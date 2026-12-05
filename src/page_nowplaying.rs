//! "Now Playing": a music ball ringed by sticks that move with the audio
//! (GStreamer `spectrum` analyser) next to the song's lyrics.
//!
//! * The sticks are drawn with cairo in one DrawingArea, animated by a frame
//!   clock callback that only runs while this page is on screen.
//! * Lyrics come from lyrics.rs (worker thread). Synced lyrics follow the
//!   music and can be clicked to seek; plain lyrics are shown as text.

use crate::app::Ctx;
use crate::audio::SPECTRUM_BINS;
use crate::lyrics::{self, Lyrics};
use crate::ui;
use gtk::glib;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;

/// Distinct frequency bars; the ring mirrors them left/right (2 x this many sticks).
const HALF: usize = 36;
/// Assumed sample rate for mapping bins to Hz (only affects which stick shows which pitch).
const RATE: f64 = 44100.0;
const F_LOW: f64 = 55.0;
const F_HIGH: f64 = 12000.0;

struct Vis {
    levels: Vec<f64>,
    bass: f64,
    phase: f64,
    /// 0 = idle breathing, 1 = fully reacting to audio (fades smoothly).
    energy: f64,
    last_frame: Option<i64>,
    lyric_clock: f64,
}

struct LyricState {
    lyrics: Option<Lyrics>,
    labels: Vec<gtk::Label>,
    current: Option<usize>,
}

pub struct NowUi {
    pub root: gtk::Box,
    title: gtk::Label,
    artist: gtk::Label,
    status: gtk::Label,
    lines_box: gtk::Box,
    scroll: gtk::ScrolledWindow,
    state: RefCell<LyricState>,
    /// Line the view is currently easing towards (None = leave the scroll position alone).
    follow: Cell<Option<usize>>,
    gen: Cell<u64>,
}

// ------------------------------------------------------------------ build

pub fn build(ctx: &Rc<Ctx>) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.add_css_class("lx-content");
    root.set_hexpand(true);
    root.set_vexpand(true);

    // ---- left: ball + song
    let left = gtk::Box::new(gtk::Orientation::Vertical, 6);
    left.set_hexpand(true);
    left.set_margin_start(24);
    left.set_margin_end(12);
    left.set_margin_top(20);
    left.set_margin_bottom(20);

    let area = gtk::DrawingArea::new();
    area.add_css_class("lx-ball");
    area.set_size_request(220, 220);
    area.set_hexpand(true);
    area.set_vexpand(true);
    left.append(&area);

    let title = ui::label("Nothing playing", &["lx-h2"]);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.set_max_width_chars(34);
    let artist = ui::label("Play a song to see it here", &["lx-sub"]);
    artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
    artist.set_max_width_chars(40);
    left.append(&title);
    left.append(&artist);
    root.append(&left);

    // ---- right: lyrics
    let right = gtk::Box::new(gtk::Orientation::Vertical, 4);
    right.set_hexpand(true);
    right.set_margin_start(12);
    right.set_margin_end(24);
    right.set_margin_top(24);
    right.set_margin_bottom(12);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let heading = ui::label("LYRICS", &["lx-mono"]);
    heading.set_xalign(0.0);
    let status = ui::label("", &["lx-mono"]);
    status.set_hexpand(true);
    status.set_xalign(1.0);
    head.append(&heading);
    head.append(&status);
    right.append(&head);

    let lines_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
    lines_box.set_margin_start(6);
    lines_box.set_margin_end(10);
    let scroll = ui::scrolled(&lines_box);
    right.append(&scroll);
    root.append(&right);

    let now = NowUi {
        root: root.clone(),
        title,
        artist,
        status,
        lines_box,
        scroll: scroll.clone(),
        state: RefCell::new(LyricState {
            lyrics: None,
            labels: Vec::new(),
            current: None,
        }),
        follow: Cell::new(None),
        gen: Cell::new(0),
    };
    show_message(&now, "Lyrics appear here while a song plays.");
    let _ = ctx.now_ui.set(now);

    // ---- animation: runs only while the page is mapped
    let vis = Rc::new(RefCell::new(Vis {
        levels: vec![0.0; HALF],
        bass: 0.0,
        phase: 0.0,
        energy: 0.0,
        last_frame: None,
        lyric_clock: 0.0,
    }));
    {
        let vis = vis.clone();
        area.set_draw_func(move |area, cr, w, h| draw_ball(area, cr, w, h, &vis.borrow()));
    }
    let weak = Rc::downgrade(ctx);
    let vis2 = vis.clone();
    area.add_tick_callback(move |area, clock| {
        let Some(ctx) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let t = clock.frame_time();
        let dt = {
            let v = vis2.borrow();
            v.last_frame
                .map(|l| ((t - l) as f64 / 1e6).clamp(0.0, 0.1))
                .unwrap_or(0.016)
        };
        step_visual(&ctx, &mut vis2.borrow_mut(), dt, t);
        area.queue_draw();

        // lyrics position ~10x per second
        let due = {
            let mut v = vis2.borrow_mut();
            v.lyric_clock += dt;
            if v.lyric_clock >= 0.1 {
                v.lyric_clock = 0.0;
                true
            } else {
                false
            }
        };
        if due {
            update_lyric_position(&ctx);
        }
        glib::ControlFlow::Continue
    });

    // ---- smooth scrolling of the lyrics towards the highlighted line
    let weak = Rc::downgrade(ctx);
    scroll.add_tick_callback(move |_, _| {
        let Some(ctx) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if let Some(ui) = ctx.now_ui.get() {
            ease_scroll(ui);
        }
        glib::ControlFlow::Continue
    });

    root
}

// ------------------------------------------------------------------ visual

/// Maps the analyser's linear bins to `HALF` log-spaced stick levels (0..1).
fn map_bands(spec: &[f32]) -> [f64; HALF] {
    let mut out = [0.0f64; HALF];
    if spec.len() < 8 {
        return out;
    }
    let n = spec.len();
    let bin_hz = RATE / 2.0 / n as f64;
    let ratio = F_HIGH / F_LOW;
    for (k, slot) in out.iter_mut().enumerate() {
        let f0 = F_LOW * ratio.powf(k as f64 / HALF as f64);
        let f1 = F_LOW * ratio.powf((k + 1) as f64 / HALF as f64);
        let b0 = ((f0 / bin_hz).floor() as usize).min(n - 1);
        let b1 = ((f1 / bin_hz).ceil() as usize).clamp(b0 + 1, n);
        let mut db = f64::NEG_INFINITY;
        for v in &spec[b0..b1] {
            db = db.max(*v as f64);
        }
        // treble carries less energy: tilt the curve upwards a little
        let tilt = 16.0 * k as f64 / HALF as f64;
        let x = ((db + tilt + 72.0) / 72.0).clamp(0.0, 1.0);
        *slot = x.powf(1.5);
    }
    out
}

fn step_visual(ctx: &Rc<Ctx>, v: &mut Vis, dt: f64, frame_time: i64) {
    v.last_frame = Some(frame_time);
    v.phase += dt;
    let playing = ctx.player.borrow().playing;
    let spec: Vec<f32> = if playing {
        ctx.engine
            .borrow()
            .as_ref()
            .map(|e| e.spectrum.borrow().clone())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let target_energy = if playing && !spec.is_empty() { 1.0 } else { 0.0 };
    v.energy += (target_energy - v.energy) * (1.0 - (-dt * 6.0).exp());

    let mapped = map_bands(&spec);
    let attack = 1.0 - (-dt * 30.0).exp();
    let release = 1.0 - (-dt * 7.0).exp();
    for k in 0..HALF {
        let idle = 0.05 + 0.03 * (v.phase * 1.6 + k as f64 * 0.45).sin();
        let target = mapped[k] * v.energy + idle * (1.0 - v.energy);
        let cur = v.levels[k];
        v.levels[k] = cur + (target - cur) * if target > cur { attack } else { release };
    }
    let bass = v.levels[..5].iter().sum::<f64>() / 5.0;
    v.bass += (bass - v.bass) * (1.0 - (-dt * 14.0).exp());
}

fn draw_ball(area: &gtk::DrawingArea, cr: &gtk::cairo::Context, w: i32, h: i32, v: &Vis) {
    #[allow(deprecated)]
    let c = area.style_context().color();
    let (ar, ag, ab) = (c.red() as f64, c.green() as f64, c.blue() as f64);
    let (w, h) = (w as f64, h as f64);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let side = w.min(h);
    if side < 40.0 {
        return;
    }

    let ball_r = side * 0.17 * (1.0 + 0.10 * v.bass);
    let gap = ball_r + side * 0.04;
    let max_len = (side * 0.5 - gap - side * 0.02).max(side * 0.06);
    let min_len = side * 0.018;
    let n = HALF * 2;
    let thick = (TAU * gap / n as f64 * 0.42).clamp(2.0, 9.0);

    cr.set_line_cap(gtk::cairo::LineCap::Round);
    for j in 0..n {
        let k = if j < HALF { j } else { n - 1 - j };
        let lvl = v.levels[k].clamp(0.0, 1.0);
        // bass at the bottom centre, treble at the top; mirrored left/right
        let ang = FRAC_PI_2 + (j as f64 + 0.5) / n as f64 * TAU;
        let (s, co) = ang.sin_cos();
        let len = min_len + lvl * max_len;
        let (x0, y0) = (cx + co * gap, cy + s * gap);
        let (x1, y1) = (cx + co * (gap + len), cy + s * (gap + len));

        // soft glow under the stick
        cr.set_line_width(thick * 2.6);
        cr.set_source_rgba(ar, ag, ab, 0.06 + 0.16 * lvl);
        cr.move_to(x0, y0);
        cr.line_to(x1, y1);
        let _ = cr.stroke();

        // stick: accent colour, whiter as it gets louder
        let m = lvl * 0.55;
        cr.set_line_width(thick);
        cr.set_source_rgba(
            ar + (1.0 - ar) * m,
            ag + (1.0 - ag) * m,
            ab + (1.0 - ab) * m,
            0.50 + 0.50 * lvl,
        );
        cr.move_to(x0, y0);
        cr.line_to(x1, y1);
        let _ = cr.stroke();
    }

    // halo behind the ball, pulsing with the bass
    let halo = gtk::cairo::RadialGradient::new(cx, cy, ball_r * 0.8, cx, cy, ball_r * (1.6 + 0.5 * v.bass));
    halo.add_color_stop_rgba(0.0, ar, ag, ab, 0.28 + 0.25 * v.bass);
    halo.add_color_stop_rgba(1.0, ar, ag, ab, 0.0);
    let _ = cr.set_source(&halo);
    cr.arc(cx, cy, ball_r * (1.6 + 0.5 * v.bass), 0.0, TAU);
    let _ = cr.fill();

    // the ball: lit from the upper left
    let ball = gtk::cairo::RadialGradient::new(
        cx - ball_r * 0.35,
        cy - ball_r * 0.40,
        ball_r * 0.05,
        cx,
        cy,
        ball_r,
    );
    ball.add_color_stop_rgba(0.0, ar + (1.0 - ar) * 0.55, ag + (1.0 - ag) * 0.55, ab + (1.0 - ab) * 0.55, 1.0);
    ball.add_color_stop_rgba(0.55, ar, ag, ab, 1.0);
    ball.add_color_stop_rgba(1.0, ar * 0.45, ag * 0.45, ab * 0.45, 1.0);
    let _ = cr.set_source(&ball);
    cr.arc(cx, cy, ball_r, 0.0, TAU);
    let _ = cr.fill();
}

// ------------------------------------------------------------------ lyrics

fn show_message(ui: &NowUi, msg: &str) {
    ui::clear_box(&ui.lines_box);
    {
        let mut st = ui.state.borrow_mut();
        st.lyrics = None;
        st.labels.clear();
        st.current = None;
    }
    ui.follow.set(None);
    ui.status.set_text("");
    let l = ui::para(msg, &["lx-muted"]);
    l.set_xalign(0.0);
    l.set_margin_top(12);
    ui.lines_box.append(&l);
}

fn spacer() -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.set_size_request(-1, 150);
    b
}

fn show_lyrics(ctx: &Rc<Ctx>, ui: &NowUi, ly: Lyrics) {
    ui::clear_box(&ui.lines_box);
    let mut labels = Vec::with_capacity(ly.lines.len());
    ui.lines_box.append(&spacer());
    for (t, text) in &ly.lines {
        let shown = if text.is_empty() && ly.synced { "\u{266A}" } else { text.as_str() };
        let l = gtk::Label::new(Some(shown));
        l.set_xalign(0.0);
        l.set_wrap(true);
        l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        l.add_css_class(if ly.synced { "lx-lyric" } else { "lx-lyric-plain" });
        if ly.synced {
            l.set_cursor_from_name(Some("pointer"));
            let g = gtk::GestureClick::new();
            let c = ctx.clone();
            let secs = *t;
            g.connect_released(move |_, _, _, _| c.seek(secs));
            l.add_controller(g);
        }
        ui.lines_box.append(&l);
        labels.push(l);
    }
    ui.lines_box.append(&spacer());
    ui.status.set_text(&format!(
        "{}{}",
        ly.source.to_uppercase(),
        if ly.synced { "" } else { " \u{00B7} NOT SYNCED" }
    ));
    {
        let mut st = ui.state.borrow_mut();
        st.lyrics = Some(ly);
        st.labels = labels;
        st.current = None;
    }
    ui.scroll.vadjustment().set_value(0.0);
    ui.follow.set(None);
    update_lyric_position(ctx);
}

/// Called whenever a new song starts playing.
pub fn track_changed(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.now_ui.get() else {
        return;
    };
    let g = ui.gen.get() + 1;
    ui.gen.set(g);
    let Some(t) = ctx.current_track() else {
        ui.title.set_text("Nothing playing");
        ui.artist.set_text("Play a song to see it here");
        show_message(ui, "Lyrics appear here while a song plays.");
        return;
    };
    ui.title.set_text(&t.title);
    ui.artist.set_text(if t.artist.is_empty() { "Unknown artist" } else { &t.artist });
    show_message(ui, "Looking for lyrics\u{2026}");

    let query = lyrics::Query {
        path: t.path.clone(),
        title: t.title.clone(),
        artist: t.artist.clone(),
        album: t.album.clone(),
        duration: t.duration,
        online: ctx.settings.borrow().lyrics_online,
    };
    let online = query.online;
    let (tx, rx) = async_channel::bounded::<Option<Lyrics>>(1);
    std::thread::spawn(move || {
        let _ = tx.send_blocking(lyrics::find(&query));
    });
    let weak = Rc::downgrade(ctx);
    glib::spawn_future_local(async move {
        let found = rx.recv().await.ok().flatten();
        let Some(ctx) = weak.upgrade() else {
            return;
        };
        let Some(ui) = ctx.now_ui.get() else {
            return;
        };
        if ui.gen.get() != g {
            return; // another song started meanwhile
        }
        match found {
            Some(ly) => show_lyrics(&ctx, ui, ly),
            None => show_message(
                ui,
                if online {
                    "No lyrics found for this song.\n\nTip: put a .lrc file with the same name next to the audio file to add your own."
                } else {
                    "No local lyrics found.\n\nPut a .lrc file with the same name next to the audio file, or turn on \"Look up lyrics online\" in Settings > General."
                },
            ),
        }
    });
}

/// Highlights the line that matches the playback position.
fn update_lyric_position(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.now_ui.get() else {
        return;
    };
    let pos = ctx.pos_dur().0;
    let mut st = ui.state.borrow_mut();
    let Some(ly) = st.lyrics.as_ref() else {
        return;
    };
    // show a line a touch early so it is readable when it is sung
    let idx = lyrics::current_line(ly, pos + 0.25);
    if idx == st.current {
        return;
    }
    if let Some(old) = st.current.and_then(|i| st.labels.get(i)) {
        old.remove_css_class("lx-lyric-cur");
        old.add_css_class("lx-lyric");
    }
    if let Some(new) = idx.and_then(|i| st.labels.get(i)) {
        new.remove_css_class("lx-lyric");
        new.add_css_class("lx-lyric-cur");
    }
    st.current = idx;
    drop(st);
    if idx.is_some() {
        ui.follow.set(idx);
    }
}

fn ease_scroll(ui: &NowUi) {
    let Some(i) = ui.follow.get() else {
        return;
    };
    let label = ui.state.borrow().labels.get(i).cloned();
    let Some(label) = label else {
        ui.follow.set(None);
        return;
    };
    let Some(r) = label.compute_bounds(&ui.lines_box) else {
        return;
    };
    let adj = ui.scroll.vadjustment();
    let page = adj.page_size();
    let max = (adj.upper() - page).max(0.0);
    let want = (r.y() as f64 + r.height() as f64 / 2.0 - page / 2.0).clamp(0.0, max);
    let cur = adj.value();
    let diff = want - cur;
    if diff.abs() < 0.6 {
        adj.set_value(want);
        ui.follow.set(None);
    } else {
        adj.set_value(cur + diff * 0.16);
    }
}

#[allow(dead_code)]
const _: () = assert!(SPECTRUM_BINS >= 64);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_maps_to_zero_and_loud_to_high() {
        let quiet = vec![-80.0f32; 256];
        assert!(map_bands(&quiet).iter().all(|v| *v < 0.05));
        let loud = vec![-5.0f32; 256];
        assert!(map_bands(&loud).iter().all(|v| *v > 0.85));
        assert_eq!(map_bands(&[]).len(), HALF);
    }

    #[test]
    fn bass_only_lights_low_sticks() {
        let mut spec = vec![-80.0f32; 256];
        for v in spec.iter_mut().take(3) {
            *v = -10.0;
        }
        let m = map_bands(&spec);
        assert!(m[0] > 0.5);
        assert!(m[HALF - 1] < 0.1);
    }
}

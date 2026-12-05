//! The persistent playback bar at the bottom of the window.

use crate::app::Ctx;
use crate::ui;
use crate::util;
use gtk::glib;
use gtk::prelude::*;
use std::rc::Rc;

pub struct Bar {
    pub title: gtk::Label,
    pub artist: gtk::Label,
    pub fav_icon: gtk::Image,
    pub fav: gtk::Button,
    pub play_icon: gtk::Image,
    pub shuffle: gtk::Button,
    pub progress: gtk::Scale,
    pub cur: gtk::Label,
    pub total: gtk::Label,
    pub volume: gtk::Scale,
    pub mute_icon: gtk::Image,
}

pub fn build(ctx: &Rc<Ctx>) -> gtk::Widget {
    let root = gtk::CenterBox::new();
    root.add_css_class("lx-bar");
    root.set_height_request(86);

    // ---- left: song info + favourite
    let left = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    left.set_margin_start(20);
    left.set_valign(gtk::Align::Center);
    left.set_size_request(230, -1);
    let info = gtk::Box::new(gtk::Orientation::Vertical, 2);
    info.set_hexpand(true);
    let title = ui::label("Nothing playing", &["lx-h3"]);
    title.set_xalign(0.0);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.set_max_width_chars(22);
    let artist = ui::label("", &["lx-muted"]);
    artist.set_xalign(0.0);
    artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
    artist.set_max_width_chars(24);
    info.append(&title);
    info.append(&artist);
    let fav = ui::icon_button("luxify-heart-symbolic", "Add to Liked Songs", 18);
    let fav_icon = fav
        .child()
        .and_downcast::<gtk::Image>()
        .expect("icon button child");
    left.append(&info);
    left.append(&fav);
    root.set_start_widget(Some(&left));

    // ---- center: transport + progress
    let center = gtk::Box::new(gtk::Orientation::Vertical, 4);
    center.set_valign(gtk::Align::Center);
    center.set_size_request(340, -1);
    let transport = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    transport.set_halign(gtk::Align::Center);
    let shuffle = ui::icon_button("luxify-shuffle-symbolic", "Shuffle: off", 18);
    let prev = ui::icon_button("luxify-prev-symbolic", "Previous", 18);
    let next = ui::icon_button("luxify-next-symbolic", "Next", 18);
    let play = gtk::Button::new();
    play.add_css_class("lx-play");
    let play_icon = ui::icon("luxify-play-symbolic", 18);
    play.set_child(Some(&play_icon));
    play.set_tooltip_text(Some("Play / Pause"));
    transport.append(&shuffle);
    transport.append(&prev);
    transport.append(&play);
    transport.append(&next);
    center.append(&transport);

    let timeline = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let cur = ui::label("00:00", &["lx-mono"]);
    let total = ui::label("00:00", &["lx-mono"]);
    let progress = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.1);
    progress.add_css_class("lx-scale");
    progress.set_draw_value(false);
    progress.set_hexpand(true);
    timeline.append(&cur);
    timeline.append(&progress);
    timeline.append(&total);
    center.append(&timeline);
    root.set_center_widget(Some(&center));

    // ---- right: volume
    let right = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    right.set_margin_end(22);
    right.set_valign(gtk::Align::Center);
    right.set_halign(gtk::Align::End);
    right.set_size_request(190, -1);
    let mute = ui::icon_button("luxify-volume-symbolic", "Mute / Unmute", 18);
    let mute_icon = mute
        .child()
        .and_downcast::<gtk::Image>()
        .expect("icon button child");
    let volume = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.01);
    volume.add_css_class("lx-scale");
    volume.set_draw_value(false);
    volume.set_size_request(110, -1);
    volume.set_value(ctx.settings.borrow().volume);
    right.append(&mute);
    right.append(&volume);
    root.set_end_widget(Some(&right));

    // ---- wiring
    let c = ctx.clone();
    play.connect_clicked(move |_| c.toggle_play());
    let c = ctx.clone();
    prev.connect_clicked(move |_| c.prev());
    let c = ctx.clone();
    next.connect_clicked(move |_| c.next());
    let c = ctx.clone();
    shuffle.connect_clicked(move |_| c.toggle_shuffle());
    let c = ctx.clone();
    mute.connect_clicked(move |_| c.toggle_mute());
    let c = ctx.clone();
    fav.connect_clicked(move |_| {
        let id = c.player.borrow().current;
        match id {
            Some(id) => c.toggle_fav(id),
            None => c.toast("Play a song first, then tap the heart to like it."),
        }
    });
    let c = ctx.clone();
    progress.connect_change_value(move |_, _, v| {
        if c.player.borrow().current.is_some() {
            c.seek(v.max(0.0));
        }
        glib::Propagation::Proceed
    });
    let c = ctx.clone();
    volume.connect_value_changed(move |s| c.set_volume(s.value()));

    let _ = ctx.bar.set(Bar {
        title,
        artist,
        fav_icon,
        fav,
        play_icon,
        shuffle,
        progress,
        cur,
        total,
        volume,
        mute_icon,
    });
    ctx.update_bar();
    root.upcast()
}

impl Ctx {
    /// Refreshes every part of the bar from the current state.
    pub fn update_bar(&self) {
        let Some(bar) = self.bar.get() else {
            return;
        };
        let (playing, cur_id, fresh) = {
            let p = self.player.borrow();
            (p.playing, p.current, p.shown_duration == 0)
        };
        let track = self.current_track();
        match &track {
            Some(t) => {
                bar.title.set_text(&t.title);
                bar.artist.set_text(if t.artist.is_empty() {
                    "Unknown artist"
                } else {
                    &t.artist
                });
                if fresh {
                    bar.progress.set_range(0.0, (t.duration as f64).max(1.0));
                    bar.progress.set_value(0.0);
                    bar.cur.set_text("00:00");
                    bar.total.set_text(&util::fmt_time(t.duration));
                }
            }
            None => {
                bar.title.set_text("Nothing playing");
                bar.artist.set_text("");
                bar.progress.set_range(0.0, 1.0);
                bar.progress.set_value(0.0);
                bar.cur.set_text("00:00");
                bar.total.set_text("00:00");
            }
        }
        bar.play_icon.set_icon_name(Some(if playing {
            "luxify-pause-symbolic"
        } else {
            "luxify-play-symbolic"
        }));

        let fav = cur_id.map(|id| self.lib.borrow().is_fav(id)).unwrap_or(false);
        bar.fav_icon.set_icon_name(Some(if fav {
            "luxify-heart-filled-symbolic"
        } else {
            "luxify-heart-symbolic"
        }));
        if fav {
            bar.fav.add_css_class("lx-on");
        } else {
            bar.fav.remove_css_class("lx-on");
        }
        bar.fav.set_tooltip_text(Some(if fav {
            "Remove from Liked Songs"
        } else {
            "Add to Liked Songs"
        }));

        let (shuffle, muted) = {
            let s = self.settings.borrow();
            (s.shuffle, s.muted)
        };
        if shuffle {
            bar.shuffle.add_css_class("lx-on");
        } else {
            bar.shuffle.remove_css_class("lx-on");
        }
        bar.shuffle
            .set_tooltip_text(Some(if shuffle { "Shuffle: on" } else { "Shuffle: off" }));
        bar.mute_icon.set_icon_name(Some(if muted {
            "luxify-volume-muted-symbolic"
        } else {
            "luxify-volume-symbolic"
        }));
    }
}

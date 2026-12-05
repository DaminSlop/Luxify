//! Application context: window, styling, playback control, shortcuts,
//! Discord presence and the glue between every page.

use crate::audio::{self, Engine, EngineEvent};
use crate::hotkeys::Hotkeys;
use crate::ipc::Cmd;
use crate::keys::{self, Action, Tok};
use crate::library::{Library, Sel, Track};
use crate::presence::{self, Presence};
use crate::settings::Settings;
use crate::{css, paths, theme, util};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct PlayerState {
    pub queue: Vec<u64>,
    pub pos: usize,
    pub current: Option<u64>,
    pub playing: bool,
    pub last_seek: Option<Instant>,
    pub ticking: bool,
    pub fail_streak: usize,
    pub shown_duration: u32,
}

/// Luxify's own Discord application (public by design, safe to ship).
pub const DEFAULT_DISCORD_CLIENT_ID: &str = "1578522447890874449";

pub struct Ctx {
    pub app: gtk::Application,
    pub window: gtk::ApplicationWindow,
    pub cmd_tx: async_channel::Sender<Cmd>,

    pub settings: RefCell<Settings>,
    pub lib: RefCell<Library>,
    pub engine: RefCell<Option<Engine>>,
    pub web: RefCell<Option<crate::webplayer::WebPlayer>>,
    pub web_panel: gtk::Box,
    pub web_mode: Cell<bool>,
    pub audio_error: RefCell<String>,
    pub presence: RefCell<Option<Presence>>,
    pub hotkeys: RefCell<Option<Hotkeys>>,
    pub hotkey_note: RefCell<String>,
    pub player: RefCell<PlayerState>,
    pub cur_sel: RefCell<Sel>,

    // widgets
    pub root_stack: gtk::Stack,
    pub bg: gtk::Box,
    pub dim: gtk::Box,
    pub toast_rev: gtk::Revealer,
    pub toast_label: gtk::Label,
    toast_gen: Rc<Cell<u32>>,
    style_provider: gtk::CssProvider,
    bg_provider: gtk::CssProvider,
    pub bar: OnceCell<crate::bar::Bar>,
    pub lib_ui: OnceCell<crate::page_library::LibUi>,
    pub folder_ui: OnceCell<crate::page_folder::FolderUi>,
    pub now_ui: OnceCell<crate::page_nowplaying::NowUi>,
    pub keys_ui: RefCell<Option<crate::page_settings::KeysUi>>,
    pub settings_cat: Cell<usize>,
    pub chooser: RefCell<Option<gtk::FileChooserNative>>,
    pub splash_tick: RefCell<Option<gtk::TickCallbackId>>,

    // key handling
    pub capture: RefCell<Option<Action>>,
    held: RefCell<Vec<&'static str>>,
    seq_mods: RefCell<Vec<&'static str>>,
    key_dirty: Cell<bool>,

    style_pending: Cell<bool>,
    save_pending: Cell<bool>,
    shut: Cell<bool>,
}

/// CSS that points at the bundled images (the paths are only known at run time).
fn asset_css() -> String {
    let dir = paths::assets_dir();
    let uri = |f: &str| gio::File::for_path(dir.join(f)).uri().to_string();
    let rule = |class: &str, file: &str, pos: &str| {
        format!(
            ".{class} {{ background-image: url(\"{}\"); background-size: contain; background-repeat: no-repeat; background-position: {pos}; }}\n",
            uri(file)
        )
    };
    let mut s = String::new();
    s.push_str(&rule("lx-img-logo", "luxify-logo.png", "center"));
    s.push_str(&rule("lx-img-wordmark", "luxify-wordmark.png", "left center"));
    s.push_str(&rule("lx-img-splash", "luxify-wordmark.png", "center"));
    s
}

/// Does the desktop ask for a dark appearance? (GNOME colour-scheme, then theme name.)
fn system_prefers_dark() -> bool {
    if let Some(src) = gio::SettingsSchemaSource::default() {
        if let Some(schema) = src.lookup("org.gnome.desktop.interface", true) {
            if schema.has_key("color-scheme") {
                let s = gio::Settings::new("org.gnome.desktop.interface");
                match s.string("color-scheme").as_str() {
                    "prefer-dark" => return true,
                    "prefer-light" => return false,
                    _ => {}
                }
            }
        }
    }
    if let Some(gs) = gtk::Settings::default() {
        if gs.is_gtk_application_prefer_dark_theme() {
            return true;
        }
        if let Some(name) = gs.gtk_theme_name() {
            return name.to_lowercase().contains("dark");
        }
    }
    true
}

impl Ctx {
    pub fn new(
        app: &gtk::Application,
        settings: Settings,
        cmd_tx: async_channel::Sender<Cmd>,
    ) -> Rc<Ctx> {
        let display = gdk::Display::default().expect("Luxify needs a graphical session");
        gtk::IconTheme::for_display(&display).add_search_path(paths::assets_dir().join("icons"));

        let asset_provider = gtk::CssProvider::new();
        asset_provider.load_from_data(&asset_css());
        gtk::style_context_add_provider_for_display(
            &display,
            &asset_provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        let style_provider = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(
            &display,
            &style_provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
        );
        let bg_provider = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(
            &display,
            &bg_provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 2,
        );

        let window = gtk::ApplicationWindow::new(app);
        window.set_title(Some("Luxify"));
        window.set_default_size(settings.window_width, settings.window_height);
        window.set_size_request(760, 520);
        window.set_icon_name(Some(crate::APP_ID));
        window.add_css_class("lx-window");

        // Layers: background image < dimmer < pages < toast.
        let overlay = gtk::Overlay::new();
        let bg = gtk::Box::new(gtk::Orientation::Vertical, 0);
        bg.set_widget_name("lx-bg");
        bg.set_hexpand(true);
        bg.set_vexpand(true);
        overlay.set_child(Some(&bg));
        let dim = gtk::Box::new(gtk::Orientation::Vertical, 0);
        dim.add_css_class("lx-bgdim");
        dim.set_can_target(false);
        dim.set_visible(false);
        overlay.add_overlay(&dim);
        overlay.set_measure_overlay(&dim, false);

        let root_stack = gtk::Stack::new();
        root_stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        root_stack.set_transition_duration(180);
        root_stack.set_hexpand(true);
        root_stack.set_vexpand(true);
        overlay.add_overlay(&root_stack);

        let toast_label = gtk::Label::new(None);
        let toast_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        toast_box.add_css_class("lx-toast");
        toast_box.append(&toast_label);
        let toast_rev = gtk::Revealer::new();
        toast_rev.set_transition_type(gtk::RevealerTransitionType::SlideUp);
        toast_rev.set_halign(gtk::Align::Center);
        toast_rev.set_valign(gtk::Align::End);
        toast_rev.set_can_target(false);
        toast_rev.set_child(Some(&toast_box));
        overlay.add_overlay(&toast_rev);
        overlay.set_measure_overlay(&toast_rev, false);

        // Panel for the official YouTube player (hidden unless a YouTube track plays).
        let web_panel = gtk::Box::new(gtk::Orientation::Vertical, 6);
        web_panel.add_css_class("lx-webpanel");
        web_panel.set_halign(gtk::Align::End);
        web_panel.set_valign(gtk::Align::End);
        web_panel.set_margin_end(18);
        web_panel.set_margin_bottom(104);
        web_panel.set_size_request(336, -1);
        web_panel.set_visible(false);
        let web_title = gtk::Label::new(Some("YouTube player"));
        web_title.add_css_class("lx-webtitle");
        web_title.set_xalign(0.0);
        web_panel.append(&web_title);
        overlay.add_overlay(&web_panel);
        overlay.set_measure_overlay(&web_panel, false);

        window.set_child(Some(&overlay));

        let initial_sel = Sel::from_key(&settings.last_playlist);
        Rc::new(Ctx {
            app: app.clone(),
            window,
            cmd_tx,
            settings: RefCell::new(settings),
            lib: RefCell::new(Library::default()),
            engine: RefCell::new(None),
            web: RefCell::new(None),
            web_panel,
            web_mode: Cell::new(false),
            audio_error: RefCell::new(String::new()),
            presence: RefCell::new(None),
            hotkeys: RefCell::new(None),
            hotkey_note: RefCell::new(String::new()),
            player: RefCell::new(PlayerState::default()),
            cur_sel: RefCell::new(initial_sel),
            root_stack,
            bg,
            dim,
            toast_rev,
            toast_label,
            toast_gen: Rc::new(Cell::new(0)),
            style_provider,
            bg_provider,
            bar: OnceCell::new(),
            lib_ui: OnceCell::new(),
            folder_ui: OnceCell::new(),
            now_ui: OnceCell::new(),
            keys_ui: RefCell::new(None),
            settings_cat: Cell::new(0),
            chooser: RefCell::new(None),
            splash_tick: RefCell::new(None),
            capture: RefCell::new(None),
            held: RefCell::new(Vec::new()),
            seq_mods: RefCell::new(Vec::new()),
            key_dirty: Cell::new(false),
            style_pending: Cell::new(false),
            save_pending: Cell::new(false),
            shut: Cell::new(false),
        })
    }

    /// Shows the loading screen immediately, then initialises in the background
    /// of the main loop (so the first frame is the splash, not a frozen window).
    pub fn start(self: &Rc<Self>, rx: async_channel::Receiver<Cmd>) {
        let splash = crate::splash::build(self);
        self.root_stack.add_named(&splash, Some("splash"));
        self.root_stack.set_visible_child_name("splash");
        self.apply_style();

        let weak = Rc::downgrade(self);
        self.window.connect_close_request(move |_| {
            if let Some(c) = weak.upgrade() {
                c.shutdown();
            }
            glib::Propagation::Proceed
        });
        self.install_key_handler();

        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Ok(cmd) = rx.recv().await {
                match weak.upgrade() {
                    Some(c) => c.handle_cmd(cmd),
                    None => break,
                }
            }
        });

        self.window.present();
        if self.settings.borrow().start_minimized {
            self.window.minimize();
        }
        let c = self.clone();
        glib::idle_add_local_once(move || c.init());
    }

    fn init(self: &Rc<Self>) {
        *self.lib.borrow_mut() = Library::load();

        match audio::init() {
            Ok(()) => {
                let weak = Rc::downgrade(self);
                let made = Engine::new(move |ev| {
                    if let Some(c) = weak.upgrade() {
                        c.on_engine_event(ev);
                    }
                });
                match made {
                    Ok(e) => {
                        {
                            let s = self.settings.borrow();
                            e.set_volume(s.volume);
                            e.set_mute(s.muted);
                            if !s.audio_device.is_empty() {
                                if let Err(m) = e.set_device(&s.audio_device) {
                                    crate::log_warn!("{m}");
                                }
                            }
                        }
                        *self.engine.borrow_mut() = Some(e);
                    }
                    Err(m) => *self.audio_error.borrow_mut() = m,
                }
            }
            Err(m) => *self.audio_error.borrow_mut() = m,
        }
        if !self.audio_error.borrow().is_empty() {
            crate::log_err!("{}", self.audio_error.borrow());
        }

        crate::page_welcome::build(self);
        crate::page_folder::build(self);
        crate::page_library::build(self);
        self.apply_style();

        let first_run = {
            let s = self.settings.borrow();
            !s.setup_done && self.lib.borrow().tracks.is_empty()
        };
        if first_run {
            self.show_page("welcome");
        } else {
            self.settings.borrow_mut().setup_done = true;
            self.enter_main();
        }
        crate::splash::stop(self);

        self.apply_hotkeys();
        self.ensure_presence();

        let err = self.audio_error.borrow().clone();
        if !err.is_empty() {
            crate::ui::info(
                &self.window,
                "Audio engine",
                "Playback is unavailable",
                &format!("{err}\n\nYou can still browse and import music. See the README (Dependencies) for the packages to install."),
            );
        }
        if self.settings.borrow().autoplay_on_startup && !first_run {
            let sel = self.cur_sel.borrow().clone();
            let start = self.settings.borrow().last_track;
            self.play_from(&sel, Some(start));
        }
    }

    // ------------------------------------------------------------ navigation

    pub fn show_page(&self, name: &str) {
        self.root_stack.set_visible_child_name(name);
    }

    pub fn enter_main(self: &Rc<Self>) {
        let sel = {
            let s = self.settings.borrow();
            if s.remember_last_playlist {
                Sel::from_key(&s.last_playlist)
            } else {
                Sel::All
            }
        };
        let sel = if self.lib.borrow().exists(&sel) { sel } else { Sel::All };
        self.show_page("main");
        crate::page_library::select(self, sel);
    }

    // ------------------------------------------------------------ small helpers

    pub fn toast(&self, msg: &str) {
        self.toast_label.set_text(msg);
        self.toast_rev.set_reveal_child(true);
        let id = self.toast_gen.get().wrapping_add(1);
        self.toast_gen.set(id);
        let gen = self.toast_gen.clone();
        let rev = self.toast_rev.clone();
        glib::timeout_add_local_once(Duration::from_millis(3000), move || {
            if gen.get() == id {
                rev.set_reveal_child(false);
            }
        });
    }

    /// Coalesces bursts of changes (sliders) into a single write.
    pub fn save_settings_soon(self: &Rc<Self>) {
        if self.save_pending.replace(true) {
            return;
        }
        let c = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(600), move || {
            c.save_pending.set(false);
            c.settings.borrow().save();
        });
    }

    pub fn save_library(&self) {
        self.lib.borrow().save();
    }

    /// Re-applies the theme at most once per ~40 ms (slider friendly).
    pub fn apply_style_soon(self: &Rc<Self>) {
        if self.style_pending.replace(true) {
            return;
        }
        let c = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(40), move || {
            c.style_pending.set(false);
            c.apply_style();
        });
    }

    pub fn apply_style(&self) {
        let s = self.settings.borrow();
        let light = match s.theme_mode.as_str() {
            "light" => true,
            "system" => !system_prefers_dark(),
            _ => false,
        };
        let installed = if s.active_theme.is_empty() {
            None
        } else {
            theme::load_installed(&s.active_theme)
        };
        let file = installed.as_ref().map(|i| &i.file);
        let palette = theme::palette(light, &s.accent, file);
        let is_light = palette.light;

        let user_img = if !s.bg_image.is_empty() && Path::new(&s.bg_image).exists() {
            Some(PathBuf::from(&s.bg_image))
        } else {
            None
        };
        let (img, blur) = match (user_img, installed.as_ref().and_then(|i| i.image_path.clone())) {
            (Some(p), _) => (Some(p), s.bg_blur),
            (None, Some(p)) => (
                Some(p),
                file.and_then(|f| f.background.blur).unwrap_or(0.0),
            ),
            (None, None) => (None, 0.0),
        };
        let radius = file.and_then(|f| f.radius).unwrap_or(10);
        let extra = file.map(|f| f.css.as_str()).unwrap_or("");
        let text = css::build(&css::Style {
            palette,
            alpha: s.transparency,
            has_image: img.is_some(),
            radius,
            extra,
        });
        self.style_provider.load_from_data(&text);

        let bg_css = match &img {
            Some(p) => {
                let filter = if blur >= 0.5 {
                    format!(" filter: blur({}px);", blur.round() as i32)
                } else {
                    String::new()
                };
                format!(
                    "#lx-bg {{ background-image: url(\"{}\"); background-size: cover; background-position: center; background-repeat: no-repeat;{filter} }}",
                    gio::File::for_path(p).uri()
                )
            }
            None => String::new(),
        };
        self.bg_provider.load_from_data(&bg_css);
        self.dim.set_visible(img.is_some());
        if let Some(gs) = gtk::Settings::default() {
            gs.set_gtk_application_prefer_dark_theme(!is_light);
        }
    }

    // ------------------------------------------------------------ library glue

    /// Call after any change to tracks / playlists / favourites.
    pub fn lib_changed(self: &Rc<Self>) {
        self.save_library();
        self.fix_queue();
        crate::page_library::refresh_all(self);
        crate::page_folder::refresh(self);
        self.update_bar();
    }

    /// Drops removed tracks from the play queue (and stops if the current one vanished).
    fn fix_queue(self: &Rc<Self>) {
        let alive: Vec<u64> = {
            let lib = self.lib.borrow();
            self.player
                .borrow()
                .queue
                .iter()
                .copied()
                .filter(|id| lib.track(*id).is_some())
                .collect()
        };
        let gone = {
            let mut p = self.player.borrow_mut();
            let cur = p.current;
            p.queue = alive;
            match cur {
                Some(id) if !p.queue.contains(&id) => {
                    p.current = None;
                    p.playing = false;
                    p.pos = 0;
                    true
                }
                Some(id) => {
                    p.pos = p.queue.iter().position(|x| *x == id).unwrap_or(0);
                    false
                }
                None => false,
            }
        };
        if gone {
            if let Some(e) = self.engine.borrow().as_ref() {
                e.stop();
            }
            self.push_presence();
        }
    }

    pub fn current_track(&self) -> Option<Track> {
        let id = self.player.borrow().current?;
        self.lib.borrow().track(id).cloned()
    }

    pub fn toggle_fav(self: &Rc<Self>, id: u64) {
        let now = self.lib.borrow_mut().toggle_fav(id);
        self.save_library();
        crate::page_library::on_fav_changed(self, id, now);
        self.update_bar();
    }

    // ------------------------------------------------------------ playback

    fn playable_ids(&self, sel: &Sel) -> Vec<u64> {
        self.lib
            .borrow()
            .tracks_of(sel)
            .iter()
            .filter(|t| t.playable())
            .map(|t| t.id)
            .collect()
    }

    /// Starts playing `sel` (queue = that list, shuffled when shuffle is on).
    pub fn play_from(self: &Rc<Self>, sel: &Sel, start: Option<u64>) {
        let ids = self.playable_ids(sel);
        if ids.is_empty() {
            let any_remote = !self.lib.borrow().tracks_of(sel).is_empty();
            if any_remote {
                self.toast("These songs are metadata only. Add the audio files with Import from Folder to play them.");
            } else {
                self.toast("There is nothing to play in this list yet.");
            }
            return;
        }
        let shuffle = self.settings.borrow().shuffle;
        let start = start.filter(|i| ids.contains(i));
        let (queue, pos) = if shuffle {
            (util::shuffled(&ids, start), 0)
        } else {
            let pos = start
                .and_then(|s| ids.iter().position(|i| *i == s))
                .unwrap_or(0);
            (ids, pos)
        };
        {
            let mut p = self.player.borrow_mut();
            p.queue = queue;
            p.pos = pos;
            p.fail_streak = 0;
        }
        self.start_current();
    }

    /// Plays `queue[pos]`, skipping files that are missing or unplayable.
    fn start_current(self: &Rc<Self>) {
        if self.engine.borrow().is_none() && !crate::webplayer::available() {
            self.toast("The audio engine is not available (see Settings > Advanced > logs).");
            return;
        }
        let len = self.player.borrow().queue.len();
        let mut attempts = 0;
        while attempts < len.max(1) {
            let id = {
                let p = self.player.borrow();
                p.queue.get(p.pos).copied()
            };
            let track = id.and_then(|i| self.lib.borrow().track(i).cloned());
            let Some(track) = track else {
                break;
            };
            let web_id = track.web_video_id();
            if web_id.is_none() && !track.is_streamed() && !Path::new(&track.path).exists() {
                self.toast(&format!(
                    "\"{}\" could not be found. Was the file moved or deleted?",
                    track.title
                ));
                crate::log_warn!("missing file: {}", track.path);
                self.step_pos(1);
                attempts += 1;
                continue;
            }
            let res = if let Some(vid) = web_id {
                if let Some(e) = self.engine.borrow().as_ref() {
                    e.stop();
                }
                self.play_web(&vid)
            } else {
                self.leave_web();
                self.engine
                    .borrow()
                    .as_ref()
                    .map(|e| {
                        if track.is_streamed() {
                            e.play_uri(&track.stream)
                        } else {
                            e.play_file(&track.path)
                        }
                    })
                    .unwrap_or_else(|| Err("no audio engine".into()))
            };
            match res {
                Ok(()) => {
                    {
                        let mut p = self.player.borrow_mut();
                        p.current = Some(track.id);
                        p.playing = true;
                        p.last_seek = None;
                        p.shown_duration = 0;
                    }
                    {
                        let mut s = self.settings.borrow_mut();
                        s.last_track = track.id;
                    }
                    self.save_settings_soon();
                    self.update_bar();
                    crate::page_library::mark_playing(self);
                    crate::page_nowplaying::track_changed(self);
                    self.push_presence();
                    self.ensure_ticker();
                    return;
                }
                Err(e) => {
                    crate::log_err!("cannot play {}: {e}", track.path);
                    self.toast(&format!("Could not play \"{}\".", track.title));
                    self.step_pos(1);
                    attempts += 1;
                }
            }
        }
        self.stop_playback();
    }

    /// Starts a YouTube video in the official embedded player.
    fn play_web(self: &Rc<Self>, id: &str) -> Result<(), String> {
        if !crate::webplayer::available() {
            return Err("Luxify was built without the YouTube player".into());
        }
        if self.web.borrow().is_none() {
            let weak = Rc::downgrade(self);
            let (tx, rx) = async_channel::unbounded::<crate::webplayer::WebEvent>();
            let player = crate::webplayer::WebPlayer::new(move |ev| {
                let _ = tx.try_send(ev);
            });
            self.web_panel.append(&player.widget());
            player.widget().set_size_request(336, 189);
            let (vol, muted) = {
                let s = self.settings.borrow();
                (s.volume, s.muted)
            };
            player.set_volume(vol);
            player.set_mute(muted);
            *self.web.borrow_mut() = Some(player);
            glib::spawn_future_local(async move {
                while let Ok(ev) = rx.recv().await {
                    let Some(c) = weak.upgrade() else { break };
                    if !c.web_mode.get() {
                        continue;
                    }
                    match ev {
                        crate::webplayer::WebEvent::Ended => c.on_engine_event(EngineEvent::Eos),
                        crate::webplayer::WebEvent::Error(m) => {
                            c.on_engine_event(EngineEvent::Error(m))
                        }
                    }
                }
            });
        }
        self.web_mode.set(true);
        self.web_panel.set_visible(true);
        if let Some(w) = self.web.borrow().as_ref() {
            w.load(id);
        }
        Ok(())
    }

    /// Switches back to the normal audio engine and hides the YouTube panel.
    fn leave_web(&self) {
        if self.web_mode.get() {
            if let Some(w) = self.web.borrow().as_ref() {
                w.stop();
            }
        }
        self.web_mode.set(false);
        self.web_panel.set_visible(false);
    }

    pub fn pos_dur(&self) -> (f64, Option<f64>) {
        if self.web_mode.get() {
            if let Some(w) = self.web.borrow().as_ref() {
                let d = w.duration();
                return (w.position(), (d > 0.5).then_some(d));
            }
        }
        match self.engine.borrow().as_ref() {
            Some(e) => (e.position().unwrap_or(0.0), e.duration()),
            None => (0.0, None),
        }
    }

    fn step_pos(&self, delta: i32) {
        let mut p = self.player.borrow_mut();
        let n = p.queue.len() as i32;
        if n == 0 {
            return;
        }
        p.pos = (((p.pos as i32 + delta) % n + n) % n) as usize;
    }

    pub fn stop_playback(self: &Rc<Self>) {
        if let Some(e) = self.engine.borrow().as_ref() {
            e.stop();
        }
        self.leave_web();
        self.player.borrow_mut().playing = false;
        self.update_bar();
        crate::page_library::mark_playing(self);
        self.push_presence();
    }

    pub fn toggle_play(self: &Rc<Self>) {
        let (current, playing) = {
            let p = self.player.borrow();
            (p.current, p.playing)
        };
        if current.is_none() {
            let sel = self.cur_sel.borrow().clone();
            let start = self.settings.borrow().last_track;
            self.play_from(&sel, Some(start));
            return;
        }
        if self.web_mode.get() {
            if let Some(w) = self.web.borrow().as_ref() {
                if playing {
                    w.pause();
                } else {
                    w.resume();
                }
            }
        } else if let Some(e) = self.engine.borrow().as_ref() {
            if playing {
                e.pause();
            } else {
                e.resume();
            }
        }
        self.player.borrow_mut().playing = !playing;
        self.update_bar();
        crate::page_library::mark_playing(self);
        self.push_presence();
        if !playing {
            self.ensure_ticker();
        }
    }

    pub fn next(self: &Rc<Self>) {
        if self.player.borrow().queue.is_empty() {
            // nothing queued yet: behave like Play
            self.toggle_play();
            return;
        }
        let wrapped = {
            let p = self.player.borrow();
            p.pos + 1 >= p.queue.len()
        };
        if wrapped && self.settings.borrow().shuffle {
            self.reshuffle_queue();
        } else {
            self.step_pos(1);
        }
        self.start_current();
    }

    pub fn prev(self: &Rc<Self>) {
        if self.player.borrow().queue.is_empty() {
            return;
        }
        let pos = self
            .engine
            .borrow()
            .as_ref()
            .and_then(|e| e.position())
            .unwrap_or(0.0);
        if pos > 3.0 {
            self.seek(0.0);
            return;
        }
        self.step_pos(-1);
        self.start_current();
    }

    fn reshuffle_queue(&self) {
        let mut p = self.player.borrow_mut();
        let cur = p.current;
        let mut q = util::shuffled(&p.queue.clone(), None);
        // avoid repeating the song that just finished
        if q.len() > 1 && q.first().copied() == cur {
            q.swap(0, 1);
        }
        p.queue = q;
        p.pos = 0;
    }

    pub fn seek(self: &Rc<Self>, secs: f64) {
        if self.web_mode.get() {
            if let Some(w) = self.web.borrow().as_ref() {
                w.seek(secs);
            }
        } else if let Some(e) = self.engine.borrow().as_ref() {
            e.seek(secs);
        }
        self.player.borrow_mut().last_seek = Some(Instant::now());
        self.push_presence();
    }

    pub fn set_volume(self: &Rc<Self>, v: f64) {
        if let Some(e) = self.engine.borrow().as_ref() {
            e.set_volume(v);
        }
        if let Some(w) = self.web.borrow().as_ref() {
            w.set_volume(v);
        }
        {
            let mut s = self.settings.borrow_mut();
            s.volume = v.clamp(0.0, 1.0);
        }
        self.save_settings_soon();
    }

    pub fn toggle_mute(self: &Rc<Self>) {
        let m = {
            let mut s = self.settings.borrow_mut();
            s.muted = !s.muted;
            s.muted
        };
        if let Some(e) = self.engine.borrow().as_ref() {
            e.set_mute(m);
        }
        if let Some(w) = self.web.borrow().as_ref() {
            w.set_mute(m);
        }
        self.save_settings_soon();
        self.update_bar();
    }

    pub fn toggle_shuffle(self: &Rc<Self>) {
        let on = {
            let mut s = self.settings.borrow_mut();
            s.shuffle = !s.shuffle;
            s.shuffle
        };
        self.save_settings_soon();
        // Re-order the running queue without interrupting the current song.
        let sel = self.cur_sel.borrow().clone();
        let cur = self.player.borrow().current;
        if cur.is_some() && !self.player.borrow().queue.is_empty() {
            let ids = self.playable_ids(&sel);
            let ids = if ids.iter().any(|i| Some(*i) == cur) {
                ids
            } else {
                self.player.borrow().queue.clone()
            };
            let mut p = self.player.borrow_mut();
            if on {
                p.queue = util::shuffled(&ids, cur);
                p.pos = 0;
            } else {
                p.pos = ids.iter().position(|i| Some(*i) == cur).unwrap_or(0);
                p.queue = ids;
            }
        }
        self.update_bar();
        self.toast(if on { "Shuffle on" } else { "Shuffle off" });
    }

    fn on_engine_event(self: &Rc<Self>, ev: EngineEvent) {
        match ev {
            EngineEvent::Eos => {
                let (auto, shuffle) = {
                    let s = self.settings.borrow();
                    (s.auto_next, s.shuffle)
                };
                let at_end = {
                    let p = self.player.borrow();
                    p.pos + 1 >= p.queue.len()
                };
                if auto && (shuffle || !at_end) {
                    self.next();
                } else {
                    self.stop_playback();
                }
            }
            EngineEvent::Error(msg) => {
                crate::log_err!("playback error: {msg}");
                let streak = {
                    let mut p = self.player.borrow_mut();
                    p.fail_streak += 1;
                    p.fail_streak
                };
                let title = self.current_track().map(|t| t.title).unwrap_or_default();
                self.toast(&format!("Could not play \"{title}\" (unsupported or damaged file)."));
                let n = self.player.borrow().queue.len();
                if streak < n {
                    self.next();
                } else {
                    self.stop_playback();
                }
            }
        }
    }

    /// 4 Hz UI refresh, only alive while something is playing.
    fn ensure_ticker(self: &Rc<Self>) {
        if self.player.borrow().ticking {
            return;
        }
        self.player.borrow_mut().ticking = true;
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(250), move || {
            let Some(c) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if !c.player.borrow().playing {
                c.player.borrow_mut().ticking = false;
                return glib::ControlFlow::Break;
            }
            c.tick();
            glib::ControlFlow::Continue
        });
    }

    fn tick(&self) {
        let (pos, dur) = self.pos_dur();
        let track_dur = self.current_track().map(|t| t.duration).unwrap_or(0);
        let total = dur.filter(|d| *d > 0.5).unwrap_or(track_dur as f64);
        if let Some(bar) = self.bar.get() {
            let recently_sought = self
                .player
                .borrow()
                .last_seek
                .map(|t| t.elapsed() < Duration::from_millis(500))
                .unwrap_or(false);
            let shown = total.round() as u32;
            if self.player.borrow().shown_duration != shown {
                self.player.borrow_mut().shown_duration = shown;
                bar.progress.set_range(0.0, total.max(1.0));
                bar.total.set_text(&util::fmt_time(shown));
            }
            if !recently_sought {
                bar.progress.set_value(pos);
            }
            bar.cur.set_text(&util::fmt_time(pos as u32));
        }
    }

    // ------------------------------------------------------------ commands

    pub fn handle_cmd(self: &Rc<Self>, cmd: Cmd) {
        match cmd {
            Cmd::PlayPause => self.toggle_play(),
            Cmd::Next => self.next(),
            Cmd::Prev => self.prev(),
            Cmd::Mute => self.toggle_mute(),
            Cmd::Raise => self.window.present(),
        }
    }

    // ------------------------------------------------------------ Discord

    pub fn discord_client_id(&self) -> String {
        let own = self.settings.borrow().discord.client_id.trim().to_string();
        if !own.is_empty() {
            return own;
        }
        option_env!("LUXIFY_DISCORD_CLIENT_ID")
            .unwrap_or(DEFAULT_DISCORD_CLIENT_ID)
            .to_string()
    }

    /// Starts / stops the Rich Presence worker according to the settings.
    pub fn ensure_presence(self: &Rc<Self>) {
        let enabled = self.settings.borrow().discord.enabled;
        let id = self.discord_client_id();
        if enabled && !id.is_empty() {
            let mut slot = self.presence.borrow_mut();
            match slot.as_ref() {
                Some(p) => p.set_client_id(id),
                None => *slot = Some(Presence::start(id)),
            }
            drop(slot);
            self.push_presence();
        } else if let Some(p) = self.presence.borrow().as_ref() {
            p.clear();
        }
    }

    pub fn push_presence(&self) {
        let slot = self.presence.borrow();
        let Some(p) = slot.as_ref() else {
            return;
        };
        let (opts, enabled) = {
            let d = &self.settings.borrow().discord;
            (
                presence::Opts {
                    show_song: d.show_song,
                    show_artist: d.show_artist,
                    show_artwork: d.show_artwork,
                    show_duration: d.show_duration,
                    show_status: d.show_status,
                },
                d.enabled,
            )
        };
        let (playing, has_current) = {
            let pl = self.player.borrow();
            (pl.playing, pl.current.is_some())
        };
        let Some(track) = self.current_track() else {
            p.clear();
            return;
        };
        if !enabled || !has_current {
            p.clear();
            return;
        }
        let (pos, dur) = {
            let (p, d) = self.pos_dur();
            (p, d.unwrap_or(0.0))
        };
        p.update(
            presence::NowPlaying {
                title: track.title,
                artist: track.artist,
                playing,
                position: pos,
                duration: if dur > 0.5 { dur } else { track.duration as f64 },
            },
            opts,
        );
    }

    // ------------------------------------------------------------ shortcuts

    pub fn globally_registered(&self, a: Action) -> bool {
        self.hotkeys
            .borrow()
            .as_ref()
            .map(|h| h.registered.contains(&a))
            .unwrap_or(false)
    }

    /// (Re)registers system-wide shortcuts from the settings.
    pub fn apply_hotkeys(self: &Rc<Self>) {
        let (enabled, binds) = {
            let s = self.settings.borrow();
            (s.global_binds, s.binds_list())
        };
        if enabled && self.hotkeys.borrow().is_none() {
            match Hotkeys::new(self.cmd_tx.clone()) {
                Ok(h) => *self.hotkeys.borrow_mut() = Some(h),
                Err(e) => {
                    crate::log_warn!("{e}");
                    *self.hotkey_note.borrow_mut() = e;
                    crate::page_settings::refresh_keys(self);
                    return;
                }
            }
        }
        let active = enabled && self.capture.borrow().is_none();
        let note = match self.hotkeys.borrow_mut().as_mut() {
            Some(h) => h.apply(&binds, active).join("\n"),
            None => String::new(),
        };
        for line in note.lines() {
            crate::log_warn!("{line}");
        }
        *self.hotkey_note.borrow_mut() = note;
        crate::page_settings::refresh_keys(self);
    }

    pub fn begin_capture(self: &Rc<Self>, action: Action) {
        *self.capture.borrow_mut() = Some(action);
        self.held.borrow_mut().clear();
        self.seq_mods.borrow_mut().clear();
        self.key_dirty.set(false);
        // release system-wide grabs so the key reaches this window
        self.apply_hotkeys();
        crate::page_settings::set_key_status(self, "Press the new shortcut now (Esc to cancel).", false);
    }

    fn finish_capture(self: &Rc<Self>, chord: Option<String>) {
        let Some(action) = self.capture.borrow_mut().take() else {
            return;
        };
        match chord {
            None => crate::page_settings::set_key_status(self, "Cancelled.", false),
            Some(raw) => match keys::normalize(&raw) {
                Err(e) => crate::page_settings::set_key_status(self, &e, true),
                Ok(norm) => {
                    let binds = self.settings.borrow().binds_list();
                    if let Some(other) = keys::find_conflict(&binds, action, &norm) {
                        let msg = format!(
                            "\"{}\" is already used by {}. Choose another shortcut.",
                            keys::pretty(&norm),
                            other.label()
                        );
                        crate::page_settings::set_key_status(self, &msg, true);
                    } else {
                        self.settings.borrow_mut().set_bind(action, norm.clone());
                        self.save_settings_soon();
                        let msg = format!("{} is now {}.", action.label(), keys::pretty(&norm));
                        crate::page_settings::set_key_status(self, &msg, false);
                    }
                }
            },
        }
        self.apply_hotkeys();
    }

    fn typing_focus(&self) -> bool {
        match GtkWindowExt::focus(&self.window) {
            Some(w) => w.is::<gtk::Text>() || w.is::<gtk::TextView>(),
            None => false,
        }
    }

    fn install_key_handler(self: &Rc<Self>) {
        let ctrl = gtk::EventControllerKey::new();
        ctrl.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        ctrl.connect_key_pressed(move |_, key, _, _| match weak.upgrade() {
            Some(c) => c.on_key(key, true),
            None => glib::Propagation::Proceed,
        });
        let weak = Rc::downgrade(self);
        ctrl.connect_key_released(move |_, key, _, _| {
            if let Some(c) = weak.upgrade() {
                c.on_key(key, false);
            }
        });
        self.window.add_controller(ctrl);

        // A modifier released while another window had focus would stay "held".
        let weak = Rc::downgrade(self);
        self.window.connect_is_active_notify(move |w| {
            if !w.is_active() {
                if let Some(c) = weak.upgrade() {
                    c.held.borrow_mut().clear();
                    c.seq_mods.borrow_mut().clear();
                    c.key_dirty.set(false);
                }
            }
        });
    }

    fn on_key(self: &Rc<Self>, key: gdk::Key, pressed: bool) -> glib::Propagation {
        use glib::Propagation::{Proceed, Stop};
        let capturing = self.capture.borrow().is_some();
        if capturing && pressed && key == gdk::Key::Escape {
            self.finish_capture(None);
            return Stop;
        }
        let Some(name) = key.name() else {
            return Proceed;
        };
        let Some(tok) = keys::token_from_gdk_name(&name) else {
            return if capturing && pressed { Stop } else { Proceed };
        };
        let swallow = if capturing { Stop } else { Proceed };
        match tok {
            Tok::Mod(m) => {
                if pressed {
                    let mut held = self.held.borrow_mut();
                    if held.is_empty() {
                        self.key_dirty.set(false);
                        self.seq_mods.borrow_mut().clear();
                    }
                    if !held.contains(&m) {
                        held.push(m);
                    }
                    let mut seq = self.seq_mods.borrow_mut();
                    if !seq.contains(&m) {
                        seq.push(m);
                    }
                    return swallow;
                }
                let now_empty = {
                    let mut held = self.held.borrow_mut();
                    held.retain(|h| *h != m);
                    held.is_empty()
                };
                if now_empty {
                    let seq: Vec<&'static str> = std::mem::take(&mut *self.seq_mods.borrow_mut());
                    let dirty = self.key_dirty.replace(false);
                    if !dirty && seq.len() >= 2 {
                        if capturing {
                            self.finish_capture(Some(seq.join("+")));
                        } else {
                            self.fire_modifier_chord(&seq);
                        }
                    } else if !dirty && capturing && seq.len() == 1 {
                        crate::page_settings::set_key_status(
                            self,
                            "A shortcut made only of modifiers needs two of them (e.g. Left Ctrl + Left Alt), or add a key.",
                            true,
                        );
                    }
                }
                swallow
            }
            Tok::Key(k) => {
                if !pressed {
                    return Proceed;
                }
                self.key_dirty.set(true);
                if capturing {
                    let mut parts: Vec<String> =
                        self.held.borrow().iter().map(|s| s.to_string()).collect();
                    parts.push(k);
                    self.finish_capture(Some(parts.join("+")));
                    return Stop;
                }
                if self.typing_focus() {
                    return Proceed;
                }
                let held: Vec<&'static str> = self.held.borrow().clone();
                let binds = self.settings.borrow().binds_list();
                for (action, chord) in binds {
                    if self.globally_registered(action) {
                        continue;
                    }
                    if let Ok(c) = keys::parse(&chord) {
                        if c.key.is_some() && keys::matches(&c, &held, Some(&k)) {
                            self.handle_cmd(Cmd::from(action));
                            return Stop;
                        }
                    }
                }
                Proceed
            }
        }
    }

    fn fire_modifier_chord(self: &Rc<Self>, seq: &[&'static str]) {
        let binds = self.settings.borrow().binds_list();
        for (action, chord) in binds {
            if let Ok(c) = keys::parse(&chord) {
                if c.key.is_none() && keys::matches(&c, seq, None) {
                    self.handle_cmd(Cmd::from(action));
                    return;
                }
            }
        }
    }

    // ------------------------------------------------------------ lifecycle

    /// Saves everything. Safe to call more than once.
    pub fn shutdown(&self) {
        if self.shut.replace(true) {
            return;
        }
        {
            let mut s = self.settings.borrow_mut();
            if !self.window.is_maximized() {
                let (w, h) = self.window.default_size();
                if w > 0 && h > 0 {
                    s.window_width = w;
                    s.window_height = h;
                }
            }
            let key = self.cur_sel.borrow().key();
            s.last_playlist = key;
            s.save();
        }
        self.lib.borrow().save();
        if let Some(p) = self.presence.borrow().as_ref() {
            p.shutdown();
        }
        if let Some(e) = self.engine.borrow().as_ref() {
            e.stop();
        }
        self.leave_web();
        crate::ipc::cleanup();
    }

    /// Starts a fresh copy of Luxify (loading screen included) and quits this one.
    pub fn restart(self: &Rc<Self>) {
        let exe = std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .or_else(|| std::env::current_exe().ok());
        let Some(exe) = exe else {
            self.toast("Could not find the Luxify executable to restart.");
            return;
        };
        self.shutdown();
        #[cfg(unix)]
        let spawned = std::process::Command::new("sh")
            .arg("-c")
            .arg("sleep 0.6; exec \"$0\"")
            .arg(&exe)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        #[cfg(windows)]
        let spawned = {
            use std::os::windows::process::CommandExt;
            // ping waits ~1 s so this instance has released the control port first.
            std::process::Command::new("cmd")
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                .arg("/C")
                .raw_arg(format!("ping -n 2 127.0.0.1 >nul & start \"\" \"{}\"", exe.display()))
                .spawn()
        };
        match spawned {
            Ok(_) => self.app.quit(),
            Err(e) => {
                self.shut.set(false);
                crate::log_err!("restart failed: {e}");
                self.toast(&format!("Could not restart: {e}"));
            }
        }
    }
}

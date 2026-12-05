//! Spotify and YouTube import pages.
//!
//! Both only read playlist *metadata* (title, artist, duration) through the
//! official APIs. Neither downloads or streams protected audio. Imported songs
//! that have no matching local file are listed but flagged as "not playable".

use crate::app::Ctx;
use crate::import::{self, ImportError, ImportedPlaylist};
use crate::library::Sel;
use crate::{links, ui};
use gtk::glib;
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

enum Msg {
    Status(String),
    Refresh(Option<String>),
    NeedLogin,
    Failed(String),
    Done(ImportedPlaylist),
}

// ------------------------------------------------------------------ form

struct Form {
    root: gtk::Box,
    entry: gtk::Entry,
    submit: gtk::Button,
    cancel: gtk::Button,
    spinner: gtk::Spinner,
    status_row: gtk::Box,
    status: gtk::Label,
    cancel_flag: RefCell<Option<Arc<AtomicBool>>>,
}

impl Form {
    fn new() -> Rc<Form> {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 10);

        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let entry = gtk::Entry::new();
        entry.add_css_class("lx-entry");
        entry.set_placeholder_text(Some("Paste the link here"));
        entry.set_hexpand(true);
        let submit = ui::pill("Submit", "lx-submit");
        row.append(&entry);
        row.append(&submit); // directly to the right of the input
        root.append(&row);

        let status_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        status_row.set_visible(false);
        let spinner = gtk::Spinner::new();
        let status = ui::para("", &["lx-muted"]);
        status.set_max_width_chars(70);
        status.set_hexpand(true);
        let cancel = ui::pill("Cancel", "lx-grey");
        cancel.set_visible(false);
        status_row.append(&spinner);
        status_row.append(&status);
        status_row.append(&cancel);
        root.append(&status_row);

        let e2 = entry.clone();
        entry.connect_changed(move |_| e2.remove_css_class("lx-error"));
        let s2 = submit.clone();
        entry.connect_activate(move |_| s2.emit_clicked());

        Rc::new(Form {
            root,
            entry,
            submit,
            cancel,
            spinner,
            status_row,
            status,
            cancel_flag: RefCell::new(None),
        })
    }

    fn set_status(&self, msg: &str, class: &str) {
        for c in ["lx-muted", "lx-error-text", "lx-ok-text"] {
            self.status.remove_css_class(c);
        }
        self.status.add_css_class(class);
        self.status.set_text(msg);
        self.status_row.set_visible(!msg.is_empty());
    }

    /// Loading indicator + disabled inputs while a worker is running.
    fn busy(&self, on: bool, msg: &str) {
        self.entry.set_sensitive(!on);
        self.submit.set_sensitive(!on);
        self.spinner.set_visible(on);
        if on {
            self.spinner.start();
            self.set_status(msg, "lx-muted");
        } else {
            self.spinner.stop();
            self.cancel.set_visible(false);
            *self.cancel_flag.borrow_mut() = None;
        }
    }

    fn fail(&self, msg: &str) {
        self.busy(false, "");
        self.entry.add_css_class("lx-error");
        self.set_status(msg, "lx-error-text");
    }
}

fn steps(items: &[&str]) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 14);
    card.add_css_class("lx-card");
    card.add_css_class("lx-cardpad");
    for (i, t) in items.iter().enumerate() {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        let n = ui::label(&(i + 1).to_string(), &["lx-step-num"]);
        n.set_valign(gtk::Align::Start);
        let txt = ui::para(t, &[]);
        txt.set_hexpand(true);
        txt.set_max_width_chars(64);
        row.append(&n);
        row.append(&txt);
        card.append(&row);
    }
    card
}

/// Page skeleton: back button, centred scrolling column. Returns (page, column).
fn skeleton(ctx: &Rc<Ctx>) -> (gtk::Box, gtk::Box) {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let back = ui::pill("Back", "lx-grey");
    back.set_halign(gtk::Align::Start);
    back.set_margin_top(16);
    back.set_margin_start(18);
    let c = ctx.clone();
    back.connect_clicked(move |_| c.show_page("welcome"));
    page.append(&back);

    let col = gtk::Box::new(gtk::Orientation::Vertical, 16);
    col.set_halign(gtk::Align::Center);
    col.set_width_request(560);
    col.set_margin_top(10);
    col.set_margin_bottom(40);
    col.set_margin_start(20);
    col.set_margin_end(20);
    page.append(&ui::scrolled(&col));
    (page, col)
}

fn collapsible(title: &str, body: &gtk::Box) -> gtk::Expander {
    let ex = gtk::Expander::new(Some(title));
    body.set_margin_top(10);
    ex.set_child(Some(body));
    ex
}

fn link_button(text: &str, uri: &'static str, ctx: &Rc<Ctx>) -> gtk::Button {
    let b = ui::pill(text, "lx-grey");
    b.set_halign(gtk::Align::Start);
    let c = ctx.clone();
    b.connect_clicked(move |_| {
        if let Err(e) = ui::open_uri(uri) {
            c.toast(&e);
        }
    });
    b
}

// ------------------------------------------------------------------ Spotify

#[allow(dead_code)]
pub fn build_spotify(ctx: &Rc<Ctx>) {
    let (page, col) = skeleton(ctx);

    let logo = ui::icon("luxify-spotify", 72);
    logo.set_halign(gtk::Align::Center);
    col.append(&logo);
    col.append(&steps(&[
        "Open Spotify (the desktop app or open.spotify.com).",
        "Go to the playlist you want to import.",
        "Click the three dots (\u{22EF}) next to the Play button and choose Share.",
        "Choose \"Copy link to playlist\", then paste it below.",
    ]));

    let form = Form::new();
    col.append(&form.root);

    // one-time setup (Spotify requires every app to have its own Client ID)
    let setup = gtk::Box::new(gtk::Orientation::Vertical, 10);
    setup.append(&ui::para(
        "Spotify only lets apps read playlists through its official login, and every app needs its own free Client ID (one time):",
        &[],
    ));
    setup.append(&ui::para(
        "1. Open the Spotify Developer Dashboard and click \"Create app\".\n\
         2. Add this Redirect URI:  http://127.0.0.1:43821/callback  and tick \"Web API\".\n\
         3. Save, open the app's Settings and copy the Client ID into the field below.",
        &["lx-muted"],
    ));
    setup.append(&link_button(
        "Open Spotify Developer Dashboard",
        "https://developer.spotify.com/dashboard",
        ctx,
    ));
    let cid = gtk::Entry::new();
    cid.add_css_class("lx-entry");
    cid.add_css_class("lx-sq");
    cid.set_placeholder_text(Some("Spotify Client ID"));
    cid.set_text(&ctx.settings.borrow().spotify_client_id);
    setup.append(&cid);
    setup.append(&ui::para(
        "Luxify only reads playlist details (names, artists, durations). Spotify audio is DRM protected: it is never streamed or downloaded. Under Spotify's current rules an app in development mode can read playlists you own or collaborate on.",
        &["lx-muted"],
    ));
    let expander = collapsible("Spotify app setup (required once)", &setup);
    if ctx.settings.borrow().spotify_client_id.is_empty() {
        expander.set_expanded(true);
    }
    col.append(&expander);

    let c = ctx.clone();
    let f = form.clone();
    let cid2 = cid.clone();
    let ex2 = expander.clone();
    form.submit.connect_clicked(move |_| {
        let id = match links::parse_spotify_playlist(&f.entry.text()) {
            Ok(id) => id,
            Err(e) => {
                f.fail(&e);
                return;
            }
        };
        let client = cid2.text().trim().to_string();
        if client.is_empty() {
            ex2.set_expanded(true);
            cid2.grab_focus();
            f.fail("Add your Spotify Client ID in \"Spotify app setup\" first (one time, free).");
            return;
        }
        {
            let mut s = c.settings.borrow_mut();
            if s.spotify_client_id != client {
                s.spotify_client_id = client.clone();
                s.spotify_refresh_token.clear();
            }
        }
        c.save_settings_soon();
        spotify_run(&c, &f, id, client, true);
    });
    let f = form.clone();
    form.cancel.connect_clicked(move |_| {
        if let Some(flag) = f.cancel_flag.borrow().as_ref() {
            flag.store(true, Ordering::Relaxed);
        }
    });

    ctx.root_stack.add_named(&page, Some("spotify"));
}

fn fetch_spotify(access: &str, id: &str, tx: &async_channel::Sender<Msg>) {
    let progress = |m: &str| {
        let _ = tx.send_blocking(Msg::Status(m.to_string()));
    };
    let msg = match import::spotify_fetch_playlist(access, id, &progress) {
        Ok(pl) => Msg::Done(pl),
        Err(ImportError::NeedLogin) => Msg::NeedLogin,
        Err(ImportError::Msg(m)) => Msg::Failed(m),
    };
    let _ = tx.send_blocking(msg);
}

fn spotify_run(ctx: &Rc<Ctx>, form: &Rc<Form>, id: String, client: String, allow_refresh: bool) {
    let refresh = if allow_refresh {
        ctx.settings.borrow().spotify_refresh_token.clone()
    } else {
        String::new()
    };
    let (tx, rx) = async_channel::unbounded::<Msg>();
    form.busy(true, "Connecting to Spotify...");

    if refresh.is_empty() {
        let login = match import::spotify_begin_login(&client) {
            Ok(l) => l,
            Err(e) => {
                form.fail(&e);
                return;
            }
        };
        let url = login.url.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        *form.cancel_flag.borrow_mut() = Some(cancel.clone());
        form.cancel.set_visible(true);
        match ui::open_uri(&url) {
            Ok(()) => form.set_status(
                "Approve Luxify in the browser window that just opened (waiting up to 3 minutes)...",
                "lx-muted",
            ),
            Err(_) => form.set_status(
                &format!("Could not open your browser. Open this link yourself to sign in:\n{url}"),
                "lx-muted",
            ),
        }
        let id2 = id.clone();
        std::thread::spawn(move || match login.wait(&cancel) {
            Ok(tokens) => {
                let _ = tx.send_blocking(Msg::Refresh(tokens.refresh));
                let _ = tx.send_blocking(Msg::Status("Reading the playlist...".into()));
                fetch_spotify(&tokens.access, &id2, &tx);
            }
            Err(e) => {
                let _ = tx.send_blocking(Msg::Failed(e));
            }
        });
    } else {
        let id2 = id.clone();
        let client2 = client.clone();
        std::thread::spawn(move || match import::spotify_refresh(&client2, &refresh) {
            Ok(tokens) => {
                let _ = tx.send_blocking(Msg::Refresh(tokens.refresh));
                fetch_spotify(&tokens.access, &id2, &tx);
            }
            Err(ImportError::NeedLogin) => {
                let _ = tx.send_blocking(Msg::NeedLogin);
            }
            Err(ImportError::Msg(m)) => {
                let _ = tx.send_blocking(Msg::Failed(m));
            }
        });
    }

    let c = ctx.clone();
    let f = form.clone();
    pump(
        ctx,
        form,
        rx,
        Rc::new(move || {
            // saved login expired: sign in again
            spotify_run(&c, &f, id.clone(), client.clone(), false);
        }),
    );
}

/// Moves worker messages onto the UI thread.
fn pump(ctx: &Rc<Ctx>, form: &Rc<Form>, rx: async_channel::Receiver<Msg>, on_need_login: Rc<dyn Fn()>) {
    let ctx = ctx.clone();
    let form = form.clone();
    glib::spawn_future_local(async move {
        while let Ok(msg) = rx.recv().await {
            match msg {
                Msg::Status(s) => form.set_status(&s, "lx-muted"),
                Msg::Refresh(t) => {
                    if let Some(t) = t {
                        ctx.settings.borrow_mut().spotify_refresh_token = t;
                        ctx.save_settings_soon();
                    }
                }
                Msg::NeedLogin => {
                    ctx.settings.borrow_mut().spotify_refresh_token.clear();
                    form.busy(false, "");
                    on_need_login();
                    break;
                }
                Msg::Failed(e) => {
                    form.fail(&e);
                    break;
                }
                Msg::Done(pl) => {
                    form.busy(false, "");
                    form.set_status("", "lx-muted");
                    form.entry.set_text("");
                    finish_import(&ctx, pl);
                    break;
                }
            }
        }
    });
}

// ------------------------------------------------------------------ YouTube

#[allow(dead_code)]
pub fn build_youtube(ctx: &Rc<Ctx>) {
    let (page, col) = skeleton(ctx);

    let logo = ui::icon("luxify-youtube", 80);
    logo.set_halign(gtk::Align::Center);
    col.append(&logo);
    col.append(&steps(&[
        "Open YouTube (youtube.com or the app).",
        "Go to the playlist you want to import (Library > Playlists). It must be Public or Unlisted.",
        "Copy the playlist URL from the address bar.",
        "Return to Luxify and paste the URL below.",
    ]));
    let note = ui::para("Note: Luxify will only play audio, not video.", &["lx-note"]);
    col.append(&note);

    let form = Form::new();
    col.append(&form.root);

    let setup = gtk::Box::new(gtk::Orientation::Vertical, 10);
    setup.append(&ui::para(
        "YouTube lets apps read playlists through the YouTube Data API, which needs a free API key (one time):",
        &[],
    ));
    setup.append(&ui::para(
        "1. Open the Google Cloud Console and create a project.\n\
         2. Enable \"YouTube Data API v3\" for it.\n\
         3. Create credentials > API key and paste it below.",
        &["lx-muted"],
    ));
    setup.append(&link_button(
        "Open Google Cloud Console",
        "https://console.cloud.google.com/apis/library/youtube.googleapis.com",
        ctx,
    ));
    let key = gtk::Entry::new();
    key.add_css_class("lx-entry");
    key.add_css_class("lx-sq");
    key.set_placeholder_text(Some("YouTube Data API key"));
    key.set_text(&ctx.settings.borrow().youtube_api_key);
    setup.append(&key);
    setup.append(&ui::para(
        "Luxify reads titles, channels and durations only. It never downloads video or audio from YouTube. Songs play through YouTube's own official player, shown inside Luxify, so you can listen for free.",
        &["lx-muted"],
    ));
    let expander = collapsible("YouTube API key (required once)", &setup);
    if ctx.settings.borrow().youtube_api_key.is_empty() {
        expander.set_expanded(true);
    }
    col.append(&expander);

    let c = ctx.clone();
    let f = form.clone();
    let key2 = key.clone();
    let ex2 = expander.clone();
    form.submit.connect_clicked(move |_| {
        let list_id = match links::parse_youtube_playlist(&f.entry.text()) {
            Ok(id) => id,
            Err(e) => {
                f.fail(&e);
                return;
            }
        };
        let api_key = key2.text().trim().to_string();
        if api_key.is_empty() {
            ex2.set_expanded(true);
            key2.grab_focus();
            f.fail("Add your YouTube API key in \"YouTube API key\" first (one time, free).");
            return;
        }
        c.settings.borrow_mut().youtube_api_key = api_key.clone();
        c.save_settings_soon();

        let (tx, rx) = async_channel::unbounded::<Msg>();
        f.busy(true, "Contacting YouTube...");
        std::thread::spawn(move || {
            let progress = |m: &str| {
                let _ = tx.send_blocking(Msg::Status(m.to_string()));
            };
            let msg = match import::youtube_fetch_playlist(&api_key, &list_id, &progress) {
                Ok(pl) => Msg::Done(pl),
                Err(e) => Msg::Failed(e),
            };
            let _ = tx.send_blocking(msg);
        });
        pump(&c, &f, rx, Rc::new(|| {}));
    });

    ctx.root_stack.add_named(&page, Some("youtube"));
}

// ------------------------------------------------------------------ result

/// Adds the fetched playlist to the library and explains what can be played.
fn finish_import(ctx: &Rc<Ctx>, pl: ImportedPlaylist) {
    let source = pl.source;
    let name = if pl.name.trim().is_empty() {
        format!("{} playlist", source.label())
    } else {
        pl.name.trim().to_string()
    };
    let (pid, total, playable) = {
        let mut lib = ctx.lib.borrow_mut();
        let pid = lib.create_playlist(&name);
        for t in &pl.tracks {
            let id = lib.add_remote(source, &t.title, &t.artist, &t.album, t.duration, &t.url);
            lib.add_to_playlist(pid, id);
        }
        // songs that match audio files already in the library become playable
        lib.relink();
        let all = lib.tracks_of(&Sel::User(pid));
        (pid, all.len(), all.iter().filter(|t| t.playable()).count())
    };
    ctx.settings.borrow_mut().setup_done = true;
    ctx.save_settings_soon();
    ctx.lib_changed();

    // songs that are still metadata-only: try to find free playable versions
    let todo: Vec<crate::audius::Item> = ctx
        .lib
        .borrow()
        .tracks_of(&Sel::User(pid))
        .iter()
        .filter(|t| !t.playable())
        .map(|t| crate::audius::Item {
            id: t.id,
            title: t.title.clone(),
            artist: t.artist.clone(),
            secs: t.duration,
        })
        .collect();
    let matching = ctx.settings.borrow().auto_match && !todo.is_empty();
    let skipped = pl.skipped;

    // `state`: (matched by Audius, Some((checked, total)) while searching, error text)
    let summary = move |matched: usize, searching: Option<(usize, usize)>, error: Option<&str>| -> String {
        let rest = total.saturating_sub(playable + matched);
        let mut text = format!("Imported {total} songs into the playlist \"{name}\".\n\n");
        if playable > 0 {
            text.push_str(&format!(
                "\u{2022} {playable} can be played now (matched with audio files already in Luxify).\n"
            ));
        }
        if matched > 0 {
            text.push_str(&format!(
                "\u{2022} {matched} matched to a free version by the same artist on Audius.\n"
            ));
        }
        if let Some((done, all)) = searching {
            text.push_str(&format!(
                "\u{2022} Looking for free versions of the rest\u{2026} {done}/{all}\n"
            ));
        } else if rest > 0 {
            let why = match source {
                crate::library::Source::Spotify => "Spotify audio is DRM protected, so Luxify can't stream it.",
                _ => "Luxify never downloads or rips YouTube audio (and this build has no YouTube player).",
            };
            text.push_str(&format!(
                "\u{2022} {rest} are listed with their details only. {why} Audius only has music its artists publish there, so most mainstream songs can't be matched. To play them, add audio files you own with Import from Folder: Luxify links them by title and artist automatically.\n"
            ));
        }
        if let Some(e) = error {
            text.push_str(&format!("\u{2022} Could not reach Audius ({e}). Your songs are still listed.\n"));
        }
        if skipped > 0 {
            text.push_str(&format!(
                "\u{2022} {skipped} items were skipped (unavailable, private, local files or podcasts).\n"
            ));
        }
        text.trim_end().to_string()
    };

    let (win, body) = ui::modal(&ctx.window, "Import finished", 480);
    body.append(&ui::para("Import finished", &["lx-h2"]));
    let initial = summary(0, if matching { Some((0, todo.len())) } else { None }, None);
    let t = ui::para(&initial, &[]);
    t.set_max_width_chars(58);
    body.append(&t);
    let open = ui::pill("Open playlist", "lx-primary");
    let close = ui::pill("Stay here", "lx-grey");
    body.append(&ui::button_row(&[&open, &close]));
    let w = win.clone();
    close.connect_clicked(move |_| w.close());
    let w = win.clone();
    let c = ctx.clone();
    open.connect_clicked(move |_| {
        w.close();
        c.enter_main();
        crate::page_library::select(&c, Sel::User(pid));
    });
    win.present();

    if !matching {
        return;
    }
    let total_todo = todo.len();
    let (tx, rx) = async_channel::unbounded::<crate::audius::MatchMsg>();
    std::thread::spawn(move || {
        crate::audius::match_all(todo, |m| {
            let _ = tx.send_blocking(m);
        });
    });
    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        use crate::audius::MatchMsg;
        let mut found = 0usize;
        let mut checked = 0usize;
        let mut error: Option<String> = None;
        while let Ok(msg) = rx.recv().await {
            match msg {
                MatchMsg::Progress(done, all) => {
                    checked = done;
                    t.set_text(&summary(found, Some((done, all)), None));
                }
                MatchMsg::Found { id, url, note } => {
                    ctx.lib.borrow_mut().set_stream(id, &url, &note);
                    found += 1;
                    t.set_text(&summary(found, Some((checked, total_todo)), None));
                }
                MatchMsg::Error(e) => error = Some(e),
                MatchMsg::Done => break,
            }
        }
        t.set_text(&summary(found, None, error.as_deref()));
        if found > 0 {
            ctx.lib_changed();
            ctx.toast(&format!("{found} imported songs are now playable."));
        }
    });
}

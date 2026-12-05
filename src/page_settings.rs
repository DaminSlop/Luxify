//! Settings: General, Themes, Advanced and Key Binds.
//!
//! The page is built lazily the first time the user opens Settings and is
//! rebuilt after "Reset application settings".

use crate::app::Ctx;
use crate::keys::{self, Action};
use crate::settings::Settings;
use crate::{audio, log, paths, theme, ui};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Widgets of the Key Binds page that other modules update (capture state,
/// status line, global-shortcut warnings).
pub struct KeysUi {
    buttons: Vec<(Action, gtk::Button)>,
    status: gtk::Label,
    note: gtk::Label,
}

const CATEGORIES: [&str; 4] = ["General", "Themes", "Advanced", "Key Binds"];
const DEFAULT_ACCENT: &str = "#F5B83D";
const MAX_BG_BYTES: u64 = 40 * 1024 * 1024;

pub fn build(ctx: &Rc<Ctx>) -> gtk::Widget {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);

    // ---- settings navigation (its own sidebar)
    let nav_col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    nav_col.add_css_class("lx-sidebar");
    nav_col.set_width_request(200);
    let head = ui::label("SETTINGS", &["lx-mono"]);
    head.set_xalign(0.0);
    head.set_margin_start(20);
    head.set_margin_top(26);
    head.set_margin_bottom(10);
    nav_col.append(&head);
    let nav = gtk::ListBox::new();
    nav.add_css_class("lx-nav");
    nav.set_selection_mode(gtk::SelectionMode::Single);
    for name in CATEGORIES {
        let l = gtk::Label::new(Some(name));
        l.set_xalign(0.0);
        nav.append(&l);
    }
    nav_col.append(&nav);
    root.append(&nav_col);

    // ---- pages
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(120);
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    stack.add_named(&ui::scrolled(&general_page(ctx)), Some("0"));
    stack.add_named(&ui::scrolled(&themes_page(ctx)), Some("1"));
    stack.add_named(&ui::scrolled(&advanced_page(ctx)), Some("2"));
    stack.add_named(&ui::scrolled(&keys_page(ctx)), Some("3"));
    root.append(&stack);

    let c = ctx.clone();
    let st = stack.clone();
    nav.connect_row_selected(move |_, row| {
        if let Some(row) = row {
            let i = row.index().max(0) as usize;
            c.settings_cat.set(i);
            st.set_visible_child_name(&i.to_string());
        }
    });
    let start = ctx.settings_cat.get().min(CATEGORIES.len() - 1);
    stack.set_visible_child_name(&start.to_string());
    if let Some(row) = nav.row_at_index(start as i32) {
        nav.select_row(Some(&row));
    }
    root.upcast()
}

fn page_box(title: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
    b.set_margin_top(30);
    b.set_margin_bottom(34);
    b.set_margin_start(36);
    b.set_margin_end(36);
    b.set_hexpand(true);
    let t = ui::label(title, &["lx-title"]);
    t.set_xalign(0.0);
    t.set_halign(gtk::Align::Start);
    t.set_margin_bottom(10);
    b.append(&t);
    b
}

fn toggle(
    ctx: &Rc<Ctx>,
    title: &str,
    sub: Option<&str>,
    value: bool,
    set: fn(&mut Settings, bool),
) -> gtk::Box {
    let c = ctx.clone();
    ui::switch_row(title, sub, value, move |on| {
        set(&mut c.settings.borrow_mut(), on);
        c.save_settings_soon();
    })
    .0
}

// =====================================================================
// General
// =====================================================================

fn device_model(devs: &[String]) -> gtk::StringList {
    let list = gtk::StringList::new(&["System default"]);
    for d in devs {
        list.append(d);
    }
    list
}

fn device_index(devs: &[String], saved: &str) -> u32 {
    devs.iter()
        .position(|d| d == saved)
        .map(|i| i as u32 + 1)
        .unwrap_or(0)
}

fn general_page(ctx: &Rc<Ctx>) -> gtk::Widget {
    let s = ctx.settings.borrow().clone();
    let page = page_box("General");

    page.append(&toggle(
        ctx,
        "Autoplay on startup",
        Some("Start playing as soon as Luxify has loaded."),
        s.autoplay_on_startup,
        |s, v| s.autoplay_on_startup = v,
    ));
    page.append(&toggle(
        ctx,
        "Automatically play next song",
        Some("Continue with the next track when a song ends."),
        s.auto_next,
        |s, v| s.auto_next = v,
    ));
    page.append(&toggle(
        ctx,
        "Remember last opened playlist",
        Some("Open the playlist you were last looking at."),
        s.remember_last_playlist,
        |s, v| s.remember_last_playlist = v,
    ));
    page.append(&toggle(
        ctx,
        "Start minimized",
        Some("Open Luxify minimized to the taskbar."),
        s.start_minimized,
        |s, v| s.start_minimized = v,
    ));
    page.append(&toggle(
        ctx,
        "Look up lyrics online",
        Some("Finds lyrics on lrclib.net (sends the song title, artist and length). .lrc files next to your songs are always used first."),
        s.lyrics_online,
        |s, v| s.lyrics_online = v,
    ));
    page.append(&toggle(
        ctx,
        "Match imported songs to free versions",
        Some("After a Spotify/YouTube import, searches audius.co for the same song by the same artist (sends title, artist and length)."),
        s.auto_match,
        |s, v| s.auto_match = v,
    ));

    // ---- audio output device
    let engine_ok = ctx.engine.borrow().is_some();
    // Device enumeration needs an initialised GStreamer, i.e. a working engine.
    let devices: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(if engine_ok {
        audio::list_output_devices()
    } else {
        Vec::new()
    }));
    let guard = Rc::new(Cell::new(false));
    let dd = gtk::DropDown::new(Some(device_model(&devices.borrow())), gtk::Expression::NONE);
    dd.add_css_class("lx-dd");
    dd.set_selected(device_index(&devices.borrow(), &s.audio_device));
    dd.set_size_request(240, -1);
    dd.set_sensitive(engine_ok);

    let refresh = ui::pill("Refresh", "lx-grey");
    refresh.set_sensitive(engine_ok);
    let control = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    control.append(&dd);
    control.append(&refresh);

    {
        let c = ctx.clone();
        let devices = devices.clone();
        let guard = guard.clone();
        dd.connect_selected_notify(move |d| {
            if guard.get() {
                return;
            }
            let idx = d.selected() as usize;
            let name = if idx == 0 {
                String::new()
            } else {
                devices.borrow().get(idx - 1).cloned().unwrap_or_default()
            };
            let res = match c.engine.borrow().as_ref() {
                Some(e) => e.set_device(&name),
                None => Err("The audio engine is not available.".to_string()),
            };
            match res {
                Ok(()) => {
                    c.settings.borrow_mut().audio_device = name;
                    c.save_settings_soon();
                }
                Err(m) => {
                    c.toast(&m);
                    crate::log_warn!("{m}");
                    let prev = device_index(&devices.borrow(), &c.settings.borrow().audio_device);
                    guard.set(true);
                    d.set_selected(prev);
                    guard.set(false);
                }
            }
        });
    }
    {
        let c = ctx.clone();
        let dd = dd.clone();
        let devices = devices.clone();
        let guard = guard.clone();
        refresh.connect_clicked(move |_| {
            let found = audio::list_output_devices();
            *devices.borrow_mut() = found;
            guard.set(true);
            dd.set_model(Some(&device_model(&devices.borrow())));
            dd.set_selected(device_index(&devices.borrow(), &c.settings.borrow().audio_device));
            guard.set(false);
            c.toast("Audio devices refreshed.");
        });
    }
    let sub = if engine_ok {
        "Where Luxify plays sound. \"System default\" follows your desktop's choice."
    } else {
        "Unavailable: the audio engine could not start (see Advanced > View logs)."
    };
    page.append(&ui::setting_row("Default audio output device", Some(sub), &control));

    // ---- restart
    let restart = ui::pill("Restart", "lx-grey");
    let c = ctx.clone();
    restart.connect_clicked(move |_| c.restart());
    page.append(&ui::setting_row(
        "Restart application",
        Some("Closes Luxify and opens it again."),
        &restart,
    ));
    page.upcast()
}

// =====================================================================
// Themes
// =====================================================================

fn to_hex(c: &gdk::RGBA) -> String {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", b(c.red()), b(c.green()), b(c.blue()))
}

fn themes_page(ctx: &Rc<Ctx>) -> gtk::Widget {
    let s = ctx.settings.borrow().clone();
    let page = page_box("Themes");

    // ---- theme mode
    page.append(&ui::section("Appearance"));
    let seg = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let mut first: Option<gtk::ToggleButton> = None;
    for (id, text) in [("dark", "Dark"), ("light", "Light"), ("system", "System")] {
        let b = gtk::ToggleButton::with_label(text);
        b.add_css_class("lx-grey");
        if let Some(g) = first.clone() {
            b.set_group(Some(&g));
        } else {
            first = Some(b.clone());
        }
        b.set_active(s.theme_mode == id);
        let c = ctx.clone();
        b.connect_toggled(move |b| {
            if b.is_active() {
                c.settings.borrow_mut().theme_mode = id.to_string();
                c.save_settings_soon();
                c.apply_style_soon();
            }
        });
        seg.append(&b);
    }
    page.append(&ui::setting_row(
        "Theme",
        Some("Dark, Light, or follow your desktop. An imported custom theme sets its own base."),
        &seg,
    ));

    // ---- accent colour
    let rgba = gdk::RGBA::parse(s.accent.as_str())
        .unwrap_or_else(|_| gdk::RGBA::new(0.96, 0.72, 0.24, 1.0));
    let picker = gtk::ColorButton::with_rgba(&rgba);
    picker.set_title("Accent colour");
    let reset_accent = ui::pill("Reset", "lx-grey");
    let accent_ctl = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    accent_ctl.append(&picker);
    accent_ctl.append(&reset_accent);
    {
        let c = ctx.clone();
        picker.connect_color_set(move |b| {
            c.settings.borrow_mut().accent = to_hex(&b.rgba());
            c.save_settings_soon();
            c.apply_style_soon();
        });
    }
    {
        let c = ctx.clone();
        let picker = picker.clone();
        reset_accent.connect_clicked(move |_| {
            if let Ok(d) = gdk::RGBA::parse(DEFAULT_ACCENT) {
                picker.set_rgba(&d);
            }
            c.settings.borrow_mut().accent = DEFAULT_ACCENT.to_string();
            c.save_settings_soon();
            c.apply_style_soon();
        });
    }
    page.append(&ui::setting_row(
        "Accent colour",
        Some("Used for highlights, the play button, sliders and the selected playlist."),
        &accent_ctl,
    ));

    // ---- transparency
    let trans = gtk::Scale::with_range(gtk::Orientation::Horizontal, 30.0, 100.0, 1.0);
    trans.add_css_class("lx-scale");
    trans.set_draw_value(true);
    trans.set_value_pos(gtk::PositionType::Right);
    trans.set_size_request(220, -1);
    trans.set_value((s.transparency * 100.0).round());
    trans.set_format_value_func(|_, v| format!("{}%", v.round() as i32));
    {
        let c = ctx.clone();
        trans.connect_value_changed(move |sc| {
            c.settings.borrow_mut().transparency = (sc.value() / 100.0).clamp(0.3, 1.0);
            c.save_settings_soon();
            c.apply_style_soon();
        });
    }
    page.append(&ui::setting_row(
        "Interface transparency",
        Some("Lower values let the desktop show through. Needs a compositor that supports transparent windows (most Wayland and X11 desktops do)."),
        &trans,
    ));

    // ---- custom themes
    page.append(&ui::section("Custom themes"));
    page.append(&ui::para(
        "Themes are single .luxtheme files that can change colours, corner radius, the background and extra styling. Download one from a friend, import it here, and switch back to the default at any time.",
        &["lx-muted"],
    ));
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.set_margin_top(8);
    fill_themes(ctx, &list);
    page.append(&list);

    let import = ui::pill("Import Theme", "lx-primary");
    let folder = ui::pill("Open themes folder", "lx-grey");
    let default_btn = ui::pill("Use default theme", "lx-grey");
    let btns = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    btns.set_margin_top(10);
    btns.append(&import);
    btns.append(&default_btn);
    btns.append(&folder);
    page.append(&btns);
    {
        let c = ctx.clone();
        let list = list.clone();
        import.connect_clicked(move |_| import_theme(&c, &list));
    }
    {
        let c = ctx.clone();
        let list = list.clone();
        default_btn.connect_clicked(move |_| {
            apply_theme(&c, "");
            fill_themes(&c, &list);
        });
    }
    folder.connect_clicked(move |_| {
        let _ = std::fs::create_dir_all(paths::themes_dir());
        let uri = gio::File::for_path(paths::themes_dir()).uri().to_string();
        let _ = ui::open_uri(&uri);
    });

    // ---- background image
    page.append(&ui::section("Image background"));
    page.append(&ui::para(
        "The image is only the backdrop. Every button, list and control stays where it is.",
        &["lx-muted"],
    ));
    let bg_label = ui::label("", &["lx-muted"]);
    bg_label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    bg_label.set_max_width_chars(28);
    let choose = ui::pill("Choose image…", "lx-grey");
    let remove = ui::pill("Remove", "lx-danger");
    let bg_ctl = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    bg_ctl.append(&bg_label);
    bg_ctl.append(&choose);
    bg_ctl.append(&remove);
    page.append(&ui::setting_row(
        "Background image",
        Some("PNG, JPEG or WebP."),
        &bg_ctl,
    ));

    let blur = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 20.0, 1.0);
    blur.add_css_class("lx-scale");
    blur.set_draw_value(true);
    blur.set_value_pos(gtk::PositionType::Right);
    blur.set_size_request(220, -1);
    blur.set_value(s.bg_blur);
    blur.set_format_value_func(|_, v| format!("{}", v.round() as i32));
    {
        let c = ctx.clone();
        blur.connect_value_changed(move |sc| {
            c.settings.borrow_mut().bg_blur = sc.value().clamp(0.0, 20.0);
            c.save_settings_soon();
            c.apply_style_soon();
        });
    }
    page.append(&ui::setting_row(
        "Background blur",
        Some("How soft the background image looks."),
        &blur,
    ));

    let sync_bg = {
        let c = ctx.clone();
        let bg_label = bg_label.clone();
        let remove = remove.clone();
        let blur = blur.clone();
        Rc::new(move || {
            let path = c.settings.borrow().bg_image.clone();
            let has = !path.is_empty();
            let name = Path::new(&path)
                .file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_default();
            bg_label.set_text(if has { "Custom image set" } else { "No image" });
            bg_label.set_tooltip_text(if has { Some(name.as_str()) } else { None });
            remove.set_sensitive(has);
            blur.set_sensitive(has);
        })
    };
    sync_bg();
    {
        let c = ctx.clone();
        let sync = sync_bg.clone();
        choose.connect_clicked(move |_| choose_background(&c, sync.clone()));
    }
    {
        let c = ctx.clone();
        let sync = sync_bg.clone();
        remove.connect_clicked(move |_| {
            let old = std::mem::take(&mut c.settings.borrow_mut().bg_image);
            remove_stored_background(&old);
            c.save_settings_soon();
            c.apply_style();
            sync();
            c.toast("Background removed.");
        });
    }
    page.upcast()
}

fn apply_theme(ctx: &Rc<Ctx>, slug: &str) {
    ctx.settings.borrow_mut().active_theme = slug.to_string();
    ctx.save_settings_soon();
    ctx.apply_style();
}

fn fill_themes(ctx: &Rc<Ctx>, list: &gtk::Box) {
    ui::clear_box(list);
    let active = ctx.settings.borrow().active_theme.clone();
    list.append(&theme_row(
        ctx,
        list,
        "",
        "Default",
        "Built-in Luxify look",
        active.is_empty(),
    ));
    for t in theme::list_installed() {
        let sub = if t.file.author.trim().is_empty() {
            format!("{} theme", t.file.mode)
        } else {
            format!("by {} · {} theme", t.file.author.trim(), t.file.mode)
        };
        list.append(&theme_row(
            ctx,
            list,
            &t.slug,
            &t.file.name,
            &sub,
            active == t.slug,
        ));
    }
}

fn theme_row(
    ctx: &Rc<Ctx>,
    list: &gtk::Box,
    slug: &str,
    name: &str,
    sub: &str,
    active: bool,
) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.add_css_class("lx-setrow");
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 3);
    texts.set_hexpand(true);
    texts.append(&ui::para(name, &["lx-h3"]));
    texts.append(&ui::para(sub, &["lx-muted"]));
    row.append(&texts);

    let apply = ui::pill(if active { "Active" } else { "Apply" }, "lx-grey");
    apply.set_sensitive(!active);
    apply.set_valign(gtk::Align::Center);
    {
        let c = ctx.clone();
        let list = list.clone();
        let slug = slug.to_string();
        apply.connect_clicked(move |_| {
            apply_theme(&c, &slug);
            fill_themes(&c, &list);
        });
    }
    row.append(&apply);

    if !slug.is_empty() {
        let del = ui::icon_button("luxify-trash-symbolic", "Delete this theme", 16);
        let c = ctx.clone();
        let list = list.clone();
        let slug = slug.to_string();
        let name = name.to_string();
        del.connect_clicked(move |_| {
            let c2 = c.clone();
            let list2 = list.clone();
            let slug2 = slug.clone();
            ui::confirm(
                &c.window,
                "Delete theme",
                &format!("Are you sure you want to delete the theme \"{name}\"?"),
                "Confirm",
                move || {
                    theme::delete_installed(&slug2);
                    if c2.settings.borrow().active_theme == slug2 {
                        apply_theme(&c2, "");
                    }
                    fill_themes(&c2, &list2);
                },
            );
        });
        row.append(&del);
    }
    row
}

fn import_theme(ctx: &Rc<Ctx>, list: &gtk::Box) {
    let chooser = gtk::FileChooserNative::new(
        Some("Import theme"),
        Some(&ctx.window),
        gtk::FileChooserAction::Open,
        Some("Import"),
        Some("Cancel"),
    );
    chooser.add_filter(&ui::theme_filter());
    let c = ctx.clone();
    let list = list.clone();
    chooser.connect_response(move |ch, resp| {
        if resp == gtk::ResponseType::Accept {
            if let Some(path) = ui::chosen_paths(ch).into_iter().next() {
                match theme::import_from_path(&path) {
                    Ok(inst) => {
                        apply_theme(&c, &inst.slug);
                        fill_themes(&c, &list);
                        c.toast(&format!("Theme \"{}\" applied.", inst.file.name));
                    }
                    Err(e) => {
                        crate::log_warn!("theme import failed: {e}");
                        ui::info(
                            &c.window,
                            "Import theme",
                            "This theme could not be imported",
                            &e,
                        );
                    }
                }
            }
        }
        c.chooser.borrow_mut().take();
    });
    chooser.show();
    *ctx.chooser.borrow_mut() = Some(chooser);
}

fn choose_background(ctx: &Rc<Ctx>, sync: Rc<dyn Fn()>) {
    let chooser = gtk::FileChooserNative::new(
        Some("Choose a background image"),
        Some(&ctx.window),
        gtk::FileChooserAction::Open,
        Some("Choose"),
        Some("Cancel"),
    );
    chooser.add_filter(&ui::image_filter());
    let c = ctx.clone();
    chooser.connect_response(move |ch, resp| {
        if resp == gtk::ResponseType::Accept {
            if let Some(path) = ui::chosen_paths(ch).into_iter().next() {
                match store_background(&path) {
                    Ok(dest) => {
                        let old = std::mem::replace(
                            &mut c.settings.borrow_mut().bg_image,
                            dest.to_string_lossy().to_string(),
                        );
                        remove_stored_background(&old);
                        c.save_settings_soon();
                        c.apply_style();
                        sync();
                    }
                    Err(e) => ui::info(&c.window, "Background image", "The image could not be used", &e),
                }
            }
        }
        c.chooser.borrow_mut().take();
    });
    chooser.show();
    *ctx.chooser.borrow_mut() = Some(chooser);
}

/// Validates the image and copies it into Luxify's data folder, so the
/// background survives the original being moved or deleted.
fn store_background(src: &Path) -> Result<PathBuf, String> {
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    let ext = match ext.as_str() {
        "png" => "png",
        "jpg" | "jpeg" => "jpg",
        "webp" => "webp",
        _ => return Err("Please choose a PNG, JPEG or WebP image.".into()),
    };
    let meta = std::fs::metadata(src).map_err(|e| format!("Cannot read the image: {e}"))?;
    if meta.len() > MAX_BG_BYTES {
        return Err("The image is too large (limit 40 MB).".into());
    }
    gdk::Texture::from_filename(src)
        .map_err(|_| "That file could not be opened as an image. It may be damaged.".to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dir = paths::data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create Luxify's data folder: {e}"))?;
    let dest = dir.join(format!("background-{stamp}.{ext}"));
    std::fs::copy(src, &dest).map_err(|e| format!("Cannot store the image: {e}"))?;
    Ok(dest)
}

/// Deletes a stored background copy (never anything outside Luxify's data folder).
fn remove_stored_background(path: &str) {
    if path.is_empty() {
        return;
    }
    let p = Path::new(path);
    let ours = p.parent() == Some(paths::data_dir().as_path())
        && p.file_name()
            .map(|n| n.to_string_lossy().starts_with("background-"))
            .unwrap_or(false);
    if ours {
        let _ = std::fs::remove_file(p);
    }
}

// =====================================================================
// Advanced
// =====================================================================

fn advanced_page(ctx: &Rc<Ctx>) -> gtk::Widget {
    let s = ctx.settings.borrow().clone();
    let page = page_box("Advanced");

    // ---- Discord Rich Presence
    page.append(&ui::section("Discord Rich Presence"));
    let warn = ui::para("", &["lx-warn-text"]);
    let update_warn = {
        let c = ctx.clone();
        let warn = warn.clone();
        Rc::new(move || {
            let d = c.settings.borrow().discord.clone();
            let missing = d.enabled && c.discord_client_id().is_empty();
            warn.set_text(if missing {
                "Add your Discord Application ID below to start showing your music."
            } else {
                ""
            });
            warn.set_visible(missing);
        })
    };

    let c = ctx.clone();
    let uw = update_warn.clone();
    let (row, _) = ui::switch_row(
        "Enable Discord Rich Presence",
        Some("Show what you are listening to on your Discord profile (needs the Discord desktop app running)."),
        s.discord.enabled,
        move |on| {
            c.settings.borrow_mut().discord.enabled = on;
            c.save_settings_soon();
            c.ensure_presence();
            uw();
        },
    );
    page.append(&row);
    page.append(&warn);

    let opts: [(&str, &str, bool, fn(&mut Settings, bool)); 5] = [
        ("Show current song", "The title of the song that is playing.", s.discord.show_song, |s, v| s.discord.show_song = v),
        ("Show artist name", "The artist, under the title.", s.discord.show_artist, |s, v| s.discord.show_artist = v),
        ("Show album artwork", "Luxify's artwork asset (see the README) as the large image.", s.discord.show_artwork, |s, v| s.discord.show_artwork = v),
        ("Show playback duration", "A live progress timer for the song.", s.discord.show_duration, |s, v| s.discord.show_duration = v),
        ("Show listening status", "Paused / playing state.", s.discord.show_status, |s, v| s.discord.show_status = v),
    ];
    for (title, sub, value, set) in opts {
        let c = ctx.clone();
        let (row, _) = ui::switch_row(title, Some(sub), value, move |on| {
            set(&mut c.settings.borrow_mut(), on);
            c.save_settings_soon();
            c.push_presence();
        });
        page.append(&row);
    }

    let id_entry = gtk::Entry::new();
    id_entry.add_css_class("lx-entry");
    id_entry.set_placeholder_text(Some("Discord Application ID"));
    id_entry.set_text(&s.discord.client_id);
    id_entry.set_size_request(230, -1);
    id_entry.set_max_length(32);
    let apply_id = ui::pill("Apply", "lx-grey");
    let id_ctl = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    id_ctl.append(&id_entry);
    id_ctl.append(&apply_id);
    page.append(&ui::setting_row(
        "Custom Discord Application ID (optional)",
        Some("Luxify already includes its own Discord application, so you can leave this empty. Only fill it in to show your own app name and art."),
        &id_ctl,
    ));
    {
        let c = ctx.clone();
        let entry = id_entry.clone();
        let uw = update_warn.clone();
        let apply = move || {
            let raw = entry.text().trim().to_string();
            if !raw.is_empty() && !raw.chars().all(|ch| ch.is_ascii_digit()) {
                c.toast("A Discord Application ID only contains digits.");
                return;
            }
            c.settings.borrow_mut().discord.client_id = raw;
            c.save_settings_soon();
            c.ensure_presence();
            uw();
            c.toast("Discord Application ID saved.");
        };
        let apply = Rc::new(apply);
        let a2 = apply.clone();
        apply_id.connect_clicked(move |_| a2());
        id_entry.connect_activate(move |_| apply());
    }
    update_warn();

    // ---- diagnostics
    page.append(&ui::section("Diagnostics"));
    let (row, _) = ui::switch_row(
        "Enable debug logging",
        Some("Write extra detail to the log file. Leave off unless you are chasing a problem."),
        s.debug_logging,
        {
            let c = ctx.clone();
            move |on| {
                c.settings.borrow_mut().debug_logging = on;
                c.save_settings_soon();
                log::set_debug(on);
            }
        },
    );
    page.append(&row);

    let view = ui::pill("View logs", "lx-grey");
    let c = ctx.clone();
    view.connect_clicked(move |_| show_logs(&c));
    page.append(&ui::setting_row(
        "Application logs",
        Some("Shows the most recent entries of Luxify's log."),
        &view,
    ));

    // ---- reset
    page.append(&ui::section("Reset"));
    let reset = ui::pill("Reset application settings", "lx-danger");
    let c = ctx.clone();
    reset.connect_clicked(move |_| {
        let c2 = c.clone();
        ui::confirm(
            &c.window,
            "Reset application settings",
            "Reset all settings to their defaults? Your music files, library and playlists will not be touched.",
            "Confirm",
            move || reset_settings(&c2),
        );
    });
    page.append(&ui::setting_row(
        "Reset application settings",
        Some("Restores every preference to its default. Your music and playlists are kept."),
        &reset,
    ));
    page.upcast()
}

fn reset_settings(ctx: &Rc<Ctx>) {
    let old_bg = ctx.settings.borrow().bg_image.clone();
    {
        let mut s = ctx.settings.borrow_mut();
        s.reset_all();
        s.save();
    }
    remove_stored_background(&old_bg);
    log::set_debug(false);
    ctx.apply_style();
    let (vol, muted) = {
        let s = ctx.settings.borrow();
        (s.volume, s.muted)
    };
    if let Some(e) = ctx.engine.borrow().as_ref() {
        e.set_volume(vol);
        e.set_mute(muted);
        if let Err(m) = e.set_device("") {
            crate::log_warn!("{m}");
        }
    }
    if let Some(bar) = ctx.bar.get() {
        bar.volume.set_value(vol);
    }
    *ctx.capture.borrow_mut() = None;
    ctx.apply_hotkeys();
    ctx.ensure_presence();
    ctx.push_presence();
    ctx.update_bar();
    ctx.toast("Settings were reset to their defaults.");
    // Rebuild after the click handler has finished (it lives inside the page).
    let c = ctx.clone();
    glib::idle_add_local_once(move || crate::page_library::rebuild_settings(&c));
}

fn show_logs(ctx: &Rc<Ctx>) {
    let (win, body) = ui::modal(&ctx.window, "Luxify logs", 760);
    body.append(&ui::label("Application log", &["lx-h2"]));
    let text = log::tail(500);
    let tv = gtk::TextView::new();
    tv.add_css_class("lx-log");
    tv.set_editable(false);
    tv.set_cursor_visible(false);
    tv.set_monospace(true);
    tv.set_wrap_mode(gtk::WrapMode::WordChar);
    tv.set_left_margin(10);
    tv.set_right_margin(10);
    tv.set_top_margin(8);
    tv.set_bottom_margin(8);
    tv.buffer().set_text(&text);
    let sc = gtk::ScrolledWindow::new();
    sc.set_min_content_height(360);
    sc.set_child(Some(&tv));
    body.append(&sc);

    let copy = ui::pill("Copy", "lx-grey");
    let folder = ui::pill("Open log folder", "lx-grey");
    let close = ui::pill("Close", "lx-grey");
    body.append(&ui::button_row(&[&copy, &folder, &close]));
    {
        let tv = tv.clone();
        let c = ctx.clone();
        copy.connect_clicked(move |_| {
            tv.clipboard().set_text(&text);
            c.toast("Log copied to the clipboard.");
        });
    }
    folder.connect_clicked(move |_| {
        let uri = gio::File::for_path(paths::data_dir()).uri().to_string();
        let _ = ui::open_uri(&uri);
    });
    let w = win.clone();
    close.connect_clicked(move |_| w.close());
    win.present();

    let buf = tv.buffer();
    let mark = buf.create_mark(None, &buf.end_iter(), false);
    glib::idle_add_local_once(move || {
        tv.scroll_to_mark(&mark, 0.0, false, 0.0, 0.0);
    });
}

// =====================================================================
// Key binds
// =====================================================================

fn keys_page(ctx: &Rc<Ctx>) -> gtk::Widget {
    let s = ctx.settings.borrow().clone();
    let page = page_box("Key Binds");

    page.append(&ui::section("Global key binds"));
    let c = ctx.clone();
    let (row, _) = ui::switch_row(
        "Enable global key binds",
        Some("Shortcuts also work while Luxify is in the background. When off, they only work while the Luxify window has focus."),
        s.global_binds,
        move |on| {
            c.settings.borrow_mut().global_binds = on;
            c.save_settings_soon();
            c.apply_hotkeys();
        },
    );
    page.append(&row);

    let note = ui::para("", &["lx-warn-text"]);
    note.set_visible(false);
    page.append(&note);
    if std::env::var("XDG_SESSION_TYPE").map(|v| v == "wayland").unwrap_or(false) {
        page.append(&ui::para(
            "You are on Wayland, where apps cannot grab keys system-wide. If global binds do not react, add shortcuts in your desktop's keyboard settings that run: luxify --play-pause, luxify --next, luxify --prev, luxify --mute.",
            &["lx-muted"],
        ));
    }

    page.append(&ui::section("Shortcuts"));
    page.append(&ui::para(
        "Click a shortcut, then press the new combination. A shortcut made only of modifiers (like Left Ctrl + Left Alt) works too: hold them together, then release. Esc cancels.",
        &["lx-muted"],
    ));
    let mut buttons = Vec::new();
    for (action, bind) in s.binds_list() {
        let b = ui::pill(&keys::pretty(&bind), "lx-grey");
        b.set_size_request(200, -1);
        let c = ctx.clone();
        b.connect_clicked(move |_| c.begin_capture(action));
        page.append(&ui::setting_row(action.label(), None, &b));
        buttons.push((action, b));
    }

    let status = ui::para("", &[]);
    status.set_margin_top(8);
    page.append(&status);

    let restore = ui::pill("Restore default shortcuts", "lx-grey");
    restore.set_halign(gtk::Align::Start);
    restore.set_margin_top(8);
    {
        let c = ctx.clone();
        restore.connect_clicked(move |_| {
            *c.capture.borrow_mut() = None;
            c.settings.borrow_mut().reset_binds();
            c.save_settings_soon();
            c.apply_hotkeys();
            set_key_status(&c, "Default shortcuts restored.", false);
        });
    }
    page.append(&restore);

    *ctx.keys_ui.borrow_mut() = Some(KeysUi { buttons, status, note });
    refresh_keys(ctx);
    page.upcast()
}

/// Re-reads the shortcuts from the settings into the buttons.
pub fn refresh_keys(ctx: &Rc<Ctx>) {
    let slot = ctx.keys_ui.borrow();
    let Some(k) = slot.as_ref() else {
        return;
    };
    let binds = ctx.settings.borrow().binds_list();
    let capturing = *ctx.capture.borrow();
    for (action, btn) in &k.buttons {
        if capturing == Some(*action) {
            btn.set_label("Press keys…");
            btn.add_css_class("lx-on");
        } else {
            btn.remove_css_class("lx-on");
            if let Some((_, bind)) = binds.iter().find(|(a, _)| a == action) {
                btn.set_label(&keys::pretty(bind));
            }
        }
    }
    let note = ctx.hotkey_note.borrow().clone();
    k.note.set_text(&note);
    k.note.set_visible(!note.trim().is_empty() && ctx.settings.borrow().global_binds);
}

/// One-line feedback under the shortcut list (conflicts, success, hints).
pub fn set_key_status(ctx: &Rc<Ctx>, msg: &str, error: bool) {
    let slot = ctx.keys_ui.borrow();
    let Some(k) = slot.as_ref() else {
        return;
    };
    k.status.set_text(msg);
    k.status.remove_css_class("lx-error-text");
    k.status.remove_css_class("lx-ok-text");
    k.status.add_css_class(if error { "lx-error-text" } else { "lx-ok-text" });
}

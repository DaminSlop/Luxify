//! "Import from Folder": drag & drop box with Add / Rename / Delete.
//! Renaming only changes the name shown in Luxify. Deleting only removes the
//! entry from the Luxify library; audio files on disk are never touched.

use crate::app::Ctx;
use crate::audio::{self, Meta};
use crate::library::Source;
use crate::{ui, util};
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub struct FolderUi {
    list: gtk::ListBox,
    ids: RefCell<Vec<u64>>,
    empty: gtk::Label,
    rename: gtk::Button,
    delete: gtk::Button,
    add: gtk::Button,
    busy_row: gtk::Box,
    spinner: gtk::Spinner,
    busy_label: gtk::Label,
    busy: Cell<bool>,
}

enum FMsg {
    Total(usize),
    Item { path: String, meta: Result<Meta, String> },
    Finished(Vec<String>),
}

const MAX_FILES: usize = 20_000;

pub fn build(ctx: &Rc<Ctx>) {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 10);
    page.set_margin_start(28);
    page.set_margin_end(28);
    page.set_margin_top(16);
    page.set_margin_bottom(20);

    let back = ui::pill("Back", "lx-grey");
    back.set_halign(gtk::Align::Start);
    let c = ctx.clone();
    back.connect_clicked(move |_| c.show_page("welcome"));
    page.append(&back);

    let title = ui::label("Drag or add the songs below", &["lx-title"]);
    title.set_halign(gtk::Align::Center);
    title.set_margin_top(6);
    page.append(&title);
    let note = ui::label(
        "Note: Make sure the files are supported audio formats.",
        &["lx-note"],
    );
    note.set_halign(gtk::Align::Center);
    page.append(&note);
    let formats = ui::label("MP3 \u{00B7} FLAC \u{00B7} WAV \u{00B7} OGG \u{00B7} M4A \u{00B7} AAC \u{00B7} MP4 (audio)", &["lx-mono"]);
    formats.set_halign(gtk::Align::Center);
    formats.set_margin_bottom(6);
    page.append(&formats);

    // ---- the big box that lists every imported song
    let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
    frame.add_css_class("lx-drop");
    frame.set_vexpand(true);
    let list = gtk::ListBox::new();
    list.add_css_class("lx-tracks");
    list.set_selection_mode(gtk::SelectionMode::Single);
    let overlay = gtk::Overlay::new();
    let scroller = ui::scrolled(&list);
    scroller.set_margin_top(8);
    scroller.set_margin_bottom(8);
    scroller.set_margin_start(8);
    scroller.set_margin_end(8);
    overlay.set_child(Some(&scroller));
    let empty = ui::label(
        "Drop audio files or folders here\nor press Add",
        &["lx-muted", "lx-h3"],
    );
    empty.set_justify(gtk::Justification::Center);
    empty.set_halign(gtk::Align::Center);
    empty.set_valign(gtk::Align::Center);
    empty.set_can_target(false);
    overlay.add_overlay(&empty);
    overlay.set_vexpand(true);
    frame.append(&overlay);
    page.append(&frame);

    // ---- drag & drop (files or whole folders)
    let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    let f2 = frame.clone();
    drop.connect_enter(move |_, _, _| {
        f2.add_css_class("lx-drag");
        gdk::DragAction::COPY
    });
    let f2 = frame.clone();
    drop.connect_leave(move |_| f2.remove_css_class("lx-drag"));
    let f2 = frame.clone();
    let c = ctx.clone();
    drop.connect_drop(move |_, value, _, _| {
        f2.remove_css_class("lx-drag");
        match value.get::<gdk::FileList>() {
            Ok(fl) => {
                let paths: Vec<PathBuf> = fl.files().iter().filter_map(|f| f.path()).collect();
                import_paths(&c, paths);
                true
            }
            Err(_) => false,
        }
    });
    frame.add_controller(drop);

    // ---- progress line
    let busy_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    busy_row.set_visible(false);
    let spinner = gtk::Spinner::new();
    let busy_label = ui::label("", &["lx-muted"]);
    busy_row.append(&spinner);
    busy_row.append(&busy_label);
    page.append(&busy_row);

    // ---- bottom row: continue (left) and Add / Rename / Delete (right)
    let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let cont = ui::pill("Continue to player", "lx-primary");
    cont.set_halign(gtk::Align::Start);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    let add = ui::pill("Add", "lx-grey");
    let rename = ui::pill("Rename", "lx-grey");
    let delete = ui::pill("Delete", "lx-danger");
    rename.set_sensitive(false);
    delete.set_sensitive(false);
    bottom.append(&cont);
    bottom.append(&spacer);
    bottom.append(&add);
    bottom.append(&rename);
    bottom.append(&delete);
    page.append(&bottom);

    let c = ctx.clone();
    cont.connect_clicked(move |_| {
        c.settings.borrow_mut().setup_done = true;
        c.save_settings_soon();
        c.enter_main();
    });

    let c = ctx.clone();
    add.connect_clicked(move |_| open_add_dialog(&c));

    let r = rename.clone();
    let d = delete.clone();
    list.connect_row_selected(move |_, row| {
        r.set_sensitive(row.is_some());
        d.set_sensitive(row.is_some());
    });

    let c = ctx.clone();
    rename.connect_clicked(move |_| {
        let Some(id) = selected_id(&c) else {
            return;
        };
        let Some(title) = c.lib.borrow().track(id).map(|t| t.title.clone()) else {
            return;
        };
        let c2 = c.clone();
        ui::prompt(
            &c.window,
            "Rename song",
            "Song name (only changes how it is shown in Luxify, not the file):",
            &title,
            "Save",
            move |name| {
                if name.trim().is_empty() {
                    return Err("Please enter a name.".into());
                }
                c2.lib.borrow_mut().rename_track(id, &name);
                c2.lib_changed();
                Ok(())
            },
        );
    });

    let c = ctx.clone();
    delete.connect_clicked(move |_| {
        let Some(id) = selected_id(&c) else {
            return;
        };
        let Some(title) = c.lib.borrow().track(id).map(|t| t.title.clone()) else {
            return;
        };
        let c2 = c.clone();
        ui::confirm(
            &c.window,
            "Delete song",
            &format!("Are you sure you want to delete {title}?"),
            "Confirm",
            move || {
                c2.lib.borrow_mut().remove_track(id);
                c2.lib_changed();
                c2.toast("Removed from Luxify. The audio file on your computer was not touched.");
            },
        );
    });

    let _ = ctx.folder_ui.set(FolderUi {
        list,
        ids: RefCell::new(Vec::new()),
        empty,
        rename,
        delete,
        add,
        busy_row,
        spinner,
        busy_label,
        busy: Cell::new(false),
    });
    ctx.root_stack.add_named(&page, Some("folder"));
    refresh(ctx);
}

fn selected_id(ctx: &Rc<Ctx>) -> Option<u64> {
    let f = ctx.folder_ui.get()?;
    let row = f.list.selected_row()?;
    f.ids.borrow().get(row.index() as usize).copied()
}

/// Rebuilds the list from the library (local files only).
pub fn refresh(ctx: &Rc<Ctx>) {
    let Some(f) = ctx.folder_ui.get() else {
        return;
    };
    ui::clear_list(&f.list);
    let mut ids = Vec::new();
    {
        let lib = ctx.lib.borrow();
        let locals = lib.tracks.iter().filter(|t| t.source == Source::Local);
        for (i, t) in locals.enumerate() {
            // `1. [icon] Music Name | 03:24`
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            row.set_margin_top(9);
            row.set_margin_bottom(9);
            row.set_margin_start(12);
            row.set_margin_end(14);
            let num = ui::label(&format!("{}.", i + 1), &["lx-mono"]);
            num.set_width_chars(5);
            num.set_xalign(1.0);
            let note = ui::icon("luxify-music-symbolic", 16);
            let name = ui::label(&t.title, &["lx-ttl"]);
            name.set_xalign(0.0);
            name.set_hexpand(true);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            if !Path::new(&t.path).exists() {
                name.add_css_class("lx-muted");
                row.set_tooltip_text(Some("This file was not found on disk (moved or deleted)."));
            }
            let bar = ui::label("|", &["lx-muted"]);
            let dur = ui::label(&util::fmt_time(t.duration), &["lx-mono"]);
            row.append(&num);
            row.append(&note);
            row.append(&name);
            row.append(&bar);
            row.append(&dur);
            f.list.append(&row);
            ids.push(t.id);
        }
    }
    f.empty.set_visible(ids.is_empty());
    *f.ids.borrow_mut() = ids;
    f.rename.set_sensitive(false);
    f.delete.set_sensitive(false);
}

fn open_add_dialog(ctx: &Rc<Ctx>) {
    let chooser = gtk::FileChooserNative::new(
        Some("Add songs"),
        Some(&ctx.window),
        gtk::FileChooserAction::Open,
        Some("Add"),
        Some("Cancel"),
    );
    chooser.set_select_multiple(true);
    chooser.add_filter(&ui::audio_filter());
    let c = ctx.clone();
    chooser.connect_response(move |ch, resp| {
        if resp == gtk::ResponseType::Accept {
            import_paths(&c, ui::chosen_paths(ch));
        }
        c.chooser.borrow_mut().take();
    });
    chooser.show();
    *ctx.chooser.borrow_mut() = Some(chooser);
}

fn collect(p: &Path, depth: u32, explicit: bool, files: &mut Vec<String>, rejected: &mut Vec<String>) {
    if files.len() >= MAX_FILES {
        return;
    }
    if p.is_dir() {
        if depth > 8 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(p) else {
            return;
        };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for e in entries {
            let hidden = e
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with('.'))
                .unwrap_or(false);
            if !hidden {
                collect(&e, depth + 1, false, files, rejected);
            }
        }
        return;
    }
    let s = p.to_string_lossy().to_string();
    if util::is_supported_ext(&s) {
        files.push(s);
    } else if explicit {
        rejected.push(util::title_from_path(&s));
    }
}

/// Reads tags/durations on a worker thread and adds the songs to the library.
pub fn import_paths(ctx: &Rc<Ctx>, paths: Vec<PathBuf>) {
    let Some(f) = ctx.folder_ui.get() else {
        return;
    };
    if paths.is_empty() {
        return;
    }
    if ctx.engine.borrow().is_none() {
        ctx.toast("The audio engine is not available, so song details cannot be read.");
        return;
    }
    if f.busy.replace(true) {
        ctx.toast("Still importing, one moment...");
        return;
    }
    f.busy_row.set_visible(true);
    f.spinner.start();
    f.busy_label.set_text("Looking for audio files...");
    f.add.set_sensitive(false);

    let (tx, rx) = async_channel::unbounded::<FMsg>();
    std::thread::spawn(move || {
        let mut files = Vec::new();
        let mut rejected = Vec::new();
        for p in &paths {
            collect(p, 0, true, &mut files, &mut rejected);
        }
        let _ = tx.send_blocking(FMsg::Total(files.len()));
        for path in files {
            let meta = audio::discover(&path);
            let _ = tx.send_blocking(FMsg::Item { path, meta });
        }
        let _ = tx.send_blocking(FMsg::Finished(rejected));
    });

    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        let (mut total, mut done, mut added, mut dup) = (0usize, 0usize, 0usize, 0usize);
        let mut failed: Vec<(String, String)> = Vec::new();
        while let Ok(msg) = rx.recv().await {
            let Some(f) = ctx.folder_ui.get() else {
                break;
            };
            match msg {
                FMsg::Total(n) => {
                    total = n;
                    f.busy_label.set_text(&format!("Reading {n} files..."));
                }
                FMsg::Item { path, meta } => {
                    done += 1;
                    match meta {
                        Ok(m) => {
                            let title = if m.title.is_empty() {
                                util::title_from_path(&path)
                            } else {
                                m.title
                            };
                            let (_, new) = ctx
                                .lib
                                .borrow_mut()
                                .add_local(&path, &title, &m.artist, &m.album, m.duration);
                            if new {
                                added += 1;
                            } else {
                                dup += 1;
                            }
                        }
                        Err(e) => failed.push((util::title_from_path(&path), e)),
                    }
                    f.busy_label
                        .set_text(&format!("Importing {done} of {total}..."));
                    if done % 40 == 0 {
                        refresh(&ctx);
                    }
                }
                FMsg::Finished(rejected) => {
                    for name in rejected {
                        failed.push((name, "not a supported audio format".to_string()));
                    }
                    f.spinner.stop();
                    f.busy_row.set_visible(false);
                    f.add.set_sensitive(true);
                    f.busy.set(false);

                    let linked = ctx.lib.borrow_mut().relink();
                    if added > 0 {
                        ctx.settings.borrow_mut().setup_done = true;
                        ctx.save_settings_soon();
                    }
                    ctx.lib_changed();
                    report(&ctx, added, dup, linked, &failed);
                    break;
                }
            }
        }
    });
}

fn report(ctx: &Rc<Ctx>, added: usize, dup: usize, linked: usize, failed: &[(String, String)]) {
    let mut msg = match added {
        0 => "No new songs were added".to_string(),
        1 => "Added 1 song".to_string(),
        n => format!("Added {n} songs"),
    };
    if dup > 0 {
        msg.push_str(&format!(" ({dup} already in Luxify)"));
    }
    if linked > 0 {
        msg.push_str(&format!(", {linked} imported playlist songs are now playable"));
    }
    if !failed.is_empty() {
        msg.push_str(&format!(", {} skipped", failed.len()));
    }
    ctx.toast(&msg);
    if !failed.is_empty() {
        let mut lines: Vec<String> = failed
            .iter()
            .take(8)
            .map(|(n, e)| format!("\u{2022} {n}: {e}"))
            .collect();
        if failed.len() > 8 {
            lines.push(format!("...and {} more", failed.len() - 8));
        }
        ui::info(
            &ctx.window,
            "Some files were skipped",
            "These files could not be added",
            &lines.join("\n"),
        );
    }
}

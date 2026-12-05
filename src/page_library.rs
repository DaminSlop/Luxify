//! Main window: playlist sidebar, track table and the settings host.
//! The playback bar (bar.rs) sits under both and never goes away.

use crate::app::Ctx;
use crate::library::{Sel, Source, Track};
use crate::{ui, util};
use gtk::glib;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub struct LibUi {
    sidebar: gtk::ListBox,
    sels: RefCell<Vec<Sel>>,
    settings_list: gtk::ListBox,
    content: gtk::Stack,
    settings_holder: gtk::Box,
    main_stack: gtk::Stack,
    prev_np: Cell<bool>,
    settings_built: Cell<bool>,
    in_settings: Cell<bool>,
    title: gtk::Label,
    meta: gtk::Label,
    play: gtk::Button,
    rename: gtk::Button,
    delete: gtk::Button,
    tracks: gtk::ListBox,
    ids: RefCell<Vec<u64>>,
    hearts: RefCell<Vec<(u64, gtk::Image, gtk::Button)>>,
    empty: gtk::Label,
    gen: Cell<u32>,
    guard: Cell<bool>,
    marked: Cell<Option<usize>>,
    num_group: gtk::SizeGroup,
    art_group: gtk::SizeGroup,
    dur_group: gtk::SizeGroup,
    heart_group: gtk::SizeGroup,
}

type PopCell = Rc<RefCell<Option<gtk::Popover>>>;

pub fn build(ctx: &Rc<Ctx>) {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // sidebar | content, with a draggable divider (width is remembered)
    let top = gtk::Paned::new(gtk::Orientation::Horizontal);
    top.set_vexpand(true);
    top.set_wide_handle(true);
    top.set_resize_start_child(false);
    top.set_resize_end_child(true);
    top.set_shrink_start_child(false);
    top.set_shrink_end_child(false);

    // ------------------------------------------------------------ sidebar
    let side = gtk::Box::new(gtk::Orientation::Vertical, 0);
    side.add_css_class("lx-sidebar");
    side.set_size_request(180, -1);

    let brand_wrap = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    brand_wrap.set_margin_top(18);
    brand_wrap.set_margin_bottom(14);
    brand_wrap.set_margin_start(14);
    brand_wrap.set_margin_end(14);
    let brand = gtk::Box::new(gtk::Orientation::Vertical, 0);
    brand.add_css_class("lx-brand");
    brand.append(&ui::img_box("lx-img-wordmark", 140, 35));
    brand_wrap.append(&brand);
    side.append(&brand_wrap);

    let head = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    head.set_margin_start(20);
    head.set_margin_end(10);
    let head_label = ui::label("YOUR PLAYLISTS", &["lx-mono"]);
    head_label.set_hexpand(true);
    head_label.set_xalign(0.0);
    let add_pl = ui::icon_button("luxify-plus-symbolic", "New playlist", 16);
    head.append(&head_label);
    head.append(&add_pl);
    side.append(&head);

    let sidebar = gtk::ListBox::new();
    sidebar.add_css_class("lx-nav");
    sidebar.set_selection_mode(gtk::SelectionMode::Single);
    let side_scroll = ui::scrolled(&sidebar);
    side_scroll.set_margin_top(6);
    side.append(&side_scroll);

    let import_btn = ui::pill("Import music", "lx-grey");
    import_btn.set_margin_start(14);
    import_btn.set_margin_end(14);
    import_btn.set_margin_bottom(10);
    side.append(&import_btn);

    let settings_list = gtk::ListBox::new();
    settings_list.add_css_class("lx-nav");
    settings_list.set_selection_mode(gtk::SelectionMode::Single);
    let nrow = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    nrow.append(&ui::icon("luxify-music-symbolic", 16));
    nrow.append(&gtk::Label::new(Some("Now Playing")));
    settings_list.append(&nrow);
    let srow = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    srow.append(&ui::icon("luxify-settings-symbolic", 16));
    srow.append(&gtk::Label::new(Some("Settings")));
    settings_list.append(&srow);
    settings_list.set_margin_bottom(10);
    side.append(&settings_list);
    top.set_start_child(Some(&side));
    top.set_position(ctx.settings.borrow().sidebar_width.clamp(180, 520));

    // ------------------------------------------------------------ content
    let content = gtk::Stack::new();
    content.set_transition_type(gtk::StackTransitionType::Crossfade);
    content.set_transition_duration(140);
    content.set_hexpand(true);
    content.set_vexpand(true);

    let lib_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    lib_page.add_css_class("lx-content");

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    header.add_css_class("lx-header");
    header.set_margin_start(0);
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 6);
    titles.set_hexpand(true);
    titles.set_margin_start(32);
    titles.set_margin_top(28);
    titles.set_margin_bottom(22);
    let title = ui::label("", &["lx-title"]);
    title.set_xalign(0.0);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let meta = ui::label("", &["lx-mono"]);
    meta.set_xalign(0.0);
    titles.append(&title);
    titles.append(&meta);
    header.append(&titles);

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    actions.set_valign(gtk::Align::Center);
    actions.set_margin_end(32);
    let rename = ui::icon_button("luxify-edit-symbolic", "Rename playlist", 16);
    let delete = ui::icon_button("luxify-trash-symbolic", "Delete playlist", 16);
    let play = gtk::Button::new();
    play.add_css_class("lx-primary");
    let pbox = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    pbox.append(&ui::icon("luxify-play-symbolic", 14));
    pbox.append(&gtk::Label::new(Some("Play")));
    play.set_child(Some(&pbox));
    actions.append(&rename);
    actions.append(&delete);
    actions.append(&play);
    header.append(&actions);
    lib_page.append(&header);

    // column headings share size groups with the rows so everything lines up
    let num_group = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    let art_group = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    let dur_group = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    let heart_group = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    let cols = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    cols.add_css_class("lx-colhead");
    cols.set_margin_start(32);
    cols.set_margin_end(32);
    cols.set_margin_top(12);
    cols.set_margin_bottom(6);
    let h_num = gtk::Label::new(Some("#"));
    h_num.set_xalign(0.0);
    let h_title = gtk::Label::new(Some("TITLE"));
    h_title.set_xalign(0.0);
    h_title.set_hexpand(true);
    let h_art = gtk::Label::new(Some("ARTIST"));
    h_art.set_xalign(0.0);
    let h_dur = gtk::Label::new(Some("DURATION"));
    h_dur.set_xalign(1.0);
    let h_heart = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    num_group.add_widget(&h_num);
    art_group.add_widget(&h_art);
    dur_group.add_widget(&h_dur);
    heart_group.add_widget(&h_heart);
    cols.append(&h_num);
    cols.append(&h_title);
    cols.append(&h_art);
    cols.append(&h_dur);
    cols.append(&h_heart);
    lib_page.append(&cols);

    let tracks = gtk::ListBox::new();
    tracks.add_css_class("lx-tracks");
    tracks.set_selection_mode(gtk::SelectionMode::Single);
    tracks.set_activate_on_single_click(false);
    let list_overlay = gtk::Overlay::new();
    let tscroll = ui::scrolled(&tracks);
    tscroll.set_margin_start(20);
    tscroll.set_margin_end(20);
    tscroll.set_margin_bottom(10);
    list_overlay.set_child(Some(&tscroll));
    let empty = ui::para("", &["lx-muted"]);
    empty.set_justify(gtk::Justification::Center);
    empty.set_halign(gtk::Align::Center);
    empty.set_valign(gtk::Align::Center);
    empty.set_max_width_chars(46);
    empty.set_can_target(false);
    list_overlay.add_overlay(&empty);
    list_overlay.set_vexpand(true);
    lib_page.append(&list_overlay);

    content.add_named(&lib_page, Some("library"));
    content.add_named(&crate::page_nowplaying::build(ctx), Some("nowplaying"));
    top.set_end_child(Some(&content));

    // Settings is a page of its own: no playlists, no library, just a way back.
    let settings_holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    settings_holder.add_css_class("lx-content");
    settings_holder.set_vexpand(true);
    let settings_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    settings_page.add_css_class("lx-content");
    let back_bar = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    back_bar.add_css_class("lx-header");
    back_bar.set_margin_top(14);
    back_bar.set_margin_bottom(10);
    back_bar.set_margin_start(20);
    back_bar.set_margin_end(20);
    let back = ui::pill("\u{2039}  Back", "lx-grey");
    back.set_tooltip_text(Some("Back to your music"));
    let back_title = ui::label("Settings", &["lx-h2"]);
    back_title.set_hexpand(true);
    back_title.set_xalign(0.0);
    back_bar.append(&back);
    back_bar.append(&back_title);
    settings_page.append(&back_bar);
    settings_page.append(&settings_holder);

    let main_stack = gtk::Stack::new();
    main_stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    main_stack.set_transition_duration(160);
    main_stack.set_vexpand(true);
    main_stack.add_named(&top, Some("main"));
    main_stack.add_named(&settings_page, Some("settings"));
    page.append(&main_stack);
    page.append(&crate::bar::build(ctx));

    // ------------------------------------------------------------ wiring
    let c = ctx.clone();
    play.connect_clicked(move |_| {
        let sel = c.cur_sel.borrow().clone();
        c.play_from(&sel, None);
    });
    let c = ctx.clone();
    rename.connect_clicked(move |_| {
        if let Sel::User(id) = c.cur_sel.borrow().clone() {
            rename_playlist(&c, id);
        }
    });
    let c = ctx.clone();
    delete.connect_clicked(move |_| {
        if let Sel::User(id) = c.cur_sel.borrow().clone() {
            delete_playlist(&c, id);
        }
    });
    let c = ctx.clone();
    add_pl.connect_clicked(move |_| new_playlist(&c, None));
    let c = ctx.clone();
    import_btn.connect_clicked(move |_| c.show_page("welcome"));
    let c = ctx.clone();
    back.connect_clicked(move |_| leave_settings(&c));
    let c = ctx.clone();
    top.connect_notify_local(Some("position"), move |p, _| {
        let w = p.position();
        if w >= 180 && c.settings.borrow().sidebar_width != w {
            c.settings.borrow_mut().sidebar_width = w;
            c.save_settings_soon();
        }
    });

    let c = ctx.clone();
    sidebar.connect_row_selected(move |_, row| {
        let Some(row) = row else {
            return;
        };
        let Some(ui) = c.lib_ui.get() else {
            return;
        };
        if ui.guard.get() {
            return;
        }
        let sel = ui.sels.borrow().get(row.index() as usize).cloned();
        if let Some(sel) = sel {
            select(&c, sel);
        }
    });
    let c = ctx.clone();
    settings_list.connect_row_selected(move |_, row| {
        let Some(row) = row else {
            return;
        };
        if c.lib_ui.get().map(|u| u.guard.get()).unwrap_or(true) {
            return;
        }
        if row.index() == 0 {
            show_now_playing(&c);
        } else {
            show_settings(&c);
        }
    });

    let c = ctx.clone();
    tracks.connect_row_activated(move |_, row| {
        let Some(ui) = c.lib_ui.get() else {
            return;
        };
        let id = ui.ids.borrow().get(row.index() as usize).copied();
        if let Some(id) = id {
            play_track(&c, id);
        }
    });

    let _ = ctx.lib_ui.set(LibUi {
        sidebar,
        sels: RefCell::new(Vec::new()),
        settings_list,
        content,
        settings_holder,
        main_stack,
        prev_np: Cell::new(false),
        settings_built: Cell::new(false),
        in_settings: Cell::new(false),
        title,
        meta,
        play,
        rename,
        delete,
        tracks,
        ids: RefCell::new(Vec::new()),
        hearts: RefCell::new(Vec::new()),
        empty,
        gen: Cell::new(0),
        guard: Cell::new(false),
        marked: Cell::new(None),
        num_group,
        art_group,
        dur_group,
        heart_group,
    });
    ctx.root_stack.add_named(&page, Some("main"));
    refresh_sidebar(ctx);
}

// ---------------------------------------------------------------- navigation

/// Shows `sel` in the content area (leaves Settings if it was open).
pub fn select(ctx: &Rc<Ctx>, sel: Sel) {
    let Some(ui) = ctx.lib_ui.get() else {
        return;
    };
    *ctx.cur_sel.borrow_mut() = sel.clone();
    ctx.settings.borrow_mut().last_playlist = sel.key();
    ctx.save_settings_soon();
    ui.in_settings.set(false);
    ui.guard.set(true);
    ui.settings_list.unselect_all();
    sync_selection(ui, &sel);
    ui.guard.set(false);
    ui.main_stack.set_visible_child_name("main");
    ui.content.set_visible_child_name("library");
    refresh_view(ctx);
}

fn sync_selection(ui: &LibUi, sel: &Sel) {
    let idx = ui.sels.borrow().iter().position(|s| s == sel);
    if let Some(i) = idx {
        if let Some(row) = ui.sidebar.row_at_index(i as i32) {
            ui.sidebar.select_row(Some(&row));
        }
    }
}

fn show_now_playing(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.lib_ui.get() else {
        return;
    };
    // "in_settings" really means "the library table is not what is on screen"
    ui.in_settings.set(true);
    ui.guard.set(true);
    ui.sidebar.unselect_all();
    ui.guard.set(false);
    ui.main_stack.set_visible_child_name("main");
    ui.content.set_visible_child_name("nowplaying");
}

fn show_settings(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.lib_ui.get() else {
        return;
    };
    if ui.main_stack.visible_child_name().as_deref() != Some("settings") {
        ui.prev_np
            .set(ui.content.visible_child_name().as_deref() == Some("nowplaying"));
    }
    ui.in_settings.set(true);
    ui.guard.set(true);
    ui.sidebar.unselect_all();
    ui.guard.set(false);
    if !ui.settings_built.replace(true) {
        let w = crate::page_settings::build(ctx);
        ui.settings_holder.append(&w);
    }
    ui.main_stack.set_visible_child_name("settings");
}

/// "Back" in Settings: return to whatever was open before.
fn leave_settings(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.lib_ui.get() else {
        return;
    };
    if ui.prev_np.get() {
        ui.guard.set(true);
        if let Some(row) = ui.settings_list.row_at_index(0) {
            ui.settings_list.select_row(Some(&row));
        }
        ui.guard.set(false);
        ui.main_stack.set_visible_child_name("main");
    } else {
        let sel = ctx.cur_sel.borrow().clone();
        select(ctx, sel);
    }
}

/// Rebuilds the whole settings page (used after "Reset application settings").
pub fn rebuild_settings(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.lib_ui.get() else {
        return;
    };
    ui::clear_box(&ui.settings_holder);
    let w = crate::page_settings::build(ctx);
    ui.settings_holder.append(&w);
}

pub fn refresh_all(ctx: &Rc<Ctx>) {
    refresh_sidebar(ctx);
    refresh_view(ctx);
}

// ---------------------------------------------------------------- sidebar

pub fn refresh_sidebar(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.lib_ui.get() else {
        return;
    };
    ui.guard.set(true);
    ui::clear_list(&ui.sidebar);
    let mut sels = vec![Sel::Liked, Sel::All];
    for p in &ctx.lib.borrow().playlists {
        sels.push(Sel::User(p.id));
    }
    {
        let lib = ctx.lib.borrow();
        for sel in &sels {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let name = ui::label(&lib.name_of(sel), &[]);
            name.set_xalign(0.0);
            name.set_hexpand(true);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            let count = ui::label(&format!("{:02}", lib.count_of(sel)), &["lx-mono"]);
            row.append(&name);
            row.append(&count);
            if let Sel::User(id) = sel {
                let id = *id;
                let g = gtk::GestureClick::new();
                g.set_button(3);
                let c = ctx.clone();
                let r2 = row.clone();
                g.connect_pressed(move |_, _, x, y| playlist_menu(&c, &r2, x, y, id));
                row.add_controller(g);
            }
            ui.sidebar.append(&row);
        }
    }
    *ui.sels.borrow_mut() = sels.clone();
    let cur = ctx.cur_sel.borrow().clone();
    let cur = if sels.contains(&cur) { cur } else { Sel::All };
    if cur != *ctx.cur_sel.borrow() {
        *ctx.cur_sel.borrow_mut() = cur.clone();
    }
    if !ui.in_settings.get() {
        sync_selection(ui, &cur);
    }
    ui.guard.set(false);
}

fn playlist_menu(ctx: &Rc<Ctx>, anchor: &gtk::Box, x: f64, y: f64, id: u64) {
    let menu = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let cell: PopCell = Rc::new(RefCell::new(None));
    let c = ctx.clone();
    menu_item(&menu, &cell, "Play", move || c.play_from(&Sel::User(id), None));
    let c = ctx.clone();
    menu_item(&menu, &cell, "Rename...", move || rename_playlist(&c, id));
    let c = ctx.clone();
    menu_item(&menu, &cell, "Delete", move || delete_playlist(&c, id));
    *cell.borrow_mut() = Some(ui::popup_at(anchor, x, y, &menu));
}

fn menu_item(menu: &gtk::Box, cell: &PopCell, label: &str, f: impl Fn() + 'static) {
    let b = ui::menu_item(label);
    let cell = cell.clone();
    b.connect_clicked(move |_| {
        if let Some(p) = cell.borrow().as_ref() {
            p.popdown();
        }
        f();
    });
    menu.append(&b);
}

// ---------------------------------------------------------------- playlists

pub fn new_playlist(ctx: &Rc<Ctx>, add_track: Option<u64>) {
    let c = ctx.clone();
    ui::prompt(
        &ctx.window,
        "New playlist",
        "Playlist name",
        "",
        "Create",
        move |name| {
            let name = name.trim().to_string();
            if name.is_empty() {
                return Err("Please enter a name.".into());
            }
            let id = c.lib.borrow_mut().create_playlist(&name);
            if let Some(t) = add_track {
                c.lib.borrow_mut().add_to_playlist(id, t);
            }
            c.lib_changed();
            select(&c, Sel::User(id));
            Ok(())
        },
    );
}

fn rename_playlist(ctx: &Rc<Ctx>, id: u64) {
    let current = ctx.lib.borrow().name_of(&Sel::User(id));
    let c = ctx.clone();
    ui::prompt(
        &ctx.window,
        "Rename playlist",
        "Playlist name",
        &current,
        "Save",
        move |name| {
            if name.trim().is_empty() {
                return Err("Please enter a name.".into());
            }
            c.lib.borrow_mut().rename_playlist(id, &name);
            c.lib_changed();
            Ok(())
        },
    );
}

fn delete_playlist(ctx: &Rc<Ctx>, id: u64) {
    let name = ctx.lib.borrow().name_of(&Sel::User(id));
    let c = ctx.clone();
    ui::confirm(
        &ctx.window,
        "Delete playlist",
        &format!("Are you sure you want to delete the playlist {name}? Its songs stay in your library."),
        "Confirm",
        move || {
            c.lib.borrow_mut().delete_playlist(id);
            let was_open = *c.cur_sel.borrow() == Sel::User(id);
            c.lib_changed();
            if was_open {
                select(&c, Sel::All);
            }
        },
    );
}

// ---------------------------------------------------------------- track table

/// Rebuilds header + rows for the current selection (rows are created in
/// chunks so very large libraries open instantly).
pub fn refresh_view(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.lib_ui.get() else {
        return;
    };
    let sel = ctx.cur_sel.borrow().clone();
    let tracks: Vec<Track> = {
        let lib = ctx.lib.borrow();
        ui.title.set_text(&lib.name_of(&sel));
        ui.meta.set_text(&format!(
            "{:02} TRACKS \u{00B7} {}",
            lib.count_of(&sel),
            util::fmt_total(lib.duration_of(&sel))
        ));
        lib.tracks_of(&sel).into_iter().cloned().collect()
    };
    let user = matches!(sel, Sel::User(_));
    ui.rename.set_visible(user);
    ui.delete.set_visible(user);
    ui.play.set_sensitive(!tracks.is_empty());

    ui::clear_list(&ui.tracks);
    ui.ids.borrow_mut().clear();
    ui.hearts.borrow_mut().clear();
    ui.marked.set(None);
    let gen = ui.gen.get().wrapping_add(1);
    ui.gen.set(gen);

    ui.empty.set_visible(tracks.is_empty());
    ui.empty.set_text(match &sel {
        Sel::Liked => "No liked songs yet.\nTap the heart next to a song to add it here.",
        Sel::All => "Your library is empty.\nUse \"Import music\" in the sidebar to add songs.",
        Sel::User(_) => "This playlist is empty.\nRight-click a song in Library and choose \"Add to playlist\".",
    });
    fill_rows(ctx.clone(), Rc::new(tracks), 0, gen);
}

fn fill_rows(ctx: Rc<Ctx>, tracks: Rc<Vec<Track>>, start: usize, gen: u32) {
    let Some(ui) = ctx.lib_ui.get() else {
        return;
    };
    if ui.gen.get() != gen {
        return; // a newer refresh replaced this one
    }
    let step = if start == 0 { 120 } else { 250 };
    let end = (start + step).min(tracks.len());
    for (i, t) in tracks.iter().enumerate().take(end).skip(start) {
        add_row(&ctx, ui, t, i);
    }
    if end < tracks.len() {
        glib::idle_add_local_once(move || fill_rows(ctx, tracks, end, gen));
    } else {
        mark_playing(&ctx);
    }
}

fn add_row(ctx: &Rc<Ctx>, ui: &LibUi, t: &Track, index: usize) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.set_margin_top(7);
    row.set_margin_bottom(7);
    row.set_margin_start(12);
    row.set_margin_end(12);

    let num = ui::label(&format!("{:02}", index + 1), &["lx-mono"]);
    num.set_xalign(0.0);
    ui.num_group.add_widget(&num);
    let title = ui::label(&t.title, &["lx-ttl"]);
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let artist = ui::label(&t.artist, &["lx-muted"]);
    artist.set_xalign(0.0);
    artist.set_max_width_chars(22);
    artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
    ui.art_group.add_widget(&artist);
    let dur = ui::label(&util::fmt_time(t.duration), &["lx-mono"]);
    dur.set_xalign(1.0);
    ui.dur_group.add_widget(&dur);

    let faved = ctx.lib.borrow().is_fav(t.id);
    let heart = ui::icon_button(
        if faved { "luxify-heart-filled-symbolic" } else { "luxify-heart-symbolic" },
        if faved { "Remove from Liked Songs" } else { "Add to Liked Songs" },
        16,
    );
    if faved {
        heart.add_css_class("lx-on");
    }
    let heart_icon = heart
        .child()
        .and_downcast::<gtk::Image>()
        .expect("icon button child");
    ui.heart_group.add_widget(&heart);
    let id = t.id;
    let c = ctx.clone();
    heart.connect_clicked(move |_| c.toggle_fav(id));

    row.append(&num);
    row.append(&title);
    row.append(&artist);
    row.append(&dur);
    row.append(&heart);

    let g = gtk::GestureClick::new();
    g.set_button(3);
    let c = ctx.clone();
    let r2 = row.clone();
    g.connect_pressed(move |_, _, x, y| track_menu(&c, &r2, x, y, id));
    row.add_controller(g);

    ui.tracks.append(&row);
    ui.ids.borrow_mut().push(t.id);
    ui.hearts.borrow_mut().push((t.id, heart_icon, heart));

    if let Some(lbr) = ui.tracks.row_at_index(index as i32) {
        let missing = t.source == Source::Local && !std::path::Path::new(&t.path).exists();
        if !t.playable() {
            lbr.add_css_class("lx-unavailable");
            lbr.set_tooltip_text(Some(&format!(
                "Details only ({}). Add the audio file with Import from Folder to play it.",
                t.source.label()
            )));
        } else if missing {
            lbr.add_css_class("lx-unavailable");
            lbr.set_tooltip_text(Some("This file was not found on disk (moved or deleted)."));
        } else if t.is_streamed() {
            lbr.set_tooltip_text(Some(&format!(
                "Playing a free version by {} (matched from your {} import).",
                t.matched_with,
                t.source.label()
            )));
        }
    }
}

fn play_track(ctx: &Rc<Ctx>, id: u64) {
    let Some(track) = ctx.lib.borrow().track(id).cloned() else {
        return;
    };
    if !track.playable() {
        ctx.toast(&format!(
            "\"{}\" is listed from {} but has no audio file. Add it with Import from Folder.",
            track.title,
            track.source.label()
        ));
        return;
    }
    let sel = ctx.cur_sel.borrow().clone();
    ctx.play_from(&sel, Some(id));
}

/// Accent colour on the row that is currently loaded in the player.
pub fn mark_playing(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.lib_ui.get() else {
        return;
    };
    let cur = ctx.player.borrow().current;
    let new_idx = cur.and_then(|c| ui.ids.borrow().iter().position(|i| *i == c));
    let old = ui.marked.get();
    if old == new_idx && old.is_some() {
        return;
    }
    if let Some(o) = old {
        if let Some(r) = ui.tracks.row_at_index(o as i32) {
            r.remove_css_class("lx-playing");
        }
    }
    if let Some(n) = new_idx {
        if let Some(r) = ui.tracks.row_at_index(n as i32) {
            r.add_css_class("lx-playing");
        }
    }
    ui.marked.set(new_idx);
}

/// A heart was toggled somewhere: update icons, counts and the Liked list.
pub fn on_fav_changed(ctx: &Rc<Ctx>, id: u64, now: bool) {
    let Some(ui) = ctx.lib_ui.get() else {
        return;
    };
    for (tid, img, btn) in ui.hearts.borrow().iter() {
        if *tid == id {
            img.set_icon_name(Some(if now {
                "luxify-heart-filled-symbolic"
            } else {
                "luxify-heart-symbolic"
            }));
            if now {
                btn.add_css_class("lx-on");
            } else {
                btn.remove_css_class("lx-on");
            }
            btn.set_tooltip_text(Some(if now {
                "Remove from Liked Songs"
            } else {
                "Add to Liked Songs"
            }));
        }
    }
    refresh_sidebar(ctx);
    if *ctx.cur_sel.borrow() == Sel::Liked {
        refresh_view(ctx);
    } else {
        // header counts of other lists do not change on a like
        let sel = ctx.cur_sel.borrow().clone();
        let lib = ctx.lib.borrow();
        ui.meta.set_text(&format!(
            "{:02} TRACKS \u{00B7} {}",
            lib.count_of(&sel),
            util::fmt_total(lib.duration_of(&sel))
        ));
    }
}

fn track_menu(ctx: &Rc<Ctx>, anchor: &gtk::Box, x: f64, y: f64, id: u64) {
    let Some(track) = ctx.lib.borrow().track(id).cloned() else {
        return;
    };
    let sel = ctx.cur_sel.borrow().clone();
    let menu = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let cell: PopCell = Rc::new(RefCell::new(None));

    if track.playable() {
        let c = ctx.clone();
        let s = sel.clone();
        menu_item(&menu, &cell, "Play", move || c.play_from(&s, Some(id)));
    } else {
        let url = track.path.clone();
        let c = ctx.clone();
        menu_item(&menu, &cell, &format!("Open on {}", track.source.label()), move || {
            if let Err(e) = ui::open_uri(&url) {
                c.toast(&e);
            }
        });
    }
    let faved = ctx.lib.borrow().is_fav(id);
    let c = ctx.clone();
    menu_item(
        &menu,
        &cell,
        if faved { "Remove from Liked Songs" } else { "Add to Liked Songs" },
        move || c.toggle_fav(id),
    );

    let playlists: Vec<(u64, String)> = ctx
        .lib
        .borrow()
        .playlists
        .iter()
        .map(|p| (p.id, p.name.clone()))
        .collect();
    for (pid, name) in playlists {
        if sel == Sel::User(pid) {
            continue;
        }
        let c = ctx.clone();
        menu_item(&menu, &cell, &format!("Add to \"{name}\""), move || {
            let added = c.lib.borrow_mut().add_to_playlist(pid, id);
            c.lib_changed();
            c.toast(if added {
                "Added to playlist"
            } else {
                "Already in that playlist"
            });
        });
    }
    let c = ctx.clone();
    menu_item(&menu, &cell, "Add to new playlist...", move || new_playlist(&c, Some(id)));

    if let Sel::User(pid) = sel {
        let c = ctx.clone();
        menu_item(&menu, &cell, "Remove from this playlist", move || {
            c.lib.borrow_mut().remove_from_playlist(pid, id);
            c.lib_changed();
        });
    }
    let c = ctx.clone();
    let title = track.title.clone();
    menu_item(&menu, &cell, "Rename...", move || {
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
    let title = track.title.clone();
    menu_item(&menu, &cell, "Remove from Luxify", move || {
        let c2 = c.clone();
        ui::confirm(
            &c.window,
            "Remove song",
            &format!("Are you sure you want to delete {title}?"),
            "Confirm",
            move || {
                c2.lib.borrow_mut().remove_track(id);
                c2.lib_changed();
                c2.toast("Removed from Luxify. The audio file on your computer was not touched.");
            },
        );
    });

    *cell.borrow_mut() = Some(ui::popup_at(anchor, x, y, &menu));
}

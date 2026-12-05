//! Small widget helpers shared by every page (labels, rows, dialogs, pickers).

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

pub fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    for c in classes {
        l.add_css_class(c);
    }
    l
}

/// Left aligned label that wraps long text.
pub fn para(text: &str, classes: &[&str]) -> gtk::Label {
    let l = label(text, classes);
    l.set_wrap(true);
    l.set_xalign(0.0);
    l.set_halign(gtk::Align::Start);
    l
}

pub fn icon(name: &str, px: i32) -> gtk::Image {
    let i = gtk::Image::from_icon_name(name);
    i.set_pixel_size(px);
    i
}

/// Round flat icon button used in the player bar and headers.
pub fn icon_button(name: &str, tip: &str, px: i32) -> gtk::Button {
    let b = gtk::Button::new();
    b.set_child(Some(&icon(name, px)));
    b.add_css_class("lx-flat");
    b.set_tooltip_text(Some(tip));
    b.set_valign(gtk::Align::Center);
    b
}

pub fn pill(text: &str, class: &str) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.add_css_class(class);
    b
}

/// Empty box that shows one of the bundled images (CSS classes `lx-img-*`),
/// scaled crisply to exactly `w` x `h`.
pub fn img_box(class: &str, w: i32, h: i32) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class(class);
    b.set_size_request(w, h);
    b.set_hexpand(false);
    b.set_vexpand(false);
    b
}

/// Title (+ optional description) on the left, a control on the right.
pub fn setting_row(title: &str, sub: Option<&str>, control: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    row.add_css_class("lx-setrow");
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 3);
    texts.set_hexpand(true);
    texts.set_valign(gtk::Align::Center);
    texts.append(&para(title, &["lx-h3"]));
    if let Some(s) = sub {
        let l = para(s, &["lx-muted"]);
        l.set_max_width_chars(60);
        texts.append(&l);
    }
    row.append(&texts);
    control.set_valign(gtk::Align::Center);
    control.set_halign(gtk::Align::End);
    row.append(control);
    row
}

pub fn switch_row(
    title: &str,
    sub: Option<&str>,
    active: bool,
    on_change: impl Fn(bool) + 'static,
) -> (gtk::Box, gtk::Switch) {
    let sw = gtk::Switch::new();
    sw.set_active(active);
    sw.connect_active_notify(move |s| on_change(s.is_active()));
    (setting_row(title, sub, &sw), sw)
}

pub fn section(title: &str) -> gtk::Label {
    let l = label(title, &["lx-h2"]);
    l.set_xalign(0.0);
    l.set_halign(gtk::Align::Start);
    l.set_margin_top(6);
    l
}

pub fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let sw = gtk::ScrolledWindow::new();
    sw.set_hscrollbar_policy(gtk::PolicyType::Never);
    sw.set_vexpand(true);
    sw.set_hexpand(true);
    sw.set_child(Some(child));
    sw
}

pub fn clear_box(b: &gtk::Box) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
}

pub fn clear_list(l: &gtk::ListBox) {
    while let Some(c) = l.first_child() {
        l.remove(&c);
    }
}

/// Opens a link in the user's default browser.
pub fn open_uri(uri: &str) -> Result<(), String> {
    gio::AppInfo::launch_default_for_uri(uri, None::<&gio::AppLaunchContext>)
        .map_err(|e| format!("Could not open the link: {e}"))
}

pub fn menu_item(text: &str) -> gtk::Button {
    let b = gtk::Button::new();
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.0);
    b.set_child(Some(&l));
    b.add_css_class("lx-pop-item");
    b
}

/// Shows `body` in a popover next to `parent` at pointer position (x, y).
pub fn popup_at(parent: &impl IsA<gtk::Widget>, x: f64, y: f64, body: &gtk::Box) -> gtk::Popover {
    let pop = gtk::Popover::new();
    pop.set_child(Some(body));
    pop.set_has_arrow(false);
    pop.set_parent(parent);
    pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    pop.connect_closed(|p| {
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });
    pop.popup();
    pop
}

// ------------------------------------------------------------------ dialogs

/// Modal dialog shell. Returns the window and its (empty) content column.
pub fn modal(parent: &impl IsA<gtk::Window>, title: &str, width: i32) -> (gtk::Window, gtk::Box) {
    let win = gtk::Window::new();
    win.set_title(Some(title));
    win.set_modal(true);
    win.set_transient_for(Some(parent));
    win.set_resizable(false);
    win.set_default_size(width, -1);
    win.add_css_class("lx-window");
    win.add_css_class("lx-dialog");
    let body = gtk::Box::new(gtk::Orientation::Vertical, 14);
    body.set_margin_top(22);
    body.set_margin_bottom(20);
    body.set_margin_start(24);
    body.set_margin_end(24);
    win.set_child(Some(&body));

    let key = gtk::EventControllerKey::new();
    let weak = win.downgrade();
    key.connect_key_pressed(move |_, k, _, _| {
        if k == gdk::Key::Escape {
            if let Some(w) = weak.upgrade() {
                w.close();
            }
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    win.add_controller(key);
    (win, body)
}

pub fn button_row(buttons: &[&gtk::Button]) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.set_halign(gtk::Align::End);
    row.set_margin_top(6);
    for b in buttons {
        row.append(*b);
    }
    row
}

/// "Are you sure ...?" with a red Confirm and a grey Cancel button.
pub fn confirm(
    parent: &impl IsA<gtk::Window>,
    title: &str,
    message: &str,
    confirm_label: &str,
    on_confirm: impl Fn() + 'static,
) {
    let (win, body) = modal(parent, title, 420);
    let msg = para(message, &["lx-h3"]);
    msg.set_max_width_chars(48);
    body.append(&msg);
    let ok = pill(confirm_label, "lx-danger");
    let cancel = pill("Cancel", "lx-grey");
    body.append(&button_row(&[&ok, &cancel]));
    let w = win.clone();
    cancel.connect_clicked(move |_| w.close());
    let w = win.clone();
    ok.connect_clicked(move |_| {
        w.close();
        on_confirm();
    });
    win.present();
    cancel.grab_focus();
}

/// Simple information dialog with one Close button.
pub fn info(parent: &impl IsA<gtk::Window>, title: &str, heading: &str, text: &str) {
    let (win, body) = modal(parent, title, 460);
    body.append(&para(heading, &["lx-h2"]));
    let t = para(text, &[]);
    t.set_max_width_chars(56);
    t.set_selectable(true);
    body.append(&t);
    let close = pill("Close", "lx-grey");
    body.append(&button_row(&[&close]));
    let w = win.clone();
    close.connect_clicked(move |_| w.close());
    win.present();
}

/// One-line text prompt with Save / Cancel. `on_ok` returns Err(message) to
/// keep the dialog open and show the problem.
pub fn prompt(
    parent: &impl IsA<gtk::Window>,
    title: &str,
    caption: &str,
    initial: &str,
    ok_label: &str,
    on_ok: impl Fn(String) -> Result<(), String> + 'static,
) {
    let (win, body) = modal(parent, title, 420);
    body.append(&para(caption, &["lx-h3"]));
    let entry = gtk::Entry::new();
    entry.add_css_class("lx-entry");
    entry.add_css_class("lx-sq");
    entry.set_text(initial);
    entry.set_activates_default(false);
    body.append(&entry);
    let err = para("", &["lx-error-text"]);
    body.append(&err);
    let ok = pill(ok_label, "lx-primary");
    let cancel = pill("Cancel", "lx-grey");
    body.append(&button_row(&[&ok, &cancel]));

    let w = win.clone();
    cancel.connect_clicked(move |_| w.close());

    let on_ok = std::rc::Rc::new(on_ok);
    let submit = {
        let w = win.clone();
        let entry = entry.clone();
        let err = err.clone();
        move || match on_ok(entry.text().to_string()) {
            Ok(()) => w.close(),
            Err(e) => err.set_text(&e),
        }
    };
    let submit = std::rc::Rc::new(submit);
    let s2 = submit.clone();
    ok.connect_clicked(move |_| s2());
    entry.connect_activate(move |_| submit());

    win.present();
    entry.grab_focus();
    entry.select_region(0, -1);
}

// ------------------------------------------------------------------ pickers

pub fn audio_filter() -> gtk::FileFilter {
    let f = gtk::FileFilter::new();
    f.set_name(Some("Audio files"));
    f.add_mime_type("audio/*");
    f.add_mime_type("video/mp4");
    for ext in crate::util::AUDIO_EXTS {
        f.add_suffix(ext);
    }
    f
}

pub fn image_filter() -> gtk::FileFilter {
    let f = gtk::FileFilter::new();
    f.set_name(Some("Images"));
    f.add_mime_type("image/png");
    f.add_mime_type("image/jpeg");
    f.add_mime_type("image/webp");
    for ext in ["png", "jpg", "jpeg", "webp"] {
        f.add_suffix(ext);
    }
    f
}

pub fn theme_filter() -> gtk::FileFilter {
    let f = gtk::FileFilter::new();
    f.set_name(Some("Luxify themes (*.luxtheme, *.json)"));
    f.add_suffix("luxtheme");
    f.add_suffix("json");
    f
}

/// Files returned by a chooser, as filesystem paths.
pub fn chosen_paths(chooser: &gtk::FileChooserNative) -> Vec<std::path::PathBuf> {
    let model = chooser.files();
    let mut out = Vec::new();
    for i in 0..model.n_items() {
        if let Some(f) = model.item(i).and_then(|o| o.downcast::<gio::File>().ok()) {
            if let Some(p) = f.path() {
                out.push(p);
            }
        }
    }
    out
}

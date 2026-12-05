//! First-launch welcome / import hub: logo, name and one "Import music" button.

use crate::app::Ctx;
use crate::ui;
use gtk::prelude::*;
use std::rc::Rc;

fn big_button(text: &str, class: &str, icon_name: &str, icon_px: i32) -> gtk::Button {
    let b = gtk::Button::new();
    b.add_css_class("lx-bigbtn");
    b.add_css_class(class);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    row.set_halign(gtk::Align::Center);
    row.append(&gtk::Label::new(Some(text)));
    row.append(&ui::icon(icon_name, icon_px)); // logo on the right of the text
    b.set_child(Some(&row));
    b
}

pub fn build(ctx: &Rc<Ctx>) {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.set_hexpand(true);
    page.set_vexpand(true);

    // "Back to player" is only offered once a first import has been completed.
    let back = ui::pill("Back to player", "lx-grey");
    back.set_halign(gtk::Align::Start);
    back.set_margin_top(16);
    back.set_margin_start(18);
    back.set_visible(false);
    page.append(&back);

    let col = gtk::Box::new(gtk::Orientation::Vertical, 14);
    col.set_halign(gtk::Align::Center);
    col.set_valign(gtk::Align::Center);
    col.set_vexpand(true);
    col.set_margin_bottom(40);

    let logo_wrap = gtk::Box::new(gtk::Orientation::Vertical, 0);
    logo_wrap.add_css_class("lx-brand");
    logo_wrap.set_halign(gtk::Align::Center);
    logo_wrap.append(&ui::img_box("lx-img-logo", 190, 118));
    col.append(&logo_wrap);

    let name = ui::label("Luxify", &["lx-hero"]);
    name.set_margin_top(6);
    col.append(&name);
    let sub = ui::label("Bring your music in to get started", &["lx-sub"]);
    sub.set_margin_bottom(18);
    col.append(&sub);

    let import = big_button("Import music", "lx-folderbtn", "luxify-folder-symbolic", 26);
    col.append(&import);
    page.append(&col);

    let c = ctx.clone();
    import.connect_clicked(move |_| c.show_page("folder"));
    let c = ctx.clone();
    back.connect_clicked(move |_| c.enter_main());

    let c = ctx.clone();
    let back2 = back.clone();
    page.connect_map(move |_| back2.set_visible(c.settings.borrow().setup_done));

    ctx.root_stack.add_named(&page, Some("welcome"));
}

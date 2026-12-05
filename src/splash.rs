//! Loading screen: black background, the Luxify wordmark and a thin white
//! line that sweeps left to right, disappears at the end and repeats.
//! It is shown only while the application initialises (no artificial delay).

use crate::app::Ctx;
use crate::ui;
use gtk::glib;
use gtk::prelude::*;
use std::rc::Rc;
use std::time::Duration;

const PERIOD_US: f64 = 1_500_000.0;

pub fn build(ctx: &Rc<Ctx>) -> gtk::Widget {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.add_css_class("lx-loading");
    page.set_hexpand(true);
    page.set_vexpand(true);

    let inner = gtk::Box::new(gtk::Orientation::Vertical, 28);
    inner.set_halign(gtk::Align::Center);
    inner.set_valign(gtk::Align::Center);
    inner.set_vexpand(true);
    inner.append(&ui::img_box("lx-img-splash", 380, 95));

    let line = gtk::DrawingArea::new();
    line.set_content_width(300);
    line.set_content_height(2);
    line.set_halign(gtk::Align::Center);
    line.set_draw_func(|_, cr, w, h| {
        let (w, h) = (w as f64, h as f64);
        // 0..0.8 of the period: the line travels; the rest: nothing is drawn.
        let t = (glib::monotonic_time() as f64 % PERIOD_US) / PERIOD_US;
        let run = (t / 0.8).min(1.0);
        if t > 0.8 {
            return;
        }
        let eased = run * run * (3.0 - 2.0 * run);
        let seg = w * 0.34;
        let x = -seg + (w + seg) * eased;
        cr.rectangle(0.0, 0.0, w, h);
        cr.clip();
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.rectangle(x, 0.0, seg, h);
        let _ = cr.fill();
    });
    let id = line.add_tick_callback(|da, _| {
        da.queue_draw();
        glib::ControlFlow::Continue
    });
    *ctx.splash_tick.borrow_mut() = Some(id);
    inner.append(&line);

    page.append(&inner);
    page.upcast()
}

/// Stops the animation and removes the splash page once the next page faded in.
pub fn stop(ctx: &Rc<Ctx>) {
    if let Some(id) = ctx.splash_tick.borrow_mut().take() {
        id.remove();
    }
    let stack = ctx.root_stack.clone();
    glib::timeout_add_local_once(Duration::from_millis(500), move || {
        if let Some(w) = stack.child_by_name("splash") {
            stack.remove(&w);
        }
    });
}

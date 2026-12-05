//! Luxify: a lightweight music player (Rust + GTK4 + GStreamer) for Linux and Windows.

// No console window on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod audio;
mod audius;
mod bar;
mod crypto;
mod css;
mod hotkeys;
mod import;
mod ipc;
mod keys;
mod library;
mod links;
mod log;
mod lrclib;
mod lyrics;
mod matcher;
mod page_folder;
mod page_import;
mod page_library;
mod page_nowplaying;
mod webplayer;
mod page_settings;
mod page_welcome;
mod paths;
mod presence;
mod settings;
mod splash;
mod theme;
mod ui;
mod util;

use gtk::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub const APP_ID: &str = "org.luxify.Luxify";

const HELP: &str = "\
Luxify - a lightweight music player for Linux

USAGE
  luxify                 start the player
  luxify --play-pause    toggle playback of the running player
  luxify --next          next track
  luxify --prev          previous track
  luxify --mute          mute / unmute
  luxify --raise         bring the window to the front
  luxify --version       print the version
  luxify --help          this text

The remote commands talk to the running Luxify and are meant to be bound to
keys in your desktop environment (useful on Wayland, where applications
cannot register system-wide shortcuts themselves).
";

/// The Windows package keeps GStreamer plugins and GTK data next to the program;
/// tell the libraries where to look (no installation of anything else is needed).
#[cfg(windows)]
fn setup_windows_env() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(bin) = exe.parent() else {
        return;
    };
    let root = bin.parent().unwrap_or(bin);
    let set = |k: &str, v: std::path::PathBuf| {
        if v.exists() && std::env::var_os(k).is_none() {
            std::env::set_var(k, v);
        }
    };
    set("GST_PLUGIN_SYSTEM_PATH_1_0", root.join("lib").join("gstreamer-1.0"));
    set("GST_PLUGIN_PATH_1_0", root.join("lib").join("gstreamer-1.0"));
    set(
        "GST_PLUGIN_SCANNER",
        root.join("libexec").join("gstreamer-1.0").join("gst-plugin-scanner.exe"),
    );
    set("GST_REGISTRY_1_0", std::env::temp_dir().join("luxify-gst-registry.bin"));
    set("GSETTINGS_SCHEMA_DIR", root.join("share").join("glib-2.0").join("schemas"));
    set("XDG_DATA_DIRS", root.join("share"));
}

fn main() -> glib::ExitCode {
    #[cfg(windows)]
    setup_windows_env();
    // ---- command line (handled before any GUI work so it is instant)
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(first) = args.first() {
        match first.as_str() {
            "-h" | "--help" => {
                print!("{HELP}");
                return glib::ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("luxify {}", env!("CARGO_PKG_VERSION"));
                return glib::ExitCode::SUCCESS;
            }
            flag if flag.starts_with("--") => {
                let name = flag.trim_start_matches("--");
                if ipc::Cmd::parse(name).is_none() {
                    eprintln!("luxify: unknown option '{flag}'\n\n{HELP}");
                    return glib::ExitCode::from(2);
                }
                return match ipc::send(name) {
                    Ok(()) => glib::ExitCode::SUCCESS,
                    Err(e) => {
                        eprintln!("luxify: {e}");
                        glib::ExitCode::FAILURE
                    }
                };
            }
            _ => {}
        }
    }

    // ---- settings + logging
    paths::ensure_dirs();
    let settings = settings::Settings::load();
    log::init(settings.debug_logging);
    std::panic::set_hook(Box::new(|info| {
        crate::log_err!("panic: {info}");
        eprintln!("luxify: panic: {info}");
    }));
    crate::log_info!("Luxify {} starting", env!("CARGO_PKG_VERSION"));

    // ---- single instance (a second launch just raises the first window)
    let (tx, rx) = async_channel::unbounded::<ipc::Cmd>();
    if let Err(e) = ipc::start_server(tx.clone()) {
        if ipc::send("raise").is_ok() {
            eprintln!("luxify: already running, raised the existing window.");
            return glib::ExitCode::SUCCESS;
        }
        // Could not start the control socket but nobody answers either:
        // run anyway, only remote commands are unavailable.
        crate::log_warn!("{e}");
    }

    let app = gtk::Application::builder()
        .application_id(APP_ID)
        // Single-instance is handled by the control socket above, which also
        // works without a D-Bus session.
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    // The Ctx is referenced weakly by most callbacks; this keeps it alive.
    let holder: Rc<RefCell<Option<Rc<app::Ctx>>>> = Rc::new(RefCell::new(None));
    let started = Rc::new(Cell::new(false));
    let settings = Rc::new(RefCell::new(Some(settings)));

    {
        let holder = holder.clone();
        let settings = settings.clone();
        app.connect_activate(move |app| {
            if started.replace(true) {
                return;
            }
            let Some(settings) = settings.borrow_mut().take() else {
                return;
            };
            let ctx = app::Ctx::new(app, settings, tx.clone());
            ctx.start(rx.clone());
            *holder.borrow_mut() = Some(ctx);
        });
    }
    {
        let holder = holder.clone();
        app.connect_shutdown(move |_| {
            if let Some(ctx) = holder.borrow().as_ref() {
                ctx.shutdown();
            }
            ipc::cleanup();
        });
    }

    // GTK must not parse our own flags, so run with an empty argument list.
    app.run_with_args::<&str>(&[])
}

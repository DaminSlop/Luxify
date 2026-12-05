//! Filesystem locations (XDG-compliant, no extra crates).

use std::path::PathBuf;

fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(fallback))
}

#[cfg(windows)]
fn win_dir(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(fallback))
}

pub fn config_dir() -> PathBuf {
    #[cfg(windows)]
    {
        win_dir("APPDATA", "AppData\\Roaming").join("Luxify")
    }
    #[cfg(not(windows))]
    {
        xdg("XDG_CONFIG_HOME", ".config").join("luxify")
    }
}

pub fn data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        win_dir("LOCALAPPDATA", "AppData\\Local").join("Luxify")
    }
    #[cfg(not(windows))]
    {
        xdg("XDG_DATA_HOME", ".local/share").join("luxify")
    }
}

pub fn themes_dir() -> PathBuf {
    data_dir().join("themes")
}

pub fn log_file() -> PathBuf {
    data_dir().join("luxify.log")
}

pub fn settings_file() -> PathBuf {
    config_dir().join("settings.json")
}

pub fn library_file() -> PathBuf {
    data_dir().join("library.json")
}

/// Unix socket used for single-instance handling and `luxify --next` etc.
/// (Windows uses a loopback TCP port instead, see ipc.rs.)
#[cfg_attr(windows, allow(dead_code))]
pub fn socket_path() -> PathBuf {
    if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR") {
        let p = PathBuf::from(rt);
        if p.is_absolute() {
            return p.join("luxify.sock");
        }
    }
    let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
    PathBuf::from(format!("/tmp/luxify-{user}.sock"))
}

/// Directory that contains `icons/` and `luxify-*.png`.
/// Search order: $LUXIFY_DATA_DIR, next to the binary (../share/luxify),
/// /usr/share/luxify, /usr/local/share/luxify, ./assets (development).
pub fn assets_dir() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(d) = std::env::var_os("LUXIFY_DATA_DIR") {
        candidates.push(PathBuf::from(d));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("..").join("share").join("luxify"));
            candidates.push(dir.join("../share/luxify"));
            candidates.push(dir.join("../../assets"));
        }
    }
    candidates.push(PathBuf::from("/usr/share/luxify"));
    candidates.push(PathBuf::from("/usr/local/share/luxify"));
    candidates.push(PathBuf::from("assets"));
    for c in &candidates {
        if c.join("luxify-logo.png").exists() {
            return c.clone();
        }
    }
    candidates
        .pop()
        .unwrap_or_else(|| PathBuf::from("assets"))
}

pub fn ensure_dirs() {
    let _ = std::fs::create_dir_all(config_dir());
    let _ = std::fs::create_dir_all(data_dir());
    let _ = std::fs::create_dir_all(themes_dir());
}

/// Write a file atomically (temp file + rename) so a crash never corrupts data.
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

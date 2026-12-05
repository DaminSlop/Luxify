//! Tiny file logger. WARN/ERROR are always written, INFO/DEBUG only when
//! "Enable debug logging" is on. The file is truncated when it grows past 1 MB.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

static DEBUG: AtomicBool = AtomicBool::new(false);
static FILE: Mutex<Option<File>> = Mutex::new(None);

pub fn init(debug: bool) {
    DEBUG.store(debug, Ordering::Relaxed);
    let path = crate::paths::log_file();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 1_000_000 {
            let _ = std::fs::remove_file(&path);
        }
    }
    if let Ok(f) = OpenOptions::new().create(true).append(true).open(&path) {
        if let Ok(mut g) = FILE.lock() {
            *g = Some(f);
        }
    }
}

pub fn set_debug(on: bool) {
    DEBUG.store(on, Ordering::Relaxed);
}

pub fn debug_enabled() -> bool {
    DEBUG.load(Ordering::Relaxed)
}

/// Seconds since the epoch -> "YYYY-MM-DD HH:MM:SS" (UTC), no chrono needed.
fn timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // civil_from_days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        y,
        m,
        d,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

pub fn write(level: &str, msg: &str) {
    let always = level == "WARN" || level == "ERROR";
    if !always && !debug_enabled() {
        return;
    }
    let line = format!("{} [{}] {}\n", timestamp(), level, msg);
    if debug_enabled() || always {
        eprint!("{line}");
    }
    if let Ok(mut g) = FILE.lock() {
        if let Some(f) = g.as_mut() {
            let _ = f.write_all(line.as_bytes());
        }
    }
}

/// Last `lines` lines of the log file.
pub fn tail(lines: usize) -> String {
    let text = std::fs::read_to_string(crate::paths::log_file()).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    let start = all.len().saturating_sub(lines);
    let out = all[start..].join("\n");
    if out.is_empty() {
        "(log is empty)".to_string()
    } else {
        out
    }
}

#[macro_export]
macro_rules! log_info { ($($a:tt)*) => { $crate::log::write("INFO", &format!($($a)*)) }; }
#[macro_export]
macro_rules! log_warn { ($($a:tt)*) => { $crate::log::write("WARN", &format!($($a)*)) }; }
#[macro_export]
macro_rules! log_err { ($($a:tt)*) => { $crate::log::write("ERROR", &format!($($a)*)) }; }
#[macro_export]
macro_rules! log_debug { ($($a:tt)*) => { $crate::log::write("DEBUG", &format!($($a)*)) }; }

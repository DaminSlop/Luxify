//! LRCLIB client (https://lrclib.net, free community lyrics, no account or key).
//! Blocking; call from a worker thread. Returns the raw lyrics text
//! (synced LRC if available, otherwise plain text).

use serde_json::Value;
use std::time::Duration;

const UA: &str = concat!("Luxify/", env!("CARGO_PKG_VERSION"), " (Linux music player)");
const BASE: &str = "https://lrclib.net/api";

fn get(path: &str, params: &[(&str, &str)]) -> Result<Option<Value>, String> {
    let mut req = ureq::get(&format!("{BASE}/{path}"))
        .set("User-Agent", UA)
        .timeout(Duration::from_secs(8));
    for (k, v) in params {
        req = req.query(k, v);
    }
    match req.call() {
        Ok(resp) => resp
            .into_json::<Value>()
            .map(Some)
            .map_err(|e| format!("unreadable reply: {e}")),
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn text_of(v: &Value) -> Option<String> {
    for key in ["syncedLyrics", "plainLyrics"] {
        if let Some(s) = v.get(key).and_then(|x| x.as_str()) {
            if !s.trim().is_empty() {
                return Some(s.to_string());
            }
        }
    }
    None
}

pub fn fetch(title: &str, artist: &str, album: &str, duration: u32) -> Result<Option<String>, String> {
    // 1. exact signature match
    let dur = duration.to_string();
    let mut params: Vec<(&str, &str)> = vec![("track_name", title), ("artist_name", artist)];
    if !album.is_empty() {
        params.push(("album_name", album));
    }
    if duration > 0 {
        params.push(("duration", &dur));
    }
    if !artist.is_empty() {
        if let Some(v) = get("get", &params)? {
            if let Some(t) = text_of(&v) {
                return Ok(Some(t));
            }
        }
    }

    // 2. search; accept only results whose length is close to ours
    let mut sp: Vec<(&str, &str)> = vec![("track_name", title)];
    if !artist.is_empty() {
        sp.push(("artist_name", artist));
    }
    let Some(Value::Array(items)) = get("search", &sp)? else {
        return Ok(None);
    };
    let close = |v: &Value| {
        duration == 0
            || v.get("duration")
                .and_then(|d| d.as_f64())
                .map_or(false, |d| (d - duration as f64).abs() <= 4.0)
    };
    let candidates: Vec<&Value> = items.iter().filter(|v| close(v)).collect();
    let synced = candidates
        .iter()
        .find(|v| v.get("syncedLyrics").and_then(|s| s.as_str()).map_or(false, |s| !s.trim().is_empty()));
    Ok(synced
        .copied()
        .or_else(|| candidates.first().copied())
        .and_then(text_of))
}

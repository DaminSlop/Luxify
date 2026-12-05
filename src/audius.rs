//! Auto-match: finds a free, legal stream of an imported song on Audius
//! (https://audius.co), an open streaming service whose artists publish
//! their own music. Only a strict match (same title, same artist, similar
//! length, not a remix/cover) is accepted, see matcher.rs.
//!
//! API: GET {host}/v1/tracks/search?query=...&app_name=Luxify
//!      GET {host}/v1/tracks/{id}/stream?app_name=Luxify   (MP3, supports ranges)
//! Documentation: https://docs.audius.org/developers/guides/rest-api

use crate::matcher::is_same_song;
use serde_json::Value;
use std::time::Duration;

const UA: &str = concat!("Luxify/", env!("CARGO_PKG_VERSION"), " (Linux music player)");
const APP_NAME: &str = "Luxify";
const FALLBACK_HOST: &str = "https://api.audius.co";

pub struct Item {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub secs: u32,
}

pub enum MatchMsg {
    /// (songs checked, total)
    Progress(usize, usize),
    Found { id: u64, url: String, note: String },
    /// The service could not be reached; matching stops.
    Error(String),
    Done,
}

fn get_json(url: &str, params: &[(&str, &str)]) -> Result<Value, String> {
    let mut req = ureq::get(url).set("User-Agent", UA).timeout(Duration::from_secs(8));
    for (k, v) in params {
        req = req.query(k, v);
    }
    req.call()
        .map_err(|e| e.to_string())?
        .into_json::<Value>()
        .map_err(|e| format!("unreadable reply: {e}"))
}

/// Audius recommends picking an API host at start-up from its discovery list.
fn hosts() -> Result<Vec<String>, String> {
    match get_json(FALLBACK_HOST, &[]) {
        Ok(v) => {
            let list: Vec<String> = v
                .get("data")
                .and_then(|d| d.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|h| h.as_str())
                        .map(|s| s.trim_end_matches('/').to_string())
                        .filter(|s| s.starts_with("https://"))
                        .take(3)
                        .collect()
                })
                .unwrap_or_default();
            Ok(if list.is_empty() { vec![FALLBACK_HOST.to_string()] } else { list })
        }
        // the entry point answered with something else: it is an API host itself
        Err(e) if e.starts_with("unreadable reply") => Ok(vec![FALLBACK_HOST.to_string()]),
        Err(e) => Err(e),
    }
}

/// Searches on the first host that answers. Returns (host, results).
fn search(hosts: &[String], query: &str) -> Result<(String, Vec<Value>), String> {
    let mut last = "no Audius server answered".to_string();
    for h in hosts {
        match get_json(&format!("{h}/v1/tracks/search"), &[("query", query), ("app_name", APP_NAME)]) {
            Ok(v) => {
                let items = v.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
                return Ok((h.clone(), items));
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn pick(item: &Item, host: &str, results: &[Value]) -> Option<(String, String)> {
    for r in results {
        if r.get("is_streamable").and_then(|b| b.as_bool()) == Some(false)
            || r.get("is_delete").and_then(|b| b.as_bool()) == Some(true)
        {
            continue;
        }
        let Some(id) = r.get("id").and_then(|i| i.as_str()) else {
            continue;
        };
        let title = r.get("title").and_then(|s| s.as_str()).unwrap_or("");
        let name = r.pointer("/user/name").and_then(|s| s.as_str()).unwrap_or("");
        let handle = r.pointer("/user/handle").and_then(|s| s.as_str()).unwrap_or("");
        let secs = r.get("duration").and_then(|d| d.as_f64()).unwrap_or(0.0).max(0.0) as u32;
        if is_same_song(&item.title, &item.artist, item.secs, title, &[name, handle], secs) {
            let who = if name.is_empty() { handle } else { name };
            return Some((
                format!("{host}/v1/tracks/{id}/stream?app_name={APP_NAME}"),
                format!("{who} on Audius"),
            ));
        }
    }
    None
}

/// Blocking: run on a worker thread. Reports through `send`.
pub fn match_all(items: Vec<Item>, send: impl Fn(MatchMsg)) {
    let total = items.len();
    let hosts = match hosts() {
        Ok(h) => h,
        Err(e) => {
            send(MatchMsg::Error(e));
            send(MatchMsg::Done);
            return;
        }
    };
    let mut failures = 0;
    for (i, item) in items.iter().enumerate() {
        if item.title.trim().is_empty() || item.artist.trim().is_empty() {
            send(MatchMsg::Progress(i + 1, total));
            continue;
        }
        let query = format!("{} {}", item.title, item.artist);
        match search(&hosts, &query) {
            Ok((host, results)) => {
                failures = 0;
                if let Some((url, note)) = pick(item, &host, &results) {
                    send(MatchMsg::Found { id: item.id, url, note });
                }
            }
            Err(e) => {
                failures += 1;
                crate::log_warn!("audius search failed for \"{}\": {e}", item.title);
                if failures >= 3 {
                    send(MatchMsg::Error(e));
                    break;
                }
            }
        }
        send(MatchMsg::Progress(i + 1, total));
        std::thread::sleep(Duration::from_millis(150)); // be polite to a free service
    }
    send(MatchMsg::Done);
}

//! Playlist import through the official APIs.
//!
//! * Spotify: Web API with OAuth 2.0 Authorization Code + PKCE. Only metadata is
//!   read (title, artist, album, duration). No audio is fetched; Spotify streams
//!   are DRM protected and are never played or downloaded by Luxify.
//!   Since Spotify's February 2026 Web API changes, apps in Development Mode
//!   can read the items of playlists the signed-in user owns or collaborates on.
//! * YouTube: YouTube Data API v3 with the user's own API key (metadata only).
//!
//! All functions block, so call them from a worker thread.

use crate::crypto;
use crate::library::Source;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

pub const SPOTIFY_PORT: u16 = 43821;
pub const SPOTIFY_REDIRECT: &str = "http://127.0.0.1:43821/callback";

#[derive(Clone, Debug)]
pub struct ImportedTrack {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: u32,
    pub url: String,
}

#[derive(Clone, Debug)]
pub struct ImportedPlaylist {
    pub name: String,
    pub source: Source,
    pub tracks: Vec<ImportedTrack>,
    /// Entries that could not be imported (deleted, private, local files, podcasts...).
    pub skipped: usize,
}

#[derive(Debug)]
pub enum ImportError {
    /// The Spotify token is missing/expired: sign in again.
    NeedLogin,
    Msg(String),
}

impl From<String> for ImportError {
    fn from(s: String) -> Self {
        ImportError::Msg(s)
    }
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImportError::NeedLogin => write!(f, "Please sign in to Spotify again."),
            ImportError::Msg(m) => write!(f, "{m}"),
        }
    }
}

// ---------------------------------------------------------------- HTTP helpers

enum HttpErr {
    Status(u16, Option<u64>, Value),
    Transport(String),
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(25))
        .user_agent("Luxify/1.0")
        .build()
}

fn map_resp(r: Result<ureq::Response, ureq::Error>) -> Result<Value, HttpErr> {
    match r {
        Ok(resp) => resp
            .into_json::<Value>()
            .map_err(|e| HttpErr::Transport(format!("unexpected response: {e}"))),
        Err(ureq::Error::Status(code, resp)) => {
            let retry = resp.header("Retry-After").and_then(|s| s.trim().parse().ok());
            let body = resp.into_json::<Value>().unwrap_or(Value::Null);
            Err(HttpErr::Status(code, retry, body))
        }
        Err(ureq::Error::Transport(t)) => Err(HttpErr::Transport(t.to_string())),
    }
}

fn get_json(
    agent: &ureq::Agent,
    url: &str,
    query: &[(&str, &str)],
    bearer: Option<&str>,
) -> Result<Value, HttpErr> {
    let mut req = agent.get(url);
    for (k, v) in query {
        req = req.query(k, v);
    }
    if let Some(b) = bearer {
        req = req.set("Authorization", &format!("Bearer {b}"));
    }
    map_resp(req.call())
}

fn transport_msg(e: &str) -> String {
    format!("Could not reach the server ({e}). Check your internet connection and try again.")
}

pub fn pct_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn pct_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let h = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                match h.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(v) => {
                        out.push(v);
                        i += 3;
                    }
                    None => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

// ---------------------------------------------------------------- Spotify auth

pub struct SpotifyLogin {
    /// Open this in the user's browser.
    pub url: String,
    listener: TcpListener,
    verifier: String,
    state: String,
    client_id: String,
}

pub struct SpotifyTokens {
    pub access: String,
    pub refresh: Option<String>,
}

/// Starts the local callback server and returns the URL to open.
pub fn spotify_begin_login(client_id: &str) -> Result<SpotifyLogin, String> {
    let client_id = client_id.trim();
    if client_id.is_empty() {
        return Err("Enter your Spotify Client ID first (see \"Spotify app setup\" below).".into());
    }
    let listener = TcpListener::bind(("127.0.0.1", SPOTIFY_PORT)).map_err(|e| {
        format!("Could not listen on 127.0.0.1:{SPOTIFY_PORT} for the Spotify login ({e}). Is another Luxify login still open?")
    })?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("Network error: {e}"))?;
    let (verifier, challenge) = crypto::pkce_pair();
    let state = crypto::random_token();
    let url = format!(
        "https://accounts.spotify.com/authorize?response_type=code&client_id={}&scope={}&redirect_uri={}&state={}&code_challenge_method=S256&code_challenge={}",
        pct_encode(client_id),
        pct_encode("playlist-read-private playlist-read-collaborative"),
        pct_encode(SPOTIFY_REDIRECT),
        pct_encode(&state),
        challenge
    );
    Ok(SpotifyLogin {
        url,
        listener,
        verifier,
        state,
        client_id: client_id.to_string(),
    })
}

const CALLBACK_PAGE: &str = "<!doctype html><meta charset=utf-8><title>Luxify</title>\
<body style=\"background:#0b0b0c;color:#e8e8ea;font-family:sans-serif;display:grid;place-items:center;height:100vh;margin:0\">\
<div style=\"text-align:center\"><h2>Luxify is connected to Spotify</h2><p style=\"color:#8a8a92\">You can close this tab and return to Luxify.</p></div>";

impl SpotifyLogin {
    /// Waits (up to 3 minutes) for the browser redirect, then exchanges the code.
    pub fn wait(self, cancel: &std::sync::atomic::AtomicBool) -> Result<SpotifyTokens, String> {
        let deadline = Instant::now() + Duration::from_secs(180);
        let mut code: Option<String> = None;
        while Instant::now() < deadline {
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("Spotify login cancelled.".into());
            }
            match self.listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let first = req.lines().next().unwrap_or("");
                    let target = first.split_whitespace().nth(1).unwrap_or("");
                    if let Some(q) = target.strip_prefix("/callback?") {
                        let mut got_code = None;
                        let mut got_state = None;
                        let mut err = None;
                        for pair in q.split('&') {
                            if let Some((k, v)) = pair.split_once('=') {
                                match k {
                                    "code" => got_code = Some(pct_decode(v)),
                                    "state" => got_state = Some(pct_decode(v)),
                                    "error" => err = Some(pct_decode(v)),
                                    _ => {}
                                }
                            }
                        }
                        let body = CALLBACK_PAGE;
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        if let Some(e) = err {
                            return Err(if e == "access_denied" {
                                "You declined the Spotify access request.".to_string()
                            } else {
                                format!("Spotify returned an error: {e}")
                            });
                        }
                        if got_state.as_deref() != Some(self.state.as_str()) {
                            return Err("The Spotify login response did not match this request. Please try again.".into());
                        }
                        code = got_code;
                        break;
                    } else {
                        let _ = stream.write_all(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(120));
                }
                Err(e) => return Err(format!("Network error while waiting for Spotify: {e}")),
            }
        }
        let code = code.ok_or_else(|| "Timed out waiting for the Spotify login (3 minutes).".to_string())?;

        let r = agent()
            .post("https://accounts.spotify.com/api/token")
            .send_form(&[
                ("grant_type", "authorization_code"),
                ("code", code.as_str()),
                ("redirect_uri", SPOTIFY_REDIRECT),
                ("client_id", self.client_id.as_str()),
                ("code_verifier", self.verifier.as_str()),
            ]);
        match map_resp(r) {
            Ok(v) => tokens_from(&v).ok_or_else(|| "Spotify returned an unexpected login response.".to_string()),
            Err(HttpErr::Status(_, _, body)) => {
                let d = body
                    .get("error_description")
                    .and_then(|x| x.as_str())
                    .unwrap_or("login rejected");
                Err(format!("Spotify rejected the login: {d}. Check that the Client ID is correct and that {SPOTIFY_REDIRECT} is listed as a Redirect URI in your Spotify app."))
            }
            Err(HttpErr::Transport(t)) => Err(transport_msg(&t)),
        }
    }
}

fn tokens_from(v: &Value) -> Option<SpotifyTokens> {
    Some(SpotifyTokens {
        access: v.get("access_token")?.as_str()?.to_string(),
        refresh: v
            .get("refresh_token")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string()),
    })
}

pub fn spotify_refresh(client_id: &str, refresh_token: &str) -> Result<SpotifyTokens, ImportError> {
    let r = agent()
        .post("https://accounts.spotify.com/api/token")
        .send_form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
        ]);
    match map_resp(r) {
        Ok(v) => tokens_from(&v).ok_or(ImportError::NeedLogin),
        Err(HttpErr::Status(400, _, _)) | Err(HttpErr::Status(401, _, _)) => Err(ImportError::NeedLogin),
        Err(HttpErr::Status(c, _, _)) => Err(ImportError::Msg(format!("Spotify login service error (HTTP {c}).",))),
        Err(HttpErr::Transport(t)) => Err(ImportError::Msg(transport_msg(&t))),
    }
}

// ---------------------------------------------------------------- Spotify data

fn spotify_status_msg(code: u16, retry: Option<u64>) -> ImportError {
    match code {
        401 => ImportError::NeedLogin,
        403 => ImportError::Msg(
            "Spotify does not allow Luxify to read this playlist's tracks. Third-party apps can only read playlists that you own or collaborate on. Add the songs to one of your own playlists (Spotify: ... > Add to other playlist > New playlist) and import that link instead.".into(),
        ),
        404 => ImportError::Msg(
            "Spotify could not find that playlist. It may have been deleted, or it is private to another account.".into(),
        ),
        429 => ImportError::Msg(format!(
            "Spotify is limiting requests right now. Please try again in {} seconds.",
            retry.unwrap_or(30)
        )),
        c => ImportError::Msg(format!("Spotify returned an error (HTTP {c}). Please try again later.")),
    }
}

pub fn spotify_fetch_playlist(
    access: &str,
    playlist_id: &str,
    progress: &dyn Fn(&str),
) -> Result<ImportedPlaylist, ImportError> {
    let ag = agent();
    progress("Contacting Spotify...");
    let base = format!("https://api.spotify.com/v1/playlists/{playlist_id}");
    let meta = get_json(&ag, &base, &[("fields", "name")], Some(access)).map_err(|e| match e {
        HttpErr::Status(c, r, _) => spotify_status_msg(c, r),
        HttpErr::Transport(t) => ImportError::Msg(transport_msg(&t)),
    })?;
    let name = meta
        .get("name")
        .and_then(|n| n.as_str())
        .unwrap_or("Spotify playlist")
        .to_string();

    let mut tracks = Vec::new();
    let mut skipped = 0usize;
    let mut offset = 0usize;
    let url = format!("{base}/items");
    loop {
        progress(&format!("Reading \"{name}\" ({} tracks so far)...", tracks.len()));
        let off = offset.to_string();
        let page = get_json(
            &ag,
            &url,
            &[("limit", "50"), ("offset", off.as_str()), ("additional_types", "track")],
            Some(access),
        )
        .map_err(|e| match e {
            HttpErr::Status(c, r, _) => spotify_status_msg(c, r),
            HttpErr::Transport(t) => ImportError::Msg(transport_msg(&t)),
        })?;
        let Some(items) = page.get("items").and_then(|i| i.as_array()) else {
            return Err(spotify_status_msg(403, None));
        };
        if items.is_empty() {
            break;
        }
        for it in items {
            // Newer API versions name the field "item", older ones "track".
            let obj = it.get("item").or_else(|| it.get("track"));
            let Some(obj) = obj.filter(|o| !o.is_null()) else {
                skipped += 1;
                continue;
            };
            if obj.get("type").and_then(|t| t.as_str()).unwrap_or("track") != "track"
                || obj.get("is_local").and_then(|l| l.as_bool()).unwrap_or(false)
            {
                skipped += 1;
                continue;
            }
            let title = obj.get("name").and_then(|n| n.as_str()).unwrap_or("").trim();
            if title.is_empty() {
                skipped += 1;
                continue;
            }
            let artist = obj
                .get("artists")
                .and_then(|a| a.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.get("name").and_then(|n| n.as_str()))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            let album = obj
                .get("album")
                .and_then(|a| a.get("name"))
                .and_then(|n| n.as_str())
                .unwrap_or("")
                .to_string();
            let ms = obj.get("duration_ms").and_then(|d| d.as_u64()).unwrap_or(0);
            let url = obj
                .get("external_urls")
                .and_then(|e| e.get("spotify"))
                .and_then(|s| s.as_str())
                .map(|s| s.to_string())
                .or_else(|| {
                    obj.get("id")
                        .and_then(|i| i.as_str())
                        .map(|i| format!("https://open.spotify.com/track/{i}"))
                })
                .unwrap_or_default();
            tracks.push(ImportedTrack {
                title: title.to_string(),
                artist,
                album,
                duration: (ms / 1000) as u32,
                url,
            });
        }
        offset += items.len();
        let total = page.get("total").and_then(|t| t.as_u64()).unwrap_or(0) as usize;
        if page.get("next").map(|n| n.is_null()).unwrap_or(true) || (total > 0 && offset >= total) {
            break;
        }
        if offset > 10_000 {
            break;
        }
    }
    Ok(ImportedPlaylist {
        name,
        source: Source::Spotify,
        tracks,
        skipped,
    })
}

// ---------------------------------------------------------------- YouTube

fn youtube_err(code: u16, body: &Value) -> String {
    let reason = body
        .get("error")
        .and_then(|e| e.get("errors"))
        .and_then(|e| e.get(0))
        .and_then(|e| e.get("reason"))
        .and_then(|r| r.as_str())
        .unwrap_or("");
    match reason {
        "keyInvalid" | "badRequest" if code == 400 => {
            "The YouTube API key is not valid. Check it in the \"YouTube API key\" box below.".into()
        }
        "quotaExceeded" | "dailyLimitExceeded" | "rateLimitExceeded" => {
            "The YouTube API quota for this key is used up for today. Try again tomorrow or use another key.".into()
        }
        "playlistNotFound" => "YouTube could not find that playlist. It may be private or deleted.".into(),
        "playlistForbidden" | "forbidden" => {
            "YouTube refused access to that playlist. Only public or unlisted playlists can be imported.".into()
        }
        "accessNotConfigured" | "ipRefererBlocked" => {
            "The API key is not allowed to use the YouTube Data API v3. Enable \"YouTube Data API v3\" for it in Google Cloud Console.".into()
        }
        _ => {
            let msg = body
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .unwrap_or("unknown error");
            format!("YouTube returned an error (HTTP {code}): {msg}")
        }
    }
}

pub fn youtube_fetch_playlist(
    api_key: &str,
    list_id: &str,
    progress: &dyn Fn(&str),
) -> Result<ImportedPlaylist, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Enter your YouTube Data API key first (see \"YouTube API key\" below).".into());
    }
    let ag = agent();
    let call = |path: &str, q: &[(&str, &str)]| -> Result<Value, String> {
        let mut query: Vec<(&str, &str)> = q.to_vec();
        query.push(("key", key));
        get_json(&ag, &format!("https://www.googleapis.com/youtube/v3/{path}"), &query, None).map_err(
            |e| match e {
                HttpErr::Status(c, _, b) => youtube_err(c, &b),
                HttpErr::Transport(t) => transport_msg(&t),
            },
        )
    };

    progress("Contacting YouTube...");
    let meta = call("playlists", &[("part", "snippet"), ("id", list_id)])?;
    let name = meta
        .get("items")
        .and_then(|i| i.get(0))
        .and_then(|i| i.get("snippet"))
        .and_then(|s| s.get("title"))
        .and_then(|t| t.as_str())
        .ok_or_else(|| "YouTube could not find that playlist. It may be private or deleted.".to_string())?
        .to_string();

    let mut entries: Vec<(String, String, String)> = Vec::new(); // (video id, title, channel)
    let mut skipped = 0usize;
    let mut token = String::new();
    loop {
        progress(&format!("Reading \"{name}\" ({} videos so far)...", entries.len()));
        let mut q: Vec<(&str, &str)> = vec![
            ("part", "snippet,status"),
            ("maxResults", "50"),
            ("playlistId", list_id),
        ];
        if !token.is_empty() {
            q.push(("pageToken", token.as_str()));
        }
        let page = call("playlistItems", &q)?;
        if let Some(items) = page.get("items").and_then(|i| i.as_array()) {
            for it in items {
                let sn = it.get("snippet");
                let title = sn.and_then(|s| s.get("title")).and_then(|t| t.as_str()).unwrap_or("");
                let vid = sn
                    .and_then(|s| s.get("resourceId"))
                    .and_then(|r| r.get("videoId"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let privacy = it
                    .get("status")
                    .and_then(|s| s.get("privacyStatus"))
                    .and_then(|p| p.as_str())
                    .unwrap_or("public");
                if vid.is_empty() || title == "Private video" || title == "Deleted video" || privacy == "private" {
                    skipped += 1;
                    continue;
                }
                let channel = sn
                    .and_then(|s| s.get("videoOwnerChannelTitle"))
                    .and_then(|c| c.as_str())
                    .unwrap_or("");
                entries.push((vid.to_string(), title.to_string(), crate::util::strip_topic(channel)));
            }
        }
        match page.get("nextPageToken").and_then(|t| t.as_str()) {
            Some(t) if entries.len() + skipped < 5000 => token = t.to_string(),
            _ => break,
        }
    }

    // Durations come from a second endpoint, 50 ids per request.
    let mut durations = std::collections::HashMap::new();
    for (i, chunk) in entries.chunks(50).enumerate() {
        progress(&format!("Reading durations ({}/{})...", i * 50 + chunk.len(), entries.len()));
        let ids: Vec<&str> = chunk.iter().map(|e| e.0.as_str()).collect();
        let joined = ids.join(",");
        let v = call("videos", &[("part", "contentDetails"), ("id", joined.as_str())])?;
        if let Some(items) = v.get("items").and_then(|i| i.as_array()) {
            for it in items {
                let id = it.get("id").and_then(|x| x.as_str()).unwrap_or("");
                let d = it
                    .get("contentDetails")
                    .and_then(|c| c.get("duration"))
                    .and_then(|d| d.as_str())
                    .and_then(crate::util::parse_iso8601_duration)
                    .unwrap_or(0);
                durations.insert(id.to_string(), d);
            }
        }
    }

    let tracks = entries
        .into_iter()
        .map(|(id, title, channel)| ImportedTrack {
            duration: durations.get(&id).copied().unwrap_or(0),
            url: format!("https://www.youtube.com/watch?v={id}"),
            title,
            artist: channel,
            album: String::new(),
        })
        .collect();
    Ok(ImportedPlaylist {
        name,
        source: Source::YouTube,
        tracks,
        skipped,
    })
}

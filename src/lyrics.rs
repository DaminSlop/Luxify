//! Lyrics for the Now Playing view.
//!
//! Lookup order (first hit wins), run on a worker thread:
//!   1. `<song>.lrc` / `<song>.txt` next to the audio file (always, offline)
//!   2. lyrics stored in the file's tags (USLT / LYRICS)
//!   3. Luxify's cache (~/.local/share/luxify/lyrics)
//!   4. LRCLIB (https://lrclib.net), a free community lyrics database, only if
//!      "Look up lyrics online" is enabled. It receives title, artist, album
//!      and duration of the song, nothing else.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyrics {
    /// true: every line has a time stamp and can follow the music.
    pub synced: bool,
    /// (seconds, text). For plain lyrics the time is 0.
    pub lines: Vec<(f64, String)>,
    /// Human readable origin ("Local file", "Song tags", "LRCLIB").
    pub source: String,
}

pub struct Query {
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: u32,
    pub online: bool,
}

const MAX_LYRICS_BYTES: u64 = 512 * 1024;
const NEGATIVE_CACHE: Duration = Duration::from_secs(3 * 24 * 3600);

// ------------------------------------------------------------------ parsing

fn parse_time(tag: &str) -> Option<f64> {
    let (m, s) = tag.split_once(':')?;
    let m: u32 = m.trim().parse().ok()?;
    let s: f64 = s.trim().replace(',', ".").parse().ok()?;
    if !(0.0..100.0).contains(&s) {
        return None;
    }
    Some(m as f64 * 60.0 + s)
}

/// Splits leading `[mm:ss.xx]` stamps off a line.
fn split_stamps(line: &str) -> (Vec<f64>, &str) {
    let mut rest = line;
    let mut stamps = Vec::new();
    while rest.starts_with('[') {
        let Some(end) = rest.find(']') else { break };
        match parse_time(&rest[1..end]) {
            Some(t) => {
                stamps.push(t);
                rest = &rest[end + 1..];
            }
            None => break,
        }
    }
    (stamps, rest)
}

/// Removes enhanced-LRC word stamps such as `<00:12.30>`.
fn strip_word_stamps(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = false;
    for c in text.chars() {
        match c {
            '<' => depth = true,
            '>' if depth => depth = false,
            _ if !depth => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

fn is_meta_tag(line: &str) -> bool {
    // [ar:Artist] [ti:Title] [offset:+300] ...
    let l = line.trim();
    l.starts_with('[')
        && l.ends_with(']')
        && l[1..].split_once(':').map_or(false, |(k, _)| {
            !k.is_empty() && k.chars().all(|c| c.is_ascii_alphabetic())
        })
}

/// Parses LRC (synced) or plain text lyrics. None when there is no text.
pub fn parse(text: &str) -> Option<Lyrics> {
    let text = text.trim_start_matches('\u{feff}');
    let mut synced: Vec<(f64, String)> = Vec::new();
    let mut offset = 0.0f64;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let (stamps, rest) = split_stamps(line);
        if stamps.is_empty() {
            if is_meta_tag(line) {
                if let Some(v) = line[1..line.len() - 1].strip_prefix("offset:") {
                    offset = v.trim().parse::<f64>().unwrap_or(0.0) / 1000.0;
                }
            }
            continue;
        }
        let words = strip_word_stamps(rest);
        for t in stamps {
            synced.push((t, words.clone()));
        }
    }
    if synced.iter().any(|(_, w)| !w.is_empty()) {
        for l in synced.iter_mut() {
            l.0 = (l.0 - offset).max(0.0);
        }
        synced.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        return Some(Lyrics {
            synced: true,
            lines: synced,
            source: String::new(),
        });
    }

    // plain text: keep blank lines as stanza breaks, trim the ends
    let mut lines: Vec<(f64, String)> = Vec::new();
    for raw in text.lines() {
        let l = raw.trim();
        if is_meta_tag(l) || !split_stamps(l).0.is_empty() {
            continue; // tags and empty time-stamped lines are not lyrics
        }
        if l.is_empty() && lines.last().map_or(true, |(_, p)| p.is_empty()) {
            continue;
        }
        lines.push((0.0, l.to_string()));
    }
    while lines.last().map_or(false, |(_, p)| p.is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        return None;
    }
    Some(Lyrics {
        synced: false,
        lines,
        source: String::new(),
    })
}

/// Index of the line to highlight at `pos` seconds (None before the first line).
pub fn current_line(l: &Lyrics, pos: f64) -> Option<usize> {
    if !l.synced {
        return None;
    }
    let n = l.lines.partition_point(|(t, _)| *t <= pos);
    n.checked_sub(1)
}

// ------------------------------------------------------------------ sources

fn read_limited(p: &Path) -> Option<String> {
    let meta = std::fs::metadata(p).ok()?;
    if !meta.is_file() || meta.len() > MAX_LYRICS_BYTES {
        return None;
    }
    let bytes = std::fs::read(p).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn from_local_file(audio: &str) -> Option<Lyrics> {
    let base = Path::new(audio);
    for ext in ["lrc", "LRC", "txt", "TXT"] {
        if let Some(text) = read_limited(&base.with_extension(ext)) {
            if let Some(mut l) = parse(&text) {
                l.source = "Local file".into();
                return Some(l);
            }
        }
    }
    None
}

fn cache_dir() -> PathBuf {
    crate::paths::data_dir().join("lyrics")
}

fn cache_key(q: &Query) -> String {
    let id = format!(
        "{}|{}|{}",
        crate::util::norm_title(&q.title),
        crate::util::norm_title(&q.artist),
        q.duration / 3 // tolerate small duration differences between rips
    );
    let h = crate::crypto::sha256(id.as_bytes());
    h[..10].iter().map(|b| format!("{b:02x}")).collect()
}

fn from_cache(q: &Query) -> Option<Lyrics> {
    let p = cache_dir().join(format!("{}.lrc", cache_key(q)));
    let mut l = parse(&read_limited(&p)?)?;
    l.source = "LRCLIB (cached)".into();
    Some(l)
}

fn negative_cached(q: &Query) -> bool {
    let p = cache_dir().join(format!("{}.none", cache_key(q)));
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .map_or(false, |age| age < NEGATIVE_CACHE)
}

fn store(q: &Query, text: Option<&str>) {
    let dir = cache_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let key = cache_key(q);
    match text {
        Some(t) => {
            let _ = crate::paths::write_atomic(&dir.join(format!("{key}.lrc")), t.as_bytes());
            let _ = std::fs::remove_file(dir.join(format!("{key}.none")));
        }
        None => {
            let _ = std::fs::write(dir.join(format!("{key}.none")), b"");
        }
    }
}

/// Finds lyrics for a song. Blocking: call from a worker thread.
pub fn find(q: &Query) -> Option<Lyrics> {
    // imported (streamed) songs have a web link instead of a file path
    if std::path::Path::new(&q.path).is_absolute() {
        if let Some(l) = from_local_file(&q.path) {
            return Some(l);
        }
        if let Some(text) = crate::audio::embedded_lyrics(&q.path) {
            if let Some(mut l) = parse(&text) {
                l.source = "Song tags".into();
                return Some(l);
            }
        }
    }
    if !q.online || q.title.trim().is_empty() {
        return None;
    }
    if let Some(l) = from_cache(q) {
        return Some(l);
    }
    if negative_cached(q) {
        return None;
    }
    match crate::lrclib::fetch(&q.title, &q.artist, &q.album, q.duration) {
        Ok(Some(text)) => {
            let parsed = parse(&text);
            if parsed.is_some() {
                store(q, Some(&text));
            }
            parsed.map(|mut l| {
                l.source = "LRCLIB".into();
                l
            })
        }
        Ok(None) => {
            store(q, None);
            None
        }
        Err(e) => {
            // network trouble: do not remember it as "no lyrics"
            crate::log_warn!("lyrics lookup failed: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synced_basic() {
        let l = parse("[ar:X]\n[00:12.50]Hello\n[00:05.00]Intro\n[01:02.3]World").unwrap();
        assert!(l.synced);
        assert_eq!(l.lines.len(), 3);
        assert_eq!(l.lines[0], (5.0, "Intro".to_string()));
        assert_eq!(l.lines[1].0, 12.5);
        assert!((l.lines[2].0 - 62.3).abs() < 1e-9);
    }

    #[test]
    fn multi_stamps_and_offset_and_words() {
        let l = parse("[offset:+1000]\n[00:10.00][00:30.00]<00:10.00>La <00:10.50>la").unwrap();
        assert_eq!(l.lines.len(), 2);
        assert_eq!(l.lines[0], (9.0, "La la".to_string()));
        assert_eq!(l.lines[1].0, 29.0);
    }

    #[test]
    fn empty_synced_lines_are_kept_as_gaps() {
        let l = parse("[00:01.00]a\n[00:05.00]\n[00:09.00]b").unwrap();
        assert_eq!(l.lines.len(), 3);
        assert_eq!(l.lines[1].1, "");
    }

    #[test]
    fn plain_text() {
        let l = parse("\n\nline one\nline two\n\n\nline three\n\n").unwrap();
        assert!(!l.synced);
        let texts: Vec<&str> = l.lines.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(texts, vec!["line one", "line two", "", "line three"]);
    }

    #[test]
    fn nothing_to_show() {
        assert!(parse("").is_none());
        assert!(parse("[ti:Only a title]\n[ar:A]").is_none());
        assert!(parse("[00:01.00]\n[00:02.00]").is_none());
    }

    #[test]
    fn bom_and_crlf() {
        let l = parse("\u{feff}[00:01.00]Hi\r\n[00:02.00]There\r\n").unwrap();
        assert_eq!(l.lines[0].1, "Hi");
        assert_eq!(l.lines[1].1, "There");
    }

    #[test]
    fn current_line_lookup() {
        let l = parse("[00:05.00]a\n[00:10.00]b\n[00:20.00]c").unwrap();
        assert_eq!(current_line(&l, 0.0), None);
        assert_eq!(current_line(&l, 5.0), Some(0));
        assert_eq!(current_line(&l, 15.0), Some(1));
        assert_eq!(current_line(&l, 99.0), Some(2));
        let p = parse("just text").unwrap();
        assert_eq!(current_line(&p, 3.0), None);
    }
}

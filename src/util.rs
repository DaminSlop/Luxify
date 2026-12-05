//! Small pure helpers (std only, unit-tested).

pub const AUDIO_EXTS: &[&str] = &[
    "mp3", "flac", "wav", "ogg", "oga", "opus", "m4a", "aac", "mp4", "m4b",
];

pub fn is_supported_ext(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| AUDIO_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// "03:24" style, or "1:02:03" for long tracks.
pub fn fmt_time(secs: u32) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Playlist total, e.g. "10:49" (under an hour) or "2 hr 05 min".
pub fn fmt_total(secs: u32) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    if h > 0 {
        format!("{h} hr {m:02} min")
    } else {
        format!("{:02}:{:02}", m, secs % 60)
    }
}

pub fn title_from_path(path: &str) -> String {
    std::path::Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(path)
        .replace('_', " ")
        .trim()
        .to_string()
}

/// Lowercase, drop (bracketed) text, keep only letters and digits.
pub fn norm_title(s: &str) -> String {
    let mut depth = 0i32;
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => {
                if c.is_alphanumeric() {
                    out.extend(c.to_lowercase());
                }
            }
            _ => {}
        }
    }
    out
}

/// "Artist - Topic" (auto-generated YouTube music channels) -> "Artist".
pub fn strip_topic(channel: &str) -> String {
    channel
        .strip_suffix(" - Topic")
        .unwrap_or(channel)
        .trim()
        .to_string()
}

/// ISO-8601 duration as used by the YouTube API ("PT1H2M3S", "PT45S", "P0D").
pub fn parse_iso8601_duration(s: &str) -> Option<u32> {
    let rest = s.strip_prefix('P')?;
    let mut total: u64 = 0;
    let mut num = String::new();
    let mut in_time = false;
    for c in rest.chars() {
        match c {
            'T' => in_time = true,
            '0'..='9' => num.push(c),
            'D' | 'H' | 'M' | 'S' => {
                let n: u64 = num.parse().ok()?;
                num.clear();
                total += match (c, in_time) {
                    ('D', _) => n * 86_400,
                    ('H', true) => n * 3600,
                    ('M', true) => n * 60,
                    ('S', true) => n,
                    _ => return None,
                };
            }
            _ => return None,
        }
    }
    u32::try_from(total).ok()
}

pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "theme".into()
    } else {
        out.chars().take(40).collect()
    }
}

/// Tiny xorshift RNG (no `rand` crate) for shuffle.
pub struct Rng(u64);

impl Rng {
    pub fn new() -> Rng {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(88172645463325252);
        Rng(seed | 1)
    }

    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
}

/// Fisher–Yates; keeps `first` (if given) at index 0.
pub fn shuffled(ids: &[u64], first: Option<u64>) -> Vec<u64> {
    let mut v: Vec<u64> = ids.iter().copied().filter(|i| Some(*i) != first).collect();
    let mut rng = Rng::new();
    for i in (1..v.len()).rev() {
        let j = rng.below(i + 1);
        v.swap(i, j);
    }
    if let Some(f) = first {
        v.insert(0, f);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exts() {
        assert!(is_supported_ext("/a/b/song.MP3"));
        assert!(is_supported_ext("x.flac"));
        assert!(is_supported_ext("x.m4a"));
        assert!(!is_supported_ext("x.txt"));
        assert!(!is_supported_ext("noext"));
    }

    #[test]
    fn times() {
        assert_eq!(fmt_time(204), "03:24");
        assert_eq!(fmt_time(3723), "1:02:03");
        assert_eq!(fmt_total(649), "10:49");
        assert_eq!(fmt_total(7500), "2 hr 05 min");
    }

    #[test]
    fn titles() {
        assert_eq!(title_from_path("/music/My_Song.flac"), "My Song");
        assert_eq!(norm_title("Hello, World! (Remastered 2011)"), "helloworld");
        assert_eq!(norm_title("Café [Live]"), "café");
        assert_eq!(strip_topic("Daft Punk - Topic"), "Daft Punk");
    }

    #[test]
    fn iso() {
        assert_eq!(parse_iso8601_duration("PT1H2M3S"), Some(3723));
        assert_eq!(parse_iso8601_duration("PT45S"), Some(45));
        assert_eq!(parse_iso8601_duration("PT4M"), Some(240));
        assert_eq!(parse_iso8601_duration("P0D"), Some(0));
        assert_eq!(parse_iso8601_duration("bogus"), None);
        assert_eq!(parse_iso8601_duration("PT1X"), None);
    }

    #[test]
    fn slugs() {
        assert_eq!(slugify("My Cool Theme!"), "my-cool-theme");
        assert_eq!(slugify("!!!"), "theme");
    }

    #[test]
    fn shuffle_keeps_everything() {
        let ids: Vec<u64> = (1..=50).collect();
        let s = shuffled(&ids, Some(7));
        assert_eq!(s[0], 7);
        assert_eq!(s.len(), 50);
        let mut sorted = s.clone();
        sorted.sort();
        assert_eq!(sorted, ids);
        assert!(shuffled(&[], None).is_empty());
    }
}

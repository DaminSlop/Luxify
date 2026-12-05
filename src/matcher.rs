//! Strict "is this the same song?" test used by the auto-match feature.
//!
//! The goal is to never give the user a cover, remix or sound-alike instead of
//! the original: title and artist must both agree, the length must be close,
//! and a candidate that is marked as a remix/cover/slowed/... version is
//! rejected unless the imported song says so too.

use crate::util::norm_title;

/// Words that mark a different version of a song.
const VERSION_WORDS: &[&str] = &[
    "remix", "cover", "slowed", "reverb", "sped up", "speed up", "nightcore", "bootleg", "mashup",
    "flip", "instrumental", "acoustic", "live", "karaoke", "rework", "vip", "edit", "remaster",
    "remastered", "demo", "tribute", "8d", "lofi", "lo fi", "piano version", "bass boosted",
];

fn spaced_words(s: &str) -> String {
    let mut out = String::from(" ");
    let mut last_space = true;
    for c in s.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    if !last_space {
        out.push(' ');
    }
    out
}

fn version_markers(title: &str) -> Vec<&'static str> {
    let w = spaced_words(title);
    VERSION_WORDS
        .iter()
        .copied()
        .filter(|m| w.contains(&format!(" {m} ")))
        .collect()
}

/// Splits "A, B & C feat. D" style artist strings.
fn split_artists(artist: &str) -> Vec<String> {
    let mut s = artist.to_lowercase();
    for sep in [" feat. ", " feat ", " ft. ", " ft ", " featuring ", " & ", " x ", " and ", " with ", ";", "/", ","] {
        s = s.replace(sep, "|");
    }
    s.split('|')
        .map(norm_title)
        .filter(|a| !a.is_empty())
        .collect()
}

fn artist_agrees(imported: &str, candidates: &[&str]) -> bool {
    let wanted = split_artists(imported);
    if wanted.is_empty() {
        return false;
    }
    let cands: Vec<String> = candidates.iter().map(|c| norm_title(c)).filter(|c| !c.is_empty()).collect();
    wanted.iter().any(|w| {
        cands.iter().any(|c| {
            c == w || (w.len() >= 4 && c.len() >= 4 && (c.contains(w.as_str()) || w.contains(c.as_str())))
        })
    })
}

/// `cand_names`: display name and handle of the uploader.
pub fn is_same_song(
    imp_title: &str,
    imp_artist: &str,
    imp_secs: u32,
    cand_title: &str,
    cand_names: &[&str],
    cand_secs: u32,
) -> bool {
    let nt = norm_title(imp_title);
    if nt.len() < 2 {
        return false;
    }
    // title
    let nc = norm_title(cand_title);
    let with_artist = norm_title(&format!("{imp_artist} {imp_title}"));
    if nc != nt && nc != with_artist {
        return false;
    }
    // no remix / cover / slowed ... unless the imported song is one too
    let imported_markers = version_markers(imp_title);
    if version_markers(cand_title).iter().any(|m| !imported_markers.contains(m)) {
        return false;
    }
    // artist is mandatory: a title alone is ambiguous
    if !artist_agrees(imp_artist, cand_names) {
        return false;
    }
    // length
    if imp_secs > 0 && cand_secs > 0 && (imp_secs as i64 - cand_secs as i64).abs() > 5 {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_original_matches() {
        assert!(is_same_song("Midnight Syntax", "Neon Echoes", 204, "Midnight Syntax", &["Neon Echoes", "neonechoes"], 205));
    }

    #[test]
    fn brackets_in_titles_are_ignored() {
        assert!(is_same_song("Cyber Boulevard (Original Mix)", "Vektor", 215, "Cyber Boulevard", &["Vektor"], 215));
        assert!(is_same_song("Cyber Boulevard", "Vektor", 215, "Cyber Boulevard (Original Mix)", &["Vektor"], 216));
    }

    #[test]
    fn covers_and_remixes_are_rejected() {
        assert!(!is_same_song("Midnight Syntax", "Neon Echoes", 204, "Midnight Syntax (Remix)", &["Neon Echoes"], 204));
        assert!(!is_same_song("Midnight Syntax", "Neon Echoes", 204, "Midnight Syntax (Cover)", &["Neon Echoes"], 204));
        assert!(!is_same_song("Midnight Syntax", "Neon Echoes", 204, "Midnight Syntax - slowed + reverb", &["Neon Echoes"], 204));
        assert!(!is_same_song("Midnight Syntax", "Neon Echoes", 204, "Midnight Syntax (Live)", &["Neon Echoes"], 204));
    }

    #[test]
    fn imported_remix_matches_remix() {
        assert!(is_same_song("Song (Club Remix)", "DJ A", 300, "Song (Club Remix)", &["DJ A"], 300));
    }

    #[test]
    fn someone_else_singing_it_is_rejected() {
        assert!(!is_same_song("Midnight Syntax", "Neon Echoes", 204, "Midnight Syntax", &["Random Guy", "randomguy"], 204));
    }

    #[test]
    fn missing_artist_is_rejected() {
        assert!(!is_same_song("Midnight Syntax", "", 204, "Midnight Syntax", &["Neon Echoes"], 204));
    }

    #[test]
    fn different_length_is_rejected() {
        assert!(!is_same_song("Midnight Syntax", "Neon Echoes", 204, "Midnight Syntax", &["Neon Echoes"], 260));
        // unknown length on either side is not a reason to reject
        assert!(is_same_song("Midnight Syntax", "Neon Echoes", 0, "Midnight Syntax", &["Neon Echoes"], 260));
    }

    #[test]
    fn multiple_artists_and_features() {
        assert!(is_same_song("Track", "Aero, Vektor", 180, "Track", &["Vektor"], 180));
        assert!(is_same_song("Track (feat. Aero)", "Vektor", 180, "Track", &["Vektor"], 180));
    }

    #[test]
    fn different_song_same_artist_rejected() {
        assert!(!is_same_song("Midnight Syntax", "Neon Echoes", 204, "Cloud Architecture", &["Neon Echoes"], 204));
    }

    #[test]
    fn artist_name_inside_title_is_ok() {
        assert!(is_same_song("Midnight Syntax", "Neon Echoes", 204, "Neon Echoes - Midnight Syntax", &["Neon Echoes"], 204));
    }
}

//! Link validation for Spotify and YouTube playlist URLs (std only).

fn valid_spotify_id(id: &str) -> bool {
    id.len() == 22 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Returns the 22-character playlist id.
pub fn parse_spotify_playlist(input: &str) -> Result<String, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err("Paste a Spotify playlist link first.".into());
    }

    // URI form: spotify:playlist:<id> or spotify:user:<name>:playlist:<id>
    if let Some(rest) = s.strip_prefix("spotify:") {
        let parts: Vec<&str> = rest.split(':').collect();
        let id = match parts.as_slice() {
            ["playlist", id] => *id,
            ["user", _, "playlist", id] => *id,
            [kind, _] if ["album", "track", "artist", "show", "episode"].contains(kind) => {
                return Err(format!(
                    "That is a Spotify {kind} link. Please paste a playlist link."
                ))
            }
            _ => return Err("That does not look like a Spotify playlist link.".into()),
        };
        return if valid_spotify_id(id) {
            Ok(id.to_string())
        } else {
            Err("The playlist id in that link is not valid.".into())
        };
    }

    let rest = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .ok_or_else(|| "A Spotify link starts with https://open.spotify.com/playlist/".to_string())?;
    let (host, path) = match rest.split_once('/') {
        Some((h, p)) => (h, p),
        None => (rest, ""),
    };
    let host = host.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);

    if host == "spotify.link" || host == "spotify.app.link" {
        return Err(
            "Short links (spotify.link) are not supported. In Spotify choose Share > Copy link to playlist on the desktop app."
                .into(),
        );
    }
    if host != "open.spotify.com" {
        return Err("That is not a Spotify link (expected open.spotify.com).".into());
    }

    let path = path.split(|c| c == '?' || c == '#').next().unwrap_or("");
    let mut segs: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    // Skip locale prefix (intl-de) and the embed prefix.
    while let Some(first) = segs.first() {
        if first.starts_with("intl-") || *first == "embed" {
            segs.remove(0);
        } else {
            break;
        }
    }
    match segs.as_slice() {
        ["playlist", id, ..] => {
            if valid_spotify_id(id) {
                Ok(id.to_string())
            } else {
                Err("The playlist id in that link is not valid.".into())
            }
        }
        [kind, _, ..] if ["album", "track", "artist", "show", "episode"].contains(kind) => Err(
            format!("That is a Spotify {kind} link. Please paste a playlist link."),
        ),
        _ => Err("That does not look like a Spotify playlist link.".into()),
    }
}

fn valid_youtube_list_id(id: &str) -> bool {
    (13..=64).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Returns the playlist id from a YouTube / YouTube Music link.
pub fn parse_youtube_playlist(input: &str) -> Result<String, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err("Paste a YouTube playlist link first.".into());
    }
    let rest = match s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")) {
        Some(r) => r,
        None => {
            // Allow a bare playlist id.
            return check_youtube_id(s);
        }
    };
    let (host, tail) = match rest.split_once('/') {
        Some((h, t)) => (h, t),
        None => (rest, ""),
    };
    let host = host.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let ok_host = matches!(
        host,
        "youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtu.be"
    );
    if !ok_host {
        return Err("That is not a YouTube link (expected youtube.com or youtu.be).".into());
    }
    let tail = tail.split('#').next().unwrap_or("");
    let query = tail.split_once('?').map(|(_, q)| q).unwrap_or("");
    for pair in query.split('&') {
        if let Some(("list", v)) = pair.split_once('=') {
            return check_youtube_id(v);
        }
    }
    Err("No playlist found in that link. Open the playlist page and copy its address (it contains \"list=\").".into())
}

fn check_youtube_id(id: &str) -> Result<String, String> {
    if id == "WL" {
        return Err("\"Watch later\" is private and cannot be imported. Make a normal playlist instead.".into());
    }
    if id == "LL" || id.starts_with("LM") {
        return Err("Liked videos are private and cannot be imported. Copy them into a public or unlisted playlist first.".into());
    }
    if id.starts_with("RD") {
        return Err("YouTube Mix playlists are generated automatically and cannot be imported. Save the songs to a regular playlist first.".into());
    }
    if valid_youtube_list_id(id) {
        Ok(id.to_string())
    } else {
        Err("The playlist id in that link is not valid.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "37i9dQZF1DXcBWIGoYBM5M";

    #[test]
    fn spotify_ok() {
        assert_eq!(
            parse_spotify_playlist(&format!("https://open.spotify.com/playlist/{ID}?si=abc")).unwrap(),
            ID
        );
        assert_eq!(
            parse_spotify_playlist(&format!("  https://open.spotify.com/intl-de/playlist/{ID}  ")).unwrap(),
            ID
        );
        assert_eq!(parse_spotify_playlist(&format!("spotify:playlist:{ID}")).unwrap(), ID);
        assert_eq!(
            parse_spotify_playlist(&format!("spotify:user:bob:playlist:{ID}")).unwrap(),
            ID
        );
        assert_eq!(
            parse_spotify_playlist(&format!("https://open.spotify.com/embed/playlist/{ID}")).unwrap(),
            ID
        );
    }

    #[test]
    fn spotify_errors() {
        assert!(parse_spotify_playlist("").is_err());
        assert!(parse_spotify_playlist("hello").is_err());
        assert!(parse_spotify_playlist("https://example.com/playlist/abc").is_err());
        let e = parse_spotify_playlist(&format!("https://open.spotify.com/album/{ID}")).unwrap_err();
        assert!(e.contains("album"));
        assert!(parse_spotify_playlist("https://open.spotify.com/playlist/short").is_err());
        assert!(parse_spotify_playlist("https://spotify.link/abc").unwrap_err().contains("Short"));
    }

    #[test]
    fn youtube_ok() {
        let id = "PLrAXtmErZgOeiKm4sgNOknGvNjby9efdf";
        assert_eq!(
            parse_youtube_playlist(&format!("https://www.youtube.com/playlist?list={id}")).unwrap(),
            id
        );
        assert_eq!(
            parse_youtube_playlist(&format!("https://www.youtube.com/watch?v=abc&list={id}&index=2")).unwrap(),
            id
        );
        assert_eq!(
            parse_youtube_playlist(&format!("https://music.youtube.com/playlist?list={id}")).unwrap(),
            id
        );
        assert_eq!(parse_youtube_playlist(&format!("https://youtu.be/xyz?list={id}")).unwrap(), id);
        assert_eq!(parse_youtube_playlist(id).unwrap(), id);
    }

    #[test]
    fn youtube_errors() {
        assert!(parse_youtube_playlist("").is_err());
        assert!(parse_youtube_playlist("https://vimeo.com/x?list=abc").is_err());
        assert!(parse_youtube_playlist("https://www.youtube.com/watch?v=abc").is_err());
        assert!(parse_youtube_playlist("https://www.youtube.com/playlist?list=WL").unwrap_err().contains("private"));
        assert!(parse_youtube_playlist("https://www.youtube.com/playlist?list=RDabcdefghijklmnop").unwrap_err().contains("Mix"));
    }
}

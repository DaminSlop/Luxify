//! The music library: tracks, user playlists and favourites.
//! Stored in ~/.local/share/luxify/library.json. Luxify never modifies or
//! deletes the user's audio files; "delete" only removes library entries.

use crate::util::norm_title;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Source {
    #[default]
    Local,
    Spotify,
    YouTube,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Local => "Local file",
            Source::Spotify => "Spotify",
            Source::YouTube => "YouTube",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Track {
    pub id: u64,
    /// Display name (renaming changes only this, never the file).
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub album: String,
    pub duration: u32,
    #[serde(default)]
    pub source: Source,
    /// Absolute file path for local tracks, web link for Spotify/YouTube entries.
    pub path: String,
    /// Audio stream of a free, legal version found by auto-match (Audius). Empty if none.
    #[serde(default)]
    pub stream: String,
    /// Who the matched version is by, e.g. "Neon Echoes on Audius".
    #[serde(default)]
    pub matched_with: String,
}

impl Track {
    /// Local files, and imported songs that were matched to a free stream.
    pub fn playable(&self) -> bool {
        self.source == Source::Local || !self.stream.is_empty() || self.web_video_id().is_some()
    }

    /// YouTube video id when this track plays through the official YouTube player
    /// (a YouTube import, or a song matched to a video with `yt:ID`).
    pub fn web_video_id(&self) -> Option<String> {
        if !crate::webplayer::available() {
            return None;
        }
        if let Some(id) = crate::webplayer::video_id(&self.stream) {
            return Some(id);
        }
        if self.source == Source::YouTube && self.stream.is_empty() {
            return crate::webplayer::video_id(&self.path);
        }
        None
    }

    /// True when playback goes through the network stream rather than a file.
    pub fn is_streamed(&self) -> bool {
        self.source != Source::Local && !self.stream.is_empty() && !self.stream.starts_with("yt:")
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Playlist {
    pub id: u64,
    pub name: String,
    pub tracks: Vec<u64>,
}

/// Which list is shown / played.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sel {
    All,
    Liked,
    User(u64),
}

impl Sel {
    pub fn key(&self) -> String {
        match self {
            Sel::All => "all".into(),
            Sel::Liked => "liked".into(),
            Sel::User(id) => format!("p{id}"),
        }
    }

    pub fn from_key(k: &str) -> Sel {
        match k {
            "liked" => Sel::Liked,
            _ => k
                .strip_prefix('p')
                .and_then(|n| n.parse().ok())
                .map(Sel::User)
                .unwrap_or(Sel::All),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Library {
    next_id: u64,
    pub tracks: Vec<Track>,
    pub playlists: Vec<Playlist>,
    favorites: BTreeSet<u64>,
}

impl Library {
    pub fn load() -> Library {
        let path = crate::paths::library_file();
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Library>(&text) {
                Ok(mut l) => {
                    l.repair();
                    l
                }
                Err(e) => {
                    crate::log_err!("library.json is damaged ({e}); keeping a backup and starting empty");
                    let _ = std::fs::rename(&path, path.with_extension("json.bad"));
                    Library::default()
                }
            },
            Err(_) => Library::default(),
        }
    }

    pub fn save(&self) {
        match serde_json::to_vec(self) {
            Ok(bytes) => {
                if let Err(e) = crate::paths::write_atomic(&crate::paths::library_file(), &bytes) {
                    crate::log_err!("could not save library: {e}");
                }
            }
            Err(e) => crate::log_err!("could not serialise library: {e}"),
        }
    }

    /// Make sure ids are unique and references point at existing tracks.
    fn repair(&mut self) {
        let max = self
            .tracks
            .iter()
            .map(|t| t.id)
            .chain(self.playlists.iter().map(|p| p.id))
            .max()
            .unwrap_or(0);
        if self.next_id <= max {
            self.next_id = max + 1;
        }
        let ids: BTreeSet<u64> = self.tracks.iter().map(|t| t.id).collect();
        for p in &mut self.playlists {
            p.tracks.retain(|t| ids.contains(t));
        }
        self.favorites.retain(|t| ids.contains(t));
    }

    fn alloc_id(&mut self) -> u64 {
        if self.next_id == 0 {
            self.next_id = 1;
        }
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    // ---------- tracks ----------

    pub fn track(&self, id: u64) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    /// Returns (id, newly_added). Duplicate local paths are not added twice.
    pub fn add_local(
        &mut self,
        path: &str,
        title: &str,
        artist: &str,
        album: &str,
        duration: u32,
    ) -> (u64, bool) {
        if let Some(t) = self
            .tracks
            .iter()
            .find(|t| t.source == Source::Local && t.path == path)
        {
            return (t.id, false);
        }
        let id = self.alloc_id();
        self.tracks.push(Track {
            id,
            title: title.to_string(),
            artist: artist.to_string(),
            album: album.to_string(),
            duration,
            source: Source::Local,
            path: path.to_string(),
            stream: String::new(),
            matched_with: String::new(),
        });
        (id, true)
    }

    /// Spotify / YouTube entries (metadata only). Deduplicated by link.
    pub fn add_remote(
        &mut self,
        source: Source,
        title: &str,
        artist: &str,
        album: &str,
        duration: u32,
        url: &str,
    ) -> u64 {
        if let Some(t) = self.tracks.iter().find(|t| t.source == source && t.path == url) {
            return t.id;
        }
        let id = self.alloc_id();
        self.tracks.push(Track {
            id,
            title: title.to_string(),
            artist: artist.to_string(),
            album: album.to_string(),
            duration,
            source,
            path: url.to_string(),
            stream: String::new(),
            matched_with: String::new(),
        });
        id
    }

    /// Attaches a free stream (found by auto-match) to an imported song.
    pub fn set_stream(&mut self, id: u64, url: &str, matched_with: &str) {
        if let Some(t) = self.tracks.iter_mut().find(|t| t.id == id && t.source != Source::Local) {
            t.stream = url.to_string();
            t.matched_with = matched_with.to_string();
        }
    }

    pub fn rename_track(&mut self, id: u64, new_title: &str) -> bool {
        let t = new_title.trim();
        if t.is_empty() {
            return false;
        }
        match self.tracks.iter_mut().find(|x| x.id == id) {
            Some(tr) => {
                tr.title = t.to_string();
                true
            }
            None => false,
        }
    }

    /// Removes the entry from the library, every playlist and favourites.
    /// The audio file on disk is not touched.
    pub fn remove_track(&mut self, id: u64) {
        self.tracks.retain(|t| t.id != id);
        for p in &mut self.playlists {
            p.tracks.retain(|t| *t != id);
        }
        self.favorites.remove(&id);
    }

    // ---------- favourites ----------

    pub fn is_fav(&self, id: u64) -> bool {
        self.favorites.contains(&id)
    }

    /// Returns the new state.
    pub fn toggle_fav(&mut self, id: u64) -> bool {
        if !self.favorites.remove(&id) {
            if self.track(id).is_some() {
                self.favorites.insert(id);
                return true;
            }
            return false;
        }
        false
    }

    // ---------- playlists ----------

    pub fn create_playlist(&mut self, name: &str) -> u64 {
        let id = self.alloc_id();
        self.playlists.push(Playlist {
            id,
            name: name.trim().to_string(),
            tracks: Vec::new(),
        });
        id
    }

    pub fn rename_playlist(&mut self, id: u64, name: &str) -> bool {
        let n = name.trim();
        if n.is_empty() {
            return false;
        }
        match self.playlists.iter_mut().find(|p| p.id == id) {
            Some(p) => {
                p.name = n.to_string();
                true
            }
            None => false,
        }
    }

    pub fn delete_playlist(&mut self, id: u64) {
        self.playlists.retain(|p| p.id != id);
    }

    pub fn add_to_playlist(&mut self, playlist: u64, track: u64) -> bool {
        if self.track(track).is_none() {
            return false;
        }
        match self.playlists.iter_mut().find(|p| p.id == playlist) {
            Some(p) if !p.tracks.contains(&track) => {
                p.tracks.push(track);
                true
            }
            _ => false,
        }
    }

    pub fn remove_from_playlist(&mut self, playlist: u64, track: u64) {
        if let Some(p) = self.playlists.iter_mut().find(|p| p.id == playlist) {
            p.tracks.retain(|t| *t != track);
        }
    }

    // ---------- views ----------

    pub fn tracks_of(&self, sel: &Sel) -> Vec<&Track> {
        match sel {
            Sel::All => self.tracks.iter().collect(),
            Sel::Liked => self
                .tracks
                .iter()
                .filter(|t| self.favorites.contains(&t.id))
                .collect(),
            Sel::User(pid) => match self.playlists.iter().find(|p| p.id == *pid) {
                Some(p) => p.tracks.iter().filter_map(|id| self.track(*id)).collect(),
                None => Vec::new(),
            },
        }
    }

    pub fn exists(&self, sel: &Sel) -> bool {
        match sel {
            Sel::User(id) => self.playlists.iter().any(|p| p.id == *id),
            _ => true,
        }
    }

    /// Replace metadata-only (Spotify/YouTube) entries by matching local files.
    /// Returns how many entries became playable.
    pub fn relink(&mut self) -> usize {
        let remote: Vec<(u64, String, String)> = self
            .tracks
            .iter()
            .filter(|t| !t.playable())
            .map(|t| (t.id, t.title.clone(), t.artist.clone()))
            .collect();
        let mut n = 0;
        for (rid, title, artist) in remote {
            let Some(lid) = self.find_local_match(&title, &artist) else {
                continue;
            };
            for p in &mut self.playlists {
                for t in p.tracks.iter_mut() {
                    if *t == rid {
                        *t = lid;
                    }
                }
                let mut seen = BTreeSet::new();
                p.tracks.retain(|t| seen.insert(*t));
            }
            if self.favorites.remove(&rid) {
                self.favorites.insert(lid);
            }
            self.tracks.retain(|t| t.id != rid);
            n += 1;
        }
        n
    }

    pub fn name_of(&self, sel: &Sel) -> String {
        match sel {
            Sel::All => "Library".into(),
            Sel::Liked => "Liked Songs".into(),
            Sel::User(id) => self
                .playlists
                .iter()
                .find(|p| p.id == *id)
                .map(|p| p.name.clone())
                .unwrap_or_default(),
        }
    }

    pub fn count_of(&self, sel: &Sel) -> usize {
        self.tracks_of(sel).len()
    }

    pub fn duration_of(&self, sel: &Sel) -> u32 {
        self.tracks_of(sel).iter().map(|t| t.duration).sum()
    }

    /// Find a playable local track that corresponds to an imported title/artist.
    pub fn find_local_match(&self, title: &str, artist: &str) -> Option<u64> {
        let nt = norm_title(title);
        if nt.len() < 2 {
            return None;
        }
        let na = norm_title(artist);
        self.tracks
            .iter()
            .filter(|t| t.source == Source::Local)
            .find(|t| {
                let lt = norm_title(&t.title);
                if lt.is_empty() {
                    return false;
                }
                let title_hit = lt == nt || (lt.len() >= 5 && nt.contains(&lt) && !na.is_empty() && nt.contains(&na));
                let artist_ok = na.is_empty() || t.artist.is_empty() || {
                    let la = norm_title(&t.artist);
                    la.contains(&na) || na.contains(&la)
                };
                title_hit && artist_ok
            })
            .map(|t| t.id)
    }
}

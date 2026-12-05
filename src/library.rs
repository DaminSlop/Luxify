//! The music library: tracks, user playlists and favourites.
//! Stored in ~/.local/share/luxify/library.json. Luxify never modifies or
//! deletes the user's audio files; "delete" only removes library entries.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Old library files may contain songs from removed sources; they are dropped on load.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Source {
    #[default]
    Local,
    #[serde(other)]
    Removed,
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
    #[serde(default, skip_serializing)]
    pub source: Source,
    /// Absolute path of the audio file.
    pub path: String,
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
                    l.tracks.retain(|t| t.source == Source::Local);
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
        });
        (id, true)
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
}

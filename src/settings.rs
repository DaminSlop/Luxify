//! Persistent user settings (~/.config/luxify/settings.json).

use crate::keys::{self, Action};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct DiscordSettings {
    pub enabled: bool,
    pub show_song: bool,
    pub show_artist: bool,
    pub show_artwork: bool,
    pub show_duration: bool,
    pub show_status: bool,
    /// Application ID of the user's own Discord application.
    pub client_id: String,
}

impl Default for DiscordSettings {
    fn default() -> Self {
        DiscordSettings {
            enabled: true,
            show_song: true,
            show_artist: true,
            show_artwork: true,
            show_duration: true,
            show_status: true,
            client_id: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    /// First-run import finished (welcome screen is skipped afterwards).
    pub setup_done: bool,

    // General
    pub autoplay_on_startup: bool,
    pub auto_next: bool,
    pub remember_last_playlist: bool,
    pub start_minimized: bool,
    /// Display name of the output device; empty = system default.
    pub audio_device: String,

    // Themes
    /// "dark" | "light" | "system"
    pub theme_mode: String,
    pub accent: String,
    /// Interface opacity 0.3 ..= 1.0
    pub transparency: f64,
    /// Slug of an imported custom theme; empty = built-in themes.
    pub active_theme: String,
    pub bg_image: String,
    /// 0 ..= 20
    pub bg_blur: f64,

    // Advanced
    pub discord: DiscordSettings,
    pub debug_logging: bool,
    /// Look up lyrics on lrclib.net when there is no local .lrc file.
    pub lyrics_online: bool,
    /// After a Spotify/YouTube import, look for free playable versions (Audius).
    pub auto_match: bool,
    /// Width of the playlist sidebar in pixels (drag the divider to change it).
    pub sidebar_width: i32,

    // Key binds
    pub global_binds: bool,
    pub binds: BTreeMap<String, String>,

    // Playback state
    pub volume: f64,
    pub muted: bool,
    pub shuffle: bool,
    pub last_playlist: String,
    pub last_track: u64,

    // Integrations (credentials stay on this machine, file is chmod 600)
    pub spotify_client_id: String,
    pub spotify_refresh_token: String,
    pub youtube_api_key: String,

    pub window_width: i32,
    pub window_height: i32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            setup_done: false,
            autoplay_on_startup: false,
            auto_next: true,
            remember_last_playlist: true,
            start_minimized: false,
            audio_device: String::new(),
            theme_mode: "dark".into(),
            accent: "#F5B83D".into(),
            transparency: 1.0,
            active_theme: String::new(),
            bg_image: String::new(),
            bg_blur: 0.0,
            discord: DiscordSettings::default(),
            debug_logging: false,
            lyrics_online: true,
            auto_match: true,
            sidebar_width: 232,
            global_binds: false,
            binds: BTreeMap::new(),
            volume: 0.8,
            muted: false,
            shuffle: false,
            last_playlist: "all".into(),
            last_track: 0,
            spotify_client_id: String::new(),
            spotify_refresh_token: String::new(),
            youtube_api_key: String::new(),
            window_width: 1180,
            window_height: 760,
        }
    }
}

impl Settings {
    pub fn load() -> Settings {
        let path = crate::paths::settings_file();
        let mut s: Settings = match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(s) => s,
                Err(e) => {
                    crate::log_warn!("settings.json is invalid ({e}); using defaults");
                    let _ = std::fs::rename(&path, path.with_extension("json.bad"));
                    Settings::default()
                }
            },
            Err(_) => Settings::default(),
        };
        s.sanitize();
        s
    }

    /// Clamp everything to valid ranges so a hand-edited file can't break the UI.
    pub fn sanitize(&mut self) {
        self.transparency = self.transparency.clamp(0.3, 1.0);
        self.bg_blur = self.bg_blur.clamp(0.0, 20.0);
        self.volume = self.volume.clamp(0.0, 1.0);
        if !["dark", "light", "system"].contains(&self.theme_mode.as_str()) {
            self.theme_mode = "dark".into();
        }
        if !crate::css::is_hex_color(&self.accent) {
            self.accent = Settings::default().accent;
        }
        self.window_width = self.window_width.clamp(760, 8000);
        self.window_height = self.window_height.clamp(520, 8000);
        // Drop unknown / invalid binds; fill missing ones with defaults.
        let mut clean = BTreeMap::new();
        for a in Action::ALL {
            let v = self
                .binds
                .get(a.id())
                .and_then(|b| keys::normalize(b).ok())
                .unwrap_or_else(|| a.default_bind().to_string());
            clean.insert(a.id().to_string(), v);
        }
        self.binds = clean;
    }

    pub fn save(&self) {
        #[cfg(unix)]
        use std::os::unix::fs::PermissionsExt;
        let path = crate::paths::settings_file();
        match serde_json::to_vec_pretty(self) {
            Ok(bytes) => {
                if let Err(e) = crate::paths::write_atomic(&path, &bytes) {
                    crate::log_err!("could not save settings: {e}");
                    return;
                }
                #[cfg(unix)]
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
            }
            Err(e) => crate::log_err!("could not serialise settings: {e}"),
        }
    }

    pub fn binds_list(&self) -> Vec<(Action, String)> {
        Action::ALL
            .iter()
            .map(|a| {
                (
                    *a,
                    self.binds
                        .get(a.id())
                        .cloned()
                        .unwrap_or_else(|| a.default_bind().to_string()),
                )
            })
            .collect()
    }

    pub fn set_bind(&mut self, a: Action, chord: String) {
        self.binds.insert(a.id().to_string(), chord);
    }

    pub fn reset_binds(&mut self) {
        self.binds.clear();
        self.sanitize();
    }

    /// "Reset application settings": every preference goes back to its default.
    /// The first-run import stays done and the saved Spotify / YouTube
    /// credentials are kept; the library and playlists live in another file
    /// and are never touched.
    pub fn reset_all(&mut self) {
        let keep = (
            self.setup_done,
            std::mem::take(&mut self.spotify_client_id),
            std::mem::take(&mut self.spotify_refresh_token),
            std::mem::take(&mut self.youtube_api_key),
        );
        *self = Settings::default();
        self.setup_done = keep.0;
        self.spotify_client_id = keep.1;
        self.spotify_refresh_token = keep.2;
        self.youtube_api_key = keep.3;
        self.sanitize();
    }
}

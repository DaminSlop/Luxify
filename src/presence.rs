//! Discord Rich Presence over Discord's local IPC socket.
//!
//! Needs an Application ID from https://discord.com/developers/applications
//! (free). To show the Luxify logo, upload an image named `luxify` under
//! Rich Presence > Art Assets of that application. Discord only accepts
//! uploaded assets or public https links, so embedded cover art of local files
//! cannot be shown; "Show album artwork" displays that `luxify` asset.
//!
//! Everything runs on a worker thread so a missing/slow Discord never blocks the UI.

use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct Opts {
    pub show_song: bool,
    pub show_artist: bool,
    pub show_artwork: bool,
    pub show_duration: bool,
    pub show_status: bool,
}

#[derive(Clone, Debug)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
}

enum Msg {
    Update(NowPlaying, Opts),
    Clear,
    SetClient(String),
    Quit,
}

pub struct Presence {
    tx: Sender<Msg>,
}

impl Presence {
    pub fn start(client_id: String) -> Presence {
        let (tx, rx) = channel::<Msg>();
        let _ = std::thread::Builder::new()
            .name("luxify-discord".into())
            .spawn(move || {
                let mut id = client_id;
                let mut client: Option<DiscordIpcClient> = None;
                let mut last_try: Option<Instant> = None;
                while let Ok(msg) = rx.recv() {
                    match msg {
                        Msg::Quit => {
                            if let Some(mut c) = client.take() {
                                let _ = c.clear_activity();
                                let _ = c.close();
                            }
                            break;
                        }
                        Msg::SetClient(new_id) => {
                            if let Some(mut c) = client.take() {
                                let _ = c.close();
                            }
                            id = new_id;
                            last_try = None;
                        }
                        Msg::Clear => {
                            if let Some(c) = client.as_mut() {
                                if c.clear_activity().is_err() {
                                    client = None;
                                }
                            }
                        }
                        Msg::Update(np, opts) => {
                            if id.trim().is_empty() {
                                continue;
                            }
                            if client.is_none() {
                                let recently = last_try
                                    .map(|t| t.elapsed() < Duration::from_secs(10))
                                    .unwrap_or(false);
                                if recently {
                                    continue;
                                }
                                last_try = Some(Instant::now());
                                match DiscordIpcClient::new(id.trim()) {
                                    Ok(mut c) => match c.connect() {
                                        Ok(()) => client = Some(c),
                                        Err(e) => {
                                            crate::log_debug!("Discord not reachable: {e}");
                                            continue;
                                        }
                                    },
                                    Err(e) => {
                                        crate::log_warn!("Discord client error: {e}");
                                        continue;
                                    }
                                }
                            }
                            if let Some(c) = client.as_mut() {
                                if let Err(e) = push(c, &np, &opts) {
                                    crate::log_debug!("Discord update failed: {e}");
                                    client = None;
                                }
                            }
                        }
                    }
                }
            });
        Presence { tx }
    }

    pub fn update(&self, np: NowPlaying, opts: Opts) {
        let _ = self.tx.send(Msg::Update(np, opts));
    }

    pub fn clear(&self) {
        let _ = self.tx.send(Msg::Clear);
    }

    pub fn set_client_id(&self, id: String) {
        let _ = self.tx.send(Msg::SetClient(id));
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(Msg::Quit);
    }
}

fn push(c: &mut DiscordIpcClient, np: &NowPlaying, o: &Opts) -> Result<(), String> {
    let details = if o.show_song {
        Some(np.title.clone())
    } else if o.show_status {
        Some("Listening to music".to_string())
    } else {
        None
    };
    let mut state = if o.show_artist && !np.artist.is_empty() {
        Some(np.artist.clone())
    } else {
        None
    };
    if o.show_status && !np.playing {
        state = Some(match state {
            Some(s) => format!("{s} · Paused"),
            None => "Paused".to_string(),
        });
    }
    if details.is_none() && state.is_none() {
        return c.clear_activity().map_err(|e| e.to_string());
    }

    let mut act = activity::Activity::new();
    if let Some(d) = details.as_deref() {
        act = act.details(d);
    }
    if let Some(s) = state.as_deref() {
        act = act.state(s);
    }
    if o.show_artwork {
        act = act.assets(
            activity::Assets::new()
                .large_image("luxify")
                .large_text("Luxify"),
        );
    }
    if o.show_duration && np.playing && np.duration > 0.0 {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let start = now - np.position as i64;
        let end = start + np.duration as i64;
        act = act.timestamps(activity::Timestamps::new().start(start).end(end));
    }
    c.set_activity(act).map_err(|e| e.to_string())
}

//! Single-instance + remote control over a Unix socket.
//!
//!   luxify --play-pause | --next | --prev | --mute | --raise
//!
//! These commands also make global shortcuts possible on Wayland: bind
//! `luxify --play-pause` etc. in your desktop's keyboard settings.

use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(windows)]
use std::net::{TcpListener as UnixListener, TcpStream as UnixStream};

/// Windows has no Unix sockets in std, so the control channel is a loopback-only TCP port.
#[cfg(windows)]
const WIN_ADDR: &str = "127.0.0.1:47631";
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    PlayPause,
    Next,
    Prev,
    Mute,
    Raise,
}

impl Cmd {
    pub fn parse(s: &str) -> Option<Cmd> {
        match s.trim() {
            "play-pause" | "toggle" => Some(Cmd::PlayPause),
            "next" => Some(Cmd::Next),
            "prev" | "previous" => Some(Cmd::Prev),
            "mute" => Some(Cmd::Mute),
            "raise" | "show" => Some(Cmd::Raise),
            _ => None,
        }
    }
}

impl From<crate::keys::Action> for Cmd {
    fn from(a: crate::keys::Action) -> Cmd {
        use crate::keys::Action;
        match a {
            Action::PlayPause => Cmd::PlayPause,
            Action::Next => Cmd::Next,
            Action::Prev => Cmd::Prev,
            Action::Mute => Cmd::Mute,
        }
    }
}

/// Sends a command to a running instance. Err = nothing is listening.
pub fn send(cmd: &str) -> Result<(), String> {
    let mut s = connect().map_err(|_| "Luxify is not running.".to_string())?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
    s.write_all(format!("{cmd}\n").as_bytes())
        .map_err(|e| e.to_string())?;
    let mut reply = String::new();
    let _ = BufReader::new(s).read_line(&mut reply);
    Ok(())
}

fn connect() -> std::io::Result<UnixStream> {
    #[cfg(unix)]
    {
        UnixStream::connect(crate::paths::socket_path())
    }
    #[cfg(windows)]
    {
        UnixStream::connect(WIN_ADDR)
    }
}

fn bind() -> Result<UnixListener, String> {
    #[cfg(unix)]
    {
        let path = crate::paths::socket_path();
        if path.exists() {
            if UnixStream::connect(&path).is_ok() {
                return Err("another Luxify instance is already running".into());
            }
            let _ = std::fs::remove_file(&path); // stale socket from a crash
        }
        let listener = UnixListener::bind(&path).map_err(|e| format!("cannot create control socket: {e}"))?;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        Ok(listener)
    }
    #[cfg(windows)]
    {
        if UnixStream::connect(WIN_ADDR).is_ok() {
            return Err("another Luxify instance is already running".into());
        }
        UnixListener::bind(WIN_ADDR).map_err(|e| format!("cannot create control port: {e}"))
    }
}

pub fn start_server(tx: async_channel::Sender<Cmd>) -> Result<(), String> {
    let listener = bind()?;
    std::thread::Builder::new()
        .name("luxify-ipc".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut line = String::new();
                let mut reader = BufReader::new(&stream);
                if reader.read_line(&mut line).is_ok() {
                    let reply = match Cmd::parse(&line) {
                        Some(c) => {
                            let _ = tx.send_blocking(c);
                            "ok\n"
                        }
                        None => "unknown command\n",
                    };
                    let mut w = &stream;
                    let _ = w.write_all(reply.as_bytes());
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn cleanup() {
    #[cfg(unix)]
    let _ = std::fs::remove_file(crate::paths::socket_path());
}

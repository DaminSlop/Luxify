//! System-wide shortcuts (X11 via the `global-hotkey` crate).
//!
//! * Works on X11 (and XWayland-based setups). Pure Wayland compositors do not
//!   allow applications to grab keys; there, bind `luxify --play-pause` etc.
//!   in the desktop's keyboard settings instead (see README).
//! * Modifier-only shortcuts (the default "Left Ctrl + Left Alt") cannot be
//!   registered system-wide; they work while the Luxify window has focus.

use crate::ipc::Cmd;
use crate::keys::{self, Action};
use global_hotkey::{hotkey::HotKey, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

pub struct Hotkeys {
    manager: GlobalHotKeyManager,
    active: Vec<HotKey>,
    map: Arc<Mutex<HashMap<u32, Action>>>,
    pub registered: Vec<Action>,
}

impl Hotkeys {
    pub fn new(tx: async_channel::Sender<Cmd>) -> Result<Hotkeys, String> {
        let manager = GlobalHotKeyManager::new().map_err(|e| {
            format!("System-wide shortcuts are not available in this session ({e}). On Wayland, bind `luxify --play-pause`, `--next`, `--prev`, `--mute` in your desktop's keyboard settings.")
        })?;
        let map: Arc<Mutex<HashMap<u32, Action>>> = Arc::new(Mutex::new(HashMap::new()));
        let map2 = map.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |ev: GlobalHotKeyEvent| {
            if ev.state != HotKeyState::Pressed {
                return;
            }
            let action = map2.lock().ok().and_then(|m| m.get(&ev.id).copied());
            if let Some(a) = action {
                let _ = tx.send_blocking(Cmd::from(a));
            }
        }));
        Ok(Hotkeys {
            manager,
            active: Vec::new(),
            map,
            registered: Vec::new(),
        })
    }

    /// (Re)registers all shortcuts. Returns human-readable warnings.
    pub fn apply(&mut self, binds: &[(Action, String)], enabled: bool) -> Vec<String> {
        for hk in self.active.drain(..) {
            let _ = self.manager.unregister(hk);
        }
        if let Ok(mut m) = self.map.lock() {
            m.clear();
        }
        self.registered.clear();
        let mut warnings = Vec::new();
        if !enabled {
            return warnings;
        }
        for (action, chord) in binds {
            let pretty = keys::pretty(chord);
            let Some(s) = keys::global_hotkey_string(chord) else {
                warnings.push(format!(
                    "{}: \"{pretty}\" only works while the Luxify window is focused (bare letters and modifier-only shortcuts can't be system-wide; add Ctrl/Alt to a key to make it global).",
                    action.label()
                ));
                continue;
            };
            let hk = match HotKey::from_str(&s) {
                Ok(h) => h,
                Err(e) => {
                    warnings.push(format!("{}: \"{pretty}\" is not supported system-wide ({e}).", action.label()));
                    continue;
                }
            };
            match self.manager.register(hk) {
                Ok(()) => {
                    if let Ok(mut m) = self.map.lock() {
                        m.insert(hk.id(), *action);
                    }
                    self.active.push(hk);
                    self.registered.push(*action);
                }
                Err(e) => warnings.push(format!(
                    "{}: could not register \"{pretty}\" ({e}). Another program may already use it.",
                    action.label()
                )),
            }
        }
        warnings
    }
}

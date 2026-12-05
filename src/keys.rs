//! Keyboard shortcut model: parsing, normalising, conflict detection and
//! matching. Std only so it can be unit-tested without GTK.
//!
//! Stored format examples:  "F9", "M", "Ctrl+Alt+P", "LCtrl+LAlt" (modifier-only chord).

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Action {
    PlayPause,
    Next,
    Prev,
    Mute,
}

impl Action {
    pub const ALL: [Action; 4] = [Action::PlayPause, Action::Next, Action::Prev, Action::Mute];

    pub fn id(self) -> &'static str {
        match self {
            Action::PlayPause => "play_pause",
            Action::Next => "next",
            Action::Prev => "prev",
            Action::Mute => "mute",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Action::PlayPause => "Play / Pause",
            Action::Next => "Next Track",
            Action::Prev => "Previous Track",
            Action::Mute => "Mute / Unmute",
        }
    }

    pub fn from_id(s: &str) -> Option<Action> {
        Action::ALL.iter().copied().find(|a| a.id() == s)
    }

    pub fn default_bind(self) -> &'static str {
        match self {
            Action::PlayPause => "LCtrl+LAlt",
            Action::Next => "F9",
            Action::Prev => "F10",
            Action::Mute => "M",
        }
    }
}

pub fn default_binds() -> Vec<(Action, String)> {
    Action::ALL
        .iter()
        .map(|a| (*a, a.default_bind().to_string()))
        .collect()
}

/// Case-insensitive modifier name -> canonical token ("ctrl" -> "Ctrl").
fn canonical_mod(t: &str) -> Option<&'static str> {
    match t.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Some("Ctrl"),
        "lctrl" => Some("LCtrl"),
        "rctrl" => Some("RCtrl"),
        "alt" => Some("Alt"),
        "lalt" => Some("LAlt"),
        "ralt" => Some("RAlt"),
        "shift" => Some("Shift"),
        "lshift" => Some("LShift"),
        "rshift" => Some("RShift"),
        "super" | "meta" | "win" => Some("Super"),
        "lsuper" => Some("LSuper"),
        "rsuper" => Some("RSuper"),
        _ => None,
    }
}

fn mod_family(tok: &str) -> Option<&'static str> {
    match tok {
        "Ctrl" | "LCtrl" | "RCtrl" => Some("Ctrl"),
        "Alt" | "LAlt" | "RAlt" => Some("Alt"),
        "Shift" | "LShift" | "RShift" => Some("Shift"),
        "Super" | "LSuper" | "RSuper" => Some("Super"),
        _ => None,
    }
}

fn is_sided(tok: &str) -> bool {
    mod_family(tok).is_some() && (tok.starts_with('L') || tok.starts_with('R'))
}

fn mod_rank(tok: &str) -> u8 {
    let fam = match mod_family(tok) {
        Some("Ctrl") => 0,
        Some("Alt") => 1,
        Some("Shift") => 2,
        _ => 3,
    };
    let side = if !is_sided(tok) {
        0
    } else if tok.starts_with('L') {
        1
    } else {
        2
    };
    fam * 3 + side
}

const NAMED_KEYS: &[&str] = &[
    "Space",
    "Enter",
    "Tab",
    "Backspace",
    "Delete",
    "Insert",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Left",
    "Right",
    "Up",
    "Down",
    "MediaPlayPause",
    "MediaNext",
    "MediaPrev",
    "MediaStop",
    "VolumeMute",
    "VolumeUp",
    "VolumeDown",
    "Minus",
    "Equal",
    "Comma",
    "Period",
    "Slash",
    "Semicolon",
    "Quote",
    "Backslash",
    "BracketLeft",
    "BracketRight",
    "Grave",
];

fn canonical_key(t: &str) -> Option<String> {
    if t.chars().count() == 1 {
        let c = t.chars().next()?;
        return if c.is_ascii_alphanumeric() {
            Some(c.to_ascii_uppercase().to_string())
        } else {
            None
        };
    }
    if let Some(n) = t.strip_prefix('F').or_else(|| t.strip_prefix('f')) {
        if let Ok(n) = n.parse::<u8>() {
            if (1..=24).contains(&n) {
                return Some(format!("F{n}"));
            }
        }
    }
    NAMED_KEYS
        .iter()
        .find(|n| n.eq_ignore_ascii_case(t))
        .map(|s| s.to_string())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chord {
    pub mods: Vec<String>,
    pub key: Option<String>,
}

impl std::fmt::Display for Chord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut parts: Vec<&str> = self.mods.iter().map(|s| s.as_str()).collect();
        if let Some(k) = &self.key {
            parts.push(k);
        }
        write!(f, "{}", parts.join("+"))
    }
}

pub fn parse(s: &str) -> Result<Chord, String> {
    let mut mods: Vec<String> = Vec::new();
    let mut key: Option<String> = None;
    for raw in s.split('+') {
        let t = raw.trim();
        if t.is_empty() {
            return Err("That shortcut is empty or malformed.".into());
        }
        if let Some(m) = canonical_mod(t) {
            if !mods.iter().any(|x| x == m) {
                mods.push(m.to_string());
            }
        } else if let Some(k) = canonical_key(t) {
            if key.is_some() {
                return Err("Use only one non-modifier key per shortcut.".into());
            }
            key = Some(k);
        } else {
            return Err(format!("Unknown key \"{t}\"."));
        }
    }
    if mods.is_empty() && key.is_none() {
        return Err("Press a key first.".into());
    }
    if key.is_none() {
        if mods.len() < 2 {
            return Err("A shortcut with only modifiers needs at least two (e.g. Left Ctrl + Left Alt).".into());
        }
    } else {
        // Chords with a main key use generic (side-less) modifiers.
        mods = mods
            .iter()
            .map(|m| mod_family(m).unwrap_or("Ctrl").to_string())
            .collect();
    }
    mods.sort_by_key(|m| mod_rank(m));
    mods.dedup();
    Ok(Chord { mods, key })
}

pub fn normalize(s: &str) -> Result<String, String> {
    parse(s).map(|c| c.to_string())
}

fn pretty_token(t: &str) -> String {
    match t {
        "LCtrl" => "Left Ctrl".into(),
        "RCtrl" => "Right Ctrl".into(),
        "LAlt" => "Left Alt".into(),
        "RAlt" => "Right Alt".into(),
        "LShift" => "Left Shift".into(),
        "RShift" => "Right Shift".into(),
        "LSuper" => "Left Super".into(),
        "RSuper" => "Right Super".into(),
        "MediaPlayPause" => "Media Play/Pause".into(),
        "MediaNext" => "Media Next".into(),
        "MediaPrev" => "Media Previous".into(),
        "MediaStop" => "Media Stop".into(),
        "VolumeMute" => "Volume Mute".into(),
        "VolumeUp" => "Volume Up".into(),
        "VolumeDown" => "Volume Down".into(),
        other => other.to_string(),
    }
}

pub fn pretty(s: &str) -> String {
    match parse(s) {
        Ok(c) => {
            let mut parts: Vec<String> = c.mods.iter().map(|m| pretty_token(m)).collect();
            if let Some(k) = &c.key {
                parts.push(pretty_token(k));
            }
            parts.join(" + ")
        }
        Err(_) => s.to_string(),
    }
}

/// Which other action already uses `candidate`?
pub fn find_conflict(binds: &[(Action, String)], action: Action, candidate: &str) -> Option<Action> {
    let cand = normalize(candidate).ok()?;
    binds
        .iter()
        .find(|(a, b)| *a != action && normalize(b).ok().as_deref() == Some(cand.as_str()))
        .map(|(a, _)| *a)
}

/// A key event as seen by GTK, reduced to our vocabulary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tok {
    Mod(&'static str),
    Key(String),
}

/// `name` is `gdk::Key::name()`, e.g. "Control_L", "F9", "m", "space".
pub fn token_from_gdk_name(name: &str) -> Option<Tok> {
    let m = match name {
        "Control_L" => Some("LCtrl"),
        "Control_R" => Some("RCtrl"),
        "Alt_L" => Some("LAlt"),
        "Alt_R" | "ISO_Level3_Shift" => Some("RAlt"),
        "Shift_L" => Some("LShift"),
        "Shift_R" => Some("RShift"),
        "Super_L" | "Meta_L" => Some("LSuper"),
        "Super_R" | "Meta_R" => Some("RSuper"),
        _ => None,
    };
    if let Some(m) = m {
        return Some(Tok::Mod(m));
    }
    let named = match name {
        "space" => Some("Space"),
        "Return" | "KP_Enter" => Some("Enter"),
        "Tab" | "ISO_Left_Tab" => Some("Tab"),
        "BackSpace" => Some("Backspace"),
        "Delete" => Some("Delete"),
        "Insert" => Some("Insert"),
        "Home" => Some("Home"),
        "End" => Some("End"),
        "Page_Up" => Some("PageUp"),
        "Page_Down" => Some("PageDown"),
        "Left" => Some("Left"),
        "Right" => Some("Right"),
        "Up" => Some("Up"),
        "Down" => Some("Down"),
        "XF86AudioPlay" | "XF86AudioPause" => Some("MediaPlayPause"),
        "XF86AudioNext" => Some("MediaNext"),
        "XF86AudioPrev" => Some("MediaPrev"),
        "XF86AudioStop" => Some("MediaStop"),
        "XF86AudioMute" => Some("VolumeMute"),
        "XF86AudioRaiseVolume" => Some("VolumeUp"),
        "XF86AudioLowerVolume" => Some("VolumeDown"),
        "minus" => Some("Minus"),
        "equal" => Some("Equal"),
        "comma" => Some("Comma"),
        "period" => Some("Period"),
        "slash" => Some("Slash"),
        "semicolon" => Some("Semicolon"),
        "apostrophe" => Some("Quote"),
        "backslash" => Some("Backslash"),
        "bracketleft" => Some("BracketLeft"),
        "bracketright" => Some("BracketRight"),
        "grave" => Some("Grave"),
        _ => None,
    };
    if let Some(n) = named {
        return Some(Tok::Key(n.to_string()));
    }
    canonical_key(name).map(Tok::Key)
}

fn fam_set(held: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = held
        .iter()
        .filter_map(|h| mod_family(h))
        .map(|s| s.to_string())
        .collect();
    v.sort_by_key(|m| mod_rank(m));
    v.dedup();
    v
}

/// Does the live state (`held` sided modifiers, optional main `key`) trigger `chord`?
pub fn matches(chord: &Chord, held: &[&str], key: Option<&str>) -> bool {
    match (&chord.key, key) {
        (Some(ck), Some(k)) => ck == k && fam_set(held) == chord.mods,
        (None, None) => {
            held.len() == chord.mods.len()
                && chord.mods.iter().all(|m| {
                    held.iter()
                        .any(|h| h == m || (!is_sided(m) && mod_family(h) == Some(m.as_str())))
                })
        }
        _ => false,
    }
}

/// String understood by the `global-hotkey` crate ("ctrl+alt+KeyP"), or None
/// when the chord can't be registered system-wide (modifier-only chords).
pub fn global_hotkey_string(norm: &str) -> Option<String> {
    let c = parse(norm).ok()?;
    let key = c.key.as_ref()?;
    // A bare letter/digit grabbed system-wide would break typing in every app.
    if c.mods.is_empty() && key.len() == 1 {
        return None;
    }
    let code = if key.len() == 1 {
        let ch = key.chars().next()?;
        if ch.is_ascii_digit() {
            format!("Digit{ch}")
        } else {
            format!("Key{ch}")
        }
    } else {
        match key.as_str() {
            "Left" => "ArrowLeft".to_string(),
            "Right" => "ArrowRight".to_string(),
            "Up" => "ArrowUp".to_string(),
            "Down" => "ArrowDown".to_string(),
            "MediaNext" => "MediaTrackNext".to_string(),
            "MediaPrev" => "MediaTrackPrevious".to_string(),
            "VolumeMute" => "AudioVolumeMute".to_string(),
            "VolumeUp" => "AudioVolumeUp".to_string(),
            "VolumeDown" => "AudioVolumeDown".to_string(),
            "Grave" => "Backquote".to_string(),
            other => other.to_string(),
        }
    };
    let mut parts: Vec<String> = c.mods.iter().map(|m| m.to_ascii_lowercase()).collect();
    parts.push(code);
    Some(parts.join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_unique() {
        let d = default_binds();
        for (a, b) in &d {
            assert_eq!(normalize(b).unwrap(), *b, "{:?}", a);
        }
        for (a, b) in &d {
            assert!(find_conflict(&d, *a, b).is_none());
        }
    }

    #[test]
    fn normalizes_order_and_case() {
        assert_eq!(normalize("alt + ctrl + f9").unwrap(), "Ctrl+Alt+F9");
        assert_eq!(normalize("LCtrl+LAlt+p").unwrap(), "Ctrl+Alt+P");
        assert_eq!(normalize("RAlt+LCtrl").unwrap(), "LCtrl+RAlt");
        assert_eq!(normalize("m").unwrap(), "M");
    }

    #[test]
    fn rejects_bad_input() {
        assert!(normalize("").is_err());
        assert!(normalize("Ctrl").is_err());
        assert!(normalize("A+B").is_err());
        assert!(normalize("Ctrl+Banana").is_err());
        assert!(normalize("Ctrl++A").is_err());
    }

    #[test]
    fn detects_conflicts() {
        let mut d = default_binds();
        assert_eq!(find_conflict(&d, Action::Next, "F10"), Some(Action::Prev));
        assert_eq!(find_conflict(&d, Action::Next, "f9"), None); // own bind
        d[1].1 = "Ctrl+N".into();
        assert_eq!(find_conflict(&d, Action::Mute, "ctrl+n"), Some(Action::Next));
    }

    #[test]
    fn gdk_names() {
        assert_eq!(token_from_gdk_name("Control_L"), Some(Tok::Mod("LCtrl")));
        assert_eq!(token_from_gdk_name("F9"), Some(Tok::Key("F9".into())));
        assert_eq!(token_from_gdk_name("m"), Some(Tok::Key("M".into())));
        assert_eq!(token_from_gdk_name("space"), Some(Tok::Key("Space".into())));
        assert_eq!(token_from_gdk_name("XF86AudioNext"), Some(Tok::Key("MediaNext".into())));
        assert_eq!(token_from_gdk_name("Escape"), None);
    }

    #[test]
    fn matching() {
        let f9 = parse("F9").unwrap();
        assert!(matches(&f9, &[], Some("F9")));
        assert!(!matches(&f9, &["LCtrl"], Some("F9")));
        let chord = parse("LCtrl+LAlt").unwrap();
        assert!(matches(&chord, &["LCtrl", "LAlt"], None));
        assert!(!matches(&chord, &["LCtrl"], None));
        assert!(!matches(&chord, &["RCtrl", "LAlt"], None));
        let generic = parse("Ctrl+Alt+P").unwrap();
        assert!(matches(&generic, &["RCtrl", "LAlt"], Some("P")));
        assert!(!matches(&generic, &["LAlt"], Some("P")));
    }

    #[test]
    fn global_strings() {
        assert_eq!(global_hotkey_string("F9").unwrap(), "F9");
        assert!(global_hotkey_string("M").is_none());
        assert_eq!(global_hotkey_string("Ctrl+M").unwrap(), "ctrl+KeyM");
        assert_eq!(global_hotkey_string("Ctrl+Alt+5").unwrap(), "ctrl+alt+Digit5");
        assert_eq!(global_hotkey_string("MediaNext").unwrap(), "MediaTrackNext");
        assert!(global_hotkey_string("LCtrl+LAlt").is_none());
    }

    #[test]
    fn pretty_names() {
        assert_eq!(pretty("LCtrl+LAlt"), "Left Ctrl + Left Alt");
        assert_eq!(pretty("F9"), "F9");
    }
}

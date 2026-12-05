//! Custom themes (`.luxtheme` files, plain JSON).
//!
//! A theme can change colours, corner radius, add extra CSS and embed a
//! background image (base64) or reference one next to the theme file.
//! See THEMES.md for the full format. Imported themes are validated, then
//! copied into ~/.local/share/luxify/themes/.

use crate::css::{self, Palette};
use crate::util::slugify;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_THEME_FILE: u64 = 16 * 1024 * 1024;
const MAX_IMAGE_BYTES: usize = 12 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct ThemeColors {
    pub bg: Option<String>,
    pub surface: Option<String>,
    pub surface_alt: Option<String>,
    pub text: Option<String>,
    pub muted: Option<String>,
    pub border: Option<String>,
    pub border_strong: Option<String>,
    pub accent: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct ThemeBackground {
    /// Base64 encoded PNG/JPEG/WebP (makes the theme a single shareable file).
    pub image_data: Option<String>,
    /// Alternative: path relative to the theme file (resolved on import).
    pub image: Option<String>,
    /// 0 ..= 20
    pub blur: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct ThemeFile {
    pub name: String,
    pub author: String,
    pub version: u32,
    /// "dark" or "light": which base palette the colours override.
    pub mode: String,
    pub colors: ThemeColors,
    pub background: ThemeBackground,
    pub radius: Option<u32>,
    /// Extra GTK CSS. `url()`, `@import` and remote references are rejected.
    pub css: String,
}

impl Default for ThemeFile {
    fn default() -> Self {
        ThemeFile {
            name: String::new(),
            author: String::new(),
            version: 1,
            mode: "dark".into(),
            colors: ThemeColors::default(),
            background: ThemeBackground::default(),
            radius: None,
            css: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Installed {
    pub slug: String,
    pub file: ThemeFile,
    pub image_path: Option<PathBuf>,
}

fn check_color(label: &str, v: &Option<String>) -> Result<(), String> {
    if let Some(c) = v {
        if !css::is_hex_color(c) {
            return Err(format!(
                "Colour \"{label}\" is not a valid hex colour (use #rgb or #rrggbb), got \"{c}\"."
            ));
        }
    }
    Ok(())
}

pub fn validate(t: &ThemeFile) -> Result<(), String> {
    let name = t.name.trim();
    if name.is_empty() {
        return Err("The theme has no \"name\".".into());
    }
    if name.chars().count() > 48 {
        return Err("The theme name is too long (max 48 characters).".into());
    }
    if t.version != 1 {
        return Err(format!(
            "Unsupported theme version {} (this Luxify understands version 1).",
            t.version
        ));
    }
    if t.mode != "dark" && t.mode != "light" {
        return Err("\"mode\" must be \"dark\" or \"light\".".into());
    }
    let c = &t.colors;
    check_color("bg", &c.bg)?;
    check_color("surface", &c.surface)?;
    check_color("surface_alt", &c.surface_alt)?;
    check_color("text", &c.text)?;
    check_color("muted", &c.muted)?;
    check_color("border", &c.border)?;
    check_color("border_strong", &c.border_strong)?;
    check_color("accent", &c.accent)?;
    if let Some(r) = t.radius {
        if r > 32 {
            return Err("\"radius\" must be between 0 and 32.".into());
        }
    }
    if let Some(b) = t.background.blur {
        if !(0.0..=20.0).contains(&b) {
            return Err("Background \"blur\" must be between 0 and 20.".into());
        }
    }
    css::validate_extra_css(&t.css)?;
    Ok(())
}

pub fn parse(text: &str) -> Result<ThemeFile, String> {
    let t: ThemeFile = serde_json::from_str(text)
        .map_err(|e| format!("This is not a valid Luxify theme file: {e}"))?;
    validate(&t)?;
    Ok(t)
}

fn image_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// Validate and install a theme file. Returns the installed theme.
pub fn import_from_path(src: &Path) -> Result<Installed, String> {
    let meta = std::fs::metadata(src).map_err(|e| format!("Cannot read the file: {e}"))?;
    if meta.len() > MAX_THEME_FILE {
        return Err("The theme file is too large (limit 16 MB).".into());
    }
    let text = std::fs::read_to_string(src)
        .map_err(|_| "The theme file could not be read as text. Is it a .luxtheme file?".to_string())?;
    let mut file = parse(&text)?;

    // Resolve the background image (embedded wins over a relative path).
    let mut image: Option<(Vec<u8>, &'static str)> = None;
    if let Some(b64) = &file.background.image_data {
        let bytes = crate::crypto::base64_decode(b64)
            .ok_or_else(|| "The embedded background image is not valid base64.".to_string())?;
        let kind = image_kind(&bytes)
            .ok_or_else(|| "The embedded background is not a PNG, JPEG or WebP image.".to_string())?;
        image = Some((bytes, kind));
    } else if let Some(rel) = &file.background.image {
        let rel_path = Path::new(rel);
        if rel_path.is_absolute() || rel.contains("..") {
            return Err("Theme background paths must be relative and stay inside the theme's folder.".into());
        }
        let full = src.parent().unwrap_or(Path::new(".")).join(rel_path);
        let bytes = std::fs::read(&full)
            .map_err(|_| format!("Background image \"{rel}\" was not found next to the theme file."))?;
        let kind = image_kind(&bytes)
            .ok_or_else(|| format!("\"{rel}\" is not a PNG, JPEG or WebP image."))?;
        image = Some((bytes, kind));
    }
    if let Some((bytes, _)) = &image {
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err("The theme's background image is too large (limit 12 MB).".into());
        }
    }

    // Pick a free slug.
    let dir = crate::paths::themes_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create the themes folder: {e}"))?;
    let base = slugify(&file.name);
    let mut slug = base.clone();
    let mut n = 2;
    while dir.join(format!("{slug}.luxtheme")).exists() {
        slug = format!("{base}-{n}");
        n += 1;
    }

    let mut image_path = None;
    if let Some((bytes, kind)) = image {
        let p = dir.join(format!("{slug}.bg.{kind}"));
        std::fs::write(&p, &bytes).map_err(|e| format!("Cannot store the background image: {e}"))?;
        image_path = Some(p);
    }
    file.background.image_data = None;
    file.background.image = image_path
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|f| f.to_string_lossy().to_string());
    let json = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
    crate::paths::write_atomic(&dir.join(format!("{slug}.luxtheme")), &json)
        .map_err(|e| format!("Cannot store the theme: {e}"))?;
    Ok(Installed { slug, file, image_path })
}

pub fn load_installed(slug: &str) -> Option<Installed> {
    if slug.is_empty() || slug.contains('/') || slug.contains("..") {
        return None;
    }
    let dir = crate::paths::themes_dir();
    let text = std::fs::read_to_string(dir.join(format!("{slug}.luxtheme"))).ok()?;
    let file: ThemeFile = serde_json::from_str(&text).ok()?;
    validate(&file).ok()?;
    let image_path = file
        .background
        .image
        .as_ref()
        .map(|f| dir.join(f))
        .filter(|p| p.exists());
    Some(Installed {
        slug: slug.to_string(),
        file,
        image_path,
    })
}

pub fn list_installed() -> Vec<Installed> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(crate::paths::themes_dir()) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if let Some(slug) = name.strip_suffix(".luxtheme") {
                if let Some(t) = load_installed(slug) {
                    out.push(t);
                }
            }
        }
    }
    out.sort_by(|a, b| a.file.name.to_lowercase().cmp(&b.file.name.to_lowercase()));
    out
}

pub fn delete_installed(slug: &str) {
    if slug.is_empty() || slug.contains('/') || slug.contains("..") {
        return;
    }
    let dir = crate::paths::themes_dir();
    if let Some(t) = load_installed(slug) {
        if let Some(p) = t.image_path {
            let _ = std::fs::remove_file(p);
        }
    }
    let _ = std::fs::remove_file(dir.join(format!("{slug}.luxtheme")));
}

/// Final palette = base (dark/light) + user accent + theme overrides.
pub fn palette(light: bool, user_accent: &str, theme: Option<&ThemeFile>) -> Palette {
    let light = match theme {
        Some(t) => t.mode == "light",
        None => light,
    };
    let accent = theme
        .and_then(|t| t.colors.accent.clone())
        .unwrap_or_else(|| user_accent.to_string());
    let mut p = if light {
        Palette::light(&accent)
    } else {
        Palette::dark(&accent)
    };
    if let Some(t) = theme {
        let c = &t.colors;
        if let Some(v) = &c.bg {
            p.bg = v.clone();
        }
        if let Some(v) = &c.surface {
            p.surface = v.clone();
        }
        if let Some(v) = &c.surface_alt {
            p.surface_alt = v.clone();
        }
        if let Some(v) = &c.text {
            p.text = v.clone();
        }
        if let Some(v) = &c.muted {
            p.muted = v.clone();
        }
        if let Some(v) = &c.border {
            p.border = v.clone();
        }
        if let Some(v) = &c.border_strong {
            p.border_strong = v.clone();
        }
    }
    p
}

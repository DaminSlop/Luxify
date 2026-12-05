//! Builds the application stylesheet from a palette + options (std only).

#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub bg: String,
    pub surface: String,
    pub surface_alt: String,
    pub text: String,
    pub muted: String,
    pub border: String,
    pub border_strong: String,
    pub accent: String,
    /// true for the light palette (logos get a dark tile behind them)
    pub light: bool,
}

impl Palette {
    pub fn dark(accent: &str) -> Palette {
        Palette {
            bg: "#0b0b0c".into(),
            surface: "#111113".into(),
            surface_alt: "#1a1a1d".into(),
            text: "#e8e8ea".into(),
            muted: "#8a8a92".into(),
            border: "#222226".into(),
            border_strong: "#34343a".into(),
            accent: accent.into(),
            light: false,
        }
    }

    pub fn light(accent: &str) -> Palette {
        Palette {
            bg: "#f4f4f6".into(),
            surface: "#ffffff".into(),
            surface_alt: "#ececf0".into(),
            text: "#18181b".into(),
            muted: "#6b6b75".into(),
            border: "#dcdce2".into(),
            border_strong: "#c4c4cc".into(),
            accent: accent.into(),
            light: true,
        }
    }
}

pub struct Style<'a> {
    pub palette: Palette,
    /// Interface opacity, 0.3 ..= 1.0
    pub alpha: f64,
    pub has_image: bool,
    pub radius: u32,
    /// Extra CSS from a custom theme (already validated).
    pub extra: &'a str,
}

pub fn is_hex_color(s: &str) -> bool {
    let Some(h) = s.strip_prefix('#') else {
        return false;
    };
    matches!(h.len(), 3 | 6 | 8) && h.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn hex_to_rgb(s: &str) -> Option<(u8, u8, u8)> {
    if !is_hex_color(s) {
        return None;
    }
    let h = &s[1..];
    let p = |a: &str| u8::from_str_radix(a, 16).ok();
    match h.len() {
        3 => {
            let r = p(&h[0..1])?;
            let g = p(&h[1..2])?;
            let b = p(&h[2..3])?;
            Some((r * 17, g * 17, b * 17))
        }
        _ => Some((p(&h[0..2])?, p(&h[2..4])?, p(&h[4..6])?)),
    }
}

pub fn rgba(hex: &str, alpha: f64) -> String {
    let (r, g, b) = hex_to_rgb(hex).unwrap_or((0, 0, 0));
    format!("rgba({r},{g},{b},{:.3})", alpha.clamp(0.0, 1.0))
}

/// Text colour that stays readable on top of `hex`.
pub fn on_color(hex: &str) -> &'static str {
    let (r, g, b) = hex_to_rgb(hex).unwrap_or((0, 0, 0));
    let lum = 0.2126 * r as f64 + 0.7152 * g as f64 + 0.0722 * b as f64;
    if lum > 150.0 {
        "#111111"
    } else {
        "#ffffff"
    }
}

/// Accent colour used for *text* and thin marks. On light backgrounds a bright
/// accent (the default gold) would be unreadable, so it is darkened there.
pub fn accent_text(hex: &str, light: bool) -> String {
    if !light {
        return hex.to_string();
    }
    let Some((r, g, b)) = hex_to_rgb(hex) else {
        return hex.to_string();
    };
    let lum = 0.2126 * r as f64 + 0.7152 * g as f64 + 0.0722 * b as f64;
    if lum <= 120.0 {
        return hex.to_string();
    }
    let f = (120.0 / lum).clamp(0.35, 1.0);
    format!("#{:02x}{:02x}{:02x}", (r as f64 * f) as u8, (g as f64 * f) as u8, (b as f64 * f) as u8)
}

/// Custom theme CSS may restyle things, but may not load anything from disk or the network.
pub fn validate_extra_css(css: &str) -> Result<(), String> {
    if css.len() > 20_000 {
        return Err("The theme's custom CSS is too large (limit 20 KB).".into());
    }
    let lower = css.to_ascii_lowercase();
    for bad in ["@import", "url(", "file:", "http:", "https:", "data:"] {
        if lower.contains(bad) {
            return Err(format!(
                "The theme's custom CSS uses \"{bad}\", which is not allowed. Use the theme's background image field instead."
            ));
        }
    }
    Ok(())
}

const TEMPLATE: &str = r#"
/* Luxify's own colours replace the system theme's, so a dark desktop theme can never
   leak white text into a light Luxify theme (or the other way round). */
@define-color theme_fg_color $TEXT$;
@define-color theme_text_color $TEXT$;
@define-color theme_bg_color $BGSOLID$;
@define-color theme_base_color $SURFACESOLID$;
@define-color theme_unfocused_fg_color $TEXT$;
@define-color theme_unfocused_text_color $TEXT$;
@define-color theme_unfocused_bg_color $BGSOLID$;
@define-color theme_unfocused_base_color $SURFACESOLID$;
@define-color insensitive_fg_color $MUTED$;
@define-color window_bg_color $BGSOLID$;
@define-color window_fg_color $TEXT$;
@define-color view_bg_color $SURFACESOLID$;
@define-color view_fg_color $TEXT$;
@define-color headerbar_bg_color $SURFACESOLID$;
@define-color headerbar_fg_color $TEXT$;
@define-color popover_bg_color $SURFACESOLID$;
@define-color popover_fg_color $TEXT$;
@define-color dialog_bg_color $SURFACESOLID$;
@define-color dialog_fg_color $TEXT$;
@define-color card_bg_color $ALT$;
@define-color card_fg_color $TEXT$;
@define-color sidebar_bg_color $SURFACESOLID$;
@define-color sidebar_fg_color $TEXT$;
window.lx-window { background-color: $WINBG$; color: $TEXT$; }
.lx-window, .lx-window label, .lx-window entry, .lx-window text, .lx-window button, .lx-window popover, .lx-window popover label, .lx-window dropdown, .lx-window dropdown label, .lx-window row, .lx-window row label, .lx-window switch, .lx-window checkbutton, .lx-window spinbutton, .lx-window colorbutton, .lx-window listview, .lx-window listview label { color: $TEXT$; }
.lx-window entry, .lx-window entry text { caret-color: $TEXT$; }
.lx-window entry placeholder, .lx-window text placeholder { color: $MUTED$; }
.lx-window label.lx-muted, .lx-muted { color: $MUTED$; }
.lx-window label.lx-accent-text, .lx-accent-text { color: $ACCENTTEXT$; }
.lx-mono, .lx-window label.lx-mono { font-family: "JetBrains Mono", "DejaVu Sans Mono", monospace; font-size: 10px; letter-spacing: 1.5px; color: $MUTED$; }
.lx-title { font-size: 30px; font-weight: 600; letter-spacing: -0.5px; }
.lx-h2 { font-size: 20px; font-weight: 600; }
.lx-h3 { font-size: 14px; font-weight: 600; }
.lx-brand { background-color: $BRANDBG$; border-radius: 12px; padding: 8px 14px; }
.lx-img-logo, .lx-img-wordmark { filter: $LOGOFILTER$; }
.lx-hero { font-size: 44px; font-weight: 700; letter-spacing: 2px; }
.lx-sub { font-size: 14px; color: $MUTED$; }
.lx-colhead label { font-family: "JetBrains Mono", "DejaVu Sans Mono", monospace; font-size: 10px; letter-spacing: 1.5px; color: $MUTED$; }
.lx-cardpad { padding: 18px 22px; }
.lx-ball { color: $ACCENT$; }
.lx-webpanel { background-color: rgba(18,18,22,0.96); border-radius: 14px; padding: 8px; box-shadow: 0 8px 28px rgba(0,0,0,0.55); }
.lx-webpanel .lx-webtitle { color: #ffffff; font-size: 11px; font-weight: 600; opacity: 0.8; margin: 0 4px; }
.lx-webpanel webview { border-radius: 8px; }
paned > separator { min-width: 5px; background-color: transparent; background-image: none; border: none; box-shadow: inset 1px 0 0 $BORDER$; transition: background-color 140ms ease; }
paned > separator:hover { background-color: $SELECT$; box-shadow: inset 1px 0 0 $ACCENT$; }
.lx-window label.lx-lyric { font-size: 18px; font-weight: 600; color: $MUTED$; padding: 6px 4px; }
.lx-window label.lx-lyric-cur { font-size: 22px; font-weight: 700; color: $ACCENTTEXT$; }
.lx-window label.lx-lyric-plain { font-size: 15px; font-weight: 500; color: $TEXT$; }
.lx-loading { background-color: #000000; }
.lx-loading-line { color: #ffffff; }

.lx-sidebar { background-color: $SIDEBAR$; border-right: 1px solid $BORDER$; }
.lx-content { background-color: $CONTENT$; }
.lx-bar { background-color: $BAR$; border-top: 1px solid $BORDER$; }
.lx-header { border-bottom: 1px solid $BORDER$; }
.lx-bgdim { background-color: $DIM$; }

.lx-window list, .lx-window listview, .lx-window scrolledwindow, .lx-window viewport { background-color: transparent; background-image: none; }
.lx-window list row, .lx-window row { background-color: transparent; background-image: none; box-shadow: none; outline: none; }
.lx-nav { background: none; }
.lx-nav row { padding: 9px 12px; margin: 1px 8px; border-radius: $RADIUS$px; color: $MUTED$; transition: background-color 120ms ease; }
.lx-nav row label { color: $MUTED$; }
.lx-nav row:hover label { color: $TEXT$; }
.lx-nav row:hover { background-color: $HOVER$; color: $TEXT$; }
.lx-nav row:selected { background-color: $SELECT$; color: $ACCENTTEXT$; box-shadow: inset 2px 0 0 $ACCENT$; }
.lx-nav row:selected label { color: $ACCENTTEXT$; }

.lx-tracks { background: none; }
.lx-tracks row { padding: 0; margin: 0 0 1px 0; border-radius: $RADIUS$px; transition: background-color 120ms ease; }
.lx-tracks row label { color: $TEXT$; }
.lx-tracks row label.lx-mono, .lx-tracks row label.lx-muted { color: $MUTED$; }
.lx-tracks row:hover { background-color: $HOVER$; }
.lx-tracks row:selected { background-color: $SELECT$; }
.lx-tracks row.lx-playing label.lx-ttl { color: $ACCENTTEXT$; }
.lx-tracks row.lx-unavailable label { color: $MUTED$; }

button.lx-flat { background-image: none; background-color: transparent; box-shadow: none; border: none; color: $TEXT$; padding: 6px; min-height: 0; min-width: 0; border-radius: 999px; transition: background-color 120ms ease; }
button.lx-flat:hover { background-color: $HOVER$; }
button.lx-flat.lx-on, button.lx-flat.lx-on image { color: $ACCENTTEXT$; }
button.lx-flat.lx-on { background-color: $SELECT$; }
button.lx-flat:disabled { opacity: 0.4; }
button.lx-play { background-image: none; background-color: $ACCENT$; color: $ONACCENT$; border: none; box-shadow: none; border-radius: 999px; padding: 9px; min-height: 0; min-width: 0; }
button.lx-play:hover { opacity: 0.88; }
button.lx-primary { background-image: none; background-color: $ACCENT$; color: $ONACCENT$; border: none; box-shadow: none; border-radius: 999px; padding: 9px 22px; font-weight: 600; }
button.lx-primary:hover { opacity: 0.88; }
button.lx-primary label, button.lx-primary image { color: $ONACCENT$; }
button.lx-submit { background-image: linear-gradient(135deg, #0f6a31, #17913f); color: #ffffff; border: none; box-shadow: none; border-radius: 999px; padding: 11px 26px; font-weight: 700; }
button.lx-submit label { color: #ffffff; }
button.lx-submit:hover { background-image: linear-gradient(135deg, #13803b, #1fa94b); }
button.lx-grey { background-image: none; background-color: $ALT$; color: $TEXT$; border: 1px solid $BORDERSTRONG$; box-shadow: none; border-radius: 999px; padding: 8px 20px; }
button.lx-grey:hover { background-color: $HOVER$; }
button.lx-danger { background-image: none; background-color: #c0392b; color: #ffffff; border: none; box-shadow: none; border-radius: 999px; padding: 8px 20px; }
button.lx-danger label, button.lx-danger image { color: #ffffff; }
button.lx-danger:hover { background-color: #d44637; }
button.lx-grey:disabled, button.lx-danger:disabled, button.lx-primary:disabled { opacity: 0.4; }

button.lx-bigbtn { background-image: none; border: none; border-radius: 999px; padding: 16px 30px; min-width: 330px; font-size: 16px; font-weight: 600; letter-spacing: 0.2px; box-shadow: 0 8px 22px rgba(0,0,0,0.38), inset 0 1px 0 rgba(255,255,255,0.10); transition: all 160ms ease; }
button.lx-bigbtn:hover { box-shadow: 0 12px 28px rgba(0,0,0,0.5), inset 0 1px 0 rgba(255,255,255,0.16); }
button.lx-bigbtn:active { box-shadow: 0 3px 10px rgba(0,0,0,0.4); }
button.lx-bigbtn label, button.lx-bigbtn image { color: #ffffff; }
button.lx-spotify { background-image: linear-gradient(135deg, #0c4a22, #14803c); }
button.lx-spotify:hover { background-image: linear-gradient(135deg, #0f5a29, #189a49); }
button.lx-youtube { background-image: linear-gradient(135deg, #6e1217, #b02025); }
button.lx-youtube:hover { background-image: linear-gradient(135deg, #831519, #c8272d); }
button.lx-folderbtn { background-image: linear-gradient(135deg, #202125, #3a3b42); }
button.lx-folderbtn:hover { background-image: linear-gradient(135deg, #2a2b30, #494a52); }

entry.lx-entry { background-image: none; background-color: $ALT$; color: $TEXT$; border: 1px solid $BORDERSTRONG$; border-radius: 999px; padding: 10px 18px; min-height: 24px; box-shadow: none; }
entry.lx-entry:focus-within { border-color: $ACCENT$; }
entry.lx-entry.lx-error { border-color: #d44637; }
entry.lx-sq { border-radius: $RADIUS$px; }
dropdown.lx-dd button, .lx-dd button { background-image: none; background-color: $ALT$; border: 1px solid $BORDERSTRONG$; box-shadow: none; border-radius: $RADIUS$px; color: $TEXT$; }

scale.lx-scale trough { min-height: 4px; background-color: $BORDERSTRONG$; border-radius: 999px; }
scale.lx-scale highlight { background-color: $ACCENT$; border-radius: 999px; }
scale.lx-scale slider { min-width: 12px; min-height: 12px; margin: -5px; background-image: none; background-color: $TEXT$; border: none; box-shadow: none; border-radius: 999px; }
scale.lx-scale:hover slider { background-color: $ACCENT$; }

switch { background-color: $BORDERSTRONG$; border: none; box-shadow: none; background-image: none; }
switch:checked { background-color: $ACCENT$; }
switch slider { background-color: #ffffff; background-image: none; border: none; box-shadow: none; }

.lx-drop { border: 2px dashed $BORDERSTRONG$; border-radius: 18px; background-color: $CARD$; transition: border-color 120ms ease; }
.lx-drop.lx-drag { border-color: $ACCENT$; background-color: $SELECT$; }
.lx-card { background-color: $CARD$; border: 1px solid $BORDER$; border-radius: 14px; }
.lx-step-num { background-color: $SELECT$; color: $ACCENTTEXT$; border-radius: 999px; min-width: 26px; min-height: 26px; font-weight: 700; }
.lx-note { color: $ACCENTTEXT$; font-weight: 600; }
.lx-error-text { color: #e5534b; }
.lx-ok-text { color: #3fb950; }
.lx-warn-text { color: #d9a441; }
.lx-swatch { border-radius: 999px; min-width: 22px; min-height: 22px; border: 1px solid $BORDERSTRONG$; }
window.lx-dialog { background-color: $SURFACESOLID$; color: $TEXT$; }
window.lx-dialog label { color: $TEXT$; }
popover contents { background-color: $SURFACESOLID$; color: $TEXT$; border: 1px solid $BORDER$; border-radius: 12px; }
popover contents label { color: $TEXT$; }
popover modelbutton, popover button.lx-pop-item { color: $TEXT$; }
button.lx-pop-item { background-image: none; background-color: transparent; box-shadow: none; border: none; border-radius: 8px; padding: 7px 12px; }
button.lx-pop-item:hover { background-color: $HOVER$; }
.lx-setrow { padding: 12px 0; border-bottom: 1px solid $BORDER$; }
button.lx-grey:checked { background-color: $ACCENT$; color: $ONACCENT$; border-color: $ACCENT$; }
button.lx-grey:checked label { color: $ONACCENT$; }
.lx-toast { background-color: rgba(28,28,32,0.96); color: #ffffff; border-radius: 999px; padding: 10px 20px; margin: 0 0 84px 0; box-shadow: 0 4px 18px rgba(0,0,0,0.45); }
.lx-toast label { color: #ffffff; }
progressbar.lx-progress trough { min-height: 6px; background-color: $BORDERSTRONG$; border-radius: 999px; }
progressbar.lx-progress progress { min-height: 6px; background-color: $ACCENT$; border-radius: 999px; }
scrolledwindow undershoot, scrolledwindow overshoot { background: none; }
textview.lx-log { font-family: monospace; font-size: 11px; background-color: $ALT$; color: $TEXT$; }
textview.lx-log text { background-color: $ALT$; color: $TEXT$; }
"#;

pub fn build(style: &Style) -> String {
    let p = &style.palette;
    let a = style.alpha.clamp(0.3, 1.0);
    let img = style.has_image;

    let winbg = rgba(&p.bg, if img { 0.0 } else { a });
    let sidebar = rgba(&p.surface, if img { 0.55 * a } else { a });
    let content = if img { rgba(&p.bg, 0.30 * a) } else { "transparent".to_string() };
    let bar = rgba(&p.surface, if img { 0.80 * a } else { a });
    let dim = rgba(&p.bg, 0.45);
    let card = rgba(&p.surface_alt, if img { 0.65 } else { a.max(0.55) });
    let alt = rgba(&p.surface_alt, a.max(0.6));
    let hover = rgba(&p.text, 0.07);
    let select = rgba(&p.accent, 0.16);
    // The logos are light grey (made for dark backgrounds). On light themes they are
    // darkened with a CSS filter instead of being put on a black tile.
    let brand = "transparent".to_string();
    let logo_filter = if p.light { "brightness(0.2)" } else { "none" };

    let mut css = TEMPLATE
        .replace("$WINBG$", &winbg)
        .replace("$SIDEBAR$", &sidebar)
        .replace("$CONTENT$", &content)
        .replace("$BAR$", &bar)
        .replace("$DIM$", &dim)
        .replace("$CARD$", &card)
        .replace("$ALT$", &alt)
        .replace("$HOVER$", &hover)
        .replace("$SELECT$", &select)
        .replace("$BGSOLID$", &p.bg)
        .replace("$BRANDBG$", &brand)
        .replace("$LOGOFILTER$", logo_filter)
        .replace("$ACCENTTEXT$", &accent_text(&p.accent, p.light))
        .replace("$SURFACESOLID$", &p.surface)
        .replace("$BORDERSTRONG$", &p.border_strong)
        .replace("$BORDER$", &p.border)
        .replace("$MUTED$", &p.muted)
        .replace("$TEXT$", &p.text)
        .replace("$ONACCENT$", on_color(&p.accent))
        .replace("$ACCENT$", &p.accent)
        .replace("$RADIUS$", &style.radius.to_string());
    if !style.extra.trim().is_empty() {
        css.push('\n');
        css.push_str(style.extra);
    }
    css
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        assert!(is_hex_color("#fff"));
        assert!(is_hex_color("#F5B83D"));
        assert!(is_hex_color("#F5B83D80"));
        assert!(!is_hex_color("F5B83D"));
        assert!(!is_hex_color("#12"));
        assert!(!is_hex_color("#gggggg"));
        assert!(!is_hex_color("red"));
        assert_eq!(hex_to_rgb("#fff"), Some((255, 255, 255)));
        assert_eq!(hex_to_rgb("#102030"), Some((16, 32, 48)));
        assert_eq!(rgba("#ff0000", 0.5), "rgba(255,0,0,0.500)");
        assert_eq!(on_color("#F5B83D"), "#111111");
        assert_eq!(on_color("#101010"), "#ffffff");
    }

    #[test]
    fn extra_css_validation() {
        assert!(validate_extra_css("button { color: red; }").is_ok());
        assert!(validate_extra_css("@import 'x.css';").is_err());
        assert!(validate_extra_css("a { background: url(http://x/y.png) }").is_err());
        assert!(validate_extra_css(&"a".repeat(30_000)).is_err());
    }

    #[test]
    fn build_has_no_unresolved_tokens() {
        for light in [false, true] {
            for img in [false, true] {
                let pal = if light { Palette::light("#F5B83D") } else { Palette::dark("#F5B83D") };
                let css = build(&Style { palette: pal, alpha: 0.8, has_image: img, radius: 10, extra: "/* x */" });
                assert!(!css.contains('$'), "unresolved token: {}", css.split('$').nth(1).unwrap_or(""));
                assert!(css.contains("#F5B83D"));
                assert!(css.ends_with("/* x */"));
            }
        }
    }

    #[test]
    fn accent_text_is_darkened_only_on_light() {
        assert_eq!(accent_text("#F5B83D", false), "#F5B83D");
        let d = accent_text("#F5B83D", true);
        assert_ne!(d, "#F5B83D");
        let (r, g, b) = hex_to_rgb(&d).unwrap();
        assert!(0.2126 * r as f64 + 0.7152 * g as f64 + 0.0722 * b as f64 <= 125.0);
        assert_eq!(accent_text("#7a1f3a", true), "#7a1f3a");
    }

    #[test]
    fn braces_balanced() {
        let css = build(&Style { palette: Palette::dark("#abcdef"), alpha: 1.0, has_image: false, radius: 8, extra: "" });
        assert_eq!(css.matches('{').count(), css.matches('}').count());
    }
}

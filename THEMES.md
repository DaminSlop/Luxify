# Luxify themes (`.luxtheme`)

A theme is one JSON file. Import it in **Settings > Themes > Import Theme**; Luxify validates it,
copies it to `~/.local/share/luxify/themes/` and lets you switch back to the defaults at any time.
Examples are in the `themes/` folder.

```json
{
  "name": "My Theme",
  "author": "You",
  "version": 1,
  "mode": "dark",
  "colors": {
    "bg": "#0a0e17", "surface": "#0f1522", "surface_alt": "#151d2e",
    "text": "#e6ecf7", "muted": "#7b8aa6",
    "border": "#1b2438", "border_strong": "#2a3652", "accent": "#4c8dff"
  },
  "background": { "image_data": "<base64 PNG/JPEG/WebP>", "blur": 6 },
  "radius": 10,
  "css": ".lx-play { box-shadow: 0 0 12px alpha(#4c8dff, 0.5); }"
}
```

| Field | Rules |
|---|---|
| `name` | required, max 48 characters |
| `version` | must be `1` |
| `mode` | `"dark"` or `"light"` (base palette that `colors` overrides) |
| `colors.*` | all optional, `#rgb`, `#rrggbb` or `#rrggbbaa` |
| `background.image_data` | base64 image (embedded, makes the theme a single shareable file) |
| `background.image` | alternative: relative path next to the theme file (no `..`, no absolute paths) |
| `background.blur` | 0 to 20 |
| `radius` | 0 to 32 (corner rounding) |
| `css` | extra GTK CSS, max 20 KB. `url()`, `@import`, `http:`, `file:` and `data:` are rejected |

Images are limited to 12 MB and the file to 16 MB. A background only paints behind the interface;
layout and controls never move. Useful CSS classes: `lx-sidebar`, `lx-content`, `lx-bar`, `lx-header`,
`lx-play`, `lx-playing`, `lx-ball` (the Now Playing ball and sticks take its `color`), `lx-lyric`, `lx-lyric-cur` (highlighted lyric line), `lx-tracks`, `lx-card`, `lx-bigbtn`, `lx-entry`, `lx-dialog`, `lx-toast`.
Invalid themes are refused with a message saying which field is wrong.

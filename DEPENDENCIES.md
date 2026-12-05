# Dependencies

## Runtime

| Component | Arch | Debian / Ubuntu / Mint | Fedora | openSUSE |
|---|---|---|---|---|
| GTK 4 (>= 4.6) | `gtk4` | `libgtk-4-1` | `gtk4` | `libgtk-4-1` |
| GStreamer + base/good plugins | `gstreamer gst-plugins-base gst-plugins-good` | `gstreamer1.0-plugins-base gstreamer1.0-plugins-good` | `gstreamer1-plugins-base gstreamer1-plugins-good` | `gstreamer-plugins-base gstreamer-plugins-good` |
| M4A / AAC / MP4 audio | `gst-libav` | `gstreamer1.0-libav` | `gstreamer1-plugin-libav` (RPM Fusion) | `gstreamer-plugins-libav` |
| Extra formats (optional) | `gst-plugins-bad` | `gstreamer1.0-plugins-bad` | `gstreamer1-plugins-bad-free` | `gstreamer-plugins-bad` |
| X11 (global shortcuts) | `libx11` | `libx11-6` | `libX11` | `libX11-6` |

## Build

Rust >= 1.75 (the installer uses rustup when your distro's Rust is older), a C compiler, `pkg-config`, and the `-dev`/`-devel`
packages of the above (`libgtk-4-dev libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev libx11-dev` on Debian-family systems).
If cargo reports a missing `*.pc` file, install the matching development package.

## Rust crates

`gtk4`, `gstreamer`, `gstreamer-pbutils`, `serde`, `serde_json`, `ureq` (rustls), `async-channel`,
`discord-rich-presence`, `global-hotkey`. SHA-256 and base64 are implemented in-tree.

## Minimum distro versions

Debian 12, Ubuntu 22.04, Linux Mint 21 and newer; current Arch-based systems; Fedora 38+; openSUSE Leap 15.5+/Tumbleweed.

## Optional: YouTube player

WebKitGTK 6.0 (`libwebkitgtk-6.0-dev` / `webkitgtk-6.0` / `webkitgtk6.0-devel`). Built with `cargo build --release --features youtube-player`.

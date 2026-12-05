# Luxify

A lightweight, native music player for Linux, written in Rust with GTK4 and GStreamer.

* Plays MP3, FLAC, WAV, OGG/Opus, M4A, AAC (and MP4 files with audio)
* Playlists, favourites, shuffle, persistent library
* Import: local folder / files
* Themes: dark / light / system, accent colour, transparency, background image + blur, importable `.luxtheme` files
* **Now Playing** view: a music ball ringed by sticks that move with the audio, next to the song's lyrics (synced lyrics follow the music; click a line to jump there)
* Discord Rich Presence, customisable keyboard shortcuts, `luxify --next` style remote control
* Native GTK4 interface: no web view, no Electron, release profile tuned for size (LTO, stripped)

> **Status of this snapshot:** the source was written and statically checked in an
> environment without GTK/GStreamer, so it has **not been compiled or run yet**.
> The first `cargo build` on a real desktop may report small compile errors
> (GTK bindings are strict); they are quick to fix. The installer, `.deb` builder and
> uninstaller were tested with a stand-in binary. The AppImage and Flatpak recipes are untested.

## Install

### Easiest: the installer (any distro, with a real progress bar)

```bash
unzip luxify-1.0.0.zip && cd luxify-1.0.0
./install.sh              # installs to ~/.local (or /usr/local when run with sudo)
```

The installer detects Arch-, Debian-, Fedora- and openSUSE-family systems, installs missing
system packages, installs Rust (via rustup, per-user) if yours is older than 1.75, compiles
Luxify and copies the files. The progress bar advances with real work: each package installed,
each crate compiled (counted against the real dependency tree) and each file copied.

```bash
./install.sh --prefix /usr   # system-wide (use sudo)
./install.sh --no-deps       # you already have the dependencies
./uninstall.sh                     # remove (keeps your settings and library; --purge deletes them too)
```

### Arch / Manjaro / EndeavourOS

```bash
scripts/make-source-tarball.sh
cd packaging/arch && makepkg -si
```

### Debian / Ubuntu / Linux Mint

```bash
cargo build --release
scripts/build-deb.sh                 # -> dist/luxify_1.0.0_amd64.deb
sudo apt install ./dist/luxify_1.0.0_amd64.deb
```

`apt` shows its own progress bar while installing the `.deb`.

### AppImage / Flatpak

See [BUILDING.md](BUILDING.md). `scripts/build-appimage.sh` bundles GTK4 and GStreamer;
`packaging/flatpak/org.luxify.Luxify.yml` is the Flatpak manifest.

## First launch

A short loading screen appears (only while Luxify initialises), then the import screen:

* **Import from Folder** – drag files into the box or press *Add* (multi-select). *Rename* only changes
  the name shown in Luxify, *Delete* only removes the song from the Luxify library (never from disk).
  Press *Continue* to open the player. The library is saved and restored on the next start.

## Now Playing and lyrics

Click **Now Playing** in the sidebar. The ball and its sticks react to the sound being played
(they use GStreamer's `spectrum` element from `gst-plugins-good`; if it is missing they just breathe gently).

Lyrics are looked up in this order:

1. `Song.lrc` or `Song.txt` next to `Song.mp3` (always works offline; `.lrc` files are time-synced)
2. lyrics stored inside the audio file's tags
3. Luxify's cache (`~/.local/share/luxify/lyrics`)
4. [LRCLIB](https://lrclib.net), a free community lyrics database, if **Settings > General > Look up lyrics online** is on.
   It receives only the song's title, artist, album and length. Turn the option off to stay fully offline.

## Settings

* **General** – autoplay on startup, auto-advance, remember last playlist, start minimised, output device, restart.
* **Themes** – Dark/Light/System, accent colour picker, transparency slider (needs a compositing window manager),
  background image with blur slider and *Remove*, **Import Theme**, switch back to defaults. See [THEMES.md](THEMES.md).
* **Advanced** – Discord Rich Presence (song, artist, artwork, duration, status toggles), debug logging,
  log viewer, reset settings (never touches music or playlists).
* **Key Binds** – click a shortcut and press a new combination; conflicts are rejected; restore defaults.

Defaults: Play/Pause `Left Ctrl + Left Alt`, Next `F9`, Previous `F10`, Mute `M`.

### Global shortcuts and Wayland

* **X11:** system-wide shortcuts work while Luxify is in the background.
* **Wayland:** applications are not allowed to grab keys. Bind these commands in your desktop's
  keyboard settings instead (they talk to the running Luxify):
  `luxify --play-pause`, `luxify --next`, `luxify --prev`, `luxify --mute`.
* A *modifier-only* shortcut such as the default `Left Ctrl + Left Alt` cannot be registered
  system-wide by any desktop; it works while the Luxify window is focused. Pick a key
  combination such as `Ctrl+Alt+P` for background use.

### Discord Rich Presence

Create an application at <https://discord.com/developers/applications>, copy its *Application ID* into
**Settings > Advanced**. "Show album artwork" displays an image asset named `luxify` that you upload to that application under *Rich Presence > Art Assets* (Discord cannot show local album art).

## Files Luxify creates

* `~/.config/luxify/settings.json`
* `~/.local/share/luxify/library.json`, `luxify.log`, `themes/`

## Command line

`luxify [--play-pause | --next | --prev | --mute | --raise | --version | --help]`

Further docs: [BUILDING.md](BUILDING.md), [DEPENDENCIES.md](DEPENDENCIES.md), [THEMES.md](THEMES.md).
License: MIT.

## Logs

The installer writes `luxify-install.log` next to `install.sh` (or `~/luxify-install.log`). The app log is under Settings > Advanced > View logs.

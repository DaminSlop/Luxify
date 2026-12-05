# Building Luxify

```bash
# 1. dependencies: see DEPENDENCIES.md (or run ./install.sh, which does everything)
# 2. build
cargo build --release            # -> target/release/luxify  (LTO, stripped, opt-level "s")
# 3. run from the source tree (assets are found in ./assets)
./target/release/luxify
LUXIFY_DATA_DIR=/path/to/assets ./target/release/luxify   # override the asset folder
cargo test                       # unit tests (link parsing, key chords, themes, ...)
```

Optional: build with your own Discord application id baked in:
`LUXIFY_DISCORD_CLIENT_ID=123456789 cargo build --release`.

## Packages (all scripts live in `scripts/`, outputs go to `dist/`)

| Target | Command |
|---|---|
| Installer | `install.sh` |
| Debian `.deb` | `cargo build --release && scripts/build-deb.sh` |
| Arch | `scripts/make-source-tarball.sh && cd packaging/arch && makepkg -si` |
| AppImage | `cargo build --release && scripts/build-appimage.sh` (build on the oldest distro you target; needs network for linuxdeploy) |
| Flatpak | generate `packaging/flatpak/cargo-sources.json` with flatpak-cargo-generator, then `flatpak-builder --user --install --force-clean build packaging/flatpak/org.luxify.Luxify.yml` |
| Project ZIP | `scripts/make-zip.sh` |

## Install layout

```
bin/luxify
share/luxify/{luxify-logo.png,luxify-wordmark.png,luxify.png,icons/,themes/}
share/applications/org.luxify.Luxify.desktop
share/metainfo/org.luxify.Luxify.metainfo.xml
share/icons/hicolor/256x256/apps/org.luxify.Luxify.png
```

Luxify looks for its assets in `$LUXIFY_DATA_DIR`, `<exe>/../share/luxify`, `/usr/share/luxify`,
`/usr/local/share/luxify`, then `./assets`.

#!/usr/bin/env bash
# Build luxify_<version>_<arch>.deb from target/release/luxify (run `cargo build --release` first).
# Usage: scripts/build-deb.sh [path/to/binary]
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="${1:-$ROOT/target/release/luxify}"
[ -x "$BIN" ] || { echo "Binary not found: $BIN (run: cargo build --release)" >&2; exit 1; }
VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n1)"
ARCH="$(dpkg --print-architecture)"
OUT="$ROOT/dist"; PKG="$OUT/deb-root"
rm -rf "$PKG"; mkdir -p "$PKG/DEBIAN" "$OUT"

install -Dm755 "$BIN" "$PKG/usr/bin/luxify"
install -dm755 "$PKG/usr/share/luxify"
cp -r "$ROOT/assets/." "$PKG/usr/share/luxify/"
install -Dm644 "$ROOT"/themes/*.luxtheme -t "$PKG/usr/share/luxify/themes/"
install -Dm644 "$ROOT/packaging/org.luxify.Luxify.desktop" "$PKG/usr/share/applications/org.luxify.Luxify.desktop"
install -Dm644 "$ROOT/packaging/org.luxify.Luxify.metainfo.xml" "$PKG/usr/share/metainfo/org.luxify.Luxify.metainfo.xml"
install -Dm644 "$ROOT/assets/luxify.png" "$PKG/usr/share/icons/hicolor/256x256/apps/org.luxify.Luxify.png"
install -Dm644 "$ROOT/LICENSE" "$PKG/usr/share/doc/luxify/copyright"

SIZE="$(du -sk "$PKG" | cut -f1)"
cat > "$PKG/DEBIAN/control" <<CTL
Package: luxify
Version: $VERSION
Section: sound
Priority: optional
Architecture: $ARCH
Installed-Size: $SIZE
Depends: libgtk-4-1 (>= 4.6), libglib2.0-0, libgstreamer1.0-0 (>= 1.20), libgstreamer-plugins-base1.0-0, gstreamer1.0-plugins-base, gstreamer1.0-plugins-good, libx11-6
Recommends: gstreamer1.0-libav, gstreamer1.0-plugins-bad
Maintainer: Luxify <luxify@localhost>
Homepage: https://luxify.invalid
Description: Lightweight, native music player
 Luxify is a small and fast music player built with Rust, GTK4 and GStreamer.
 It plays local audio files, manages playlists and favourites, imports playlist
 metadata from Spotify and YouTube, and supports custom themes, Discord Rich
 Presence and configurable keyboard shortcuts.
CTL
cat > "$PKG/DEBIAN/postinst" <<'S'
#!/bin/sh
set -e
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t /usr/share/icons/hicolor || true
exit 0
S
cp "$PKG/DEBIAN/postinst" "$PKG/DEBIAN/postrm"
chmod 755 "$PKG/DEBIAN/postinst" "$PKG/DEBIAN/postrm"

dpkg-deb --build --root-owner-group "$PKG" "$OUT/luxify_${VERSION}_${ARCH}.deb"
rm -rf "$PKG"
echo "Created $OUT/luxify_${VERSION}_${ARCH}.deb"

#!/usr/bin/env bash
# Build Luxify-<version>-<arch>.AppImage (bundles GTK4 + GStreamer via linuxdeploy plugins).
# Needs network the first time (downloads linuxdeploy and its plugins into dist/tools).
# Build on the OLDEST distro you want to support (e.g. Ubuntu 22.04), because an
# AppImage can only run where the host glibc is at least as new as the build host's.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="${1:-$ROOT/target/release/luxify}"
[ -x "$BIN" ] || { echo "Binary not found: $BIN (run: cargo build --release)" >&2; exit 1; }
VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n1)"
ARCH="$(uname -m)"
OUT="$ROOT/dist"; TOOLS="$OUT/tools"; APPDIR="$OUT/AppDir"
mkdir -p "$TOOLS"
fetch() { [ -x "$TOOLS/$1" ] || { echo "Downloading $1"; curl -fL --retry 3 -o "$TOOLS/$1" "$2"; chmod +x "$TOOLS/$1"; }; }
fetch linuxdeploy "https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-$ARCH.AppImage"
fetch linuxdeploy-plugin-gtk.sh "https://raw.githubusercontent.com/linuxdeploy/linuxdeploy-plugin-gtk/master/linuxdeploy-plugin-gtk.sh"
fetch linuxdeploy-plugin-gstreamer.sh "https://raw.githubusercontent.com/linuxdeploy/linuxdeploy-plugin-gstreamer/master/linuxdeploy-plugin-gstreamer.sh"

rm -rf "$APPDIR"; mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/luxify/themes"
install -m755 "$BIN" "$APPDIR/usr/bin/luxify"
cp -r "$ROOT/assets/." "$APPDIR/usr/share/luxify/"
install -m644 "$ROOT"/themes/*.luxtheme "$APPDIR/usr/share/luxify/themes/"
install -Dm644 "$ROOT/packaging/org.luxify.Luxify.metainfo.xml" "$APPDIR/usr/share/metainfo/org.luxify.Luxify.metainfo.xml"
install -Dm644 "$ROOT/assets/luxify.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/org.luxify.Luxify.png"

export PATH="$TOOLS:$PATH"
export DEPLOY_GTK_VERSION=4
export LINUXDEPLOY_OUTPUT_VERSION="$VERSION"
export APPIMAGE_EXTRACT_AND_RUN=1      # works without FUSE (containers, CI)
cd "$OUT"
"$TOOLS/linuxdeploy" --appdir "$APPDIR" \
  --executable "$APPDIR/usr/bin/luxify" \
  --desktop-file "$ROOT/packaging/org.luxify.Luxify.desktop" \
  --icon-file "$ROOT/assets/luxify.png" --icon-filename org.luxify.Luxify \
  --plugin gtk --plugin gstreamer \
  --output appimage
ls -1 "$OUT"/*.AppImage

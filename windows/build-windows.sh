#!/usr/bin/env bash
# Builds Luxify for Windows. Run inside the MSYS2 "UCRT64" shell (see BUILD-WINDOWS.md),
# or let windows/build-windows.bat do it for you.
# Output: dist/windows/Luxify/ (portable folder), dist/Luxify-windows-portable.zip,
#         and dist/Luxify-Setup.exe when Inno Setup (iscc) is installed.
set -u
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT" || exit 1
LOG="$ROOT/luxify-windows-build.log"
: > "$LOG"
say() { printf '%s\n' "$*" | tee -a "$LOG"; }
die() { say ""; say "ERROR: $*"; say "Full log: $LOG"; exit 1; }
[ "${MSYSTEM:-}" = "UCRT64" ] || die "Run this in the MSYS2 UCRT64 shell (start menu: 'MSYS2 UCRT64')."
P=mingw-w64-ucrt-x86_64

say "[1/5] Installing build packages (MSYS2)"
pacman -S --needed --noconfirm \
  $P-toolchain $P-rust $P-pkgconf $P-gtk4 $P-gstreamer \
  $P-gst-plugins-base $P-gst-plugins-good $P-gst-plugins-bad $P-gst-libav \
  $P-adwaita-icon-theme zip >>"$LOG" 2>&1 || die "pacman could not install the packages."

say "[2/5] Building Luxify (release)"
cargo build --release >>"$LOG" 2>&1 || { tail -n 25 "$LOG"; die "cargo build failed."; }
EXE="$ROOT/target/release/luxify.exe"
[ -f "$EXE" ] || die "luxify.exe was not produced."

say "[3/5] Collecting runtime files"
OUT="$ROOT/dist/windows/Luxify"
rm -rf "$OUT"; mkdir -p "$OUT/bin" "$OUT/lib/gstreamer-1.0" "$OUT/libexec/gstreamer-1.0" "$OUT/share/luxify" "$OUT/share/glib-2.0/schemas"
cp "$EXE" "$OUT/bin/"
cp -r assets/. "$OUT/share/luxify/"
mkdir -p "$OUT/share/luxify/themes"; cp themes/*.luxtheme "$OUT/share/luxify/themes/" 2>/dev/null
cp LICENSE "$OUT/" 2>/dev/null

GST=/ucrt64/lib/gstreamer-1.0
for n in coreelements playback typefindfunctions app audioconvert audioresample volume \
         autodetect directsound wasapi wasapi2 spectrum audioparsers id3demux apetag \
         isomp4 matroska ogg vorbis opus flac wavparse wavpack mpg123 lame mpegaudioparse \
         audiofx equalizer replaygain taglib gio libav videoconvertscale videoparsersbad \
         audiotestsrc multifile soup tcp udp rtp; do
  f="$GST/libgst$n.dll"; [ -f "$f" ] && cp "$f" "$OUT/lib/gstreamer-1.0/"
done
cp /ucrt64/libexec/gstreamer-1.0/gst-plugin-scanner.exe "$OUT/libexec/gstreamer-1.0/" 2>/dev/null

# Every DLL the program and the plugins need (everything that lives under /ucrt64).
copy_deps() {
  ldd "$1" 2>/dev/null | awk '/\/ucrt64\//{print $3}' | while read -r d; do
    [ -f "$OUT/bin/$(basename "$d")" ] || cp "$d" "$OUT/bin/"
  done
}
copy_deps "$EXE"
for p in "$OUT"/lib/gstreamer-1.0/*.dll "$OUT/libexec/gstreamer-1.0/gst-plugin-scanner.exe"; do copy_deps "$p"; done
for p in "$OUT"/bin/*.dll; do copy_deps "$p"; done   # second pass for nested dependencies

cp /ucrt64/share/glib-2.0/schemas/gschemas.compiled "$OUT/share/glib-2.0/schemas/" 2>/dev/null \
  || { glib-compile-schemas /ucrt64/share/glib-2.0/schemas && cp /ucrt64/share/glib-2.0/schemas/gschemas.compiled "$OUT/share/glib-2.0/schemas/"; }
mkdir -p "$OUT/share/icons"
cp -r /ucrt64/share/icons/Adwaita "$OUT/share/icons/" 2>/dev/null
cp -r /ucrt64/share/icons/hicolor "$OUT/share/icons/" 2>/dev/null
cp -r assets/icons/. "$OUT/share/luxify/icons/" 2>/dev/null

say "[4/5] Making the portable ZIP"
mkdir -p "$ROOT/dist"
( cd "$ROOT/dist/windows" && rm -f "$ROOT/dist/Luxify-windows-portable.zip" && zip -qr "$ROOT/dist/Luxify-windows-portable.zip" Luxify ) >>"$LOG" 2>&1 || die "zip failed."

say "[5/5] Making the installer (needs Inno Setup)"
ISCC=""
for c in "$(command -v iscc 2>/dev/null)" "$LOCALAPPDATA/Programs/Inno Setup 6/ISCC.exe" "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" "/c/Program Files/Inno Setup 6/ISCC.exe"; do
  [ -n "$c" ] && [ -x "$c" ] && ISCC="$c" && break
done
if [ "${LUXIFY_NO_INSTALLER:-0}" = 1 ]; then
  say "  skipped (not needed for Install-Luxify.bat)"
elif [ -n "$ISCC" ]; then
  WIN_ROOT="$(cygpath -w "$ROOT")"
  "$ISCC" "/DSourceDir=$WIN_ROOT\\dist\\windows\\Luxify" "/DOutDir=$WIN_ROOT\\dist" "$WIN_ROOT\\windows\\luxify.iss" >>"$LOG" 2>&1 \
    && say "  installer: dist/Luxify-Setup.exe" || say "  Inno Setup failed (see the log). The portable ZIP is still fine."
else
  say "  Inno Setup not found: skipping the installer. Install it from jrsoftware.org/isinfo.php to get Luxify-Setup.exe."
fi
say ""
say "Done. Portable: dist/Luxify-windows-portable.zip  (run Luxify/bin/luxify.exe)"

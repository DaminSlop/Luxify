#!/usr/bin/env bash
# Windows package: source + Windows installer (no Linux packaging). -> dist/luxify-windows-<version>.zip
set -e
ROOT="$(cd "$(dirname "$0")/.." && pwd)"; VERSION="$(grep -m1 '^version' "$ROOT/Cargo.toml" | cut -d'"' -f2)"
OUT="$ROOT/dist"; STAGE="$(mktemp -d)"; trap 'rm -rf "$STAGE"' EXIT
D="$STAGE/luxify-windows-$VERSION"; mkdir -p "$D" "$OUT"
tar -C "$ROOT" --exclude=./target --exclude=./dist --exclude=./install.sh --exclude=./uninstall.sh --exclude=./packaging --exclude=./scripts --exclude=./luxify-install.log -cf - . | tar -C "$D" -xf -
cat > "$D/START-HERE.txt" <<'TXT'
Luxify for Windows
1. Unzip this folder anywhere.
2. Double-click  Install-Luxify.bat  and wait (first time ~20-30 minutes, it builds Luxify on your PC).
3. Open the Start menu and search "Luxify".
To remove it: double-click Uninstall-Luxify.bat.
TXT
rm -f "$OUT/luxify-windows-$VERSION.zip"
( cd "$STAGE" && zip -qr -X "$OUT/luxify-windows-$VERSION.zip" "luxify-windows-$VERSION" )
echo "Created $OUT/luxify-windows-$VERSION.zip"

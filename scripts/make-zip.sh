#!/usr/bin/env bash
# Package the whole project (source, assets, packaging, scripts, docs) into dist/luxify-<version>.zip
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n1)"
OUT="$ROOT/dist"; STAGE="$(mktemp -d)"; trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$OUT" "$STAGE/luxify-$VERSION"
tar -C "$ROOT" --exclude=./target --exclude=./dist --exclude=./windows --exclude=./.github --exclude=./Install-Luxify.bat --exclude=./Uninstall-Luxify.bat --exclude=./BUILD-WINDOWS.md --exclude='./packaging/arch/*.tar.gz' -cf - . | tar -C "$STAGE/luxify-$VERSION" -xf -
rm -f "$OUT/luxify-$VERSION.zip"
( cd "$STAGE" && zip -qr -X "$OUT/luxify-$VERSION.zip" "luxify-$VERSION" )
echo "Created $OUT/luxify-$VERSION.zip"

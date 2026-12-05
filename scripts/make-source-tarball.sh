#!/usr/bin/env bash
# Create luxify-<version>.tar.gz (used by the Arch PKGBUILD in packaging/arch).
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n1)"
NAME="luxify-$VERSION"
tar --exclude=./target --exclude=./dist --exclude='*.zip' --exclude='*.tar.gz' \
    --transform "s,^\./,$NAME/," -czf "$ROOT/packaging/arch/$NAME.tar.gz" -C "$ROOT" .
echo "Created packaging/arch/$NAME.tar.gz"

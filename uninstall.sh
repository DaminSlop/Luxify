#!/usr/bin/env bash
# Removes Luxify. Finds where it was installed automatically.
#   ./uninstall.sh            remove Luxify (keeps your settings and library)
#   ./uninstall.sh --purge    also delete ~/.config/luxify and ~/.local/share/luxify
#   ./uninstall.sh --prefix D look in a specific install location
# Installed from a .deb or Arch package instead? sudo apt remove luxify / sudo pacman -R luxify
set -u
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ARGS=(); PREFIXES=()
while [ $# -gt 0 ]; do
  case "$1" in
    --prefix) PREFIXES+=("${2:-}"); shift 2 ;;
    --purge)  ARGS+=(--purge); shift ;;
    -h|--help) sed -n '2,6p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "Unknown option: $1" >&2; exit 2 ;;
  esac
done
[ ${#PREFIXES[@]} -gt 0 ] || PREFIXES=("$HOME/.local" /usr/local /usr)
found=0
for p in "${PREFIXES[@]}"; do
  if [ -f "$p/share/luxify/install-manifest.txt" ]; then
    found=1; echo "Found Luxify in $p"
    "$HERE/install.sh" --uninstall --prefix "$p" "${ARGS[@]}" || exit $?
  fi
done
if [ "$found" = 0 ]; then
  echo "No Luxify installation made by install.sh was found (looked in: ${PREFIXES[*]})."
  echo "If you installed a package: sudo apt remove luxify  |  sudo pacman -R luxify"
fi

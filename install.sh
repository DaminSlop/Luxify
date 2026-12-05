#!/usr/bin/env bash
# Luxify installer: the ONE file you need to install (or remove) Luxify.
#
# * Progress bar driven by real work (packages installed, crates compiled, files copied).
# * Everything that happens is written to luxify-install.log (next to this file, or in
#   your home folder if that is read-only). The log is kept after the install, also on
#   failure, so you can send it to someone if something goes wrong.
#
# The bar is driven by actual work: every package that gets installed, every
# crate cargo compiles (counted against the real dependency tree) and every
# file that is copied advances it. Nothing is timed or faked.
#
#   ./install.sh                   build from source + install
#   ./install.sh --no-deps         skip the system package step
#   ./install.sh --binary PATH     install a prebuilt binary (no build)
#   ./install.sh --prefix DIR      install location (default: /usr/local as root,
#                                  otherwise ~/.local)
#   ./install.sh --uninstall       remove a previous installation (--purge: also
#                                  delete your settings and library)
set -u
set -o pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP=luxify
APP_ID=org.luxify.Luxify
MIN_RUST="1.75"

PREFIX=""
DO_DEPS=1
BINARY=""
UNINSTALL=0
PURGE=0
while [ $# -gt 0 ]; do
  case "$1" in
    --prefix)    PREFIX="${2:-}"; shift 2 ;;
    --no-deps)   DO_DEPS=0; shift ;;
    --binary)    BINARY="${2:-}"; shift 2 ;;
    --uninstall) UNINSTALL=1; shift ;;
    --purge)     PURGE=1; UNINSTALL=1; shift ;;
    -h|--help)   sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "Unknown option: $1 (try --help)" >&2; exit 2 ;;
  esac
done

# ---------------------------------------------------------------- progress bar
if [ -t 1 ]; then TTY=1; else TTY=0; fi
PCT=0; LABEL=""; LAST_PLAIN=-1
draw() { # draw <percent> <label>
  PCT=$1; LABEL=$2
  [ "$PCT" -gt 100 ] && PCT=100
  if [ "$TTY" = 1 ]; then
    local width=34 filled i bar=""
    filled=$(( PCT * width / 100 ))
    for ((i=0;i<width;i++)); do
      if [ $i -lt $filled ]; then bar+="█"; else bar+="░"; fi
    done
    printf '\r\033[K  [%s] %3d%%  %s' "$bar" "$PCT" "$LABEL"
  else
    # Non-interactive output (pipes, CI): one line per 5 %.
    if [ $((PCT/5)) -ne "$LAST_PLAIN" ]; then
      LAST_PLAIN=$((PCT/5)); printf '[%3d%%] %s\n' "$PCT" "$LABEL"
    fi
  fi
}
say() { # message above the bar (also logged)
  log "$1"
  if [ "$TTY" = 1 ]; then printf '\r\033[K%s\n' "$1"; draw "$PCT" "$LABEL"; else printf '%s\n' "$1"; fi
}
# ---------------------------------------------------------------- install log
LOGFILE="$ROOT/luxify-install.log"
if ! { : >> "$LOGFILE"; } 2>/dev/null; then LOGFILE="${HOME:-/tmp}/luxify-install.log"; : >> "$LOGFILE" 2>/dev/null || LOGFILE=/dev/null; fi
log() { printf '[%s] %s\n' "$(date '+%H:%M:%S')" "$*" >> "$LOGFILE"; }
{
  echo
  echo "================================================================"
  echo "Luxify installer  $(date '+%Y-%m-%d %H:%M:%S')"
  echo "args: $*"
  echo "user: $(id -un) (uid $(id -u))   shell: ${BASH_VERSION:-?}"
  [ -r /etc/os-release ] && grep -E '^(PRETTY_NAME|ID|ID_LIKE|VERSION_ID)=' /etc/os-release
  echo "kernel: $(uname -sr)   arch: $(uname -m)"
  echo "================================================================"
} >> "$LOGFILE" 2>/dev/null
die() {
  [ "$TTY" = 1 ] && printf '\n'
  printf 'Error: %s\n' "$1" >&2
  printf 'The full installation log is saved here:\n  %s\n' "$LOGFILE" >&2
  log "FAILED: $1"
  exit 1
}
trap 'log "installer exited with status $?"' EXIT

# ---------------------------------------------------------------- environment
if [ -z "$PREFIX" ]; then
  if [ "$(id -u)" -eq 0 ]; then PREFIX=/usr/local; else PREFIX="$HOME/.local"; fi
fi
SUDO=""
needs_root() { # needs_root <dir>: can we write there as the current user?
  local d="$1"; while [ ! -e "$d" ]; do d="$(dirname "$d")"; done; [ ! -w "$d" ]
}
if [ "$(id -u)" -ne 0 ]; then
  if needs_root "$PREFIX" || [ "$DO_DEPS" = 1 ]; then
    command -v sudo >/dev/null 2>&1 && SUDO="sudo"
  fi
fi

MANIFEST="$PREFIX/share/$APP/install-manifest.txt"

# ---------------------------------------------------------------- uninstall
if [ "$UNINSTALL" = 1 ]; then
  [ -f "$MANIFEST" ] || die "No Luxify installation found under $PREFIX (missing $MANIFEST)."
  total=$(grep -c . "$MANIFEST"); n=0
  draw 0 "Removing Luxify"
  while IFS= read -r f; do
    [ -n "$f" ] || continue
    if needs_root "$f"; then $SUDO rm -f -- "$f"; else rm -f -- "$f"; fi
    n=$((n+1)); draw $((n*100/total)) "Removing $(basename "$f")"
  done < "$MANIFEST"
  for d in "$PREFIX/share/$APP/icons/hicolor/scalable/actions" "$PREFIX/share/$APP/icons/hicolor/scalable/apps" \
           "$PREFIX/share/$APP/icons/hicolor/scalable" "$PREFIX/share/$APP/icons/hicolor" "$PREFIX/share/$APP/icons" \
           "$PREFIX/share/$APP/themes" "$PREFIX/share/$APP"; do
    if needs_root "$d"; then $SUDO rmdir "$d" 2>/dev/null; else rmdir "$d" 2>/dev/null; fi
  done
  if command -v gtk-update-icon-cache >/dev/null 2>&1 && [ -d "$PREFIX/share/icons/hicolor" ]; then
    if needs_root "$PREFIX/share"; then $SUDO gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" >/dev/null 2>&1
    else gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" >/dev/null 2>&1; fi
  fi
  draw 100 "Done"; [ "$TTY" = 1 ] && printf '\n'
  if [ "$PURGE" = 1 ]; then
    rm -rf "${XDG_CONFIG_HOME:-$HOME/.config}/luxify" "${XDG_DATA_HOME:-$HOME/.local/share}/luxify"
    echo "Luxify was removed, together with your settings, library and themes."
  else
    echo "Luxify was removed. Your settings and library (~/.config/luxify, ~/.local/share/luxify) were kept (use --purge to delete them)."
  fi
  log "uninstalled from $PREFIX (purge=$PURGE)"
  exit 0
fi

# ---------------------------------------------------------------- stage weights
# Percent budget for each stage (sum = 100). Stages that are skipped donate
# their share to the next ones so the bar still ends at exactly 100 %.
W_DETECT=3; W_DEPS=22; W_BUILD=60; W_FILES=15
if [ "$DO_DEPS" = 0 ]; then W_BUILD=$((W_BUILD + W_DEPS)); W_DEPS=0; fi
if [ -n "$BINARY" ]; then W_FILES=$((W_FILES + W_BUILD)); W_BUILD=0; fi
BASE=0
stage() { # stage <weight> : returns via BASE (start) and SPAN
  BASE=$((BASE + ${SPAN:-0})); SPAN=$1
}
SPAN=0; BASE=0
sub() { # sub <done> <total> <label>  -> progress inside the current stage
  local d=$1 t=$2
  [ "$t" -le 0 ] && t=1
  [ "$d" -gt "$t" ] && d=$t
  draw $(( BASE + SPAN * d / t )) "$3"
}

echo "Installing Luxify to $PREFIX"
echo "Install log: $LOGFILE"
echo
log "prefix=$PREFIX deps=$DO_DEPS binary=${BINARY:-none}"

# ---------------------------------------------------------------- 1. detect
stage $W_DETECT
sub 0 1 "Detecting your system"
FAMILY=unknown
if [ -r /etc/os-release ]; then
  . /etc/os-release
  case " ${ID:-} ${ID_LIKE:-} " in
    *" arch "*|*" manjaro "*|*" endeavouros "*)         FAMILY=arch ;;
    *" debian "*|*" ubuntu "*|*" linuxmint "*)          FAMILY=debian ;;
    *" fedora "*|*" rhel "*|*" centos "*)               FAMILY=fedora ;;
    *" suse "*|*" opensuse "*|*" opensuse-leap "*)      FAMILY=suse ;;
  esac
fi
sub 1 1 "Detected: ${PRETTY_NAME:-Linux} (${FAMILY})"
log "detected family: $FAMILY"
say "  system: ${PRETTY_NAME:-unknown Linux} (package family: $FAMILY)"

# ---------------------------------------------------------------- 2. packages
if [ "$DO_DEPS" = 1 ]; then
  stage $W_DEPS
  case "$FAMILY" in
    arch)   PKGS_BUILD="base-devel pkgconf gtk4 gstreamer gst-plugins-base gst-plugins-good gst-plugins-bad gst-libav libx11"
            is_installed() { pacman -Qq "$1" >/dev/null 2>&1; }
            pm_install()   { $SUDO pacman -S --needed --noconfirm "$1"; } ;;
    debian) PKGS_BUILD="build-essential pkg-config libgtk-4-dev libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav libx11-dev curl ca-certificates"
            is_installed() { dpkg -s "$1" 2>/dev/null | grep -q '^Status: install ok installed'; }
            pm_install()   { DEBIAN_FRONTEND=noninteractive $SUDO apt-get install -y "$1"; } ;;
    fedora) PKGS_BUILD="gcc pkgconf-pkg-config gtk4-devel gstreamer1-devel gstreamer1-plugins-base-devel gstreamer1-plugins-good gstreamer1-plugins-bad-free libX11-devel curl"
            is_installed() { rpm -q "$1" >/dev/null 2>&1; }
            pm_install()   { $SUDO dnf install -y "$1"; } ;;
    suse)   PKGS_BUILD="gcc pkgconf-pkg-config gtk4-devel gstreamer-devel gstreamer-plugins-base-devel gstreamer-plugins-good gstreamer-plugins-bad gstreamer-plugins-libav libX11-devel curl"
            is_installed() { rpm -q "$1" >/dev/null 2>&1; }
            pm_install()   { $SUDO zypper --non-interactive install "$1"; } ;;
    *)      PKGS_BUILD=""
            say "  Unknown distribution: skipping the package step. See DEPENDENCIES.md for what to install." ;;
  esac
  if [ -n "$PKGS_BUILD" ]; then
    if [ -n "$BINARY" ]; then   # runtime only
      case "$FAMILY" in
        arch)   PKGS_BUILD="gtk4 gstreamer gst-plugins-base gst-plugins-good gst-libav libx11" ;;
        debian) PKGS_BUILD="libgtk-4-1 gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-libav" ;;
      esac
    fi
    MISSING=""
    for p in $PKGS_BUILD; do is_installed "$p" || MISSING="$MISSING $p"; done
    set -- $MISSING; NMISS=$#
    if [ "$NMISS" -eq 0 ]; then
      sub 1 1 "System packages already installed"
    else
      [ "$(id -u)" -eq 0 ] || [ -n "$SUDO" ] || die "Need root to install system packages ($MISSING). Re-run with sudo or use --no-deps."
      if [ "$FAMILY" = debian ]; then
        sub 0 $((NMISS+1)) "Updating package lists"
        DEBIAN_FRONTEND=noninteractive $SUDO apt-get update >>"$LOGFILE" 2>&1 || die "apt-get update failed (see $LOGFILE)."
      fi
      i=0
      for p in $MISSING; do
        sub $i $((NMISS+1)) "Installing package $p ($((i+1))/$NMISS)"
        if ! pm_install "$p" >>"$LOGFILE" 2>&1; then
          die "Could not install '$p'. See $LOGFILE. (On Arch try 'sudo pacman -Syu' first.)"
        fi
        i=$((i+1))
      done
      sub 1 1 "System packages installed"
    fi
    # Optional: WebKitGTK enables the official YouTube player. Failure is not fatal.
    if [ -z "$BINARY" ]; then
      case "$FAMILY" in
        arch)   WEBPKG="webkitgtk-6.0" ;;
        debian) WEBPKG="libwebkitgtk-6.0-dev" ;;
        fedora) WEBPKG="webkitgtk6.0-devel" ;;
        suse)   WEBPKG="webkit2gtk4_1-devel" ;;
        *)      WEBPKG="" ;;
      esac
      if [ -n "$WEBPKG" ] && ! is_installed "$WEBPKG"; then
        sub 0 1 "Installing optional package $WEBPKG (YouTube player)"
        if [ "$(id -u)" -eq 0 ] || [ -n "$SUDO" ]; then
          pm_install "$WEBPKG" >>"$LOGFILE" 2>&1 \
            || say "  Optional $WEBPKG could not be installed: Luxify will be built without the YouTube player."
        fi
      fi
    fi
  fi
fi

# ---------------------------------------------------------------- 3. build
if [ -z "$BINARY" ]; then
  stage $W_BUILD
  sub 0 1 "Checking the Rust toolchain"
  rust_ok() {
    command -v cargo >/dev/null 2>&1 || return 1
    local v; v="$(rustc --version 2>/dev/null | awk '{print $2}')"
    [ -n "$v" ] && [ "$(printf '%s\n%s\n' "$MIN_RUST" "$v" | sort -V | head -n1)" = "$MIN_RUST" ]
  }
  [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
  if ! rust_ok; then
    say "  Rust >= $MIN_RUST not found: installing it with rustup (per-user, ~/.cargo)."
    command -v curl >/dev/null 2>&1 || die "curl is required to install Rust. Install curl or Rust >= $MIN_RUST yourself."
    RUSTUP_SH="$(mktemp)"
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs -o "$RUSTUP_SH" >>"$LOGFILE" 2>&1 || die "Could not download rustup (network?)."
    sh "$RUSTUP_SH" -y --profile minimal --default-toolchain stable >>"$LOGFILE" 2>&1 || die "rustup failed."
    rm -f "$RUSTUP_SH"
    . "$HOME/.cargo/env"
    rust_ok || die "Rust installation did not produce a usable toolchain."
  fi
  cd "$ROOT" || die "cannot enter $ROOT"
  export CARGO_TERM_COLOR=never CARGO_TERM_PROGRESS_WHEN=never

  sub 0 1 "Downloading crates"
  cargo fetch >>"$LOGFILE" 2>&1 || die "cargo fetch failed (network? see $LOGFILE)."
  TOTAL_CRATES=$(cargo tree --prefix none --edges normal,build -f '{p}' 2>>"$LOGFILE" | sort -u | wc -l)
  [ "$TOTAL_CRATES" -ge 1 ] || TOTAL_CRATES=100
  say "  compiling about $TOTAL_CRATES crates"

  build_once() {   # $1 = extra cargo args
    done_n=0
    sub 0 "$TOTAL_CRATES" "Compiling"
    # Real progress: one tick per crate cargo actually starts compiling.
    cargo build --release $1 2>&1 | while IFS= read -r line; do
      printf '%s\n' "$line" >>"$LOGFILE"
      case "$line" in
        *Compiling*) done_n=$((done_n+1)); sub "$done_n" "$TOTAL_CRATES" "Compiling $(printf '%s' "$line" | awk '{print $2}')" ;;
      esac
    done
  }
  BIN="$ROOT/target/release/$APP"
  rm -f "$BIN"
  if [ "${LUXIFY_NO_YOUTUBE:-0}" != 1 ] && pkg-config --exists webkitgtk-6.0 2>>"$LOGFILE"; then
    say "  WebKitGTK found: building with the YouTube player"
    build_once "--features youtube-player"
    if [ ! -x "$BIN" ]; then
      say "  Build with the YouTube player failed (see $LOGFILE): retrying without it"
      build_once ""
    fi
  else
    say "  WebKitGTK 6.0 not found: building without the YouTube player"
    build_once ""
  fi
  [ -x "$BIN" ] || die "The build failed. Last lines:
$(tail -n 15 "$LOGFILE")
Full log: $LOGFILE"
  sub 1 1 "Build finished"
else
  [ -x "$BINARY" ] || die "--binary: '$BINARY' is not an executable file."
  BIN="$BINARY"
fi

# ---------------------------------------------------------------- 4. install files
stage $W_FILES
# "source|destination|mode"
ITEMS=()
ITEMS+=("$BIN|$PREFIX/bin/$APP|755")
ITEMS+=("$ROOT/packaging/$APP_ID.desktop|$PREFIX/share/applications/$APP_ID.desktop|644")
ITEMS+=("$ROOT/packaging/$APP_ID.metainfo.xml|$PREFIX/share/metainfo/$APP_ID.metainfo.xml|644")
ITEMS+=("$ROOT/assets/luxify.png|$PREFIX/share/icons/hicolor/256x256/apps/$APP_ID.png|644")
ITEMS+=("$ROOT/LICENSE|$PREFIX/share/$APP/LICENSE|644")
for f in "$ROOT"/assets/*.png; do ITEMS+=("$f|$PREFIX/share/$APP/$(basename "$f")|644"); done
while IFS= read -r f; do
  rel="${f#"$ROOT"/assets/}"; ITEMS+=("$f|$PREFIX/share/$APP/$rel|644")
done < <(find "$ROOT/assets/icons" -type f | sort)
for f in "$ROOT"/themes/*.luxtheme; do [ -f "$f" ] && ITEMS+=("$f|$PREFIX/share/$APP/themes/$(basename "$f")|644"); done

total=${#ITEMS[@]}; n=0
FILES_OUT=()
for it in "${ITEMS[@]}"; do
  src="${it%%|*}"; rest="${it#*|}"; dst="${rest%%|*}"; mode="${rest##*|}"
  [ -f "$src" ] || die "Missing file in the source tree: $src"
  dir="$(dirname "$dst")"
  if needs_root "$dir"; then
    [ -n "$SUDO" ] || die "No permission to write to $dir. Use sudo or --prefix \$HOME/.local."
    $SUDO install -Dm"$mode" "$src" "$dst" || die "Could not install $dst"
  else
    install -Dm"$mode" "$src" "$dst" || die "Could not install $dst"
  fi
  FILES_OUT+=("$dst")
  n=$((n+1)); sub "$n" "$total" "Installing $(basename "$dst")"
done

# manifest (used by --uninstall)
tmpm="$(mktemp)"; { printf '%s\n' "${FILES_OUT[@]}"; echo "$MANIFEST"; } > "$tmpm"
if needs_root "$(dirname "$MANIFEST")"; then $SUDO install -Dm644 "$tmpm" "$MANIFEST"; else install -Dm644 "$tmpm" "$MANIFEST"; fi
rm -f "$tmpm"

# desktop integration caches (best effort)
RUN() { if needs_root "$PREFIX/share"; then $SUDO "$@"; else "$@"; fi; }
command -v update-desktop-database >/dev/null 2>&1 && RUN update-desktop-database "$PREFIX/share/applications" >/dev/null 2>&1
command -v gtk-update-icon-cache >/dev/null 2>&1 && RUN gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" >/dev/null 2>&1

draw 100 "Done"; [ "$TTY" = 1 ] && printf '\n'
echo
echo "Luxify is installed:  $PREFIX/bin/$APP"
case ":$PATH:" in *":$PREFIX/bin:"*) ;; *) echo "Note: $PREFIX/bin is not in your PATH. Add it, or start Luxify from your application menu." ;; esac
echo "Start it from the application menu or run: $APP"
echo "Remove it later with: ./uninstall.sh"
echo "If something looked wrong, the log is here: $LOGFILE"
log "installation finished OK"

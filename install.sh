#!/usr/bin/env bash
# Installs the OpenMic desktop app from source, for the current user only.
# Linux and macOS; Windows has install.ps1.
#
#   curl -fsSL https://raw.githubusercontent.com/Felipe-Luvizotto/OpenMic/main/install.sh | bash
#
# Afterwards `openmic` starts it, `openmic update` fetches the latest version
# and `openmic uninstall` removes it. Running this script again also updates.
set -euo pipefail

REPO="${OPENMIC_REPO:-https://github.com/Felipe-Luvizotto/OpenMic.git}"
BRANCH="${OPENMIC_BRANCH:-main}"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
APP_DIR="$DATA_HOME/openmic"
BIN_DIR="$HOME/.local/bin"
PYTHON="${PYTHON:-python3}"

fail() {
    echo "error: $*" >&2
    exit 1
}

# What this machine lacks, as generic names mapped to packages below.
missing_requirements() {
    command -v git >/dev/null || echo git
    [ "$OS" = Darwin ] || command -v pactl >/dev/null || echo pactl
    if ! command -v "$PYTHON" >/dev/null; then
        echo python
        return
    fi
    "$PYTHON" -c 'import ensurepip, venv' 2>/dev/null || echo venv
    if [ "$OS" = Darwin ]; then
        [ -e /opt/homebrew/lib/libopus.dylib ] || [ -e /usr/local/lib/libopus.dylib ] || echo opus
        return
    fi
    "$PYTHON" - <<'PY'
import ctypes
for name, library in (("opus", "libopus.so.0"), ("pulse", "libpulse-simple.so.0")):
    try:
        ctypes.CDLL(library)
    except OSError:
        print(name)
PY
}

# Prints the command that installs the given requirements on this distro.
install_command() {
    local manager="" packages="" name
    if [ "$OS" = Darwin ]; then
        # Installs git, Python and libopus as needed; https://brew.sh has brew.
        echo "brew install $*"
        return
    fi
    for name in apt-get dnf pacman zypper; do
        if command -v "$name" >/dev/null; then
            manager="$name"
            break
        fi
    done
    for name in "$@"; do
        case "$manager:$name" in
            *:git) packages+=" git" ;;
            pacman:python | pacman:venv) packages+=" python" ;;
            *:python) packages+=" python3" ;;
            apt-get:venv) packages+=" python3-venv" ;;
            *:venv) packages+=" python3" ;;
            pacman:pactl | pacman:pulse) packages+=" libpulse" ;;
            *:pactl) packages+=" pulseaudio-utils" ;;
            apt-get:opus) packages+=" libopus0" ;;
            zypper:opus) packages+=" libopus0" ;;
            *:opus) packages+=" opus" ;;
            apt-get:pulse) packages+=" libpulse0" ;;
            zypper:pulse) packages+=" libpulse0" ;;
            *:pulse) packages+=" pulseaudio-libs" ;;
        esac
    done
    case "$manager" in
        apt-get) echo "sudo apt-get install$packages" ;;
        dnf) echo "sudo dnf install$packages" ;;
        pacman) echo "sudo pacman -S --needed$packages" ;;
        zypper) echo "sudo zypper install$packages" ;;
        *) echo "(install with your package manager: $*)" ;;
    esac
}

OS="$(uname -s)"
case "$OS" in
    Linux | Darwin) ;;
    *) fail "this installer is for Linux and macOS; on Windows use install.ps1" ;;
esac
[ "$(id -u)" -ne 0 ] || [ -n "${OPENMIC_ALLOW_ROOT:-}" ] ||
    fail "run this as your normal user, not with sudo"

# Not mapfile: macOS still ships bash 3.2.
missing="$(missing_requirements)"
if [ -n "$missing" ]; then
    echo "OpenMic needs a few system packages first. Run this, then try again:" >&2
    echo >&2
    # shellcheck disable=SC2086 # one word per requirement
    echo "    $(install_command $missing)" >&2
    exit 1
fi
"$PYTHON" -c 'import sys; sys.exit(sys.version_info < (3, 10))' ||
    fail "Python 3.10 or newer is required ($("$PYTHON" --version) found)$(
        [ "$OS" = Darwin ] && echo '; run: brew install python')"

if [ -d "$APP_DIR/.git" ]; then
    [ "$(git -C "$APP_DIR" config --local --get openmic.managed || true)" = true ] ||
        fail "$APP_DIR already exists and was not created by this installer"
    echo "Updating $APP_DIR..."
    git -C "$APP_DIR" fetch --quiet origin "$BRANCH"
    git -C "$APP_DIR" merge --ff-only --quiet FETCH_HEAD
elif [ -e "$APP_DIR" ]; then
    fail "$APP_DIR already exists and was not created by this installer"
else
    echo "Downloading OpenMic..."
    mkdir -p "$DATA_HOME"
    git clone --quiet --depth 1 --branch "$BRANCH" "$REPO" "$APP_DIR"
    git -C "$APP_DIR" config openmic.managed true
fi

echo "Installing Python packages (the first time takes a minute)..."
VENV="$APP_DIR/desktop/.venv"
[ -x "$VENV/bin/python" ] || "$PYTHON" -m venv "$VENV"
"$VENV/bin/python" -m pip install --quiet --disable-pip-version-check \
    -r "$APP_DIR/desktop/requirements.txt"

mkdir -p "$BIN_DIR"
ln -sf "$APP_DIR/desktop/packaging/openmic" "$BIN_DIR/openmic"
"$VENV/bin/python" "$APP_DIR/desktop/packaging/install_launcher.py"

echo
if [ "$OS" = Darwin ]; then
    echo "Done. Open OpenMic from the Applications folder in your home, or run: openmic"
    echo "macOS also needs a virtual audio cable, once: brew install blackhole-2ch"
    echo "Restart the Mac after installing it."
else
    echo "Done. Open OpenMic from the app menu, or run: openmic"
fi
case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *) echo "(\`openmic\` needs $BIN_DIR on your PATH: log in again, or add it to your shell profile)" ;;
esac

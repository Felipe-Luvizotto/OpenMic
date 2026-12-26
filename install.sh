#!/usr/bin/env bash
# Installs the OpenMic desktop app for the current user only.
# Linux and macOS; Windows has install.ps1.
#
#   curl -fsSL https://raw.githubusercontent.com/Felipe-Luvizotto/OpenMic/main/install.sh | bash
#
# Afterwards `openmic` starts it, `openmic update` fetches the latest version
# and `openmic uninstall` removes it. Running this script again also updates.
set -euo pipefail

UPDATES="${OPENMIC_UPDATES:-https://github.com/Felipe-Luvizotto/OpenMic/releases/download/desktop-latest}"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
APP_DIR="$DATA_HOME/openmic-app"
OLD_DIR="$DATA_HOME/openmic" # the Python version, before this one
BIN_DIR="$HOME/.local/bin"
MARK=installed-by-openmic

fail() {
    echo "error: $*" >&2
    exit 1
}

fetch() {
    curl --fail --silent --show-error --location --connect-timeout 20 "$@"
}

checksum() {
    if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1
}

# Prints the command that installs what a bare Linux may lack: `pactl` with the
# sound library it comes with, and what windows need.
install_command() {
    if command -v apt-get >/dev/null; then
        echo "sudo apt-get install pulseaudio-utils libfontconfig1 libx11-xcb1 libxcursor1 libxi6 libxkbcommon-x11-0"
    elif command -v dnf >/dev/null; then
        echo "sudo dnf install pulseaudio-utils fontconfig libX11-xcb libXcursor libXi libxkbcommon-x11"
    elif command -v pacman >/dev/null; then
        echo "sudo pacman -S --needed libpulse fontconfig libx11 libxcursor libxi libxkbcommon-x11"
    elif command -v zypper >/dev/null; then
        echo "sudo zypper install pulseaudio-utils libfontconfig1 libX11-xcb1 libXcursor1 libXi6 libxkbcommon-x11-0"
    else
        echo "(with your package manager: pactl, fontconfig, libX11, libXcursor, libXi, libxkbcommon-x11)"
    fi
}

ask_for_packages() {
    echo "OpenMic needs a few system packages first. Run this, then try again:" >&2
    echo >&2
    echo "    $(install_command)" >&2
    exit 1
}

mac_bundle() {
    local contents="$HOME/Applications/OpenMic.app/Contents"
    mkdir -p "$contents/MacOS" "$contents/Resources"
    cp "$APP_DIR/openmic.png" "$contents/Resources/openmic.png"
    cat >"$contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>OpenMic</string>
<key>CFBundleIdentifier</key><string>dev.openmic.desktop</string>
<key>CFBundleExecutable</key><string>OpenMic</string>
<key>CFBundleIconFile</key><string>openmic.png</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSAudioCaptureUsageDescription</key><string>Plays this computer's sound on your phone, when you ask for it there.</string>
<key>NSLocalNetworkUsageDescription</key><string>Receives the microphone audio from your phone.</string>
</dict></plist>
PLIST
    printf '#!/bin/sh\nexec "%s/openmic" "$@"\n' "$APP_DIR" >"$contents/MacOS/OpenMic"
    chmod 755 "$contents/MacOS/OpenMic"
}

# Everything runs from here, so a download cut short does nothing.
main() {
    local system machine archive list sum staging

    [ "$(id -u)" -ne 0 ] || [ -n "${OPENMIC_ALLOW_ROOT:-}" ] ||
        fail "run this as your normal user, not with sudo"
    case "$(uname -s)" in
        Linux) system=linux ;;
        Darwin) system=macos ;;
        *) fail "this installer is for Linux and macOS; on Windows use install.ps1" ;;
    esac
    case "$(uname -m)" in
        x86_64 | amd64) machine=x86_64 ;;
        arm64 | aarch64) machine=aarch64 ;;
        *) machine="$(uname -m)" ;;
    esac
    command -v curl >/dev/null || fail "curl is required"
    [ "$system" = macos ] || command -v pactl >/dev/null || ask_for_packages
    [ ! -e "$APP_DIR" ] || [ -e "$APP_DIR/$MARK" ] ||
        fail "$APP_DIR already exists and was not created by this installer"

    echo "Downloading OpenMic..."
    archive="openmic-$system-$machine.tar.gz"
    mkdir -p "$DATA_HOME" "$BIN_DIR"
    staging="$(mktemp -d "$DATA_HOME/.openmic-XXXXXX")"
    # shellcheck disable=SC2064 # the folder is known now, and local
    trap "rm -rf '$staging'" EXIT
    list="$(fetch "$UPDATES/builds.txt")"
    sum="$(awk -v name="$archive" '$2 == name { print $1 }' <<<"$list")"
    [ -n "$sum" ] || fail "there is no version for this computer ($system $machine)"
    fetch --output "$staging/$archive" "$UPDATES/$archive"
    [ "$(checksum "$staging/$archive")" = "$sum" ] || fail "the download was damaged; try again"
    mkdir "$staging/app"
    tar -xzf "$staging/$archive" -C "$staging/app"
    touch "$staging/app/$MARK"
    # Before touching what is installed: a version that can't open is no use.
    "$staging/app/openmic" check || ask_for_packages

    [ ! -e "$APP_DIR" ] || mv "$APP_DIR" "$staging/previous"
    mv "$staging/app" "$APP_DIR"
    ln -sf "$APP_DIR/openmic" "$BIN_DIR/openmic"
    if [ "$system" = macos ]; then mac_bundle; else "$APP_DIR/openmic" integrate; fi

    # Only ever delete a folder the previous installer made.
    if [ -d "$OLD_DIR/.git" ] && grep -q 'managed = true' "$OLD_DIR/.git/config"; then
        rm -rf "${OLD_DIR:?}"
    fi

    echo
    if [ "$system" = macos ]; then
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
}

main

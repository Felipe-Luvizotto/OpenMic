#!/usr/bin/env bash
# Turns the archive made by package.sh into a .deb and an AppImage:
#   linux_packages.sh openmic-linux-x86_64.tar.gz OUTPUT_FOLDER
set -euo pipefail

archive="$(realpath "$1")"
mkdir -p "$2"
out="$(realpath "$2")"
here="$(cd "$(dirname "$0")" && pwd)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/../Cargo.toml" | head -1)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

app="$work/app"
mkdir "$app"
tar -xzf "$archive" -C "$app"
# The archive keeps the private mode of the temporary folder it was made in.
chmod -R a+rX "$app"

deb="$work/deb"
install -Dm755 "$app/openmic" "$deb/usr/lib/openmic/openmic"
install -Dm644 "$app/librnnoise.so" "$deb/usr/lib/openmic/librnnoise.so"
install -Dm644 "$app/openmic.png" "$deb/usr/share/icons/hicolor/256x256/apps/openmic.png"
install -Dm644 "$here/openmic.desktop" "$deb/usr/share/applications/openmic.desktop"
install -Dm644 "$here/../../LICENSE" "$deb/usr/share/doc/openmic/copyright"
mkdir -p "$deb/usr/bin" "$deb/DEBIAN"
ln -s ../lib/openmic/openmic "$deb/usr/bin/openmic"
# Most of these are opened by name once the window is, so nothing but this list
# asks for them. pactl, in pulseaudio-utils, creates the virtual microphone.
cat > "$deb/DEBIAN/control" <<CONTROL
Package: openmic
Version: $version
Section: sound
Priority: optional
Architecture: amd64
Depends: libc6 (>= 2.35), libfontconfig1, libpulse0, pulseaudio-utils, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libwayland-client0
Maintainer: OpenMic contributors
Description: Use your phone as a wireless microphone
 Creates a virtual microphone on Linux and streams audio to it from the
 OpenMic app on an Android phone or iPhone over the local WiFi network.
CONTROL
dpkg-deb --build --root-owner-group "$deb" "$out/openmic_${version}_amd64.deb"

cp "$here/openmic.desktop" "$app/"
ln -s openmic "$app/AppRun"
curl -fsSL -o "$work/appimagetool" \
    https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x "$work/appimagetool"
# Extracted instead of mounted: build machines often lack FUSE.
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$work/appimagetool" "$app" "$out/OpenMic-x86_64.AppImage"
ls -l "$out"

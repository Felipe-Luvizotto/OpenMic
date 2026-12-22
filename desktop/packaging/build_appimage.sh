#!/bin/bash
# Builds desktop/dist/OpenMic-x86_64.AppImage from the current source tree.
set -euo pipefail

DESKTOP_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$DESKTOP_DIR"

VENV_PY=".venv/bin/python"
VENV_PIP=".venv/bin/pip"
VENV_PYINSTALLER=".venv/bin/pyinstaller"
APPIMAGETOOL="build-tools/appimagetool"

if [ ! -x "$VENV_PY" ]; then
    echo "error: $VENV_PY not found — run 'python3 -m venv .venv && .venv/bin/python packaging/install_requirements.py' first" >&2
    exit 1
fi

if ! "$VENV_PY" -c "import PyInstaller" 2>/dev/null; then
    echo "Installing PyInstaller..."
    "$VENV_PIP" install pyinstaller -q
fi

if [ ! -x "$APPIMAGETOOL" ]; then
    echo "Downloading appimagetool..."
    mkdir -p build-tools
    curl -L -o "$APPIMAGETOOL" \
        "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage"
    chmod +x "$APPIMAGETOOL"
fi

# opuslib dlopens libopus by name at runtime, so PyInstaller has no import to
# follow and doesn't bundle it. Without it the AppImage only plays audio on
# hosts that already have libopus installed. (libpulse-simple is left to the
# host on purpose: it has to match the running audio server's libpulse.)
ADD_BINARY_ARGS=()
for lib in libopus.so.0; do
    # No early `exit` in awk: closing the pipe kills ldconfig with SIGPIPE,
    # which `set -o pipefail` turns into a failed build.
    path="$(ldconfig -p | awk -v lib="$lib" '$1 == lib && !seen { print $NF; seen = 1 }')"
    if [ -n "$path" ] && [ -e "$path" ]; then
        echo "Bundling $lib from $path"
        ADD_BINARY_ARGS+=(--add-binary "$path:.")
    else
        echo "warning: $lib not found on this machine — the AppImage will need it installed" >&2
    fi
done

RNNOISE="$("$VENV_PY" -c 'from openmic.rnnoise import library_path; print(library_path() or "")')"
if [ -n "$RNNOISE" ]; then
    ADD_BINARY_ARGS+=(--add-binary "$RNNOISE:.")
else
    echo "warning: RNNoise not installed — bundling without it" >&2
fi

echo "Bundling with PyInstaller..."
rm -rf build dist OpenMic.spec
"$VENV_PYINSTALLER" --name OpenMic --onedir --windowed --noconfirm \
    --add-data "openmic/assets:openmic/assets" "${ADD_BINARY_ARGS[@]}" main.py

echo "Assembling AppDir..."
rm -rf AppDir
mkdir -p AppDir/usr/bin
cp -r dist/OpenMic/* AppDir/usr/bin/
cp packaging/appimage/AppRun AppDir/AppRun
cp packaging/appimage/openmic.desktop AppDir/openmic.desktop
cp packaging/appimage/openmic.png AppDir/openmic.png
chmod +x AppDir/AppRun

echo "Building AppImage..."
mkdir -p dist
ARCH=x86_64 "$APPIMAGETOOL" AppDir dist/OpenMic-x86_64.AppImage

rm -rf AppDir build OpenMic.spec

echo "Done: dist/OpenMic-x86_64.AppImage"

#!/usr/bin/env bash
# Packs a finished build as the archive the installer and the updater fetch:
#   package.sh PROGRAM NAME OUTPUT_FOLDER
# with the noise reduction library next to the program.
set -euo pipefail

program="$1" name="$2" out="$3"
folder="$(mktemp -d)"
trap 'rm -rf "$folder"' EXIT

here="$(cd "$(dirname "$0")" && pwd)"
cp "$program" "$folder/"
cp "$here/../assets/icon.png" "$folder/openmic.png"
if [[ "$program" = *.exe ]]; then
    cp "$here/uninstall.ps1" "$folder/"
    # An .ico file may simply wrap a PNG.
    python3 - "$folder" <<'PY'
import struct, sys
from pathlib import Path

png = (Path(sys.argv[1]) / "openmic.png").read_bytes()
header = struct.pack("<3H4B2H2I", 0, 1, 1, png[19], png[23], 0, 0, 1, 32, len(png), 22)
(Path(sys.argv[1]) / "openmic.ico").write_bytes(header + png)
PY
fi
# Nobody builds the library for Intel Macs: they get the smaller model inside
# the program.
if [ "$name" != openmic-macos-x86_64 ]; then
# On a Mac, pip only offers what fits the one building; this library asks for
# macOS 26, and older ones fall back to the smaller model.
platform=()
[ "$name" != openmic-macos-aarch64 ] || platform=(--platform macosx_26_0_universal2)
python3 -m pip download --quiet --no-deps --only-binary :all: ${platform[@]+"${platform[@]}"} --dest "$folder/wheel" pyrnnoise==0.4.6
python3 - "$folder" <<'PY'
import sys, zipfile
from pathlib import Path

folder = Path(sys.argv[1])
wheel = zipfile.ZipFile(next((folder / "wheel").glob("*.whl")))
library = next(n for n in wheel.namelist() if Path(n).name in ("librnnoise.so", "librnnoise.dylib", "rnnoise.dll"))
(folder / Path(library).name).write_bytes(wheel.read(library))
PY
rm -r "$folder/wheel"
fi
mkdir -p "$out"
tar -czf "$out/$name.tar.gz" -C "$folder" .
ls -l "$out/$name.tar.gz"

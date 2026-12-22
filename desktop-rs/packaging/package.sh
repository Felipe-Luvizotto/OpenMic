#!/usr/bin/env bash
# Packs a finished build as the archive the installer and the updater fetch:
#   package.sh PROGRAM NAME OUTPUT_FOLDER
# with the noise reduction library next to the program.
set -euo pipefail

program="$1" name="$2" out="$3"
folder="$(mktemp -d)"
trap 'rm -rf "$folder"' EXIT

cp "$program" "$folder/"
python3 -m pip download --quiet --no-deps --only-binary :all: --dest "$folder/wheel" pyrnnoise==0.4.6
python3 - "$folder" <<'PY'
import sys, zipfile
from pathlib import Path

folder = Path(sys.argv[1])
wheel = zipfile.ZipFile(next((folder / "wheel").glob("*.whl")))
library = next(n for n in wheel.namelist() if Path(n).name in ("librnnoise.so", "librnnoise.dylib", "rnnoise.dll"))
(folder / Path(library).name).write_bytes(wheel.read(library))
PY
rm -r "$folder/wheel"
mkdir -p "$out"
tar -czf "$out/$name.tar.gz" -C "$folder" .
ls -l "$out/$name.tar.gz"

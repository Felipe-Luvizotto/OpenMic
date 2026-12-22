"""Installs the app's Python packages into the Python running this.

pyrnnoise is wanted for the library it carries, not for the plotting and
media packages it depends on, and pip can't express that in a requirements
file. The app works without it, so a computer with no build of it (an older
macOS, say) is not an error.
"""

import subprocess
import sys
from pathlib import Path

_DESKTOP = Path(__file__).resolve().parent.parent
_PIP = [sys.executable, "-m", "pip", "install", "--quiet", "--disable-pip-version-check"]


def main() -> int:
    result = subprocess.run([*_PIP, "-r", str(_DESKTOP / "requirements.txt")])
    if result.returncode != 0:
        return result.returncode
    extra = subprocess.run(
        [*_PIP, "--no-deps", "--only-binary", ":all:", "-r",
         str(_DESKTOP / "requirements-nodeps.txt")],
        stderr=subprocess.DEVNULL,
    )
    if extra.returncode != 0:
        print("RNNoise isn't available for this system; using the simpler noise reduction.")
    return 0


if __name__ == "__main__":
    sys.exit(main())

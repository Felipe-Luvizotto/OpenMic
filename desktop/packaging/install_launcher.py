"""Add OpenMic to the app menu, so it can be opened right after installing."""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from openmic.desktop_entry import install_launcher_entry  # noqa: E402

install_launcher_entry()

"""Moves installs of this Python app to the lighter one that replaced it.

Both installs are of the current user, so its installer can run by itself.
If anything goes wrong, such as no internet, this app simply opens as always
and tries again next time.
"""

import logging
import os
import subprocess
import sys
from pathlib import Path
from typing import Optional

from . import updater

_log = logging.getLogger(__name__)

_TIMEOUT = 600
_NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)


def new_program() -> Path:
    if sys.platform == "win32":
        return Path(os.environ["LOCALAPPDATA"]) / "Programs" / "OpenMic" / "openmic.exe"
    data = os.environ.get("XDG_DATA_HOME") or Path.home() / ".local" / "share"
    return Path(data) / "openmic-app" / "openmic"


def _installer(checkout: Path) -> list[str]:
    if sys.platform == "win32":
        script = str(checkout / "install.ps1")
        return ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", script]
    return ["/bin/bash", str(checkout / "install.sh")]


def install_new(checkout: Path = updater.CHECKOUT) -> Optional[Path]:
    """The new program, installed now if needed, or None to go on with this one."""
    if not updater.is_managed(checkout):
        return None
    program = new_program()
    if not program.exists():
        try:
            subprocess.run(
                _installer(checkout), check=True, capture_output=True, text=True,
                timeout=_TIMEOUT, creationflags=_NO_WINDOW,
            )
        except (OSError, subprocess.SubprocessError) as exc:
            _log.warning("Staying on this version: %s %s", exc, getattr(exc, "stderr", "") or "")
            return None
    return program if program.exists() else None


def switch() -> None:
    """Become the new program, if possible. Otherwise just return."""
    program = install_new()
    if program is None:
        return
    try:
        # The installer may have removed the folder this runs from.
        os.chdir(Path.home())
        if sys.platform == "win32":
            subprocess.Popen([str(program)])
            os._exit(0)
        os.execv(program, [str(program)])
    except OSError as exc:
        _log.warning("Could not open the new version: %s", exc)

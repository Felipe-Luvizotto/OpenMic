"""In-place updates for installs made by ``install.sh``.

Such an install is a git checkout plus a virtualenv, so updating means
fetching the changed files — no bundle to build, publish or download. Python
packages are only touched when requirements.txt changed.

Also runnable on its own (``python -m openmic.updater``), without importing
the UI, so a broken release can still be updated away from.
"""

import subprocess
import sys
from pathlib import Path

CHECKOUT = Path(__file__).resolve().parent.parent.parent
_REQUIREMENTS = ("desktop/requirements.txt", "desktop/requirements-nodeps.txt")
_INSTALL_REQUIREMENTS = "desktop/packaging/install_requirements.py"
_TIMEOUT = 60
# Windows would flash a console for each command.
_NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)
_PIP_TIMEOUT = 600


class UpdateError(RuntimeError):
    pass


def _run(command: list[str], timeout: int) -> str:
    try:
        result = subprocess.run(
            command, capture_output=True, text=True, timeout=timeout, creationflags=_NO_WINDOW
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise UpdateError(str(exc)) from exc
    if result.returncode != 0:
        raise UpdateError(result.stderr.strip() or f"{command[0]} failed")
    return result.stdout.strip()


def _git(checkout: Path, *args: str) -> str:
    return _run(["git", "-C", str(checkout), *args], _TIMEOUT)


def is_managed(checkout: Path = CHECKOUT) -> bool:
    """Whether install.sh created this copy.

    A developer's own checkout, an AppImage or a distro package must never be
    rewritten behind its owner's back.
    """
    if not (checkout / ".git").exists():
        return False
    try:
        return _git(checkout, "config", "--local", "--get", "openmic.managed") == "true"
    except UpdateError:
        return False


def pending(checkout: Path = CHECKOUT) -> int:
    """Number of published changes this install doesn't have yet."""
    branch = _git(checkout, "rev-parse", "--abbrev-ref", "HEAD")
    _git(checkout, "fetch", "--quiet", "origin", branch)
    return int(_git(checkout, "rev-list", "--count", "HEAD..FETCH_HEAD"))


def apply(checkout: Path = CHECKOUT, python: str = sys.executable) -> None:
    """Move to the version ``pending`` just fetched."""
    before = _git(checkout, "rev-parse", "HEAD")
    changed = _git(checkout, "diff", "--name-only", "HEAD", "FETCH_HEAD").splitlines()
    _git(checkout, "merge", "--ff-only", "--quiet", "FETCH_HEAD")
    if not any(name in changed for name in _REQUIREMENTS):
        return
    try:
        _run([python, str(checkout / _INSTALL_REQUIREMENTS)], _PIP_TIMEOUT)
    except UpdateError:
        # New code without its new packages may not even start.
        _git(checkout, "reset", "--hard", "--quiet", before)
        raise


def main() -> int:
    from .i18n import tr

    if not is_managed():
        print(tr("update_not_managed"), file=sys.stderr)
        return 1
    try:
        count = pending()
        if count == 0:
            print(tr("update_none"))
            return 0
        apply()
    except UpdateError as exc:
        print(tr("update_failed", error=exc), file=sys.stderr)
        return 1
    print(tr("update_done"))
    return 0


if __name__ == "__main__":
    sys.exit(main())

"""Moves a stand-in for a Python install to a packaged build, for real.

    check_switch.py FOLDER_WITH_ARCHIVE

Uses this user's own folders: only for throwaway machines.
"""

import hashlib
import os
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
site = Path(sys.argv[1]).resolve()
if sys.platform == "win32":
    old = Path(os.environ["LOCALAPPDATA"]) / "OpenMic"
else:
    old = Path.home() / ".local" / "share" / "openmic"
assert not old.exists(), f"{old} already exists"

archive = next(site.glob("*.tar.gz"))
sums = f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}"
(site / "builds.txt").write_bytes(f"1\n{sums}\n".encode())
subprocess.run(["git", "clone", "--quiet", str(REPO), str(old)], check=True)
subprocess.run(["git", "-C", str(old), "config", "openmic.managed", "true"], check=True)

env = dict(os.environ, OPENMIC_UPDATES=site.as_uri())
code = "import logging; logging.basicConfig(); from openmic import switch; switch.switch(); print('stayed')"
new = subprocess.Popen([sys.executable, "-c", code], cwd=old / "desktop", env=env)

sys.path.insert(0, str(REPO / "desktop"))
from openmic.switch import new_program  # noqa: E402

deadline = time.monotonic() + 60
while time.monotonic() < deadline and (old.exists() or not new_program().exists()):
    time.sleep(1)
assert new_program().exists(), "the new app was not installed"
assert not old.exists(), "the old app is still there"
time.sleep(3)
if sys.platform == "win32":
    running = subprocess.run(["tasklist"], capture_output=True, text=True).stdout
    assert "openmic.exe" in running, "the new app is not open"
else:
    assert new.poll() is None, "the new app is not open"
print("switched")

if sys.platform == "win32":
    script = str(new_program().parent / "uninstall.ps1")
    subprocess.run(["powershell", "-ExecutionPolicy", "Bypass", "-File", script], check=True)
else:
    new.kill()
    subprocess.run([str(Path.home() / ".local/bin/openmic"), "uninstall"], check=True)
assert not new_program().parent.exists(), "the uninstaller left the app behind"
print("uninstalled")

"""Installs a packaged build with the real installer, opens it and removes it.

    check_install.py FOLDER_WITH_ARCHIVE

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
windows = sys.platform == "win32"
if windows:
    folder = Path(os.environ["LOCALAPPDATA"]) / "Programs" / "OpenMic"
    program = folder / "openmic.exe"
    powershell = ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]
    install = [*powershell, str(REPO / "install.ps1")]
    uninstall = [*powershell, str(folder / "uninstall.ps1")]
else:
    data = os.environ.get("XDG_DATA_HOME") or Path.home() / ".local" / "share"
    folder = Path(data) / "openmic-app"
    program = folder / "openmic"
    install = ["bash", str(REPO / "install.sh")]
    uninstall = [str(Path.home() / ".local" / "bin" / "openmic"), "uninstall"]
assert not folder.exists(), f"{folder} already exists"

archive = next(site.glob("*.tar.gz"))
sums = f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}"
(site / "builds.txt").write_bytes(f"1\n{sums}\n".encode())
env = dict(os.environ, OPENMIC_UPDATES=site.as_uri())

for _ in range(2):  # running it again is how one repairs an install
    subprocess.run(install, check=True, env=env)
    assert program.exists(), "the app was not installed"
print("installed")

app = subprocess.Popen([str(program)], env=env)
time.sleep(5)
assert app.poll() is None, f"the installed app closed by itself: {app.returncode}"
app.kill()
app.wait()
print("opened")

subprocess.run(uninstall, check=True)
assert not folder.exists(), "the uninstaller left the app behind"
print("uninstalled")

"""Launcher and autostart entries for the desktop app.

Linux uses .desktop files, macOS a small .app bundle and a LaunchAgent, and
Windows a Start menu shortcut and a value under the registry's Run key.

Everything here regenerates paths at runtime instead of hardcoding an install
location, because the same code runs from a git checkout, from a raw
PyInstaller binary, and from inside an AppImage — and only one of those has
paths that survive the process exiting.
"""

import logging
import os
import plistlib
import shlex
import struct
import subprocess
import sys
from pathlib import Path

_log = logging.getLogger(__name__)

APP_DIR = Path(__file__).resolve().parent.parent

DESKTOP_ENTRY_NAME = "openmic.desktop"
AUTOSTART_DIR = Path.home() / ".config" / "autostart"
APPLICATIONS_DIR = Path.home() / ".local" / "share" / "applications"
ICONS_DIR = Path.home() / ".local" / "share" / "icons"
INSTALLED_ICON_PATH = ICONS_DIR / "openmic.png"
SYSTEM_ICON_PATH = Path("/usr/share/icons/hicolor/256x256/apps/openmic.png")


def resolve_icon_path() -> Path:
    # Running from source, the icon sits next to main.py. Running from the
    # AppImage, main.py is frozen by PyInstaller and that relative path
    # doesn't exist in the bundle — but the AppImage runtime sets $APPDIR to
    # the mount point, and build_appimage.sh copies openmic.png there
    # (alongside AppRun), so that's where it actually lives at runtime.
    appdir = os.environ.get("APPDIR")
    if appdir:
        candidate = Path(appdir) / "openmic.png"
        if candidate.exists():
            return candidate
    source_icon = APP_DIR / "packaging" / "appimage" / "openmic.png"
    # The .deb and Arch packages install the icon system-wide instead.
    return source_icon if source_icon.exists() else SYSTEM_ICON_PATH


ICON_PATH = resolve_icon_path()


def ensure_icon_installed() -> None:
    """Copy the icon to a location that outlives this process.

    Referencing ICON_PATH directly in a .desktop file works for the source/
    venv case (a stable repo path) but breaks for the AppImage case, where it
    points inside the squashfs mount that's unmounted the moment this process
    exits — the very next click on the launcher entry would show a blank
    icon. Copying once to a persistent path sidesteps that regardless of how
    this run was launched.
    """
    if INSTALLED_ICON_PATH.exists() or not ICON_PATH.exists():
        return
    ICONS_DIR.mkdir(parents=True, exist_ok=True)
    INSTALLED_ICON_PATH.write_bytes(ICON_PATH.read_bytes())


def executable_command() -> str:
    """The command that reopens this exact install, however it was launched.

    - Inside an AppImage, sys.executable is the PyInstaller binary under the
      squashfs mount point — that mount is torn down when this process
      exits, so a launcher entry pointing at it would dangle immediately.
      $APPIMAGE (set by the AppImage runtime) is the actual .AppImage file
      path and stays valid.
    - A raw PyInstaller build run directly (no AppImage wrapper): sys.frozen
      is set and sys.executable is the real, persistent binary.
    - Running from source: venv python + main.py's path.
    """
    appimage_path = os.environ.get("APPIMAGE")
    if appimage_path:
        return appimage_path
    if getattr(sys, "frozen", False):
        return sys.executable
    return f"{sys.executable} {APP_DIR / 'main.py'}"


def entry_contents() -> str:
    lines = [
        "[Desktop Entry]",
        "Type=Application",
        "Name=OpenMic",
        "Comment=Use your phone as a wireless microphone",
        f"Exec={executable_command()}",
        f"Icon={INSTALLED_ICON_PATH}",
    ]
    if "APPIMAGE" not in os.environ:
        # Meaningless for the AppImage case: that mount point is gone the
        # moment this process exits, and $APPIMAGE re-mounts fresh anyway.
        lines.append(f"Path={APP_DIR}")
    lines += ["Categories=AudioVideo;Audio;", "Terminal=false", ""]
    return "\n".join(lines)


def _program() -> list[str]:
    """Command that opens this install, for the systems without packages."""
    python = Path(sys.executable)
    if sys.platform == "win32":
        # python.exe would keep a console window open next to the app.
        windowless = python.with_name("pythonw.exe")
        python = windowless if windowless.exists() else python
    return [str(python), str(APP_DIR / "main.py")]


def _install_windows_shortcut() -> None:
    # An .ico file may simply wrap a PNG.
    png = ICON_PATH.read_bytes()
    icon = APP_DIR / "openmic.ico"
    header = struct.pack("<3H4B2H2I", 0, 1, 1, *png[19:20], *png[23:24], 0, 0, 1, 32, len(png), 22)
    icon.write_bytes(header + png)
    python, script = _program()
    quote = "'{}'".format
    subprocess.run(
        [
            "powershell", "-NoProfile", "-Command",
            "$s = (New-Object -ComObject WScript.Shell).CreateShortcut("
            "(Join-Path ([Environment]::GetFolderPath('Programs')) 'OpenMic.lnk'));"
            f"$s.TargetPath = {quote(python.replace(chr(39), chr(39) * 2))};"
            f"$s.Arguments = {quote(chr(34) + script.replace(chr(39), chr(39) * 2) + chr(34))};"
            f"$s.WorkingDirectory = {quote(str(APP_DIR).replace(chr(39), chr(39) * 2))};"
            f"$s.IconLocation = {quote(str(icon).replace(chr(39), chr(39) * 2))};"
            "$s.Save()",
        ],
        check=True,
        capture_output=True,
        creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
    )


def mac_app_path() -> Path:
    return Path.home() / "Applications" / "OpenMic.app"


def _install_mac_app() -> None:
    contents = mac_app_path() / "Contents"
    (contents / "MacOS").mkdir(parents=True, exist_ok=True)
    (contents / "Resources").mkdir(exist_ok=True)
    (contents / "Info.plist").write_bytes(
        plistlib.dumps(
            {
                "CFBundleName": "OpenMic",
                "CFBundleIdentifier": "dev.openmic.desktop",
                "CFBundleExecutable": "OpenMic",
                "CFBundleIconFile": "openmic.png",
                "CFBundlePackageType": "APPL",
                "NSHighResolutionCapable": True,
                "NSLocalNetworkUsageDescription": "Receives the microphone audio from your phone.",
            }
        )
    )
    (contents / "Resources" / "openmic.png").write_bytes(ICON_PATH.read_bytes())
    launcher = contents / "MacOS" / "OpenMic"
    launcher.write_text(f"#!/bin/sh\nexec {shlex.join(_program())}\n")
    launcher.chmod(0o755)


def install_launcher_entry() -> None:
    """Make the app show up in the OS app launcher.

    Best-effort and silent: a missing/unwritable applications dir shouldn't
    block the app from starting, it just means no launcher entry.
    """
    try:
        if sys.platform == "win32":
            return _install_windows_shortcut()
        if sys.platform == "darwin":
            return _install_mac_app()
        ensure_icon_installed()
        APPLICATIONS_DIR.mkdir(parents=True, exist_ok=True)
        (APPLICATIONS_DIR / DESKTOP_ENTRY_NAME).write_text(entry_contents())
    except (OSError, subprocess.SubprocessError) as exc:
        _log.warning("Could not install launcher entry: %s", exc)


def autostart_entry_path() -> Path:
    return AUTOSTART_DIR / DESKTOP_ENTRY_NAME


def _launch_agent_path() -> Path:
    return Path.home() / "Library" / "LaunchAgents" / "dev.openmic.desktop.plist"


_RUN_KEY = r"Software\Microsoft\Windows\CurrentVersion\Run"


def _windows_autostart_enabled() -> bool:
    import winreg

    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, _RUN_KEY) as key:
            winreg.QueryValueEx(key, "OpenMic")
        return True
    except FileNotFoundError:
        return False


def _set_windows_autostart(enabled: bool) -> None:
    import winreg

    with winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, _RUN_KEY, 0, winreg.KEY_SET_VALUE) as key:
        if enabled:
            command = subprocess.list2cmdline(_program())
            winreg.SetValueEx(key, "OpenMic", 0, winreg.REG_SZ, command)
        else:
            try:
                winreg.DeleteValue(key, "OpenMic")
            except FileNotFoundError:
                pass


def _set_mac_autostart(enabled: bool) -> None:
    path = _launch_agent_path()
    if not enabled:
        path.unlink(missing_ok=True)
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(
        plistlib.dumps(
            {"Label": "dev.openmic.desktop", "ProgramArguments": _program(), "RunAtLoad": True}
        )
    )


def is_autostart_enabled() -> bool:
    if sys.platform == "win32":
        return _windows_autostart_enabled()
    if sys.platform == "darwin":
        return _launch_agent_path().exists()
    return autostart_entry_path().exists()


def set_autostart_enabled(enabled: bool) -> None:
    if sys.platform == "win32":
        return _set_windows_autostart(enabled)
    if sys.platform == "darwin":
        return _set_mac_autostart(enabled)
    path = autostart_entry_path()
    if enabled:
        ensure_icon_installed()
        AUTOSTART_DIR.mkdir(parents=True, exist_ok=True)
        path.write_text(entry_contents() + "X-GNOME-Autostart-enabled=true\n")
    else:
        path.unlink(missing_ok=True)

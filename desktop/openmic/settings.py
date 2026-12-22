"""User preferences, kept between runs in ``~/.config/openmic/settings.json``."""

import json
import logging
from dataclasses import asdict, dataclass, fields
from pathlib import Path
from typing import Optional

_log = logging.getLogger(__name__)

DEFAULT_PORT = 45820


def default_path() -> Path:
    return Path.home() / ".config" / "openmic" / "settings.json"


@dataclass
class Settings:
    port: int = DEFAULT_PORT
    gain_percent: int = 100
    noise_suppression: bool = True
    voice_only: bool = True
    # Whether the microphone was on when the app was last closed, so that
    # opening it (or logging in, with autostart) puts it back how it was.
    active: bool = False

    @classmethod
    def load(cls, path: Optional[Path] = None) -> "Settings":
        """Stored settings; anything missing or malformed keeps its default."""
        settings = cls()
        try:
            stored = json.loads((path or default_path()).read_text())
        except FileNotFoundError:
            return settings
        except (OSError, ValueError) as exc:
            _log.warning("Ignoring unreadable settings: %s", exc)
            return settings
        if not isinstance(stored, dict):
            return settings
        for field in fields(cls):
            value = stored.get(field.name)
            # Exact type: bool is an int subclass, so isinstance would accept
            # ``true`` as a port number.
            if type(value) is type(getattr(settings, field.name)):
                setattr(settings, field.name, value)
        return settings

    def save(self, path: Optional[Path] = None) -> None:
        target = path or default_path()
        try:
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(json.dumps(asdict(self), indent=2) + "\n")
        except OSError as exc:
            _log.warning("Could not save settings: %s", exc)

"""Updating a real (local) git checkout, the way install.sh lays it out."""

import subprocess
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from openmic import updater

_IDENTITY = ("-c", "user.name=test", "-c", "user.email=test@example.invalid")


def git(directory: Path, *args: str) -> str:
    return subprocess.run(
        ["git", *_IDENTITY, "-C", str(directory), *args],
        check=True,
        capture_output=True,
        text=True,
    ).stdout.strip()


class TestUpdater(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.published = Path(tmp.name) / "published"
        self.installed = Path(tmp.name) / "installed"
        self.published.mkdir()
        git(self.published, "init", "--quiet", "-b", "main")
        self._publish("desktop/main.py", "v1")
        git(Path(tmp.name), "clone", "--quiet", "--depth", "1",
            f"file://{self.published}", str(self.installed))

    def _publish(self, name: str, content: str) -> None:
        path = self.published / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content)
        git(self.published, "add", "-A")
        git(self.published, "commit", "--quiet", "-m", content)

    def test_only_marked_checkouts_are_managed(self):
        self.assertFalse(updater.is_managed(self.installed))
        git(self.installed, "config", "openmic.managed", "true")
        self.assertTrue(updater.is_managed(self.installed))
        self.assertFalse(updater.is_managed(self.installed / "desktop"))

    def test_brings_in_published_changes(self):
        self.assertEqual(updater.pending(self.installed), 0)
        self._publish("desktop/main.py", "v2")
        self.assertEqual(updater.pending(self.installed), 1)
        # A python that can't run proves pip isn't called needlessly.
        updater.apply(self.installed, python="/nonexistent")
        self.assertEqual((self.installed / "desktop/main.py").read_text(), "v2")
        self.assertEqual(updater.pending(self.installed), 0)

    def test_failed_dependency_install_rolls_back(self):
        self._publish("desktop/requirements.txt", "something-new")
        updater.pending(self.installed)
        with self.assertRaises(updater.UpdateError):
            updater.apply(self.installed, python="/nonexistent")
        self.assertFalse((self.installed / "desktop/requirements.txt").exists())
        self.assertEqual(updater.pending(self.installed), 1)

    def test_unreachable_server_is_reported(self):
        git(self.installed, "remote", "set-url", "origin", "file:///nonexistent")
        with self.assertRaises(updater.UpdateError):
            updater.pending(self.installed)


if __name__ == "__main__":
    unittest.main()

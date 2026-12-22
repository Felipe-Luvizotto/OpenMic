"""The window shows the right thing in each state, and drives the bridge."""

import os
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtWidgets import QApplication, QLabel

import main
from openmic.noise_suppression import NoiseSuppressor
from openmic.settings import Settings
from openmic.stream_stats import StreamSnapshot
from openmic.audio_system import CableMissingError, VirtualMicError

DEVICE = {"device_id": "ab" * 16, "name": "Android"}


class TestMainWindow(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.settings_path = Path(tmp.name) / "settings.json"
        # Nothing here may touch the real config, network, audio server or
        # leave a tray icon keeping the app alive.
        patchers = [
            patch("main.QSystemTrayIcon.isSystemTrayAvailable", return_value=False),
            patch("main.updater.is_managed", return_value=False),
            patch("main.PairingStore"),
            patch("main.audio_system.create_virtual_mic"),
            patch("main.ServiceAdvertiser"),
            patch("main.ServerThread"),
            patch("main.AudioBridge.start_output"),
            patch("main.get_local_ips", return_value=["192.168.0.10", "10.0.0.2"]),
            patch("openmic.settings.default_path", return_value=self.settings_path),
        ]
        for patcher in patchers:
            patcher.start()
            self.addCleanup(patcher.stop)
        self.window = self._open()

    def _open(self):
        window = main.MainWindow()
        self.addCleanup(window.deleteLater)
        return window

    def test_starts_off(self):
        self.assertEqual(self.window._status_label.text(), main.tr("status_off"))
        self.assertFalse(self.window._mic_button.isChecked())
        self.assertFalse(self.window._stats_timer.isActive())

    def test_turning_on_shows_the_address_to_type(self):
        self.window._mic_button.click()
        self.assertTrue(self.window._mic_button.isChecked())
        self.assertIn("192.168.0.10", self.window._hint_label.text())
        self.window._mic_button.click()
        self.assertEqual(self.window._status_label.text(), main.tr("status_off"))

    def test_failure_to_start_is_shown_and_leaves_the_mic_off(self):
        self.window._virtual_mic.create.side_effect = VirtualMicError("no pactl")
        self.window._mic_button.click()
        self.assertFalse(self.window._mic_button.isChecked())
        self.assertIn("no pactl", self.window._error_label.text())

    def test_missing_cable_offers_the_download(self):
        self.window._virtual_mic.create.side_effect = CableMissingError("none")
        self.window._mic_button.click()
        self.assertFalse(self.window._mic_button.isChecked())
        self.assertFalse(self.window._cable_button.isHidden())
        self.window._virtual_mic.create.side_effect = None
        self.window._mic_button.click()
        self.assertTrue(self.window._cable_button.isHidden())

    def test_server_error_turns_the_mic_off(self):
        self.window._mic_button.click()
        self.window._signals.error_message.emit("port in use")
        self.assertFalse(self.window._mic_button.isChecked())
        self.assertIn("port in use", self.window._error_label.text())

    def test_pairing_request_surfaces_the_pin(self):
        self.window._mic_button.click()
        self.window._on_pairing_request("10.0.0.5", "123456")
        self.assertEqual(self.window._pin_label.text(), "123456")
        self.assertFalse(self.window._pin_label.isHidden())
        self.window._on_device_connected("10.0.0.5", "Android")
        self.assertTrue(self.window._pin_label.isHidden())

    def test_newly_paired_device_appears_in_the_list(self):
        self.assertTrue(self.window._devices_list.isHidden())
        self.window._pairing_store.list_all.return_value = [DEVICE]
        self.window._mic_button.click()
        self.window._on_device_connected("10.0.0.5", "Android")
        self.assertEqual(self.window._devices_list.count(), 1)
        self.assertFalse(self.window._devices_list.isHidden())

    def test_server_shares_the_window_device_store(self):
        self.window._mic_button.click()
        self.assertIs(main.ServerThread.call_args.args[-1], self.window._pairing_store)

    def _connected_with(self, snapshot):
        self.window._mic_button.click()
        self.window._on_device_connected("10.0.0.5", "Android")
        with patch.object(self.window._bridge, "stats", return_value=snapshot):
            self.window._refresh_stats()

    def test_quality_is_described_in_words_and_numbers(self):
        self._connected_with(
            StreamSnapshot(bitrate_kbps=24.0, loss_percent=0.2, buffer_ms=20.0, receiving=True)
        )
        self.assertIn(main.tr("quality_good"), self.window._quality_label.text())
        self.assertIn("24", self.window._quality_label.text())

    def test_phone_that_goes_quiet_is_not_shown_as_on_air(self):
        self._connected_with(StreamSnapshot(receiving=False))
        self.assertEqual(
            self.window._status_label.text(), main.tr("status_stalled", name="Android")
        )

    def test_preferences_and_state_survive_a_restart(self):
        self.window._gain_slider.setValue(250)
        self.window._noise_suppression_checkbox.setChecked(False)
        self.window._mic_button.click()
        self.assertAlmostEqual(self.window._bridge.gain, 2.5)

        reopened = self._open()
        self.assertEqual(reopened._gain_label.text(), "250%")
        self.assertFalse(reopened._bridge.noise_suppression_enabled)
        reopened.resume()
        self.assertTrue(reopened._mic_button.isChecked())

    def test_noise_reduction_strength_is_remembered(self):
        self.window._noise_suppression_checkbox.setChecked(False)
        self.window._voice_only_checkbox.setChecked(False)
        self.window._mic_button.click()  # saves
        for window in (self.window, self._open()):
            self.assertFalse(window._voice_only_checkbox.isChecked())
            self.assertIsInstance(window._bridge._noise_suppressor, NoiseSuppressor)
            self.assertFalse(window._bridge.noise_suppression_enabled)

    def test_update_button_is_only_for_managed_installs(self):
        self.assertTrue(self.window._update_button.isHidden())
        with patch("main.updater.is_managed", return_value=True):
            self.assertFalse(self._open()._update_button.isHidden())

    def test_artwork_fills_the_window_at_any_size(self):
        for size in ((420, 500), (1800, 1000), (900, 1000)):
            self.window.resize(*size)
            self.window.grab()
            self.assertEqual(self.window._backdrop.size(), self.window.size())

    def test_phone_app_code_is_shown(self):
        dialog = self.window._phone_app_dialog()
        codes = [label for label in dialog.findChildren(QLabel) if label.accessibleName()]
        self.assertEqual([c.accessibleName() for c in codes], [main.PHONE_APP_URL])
        self.assertFalse(codes[0].pixmap().isNull())
        dialog.show()
        self.app.processEvents()
        self.assertEqual(codes[0].size(), codes[0].pixmap().size())
        self.assertTrue(dialog.rect().contains(codes[0].geometry()))

    def test_missing_artwork_is_not_fatal(self):
        with patch("main.BACKGROUND_PATH", Path("/nonexistent.png")):
            self._open().grab()

    def test_network_change_is_announced(self):
        self.window._mic_button.click()
        with patch("main.get_local_ips", return_value=["192.168.0.77"]):
            self.window._refresh_addresses()
        self.assertIn("192.168.0.77", self.window._hint_label.text())
        self.assertEqual(
            self.window._advertiser.start.call_args.kwargs["ip"], "192.168.0.77"
        )


class TestSettingsFile(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name) / "settings.json"

    def test_malformed_values_keep_their_defaults(self):
        self.path.write_text('{"port": "x", "gain_percent": true, "active": true, "extra": 1}')
        self.assertEqual(Settings.load(self.path), Settings(active=True))

    def test_corrupt_file_is_ignored(self):
        self.path.write_text("{")
        self.assertEqual(Settings.load(self.path), Settings())


if __name__ == "__main__":
    unittest.main()

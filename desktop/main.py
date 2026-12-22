"""OpenMic desktop app: virtual microphone fed by the phone over WiFi."""

import asyncio
import logging
import os
import subprocess
import sys
import threading
from enum import Enum
from pathlib import Path
from typing import Optional

from PySide6.QtCore import QLocale, QObject, Qt, QTimer, QUrl, Signal
from PySide6.QtGui import QColor, QDesktopServices, QIcon, QPainter, QPixmap
from PySide6.QtWidgets import (
    QApplication,
    QDialog,
    QFrame,
    QHBoxLayout,
    QLabel,
    QListWidget,
    QListWidgetItem,
    QMenu,
    QMessageBox,
    QPushButton,
    QScrollArea,
    QSlider,
    QSpinBox,
    QSystemTrayIcon,
    QTextEdit,
    QToolButton,
    QVBoxLayout,
    QWidget,
)

from openmic import __version__, audio_system, desktop_entry, switch, theme, updater
from openmic.audio_system import CableMissingError, VirtualMicError
from openmic.backdrop import load_backdrop
from openmic.discovery import ServiceAdvertiser
from openmic.i18n import detect_language, set_language, tr
from openmic.net_ifaces import get_local_ips
from openmic.pairing import PairingStore
from openmic.rnnoise import library_path as rnnoise_library
from openmic.server import KEEPALIVE_INTERVAL, AudioBridge, run_server
from openmic.settings import Settings
from openmic.stream_stats import StreamSnapshot
from openmic.widgets import LevelMeter, MicButton, Switch

CONTENT_WIDTH = 460
ASSETS = Path(__file__).resolve().parent / "openmic" / "assets"
BACKGROUND_PATH = ASSETS / "background.png"
# phone-app-qr.png encodes this address: regenerate it if this changes.
PHONE_APP_URL = (
    "https://github.com/Felipe-Luvizotto/OpenMic/releases/download/android-latest/OpenMic.apk"
)
STATS_REFRESH_MS = 1000
LEVEL_REFRESH_MS = 40
# WiFi often comes up after an autostarted app, or changes address later.
ADDRESS_REFRESH_MS = 10_000

logging.basicConfig(
    level=logging.INFO,
    format="%(asctime)s [%(levelname)s] %(message)s",
    datefmt="%H:%M:%S",
)
_log = logging.getLogger(__name__)


class ServerSignals(QObject):
    log_message = Signal(str)
    # Errors travel on their own signal instead of being pattern-matched out
    # of the log text — the log is translated, so matching on wording would
    # break in whichever language the string isn't written in.
    error_message = Signal(str)
    device_connected = Signal(str, str)
    device_disconnected = Signal(str)
    pairing_request = Signal(str, str)  # IP, PIN
    output_lost = Signal(str)
    update_finished = Signal(str, bool)  # message, whether a restart is due


class ServerThread(threading.Thread):
    def __init__(
        self,
        host: str,
        port: int,
        bridge: AudioBridge,
        signals: ServerSignals,
        store: Optional[PairingStore] = None,
    ):
        super().__init__(daemon=True)
        self._host = host
        self._port = port
        self._bridge = bridge
        self._signals = signals
        self._store = store
        self._loop: Optional[asyncio.AbstractEventLoop] = None
        self._transport = None

    def run(self) -> None:
        # The default loop on Windows stops receiving for good once a phone
        # that went away makes the system report "port unreachable".
        self._loop = asyncio.SelectorEventLoop()
        asyncio.set_event_loop(self._loop)

        def on_hello(addr, name, version, device_id, auth_token):
            _log.info("Device connected: %s (%s, v%d)", name, addr[0], version)
            self._signals.device_connected.emit(addr[0], name)

        def on_bye(addr):
            _log.info("Device disconnected: %s", addr[0])
            self._signals.device_disconnected.emit(addr[0])

        def on_pairing_request(addr, pin):
            _log.info("Pairing request from %s: PIN=%s", addr[0], pin)
            self._signals.pairing_request.emit(addr[0], pin)

        try:
            self._transport = self._loop.run_until_complete(
                run_server(
                    self._host,
                    self._port,
                    self._bridge,
                    on_hello,
                    on_bye,
                    on_pairing_request,
                    self._store,
                )
            )
            _log.info("Listening on %s:%d (UDP)", self._host, self._port)
            self._signals.log_message.emit(tr("log_listening", host=self._host, port=self._port))
            self._loop.create_task(self._keep_alive())
            self._loop.run_forever()
        except OSError as exc:
            _log.error("Failed to start server: %s", exc)
            self._signals.error_message.emit(tr("error_server", error=exc))
        finally:
            if self._transport is not None:
                self._transport.get_protocol().say_goodbye()
                self._transport.close()
                # transport.close() only *schedules* the underlying socket's
                # real close via call_soon; run_forever() already returned
                # (we're here because of loop.stop()), so without this the
                # scheduled callback never runs and loop.close() below never
                # releases the fd — the next start then fails to rebind with
                # "Address already in use".
                for task in asyncio.all_tasks(self._loop):
                    task.cancel()
                self._loop.run_until_complete(asyncio.sleep(0))
            self._loop.close()

    async def _keep_alive(self) -> None:
        while True:
            await asyncio.sleep(KEEPALIVE_INTERVAL)
            self._transport.get_protocol().send_keepalive()

    def stop(self) -> None:
        if self._loop is not None:
            self._loop.call_soon_threadsafe(self._loop.stop)


class State(Enum):
    OFF = "off"
    WAITING = "waiting"
    PAIRING = "pairing"
    CONNECTED = "connected"


class MainWindow(QWidget):
    def __init__(self):
        super().__init__()
        self.setObjectName("window")
        self.setAttribute(Qt.WA_StyledBackground)
        self.setWindowTitle("OpenMic")
        self.setMinimumWidth(380)
        self.resize(420, 500)

        self._settings = Settings.load()
        self._virtual_mic = audio_system.create_virtual_mic()
        self._bridge = AudioBridge()
        self._advertiser = ServiceAdvertiser()
        # Shared with the server: with a copy each, removing a device here
        # would leave the running server still trusting it.
        self._pairing_store = PairingStore()
        self._server_thread: Optional[ServerThread] = None
        self._local_ips = get_local_ips()
        self._state = State.OFF
        self._device_name = ""
        self._pin = ""
        self._error = ""
        self._quitting = False
        self.restart_requested = False

        self._signals = ServerSignals()
        self._signals.log_message.connect(self._append_log)
        self._signals.error_message.connect(self._fail)
        self._signals.device_connected.connect(self._on_device_connected)
        self._signals.device_disconnected.connect(self._on_device_disconnected)
        self._signals.pairing_request.connect(self._on_pairing_request)
        self._signals.output_lost.connect(self._on_output_lost)
        self._signals.update_finished.connect(self._on_update_finished)
        self._bridge.on_output_error = self._signals.output_lost.emit

        self._theme = theme.THEME
        self._artwork = load_backdrop(BACKGROUND_PATH)
        self._backdrop = QPixmap()
        self._build_layout()
        self.setStyleSheet(theme.stylesheet(self._theme))

        self._refresh_device_list()
        self._show_state()

        self._stats_timer = self._timer(STATS_REFRESH_MS, self._refresh_stats)
        self._level_timer = self._timer(LEVEL_REFRESH_MS, self._refresh_level)
        self._address_timer = self._timer(ADDRESS_REFRESH_MS, self._refresh_addresses)

        self._tray: Optional[QSystemTrayIcon] = None
        self._setup_tray_icon()

    def paintEvent(self, event) -> None:
        """The artwork fills the window, keeping its right side in view."""
        if not self._artwork.isNull() and self._backdrop.size() != self.size():
            scaled = self._artwork.scaled(
                self.size(), Qt.KeepAspectRatioByExpanding, Qt.SmoothTransformation
            )
            self._backdrop = scaled.copy(
                scaled.width() - self.width(), 0, self.width(), self.height()
            )
        painter = QPainter(self)
        painter.fillRect(self.rect(), QColor(self._theme.window))
        painter.drawPixmap(0, 0, self._backdrop)

    def resizeEvent(self, event) -> None:
        super().resizeEvent(event)
        # With room to spare, leave the character uncovered.
        wide = self.width() >= 2 * CONTENT_WIDTH + 100
        self._centered.setContentsMargins(16, 16, self.width() // 2 if wide else 16, 16)

    def _timer(self, interval_ms: int, callback) -> QTimer:
        timer = QTimer(self)
        timer.setInterval(interval_ms)
        timer.timeout.connect(callback)
        return timer

    # ---------------------------------------------------------------- layout

    def _build_layout(self) -> None:
        content = QWidget()
        content.setObjectName("content")
        # Tiling window managers stretch the window to whatever space there
        # is; the controls stay together in the middle of it.
        self._centered = centered = QHBoxLayout(content)
        centered.setContentsMargins(16, 16, 16, 16)
        controls = QWidget()
        controls.setMaximumWidth(CONTENT_WIDTH)
        centered.addStretch(1)
        centered.addWidget(controls, stretch=1000)
        centered.addStretch(1)
        column = QVBoxLayout(controls)
        column.setContentsMargins(0, 0, 0, 0)
        column.setSpacing(12)
        column.addStretch()
        column.addWidget(self._build_status_card())
        column.addWidget(self._build_sound_card())

        self._advanced_toggle = QToolButton()
        self._advanced_toggle.setText(tr("advanced"))
        self._advanced_toggle.setCheckable(True)
        self._advanced_toggle.setArrowType(Qt.RightArrow)
        self._advanced_toggle.setToolButtonStyle(Qt.ToolButtonTextBesideIcon)
        self._advanced_toggle.toggled.connect(self._on_advanced_toggled)
        self._phone_app_button = QToolButton()
        self._phone_app_button.setText(tr("phone_app"))
        self._phone_app_button.clicked.connect(self._show_phone_app)
        row = QHBoxLayout()
        row.addWidget(self._advanced_toggle)
        row.addStretch()
        row.addWidget(self._phone_app_button)
        column.addLayout(row)
        self._advanced = QWidget()
        advanced = QVBoxLayout(self._advanced)
        advanced.setContentsMargins(0, 0, 0, 0)
        advanced.setSpacing(12)
        advanced.addWidget(self._build_devices_card())
        advanced.addWidget(self._build_advanced_card())
        self._advanced.setVisible(False)
        column.addWidget(self._advanced)
        column.addStretch()

        scroll = QScrollArea()
        scroll.setWidgetResizable(True)
        scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        scroll.setWidget(content)
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        outer.addWidget(scroll)

    @staticmethod
    def _card() -> tuple[QFrame, QVBoxLayout]:
        card = QFrame()
        card.setObjectName("card")
        layout = QVBoxLayout(card)
        layout.setContentsMargins(16, 14, 16, 14)
        layout.setSpacing(10)
        return card, layout

    @staticmethod
    def _label(text: str = "", role: str = "", centered: bool = False) -> QLabel:
        label = QLabel(text)
        label.setObjectName(role)
        label.setWordWrap(True)
        if centered:
            label.setAlignment(Qt.AlignCenter)
        return label

    def _build_status_card(self) -> QFrame:
        card, layout = self._card()
        self._mic_button = MicButton(self._theme)
        self._mic_button.setAccessibleName(tr("mic_toggle"))
        self._mic_button.setToolTip(tr("mic_toggle"))
        self._mic_button.clicked.connect(self._toggle_server)
        layout.addWidget(self._mic_button, alignment=Qt.AlignHCenter)

        self._status_label = self._label(role="title", centered=True)
        self._pin_label = self._label(role="pin", centered=True)
        self._pin_label.setTextInteractionFlags(Qt.TextSelectableByMouse)
        self._hint_label = self._label(role="muted", centered=True)
        self._hint_label.setTextInteractionFlags(Qt.TextSelectableByMouse)
        self._error_label = self._label(role="error", centered=True)
        self._cable_button = QPushButton(tr("get_cable"))
        self._cable_button.clicked.connect(
            lambda: QDesktopServices.openUrl(QUrl(audio_system.DOWNLOAD_URL))
        )
        self._meter = LevelMeter(self._theme)
        self._quality_label = self._label(role="muted", centered=True)
        for widget in (
            self._status_label,
            self._pin_label,
            self._hint_label,
            self._error_label,
            self._cable_button,
            self._meter,
            self._quality_label,
        ):
            layout.addWidget(widget)
        return card

    def _build_sound_card(self) -> QFrame:
        card, layout = self._card()
        row = QHBoxLayout()
        row.addWidget(self._label(tr("gain"), "heading"))
        self._gain_label = QLabel()
        self._gain_label.setAlignment(Qt.AlignRight | Qt.AlignVCenter)
        row.addWidget(self._gain_label)
        layout.addLayout(row)

        self._gain_slider = QSlider(Qt.Horizontal)
        self._gain_slider.setAccessibleName(tr("gain"))
        self._gain_slider.setRange(0, 500)  # 0% to 500%
        self._gain_slider.setPageStep(25)
        self._gain_slider.valueChanged.connect(self._on_gain_changed)
        self._gain_slider.setValue(self._settings.gain_percent)
        self._on_gain_changed(self._gain_slider.value())
        layout.addWidget(self._gain_slider)

        self._noise_suppression_checkbox = Switch(tr("noise_suppression"), self._theme)
        self._noise_suppression_checkbox.setChecked(self._settings.noise_suppression)
        self._bridge.noise_suppression_enabled = self._settings.noise_suppression
        self._noise_suppression_checkbox.toggled.connect(self._on_noise_suppression_toggled)
        layout.addWidget(self._noise_suppression_checkbox)
        return card

    def _build_devices_card(self) -> QFrame:
        card, layout = self._card()
        layout.addWidget(self._label(tr("group_devices"), "heading"))
        self._no_devices_label = self._label(tr("no_devices"), "muted")
        layout.addWidget(self._no_devices_label)

        self._devices_list = QListWidget()
        self._devices_list.setFixedHeight(76)
        self._devices_list.itemSelectionChanged.connect(self._on_device_selection_changed)
        layout.addWidget(self._devices_list)

        self._device_buttons = QWidget()
        buttons = QHBoxLayout(self._device_buttons)
        buttons.setContentsMargins(0, 0, 0, 0)
        self._unpair_button = QPushButton(tr("remove_selected"))
        self._unpair_button.clicked.connect(self._unpair_selected)
        self._unpair_button.setEnabled(False)
        self._unpair_all_button = QPushButton(tr("remove_all"))
        self._unpair_all_button.clicked.connect(self._unpair_all)
        buttons.addWidget(self._unpair_button)
        buttons.addWidget(self._unpair_all_button)
        layout.addWidget(self._device_buttons)
        return card

    def _build_advanced_card(self) -> QFrame:
        card, layout = self._card()
        self._voice_only_checkbox = Switch(tr("voice_only"), self._theme)
        self._voice_only_checkbox.setChecked(self._settings.voice_only)
        self._voice_only_checkbox.setToolTip(tr("voice_only_hint"))
        self._voice_only_checkbox.toggled.connect(self._on_voice_only_toggled)
        self._voice_only_checkbox.setVisible(rnnoise_library() is not None)
        if not self._settings.voice_only:
            self._bridge.set_voice_only(False)
        layout.addWidget(self._voice_only_checkbox)

        self._autostart_checkbox = Switch(tr("autostart"), self._theme)
        self._autostart_checkbox.setChecked(desktop_entry.is_autostart_enabled())
        self._autostart_checkbox.toggled.connect(self._on_autostart_toggled)
        layout.addWidget(self._autostart_checkbox)

        row = QHBoxLayout()
        row.addWidget(self._label(tr("port")), stretch=1)
        self._port_spin = QSpinBox()
        self._port_spin.setAccessibleName(tr("port"))
        self._port_spin.setButtonSymbols(QSpinBox.NoButtons)  # typed, not stepped
        self._port_spin.setAlignment(Qt.AlignCenter)
        self._port_spin.setRange(1024, 65535)
        self._port_spin.setValue(self._settings.port)
        row.addWidget(self._port_spin)
        layout.addLayout(row)

        layout.addWidget(self._label(tr("addresses"), "heading"))
        self._addresses_label = self._label(", ".join(self._local_ips), "muted")
        self._addresses_label.setTextInteractionFlags(Qt.TextSelectableByMouse)
        layout.addWidget(self._addresses_label)

        self._log = QTextEdit()
        self._log.setReadOnly(True)
        self._log.setFixedHeight(120)
        self._log.setVisible(False)  # until there is something in it
        layout.addWidget(self._log)

        footer = QHBoxLayout()
        footer.addWidget(self._label(f"OpenMic {__version__}", "muted"), stretch=1)
        self._update_button = QPushButton(tr("update"))
        self._update_button.clicked.connect(self._on_update_clicked)
        # Packaged copies are updated by whatever installed them.
        self._update_button.setVisible(updater.is_managed())
        footer.addWidget(self._update_button)
        layout.addLayout(footer)
        return card

    def _show_phone_app(self) -> None:
        dialog = self._phone_app_dialog()
        dialog.open()

    def _phone_app_dialog(self) -> QDialog:
        dialog = QDialog(self)
        dialog.setAttribute(Qt.WA_DeleteOnClose)
        dialog.setObjectName("dialog")
        dialog.setWindowTitle(tr("phone_app"))
        layout = QVBoxLayout(dialog)
        layout.setContentsMargins(24, 24, 24, 24)
        layout.setSpacing(14)
        layout.addWidget(self._label(tr("phone_app_scan"), "heading", centered=True))
        code = QLabel()
        code.setPixmap(QPixmap(str(ASSETS / "phone-app-qr.png")))
        code.setFixedSize(code.pixmap().size())  # a cropped code can't be read
        code.setAccessibleName(PHONE_APP_URL)
        layout.addWidget(code, alignment=Qt.AlignHCenter)
        for step in tr("phone_app_steps").split("\n"):
            label = self._label(step)
            label.setFixedWidth(380)
            label.setMinimumHeight(label.heightForWidth(380))
            layout.addWidget(label)
        layout.addWidget(self._label(tr("phone_app_android"), "muted"))
        layout.setSizeConstraint(QVBoxLayout.SetFixedSize)
        return dialog

    def _on_advanced_toggled(self, shown: bool) -> None:
        self._advanced_toggle.setArrowType(Qt.DownArrow if shown else Qt.RightArrow)
        self._advanced.setVisible(shown)

    # ---------------------------------------------------------------- status

    def _set_state(self, state: State) -> None:
        self._state = state
        self._show_state()

    def _show_state(self, stats: Optional[StreamSnapshot] = None) -> None:
        """Make the status card describe the current state."""
        on = self._state is not State.OFF
        pin = ""
        if self._state is State.OFF:
            title, hint = tr("status_off"), tr("status_off_hint")
        elif self._state is State.WAITING:
            address = self._local_ips[0] if self._local_ips else "?"
            title, hint = tr("status_waiting"), tr("status_waiting_hint", ip=address)
        elif self._state is State.PAIRING:
            title, hint, pin = tr("status_pairing"), "", self._pin
        elif stats is not None and not stats.receiving:
            title = tr("status_stalled", name=self._device_name)
            hint = tr("status_stalled_hint")
        else:
            title = tr("status_connected", name=self._device_name)
            hint = tr("status_connected_hint", mic=self._virtual_mic.name)

        self._status_label.setText(title)
        self._hint_label.setText(hint)
        self._hint_label.setVisible(bool(hint))
        self._pin_label.setText(pin)
        self._pin_label.setVisible(bool(pin))
        self._error_label.setText(self._error)
        self._error_label.setVisible(bool(self._error))
        self._cable_button.setVisible(False)
        self._meter.setVisible(self._state is State.CONNECTED)
        self._quality_label.setVisible(self._state is State.CONNECTED)
        self._mic_button.setChecked(on)
        self._port_spin.setEnabled(not on)

    def _fail(self, message: str) -> None:
        """The microphone can't run: turn it off and say why."""
        self._append_log(message)
        self._stop_server()
        self._error = message
        self._show_state()

    # --------------------------------------------------------------- server

    def _toggle_server(self) -> None:
        if self._server_thread is None:
            self._start_server()
        else:
            self._stop_server()
        self._settings.active = self._server_thread is not None
        self._settings.save()

    def resume(self) -> None:
        """Turn the microphone back on if it was on last time."""
        if self._settings.active and self._server_thread is None:
            self._start_server()

    def _start_server(self) -> None:
        self._error = ""
        try:
            self._virtual_mic.create()
            _log.info("Virtual microphone created")
        except CableMissingError:
            self._fail(tr("error_no_cable"))
            self._cable_button.setVisible(True)
            return
        except (VirtualMicError, OSError) as exc:  # OSError: pactl isn't installed
            _log.error("Failed to create virtual mic: %s", exc)
            self._fail(tr("error_virtual_mic", error=exc))
            return
        try:
            self._bridge.start_output()
            _log.info("Audio output started")
        except RuntimeError as exc:
            _log.error("Failed to open audio output: %s", exc)
            self._fail(tr("error_audio_output", error=exc))
            return

        port = self._port_spin.value()
        self._settings.port = port
        self._server_thread = ServerThread(
            "0.0.0.0", port, self._bridge, self._signals, self._pairing_store
        )
        self._server_thread.start()

        self._local_ips = get_local_ips()
        self._advertise()
        self._stats_timer.start()
        self._level_timer.start()
        self._address_timer.start()
        self._set_state(State.WAITING)

    def _stop_server(self) -> None:
        if self._server_thread is not None:
            self._server_thread.stop()
            self._server_thread.join(timeout=2)
            self._server_thread = None
        self._advertiser.stop()
        self._bridge.stop_output()
        self._virtual_mic.destroy()
        self._stats_timer.stop()
        self._level_timer.stop()
        self._address_timer.stop()
        self._meter.clear()
        self._error = ""
        _log.info("Server stopped")
        self._set_state(State.OFF)

    def _advertise(self) -> None:
        self._addresses_label.setText(", ".join(self._local_ips))
        if self._local_ips:
            self._advertiser.start(port=self._port_spin.value(), ip=self._local_ips[0])
            self._append_log(tr("log_mdns"))

    def _refresh_addresses(self) -> None:
        addresses = get_local_ips()
        if addresses == self._local_ips:
            return
        self._local_ips = addresses
        self._advertise()
        if self._state is State.WAITING:
            self._show_state()

    # ---------------------------------------------------------------- stats

    def _refresh_stats(self) -> None:
        if self._state is not State.CONNECTED:
            return
        stats = self._bridge.stats()
        self._show_state(stats)
        self._quality_label.setText(self._describe_quality(stats) if stats.receiving else "")
        self._quality_label.setToolTip(
            tr("quality_detail", buffer=stats.buffer_ms, jitter=stats.jitter_ms, lost=stats.lost)
        )

    @staticmethod
    def _describe_quality(stats: StreamSnapshot) -> str:
        if stats.loss_percent < 1.0 and stats.buffer_ms <= 80:
            quality = "quality_good"
        elif stats.loss_percent < 5.0:
            quality = "quality_fair"
        else:
            quality = "quality_poor"
        return tr(
            "quality_line",
            quality=tr(quality),
            bitrate=stats.bitrate_kbps,
            loss=stats.loss_percent,
        )

    def _refresh_level(self) -> None:
        if self._state is State.CONNECTED and self.isVisible():
            self._meter.add(self._bridge.level)

    # ------------------------------------------------------------- signals

    def _append_log(self, message: str) -> None:
        self._log.append(message)
        self._log.setVisible(True)

    def _on_device_connected(self, ip: str, name: str) -> None:
        self._append_log(tr("log_device_connected", name=name, ip=ip))
        self._refresh_device_list()
        if self._server_thread is None:
            return  # a late signal from a server that was just turned off
        self._device_name = name
        self._quality_label.setText("")
        self._set_state(State.CONNECTED)

    def _on_device_disconnected(self, ip: str) -> None:
        self._append_log(tr("log_device_disconnected", ip=ip))
        self._meter.clear()
        if self._server_thread is not None:
            self._set_state(State.WAITING)

    def _on_pairing_request(self, ip: str, pin: str) -> None:
        self._append_log(tr("log_pairing_request", ip=ip, pin=pin))
        self._pin = pin
        self._set_state(State.PAIRING)

    def _on_output_lost(self, message: str) -> None:
        if self._server_thread is not None:
            self._fail(tr("error_output_lost", error=message))

    def _on_gain_changed(self, value: int) -> None:
        # value is 0-500, represents percentage
        self._bridge.gain = value / 100.0
        self._gain_label.setText(f"{value}%")
        self._settings.gain_percent = value

    def _on_voice_only_toggled(self, checked: bool) -> None:
        self._bridge.set_voice_only(checked)
        self._settings.voice_only = checked

    def _on_noise_suppression_toggled(self, checked: bool) -> None:
        self._bridge.noise_suppression_enabled = checked
        self._settings.noise_suppression = checked

    def _on_autostart_toggled(self, checked: bool) -> None:
        try:
            desktop_entry.set_autostart_enabled(checked)
        except OSError as exc:
            _log.warning("Could not update autostart entry: %s", exc)
            self._append_log(tr("error_autostart", error=exc))

    # ---------------------------------------------------------------- update

    def _on_update_clicked(self) -> None:
        if self.restart_requested:
            self._quit()
            return
        self._update_button.setEnabled(False)
        self._update_button.setText(tr("update_checking"))
        threading.Thread(target=self._update, name="openmic-update", daemon=True).start()

    def _update(self) -> None:
        try:
            if updater.pending() == 0:
                self._signals.update_finished.emit(tr("update_none"), False)
                return
            updater.apply()
        except updater.UpdateError as exc:
            self._signals.update_finished.emit(tr("update_failed", error=exc), False)
            return
        self._signals.update_finished.emit(tr("update_done"), True)

    def _on_update_finished(self, message: str, restart: bool) -> None:
        self._append_log(message)
        self.restart_requested = restart
        self._update_button.setText(tr("update_restart" if restart else "update"))
        self._update_button.setToolTip(message)
        self._update_button.setEnabled(True)

    # ------------------------------------------------------------------ tray

    def _setup_tray_icon(self) -> None:
        # Not every compositor implements the systray protocol (some minimal
        # Wayland setups don't) — fall back to the plain "closing quits"
        # behavior instead of hiding the window into a tray icon nobody can
        # see or click.
        if not QSystemTrayIcon.isSystemTrayAvailable():
            return

        QApplication.instance().setQuitOnLastWindowClosed(False)

        tray = QSystemTrayIcon(QIcon(str(desktop_entry.ICON_PATH)), self)
        tray.setToolTip("OpenMic")

        menu = QMenu()
        show_action = menu.addAction(tr("tray_show"))
        show_action.triggered.connect(self._show_from_tray)
        menu.addSeparator()
        quit_action = menu.addAction(tr("tray_quit"))
        quit_action.triggered.connect(self._quit)
        tray.setContextMenu(menu)

        tray.activated.connect(self._on_tray_activated)
        tray.show()
        self._tray = tray

    def _on_tray_activated(self, reason) -> None:
        if reason == QSystemTrayIcon.ActivationReason.Trigger:
            self._show_from_tray()

    def _show_from_tray(self) -> None:
        self.showNormal()
        self.raise_()
        self.activateWindow()

    def _shut_down(self) -> None:
        if self._quitting:
            return
        self._quitting = True
        self._settings.save()
        self._stop_server()
        self._advertiser.close()

    def _quit(self) -> None:
        self._shut_down()
        if self._tray is not None:
            self._tray.hide()
        QApplication.instance().quit()

    # --------------------------------------------------------------- devices

    def _refresh_device_list(self) -> None:
        self._devices_list.clear()
        for device in self._pairing_store.list_all():
            item = QListWidgetItem(f"{device['name']} ({device['device_id'][:8]}...)")
            item.setData(Qt.UserRole, device["device_id"])
            self._devices_list.addItem(item)
        any_paired = self._devices_list.count() > 0
        self._devices_list.setVisible(any_paired)
        self._device_buttons.setVisible(any_paired)
        self._no_devices_label.setVisible(not any_paired)

    def _on_device_selection_changed(self) -> None:
        self._unpair_button.setEnabled(len(self._devices_list.selectedItems()) > 0)

    def _unpair_selected(self) -> None:
        for item in self._devices_list.selectedItems():
            device_id_hex = item.data(Qt.UserRole)
            name = item.text().split(" (")[0]
            self._pairing_store.remove(bytes.fromhex(device_id_hex))
            _log.info("Unpaired device: %s (%s...)", name, device_id_hex[:8])
            self._append_log(tr("log_unpaired", name=name))
        self._refresh_device_list()

    def _unpair_all(self) -> None:
        reply = QMessageBox.question(
            self,
            tr("confirm_title"),
            tr("confirm_unpair_all"),
            QMessageBox.Yes | QMessageBox.No,
            QMessageBox.No,
        )
        if reply != QMessageBox.Yes:
            return
        for device in self._pairing_store.list_all():
            self._pairing_store.remove(bytes.fromhex(device["device_id"]))
        self._append_log(tr("log_unpaired_all"))
        self._refresh_device_list()

    def closeEvent(self, event) -> None:
        # Quitting closes every window first, and is called off if one refuses.
        if self._tray is not None and not self._quitting:
            # Minimize to tray instead of quitting — the server (and the
            # phone's connection) should survive the window being closed.
            event.ignore()
            self.hide()
            self._tray.showMessage(
                "OpenMic",
                tr("tray_minimized"),
                QSystemTrayIcon.MessageIcon.Information,
                3000,
            )
            return
        self._shut_down()
        super().closeEvent(event)


def _restart() -> None:
    command = [sys.executable, os.path.abspath(__file__)]
    if sys.platform == "win32":
        # execv there starts a detached copy with a mangled command line.
        subprocess.Popen(command)
        return
    os.execv(sys.executable, command)


def main() -> None:
    if not audio_system.IS_LINUX and "OPENMIC_LANG" not in os.environ:
        # Apps opened from the menu get no locale variables on these systems.
        set_language(detect_language({"LANG": QLocale.system().uiLanguages()[0]}))
    if sys.platform == "win32":
        import ctypes

        # Otherwise the taskbar shows this as Python, with Python's icon.
        ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID("OpenMic")
    switch.switch()
    app = QApplication(sys.argv)
    app.setStyle("Fusion")  # the stylesheet needs a base that honours it fully
    app.setWindowIcon(QIcon(str(desktop_entry.ICON_PATH)))
    app.setDesktopFileName("openmic")
    if audio_system.IS_LINUX:
        # Elsewhere the installer does it, once: it is slow on Windows.
        desktop_entry.install_launcher_entry()
    window = MainWindow()
    window.show()
    window.resume()
    code = app.exec()
    if window.restart_requested:
        _restart()
    sys.exit(code)


if __name__ == "__main__":
    main()

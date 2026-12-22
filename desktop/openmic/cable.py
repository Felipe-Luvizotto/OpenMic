"""Virtual microphone on Windows and macOS, through a virtual audio cable.

Neither system lets a normal program create an audio device: that takes a
signed driver. A "cable" driver provides a playback device whose sound comes
back out of a matching recording device, so playing the phone's audio into
one end makes the other a microphone any app can pick.
"""

import logging
import sys
from dataclasses import dataclass
from typing import Callable, Optional

import numpy as np

from .virtual_mic import VirtualMicError

_log = logging.getLogger(__name__)

IS_WINDOWS = sys.platform == "win32"

# Where to get the cable suggested when none is installed. Their licences
# don't allow shipping them with OpenMic, so the user installs it once.
DOWNLOAD_URL = (
    "https://vb-audio.com/Cable/" if IS_WINDOWS else "https://existential.audio/blackhole/"
)

CHUNK_MS = 10
TARGET_LATENCY = 0.02


@dataclass(frozen=True)
class Cable:
    playback: str  # device OpenMic plays into
    microphone: str  # device other apps should record from


# In order of preference. Playback names are matched by prefix, since Windows
# appends the driver's name ("CABLE Input (VB-Audio Virtual Cable)").
CABLES = (
    Cable("CABLE Input", "CABLE Output"),
    Cable("BlackHole 2ch", "BlackHole 2ch"),
    Cable("VB-Cable", "VB-Cable"),
    Cable("BlackHole 16ch", "BlackHole 16ch"),
)


class CableMissingError(VirtualMicError):
    """No virtual cable is installed."""


def _sounddevice():
    try:
        import sounddevice
    except (ImportError, OSError) as exc:  # OSError: PortAudio failed to load
        raise VirtualMicError(str(exc)) from exc
    return sounddevice


def find_cable(devices, host_apis) -> Optional[tuple[int, Cable]]:
    """Index of the playback end of an installed cable, and which one it is.

    Windows lists every device once per audio API; WASAPI is the one with a
    usable latency, and the only one that doesn't cut names at 31 letters.
    """
    for cable in CABLES:
        for index, device in enumerate(devices):
            if device["max_output_channels"] < 1:
                continue
            if IS_WINDOWS and host_apis[device["hostapi"]]["name"] != "Windows WASAPI":
                continue
            if device["name"].startswith(cable.playback):
                return index, cable
    return None


class CableMic:
    """Same interface as VirtualMic, except the device is always there."""

    def __init__(self):
        self.name = CABLES[0 if IS_WINDOWS else 1].microphone

    def create(self) -> None:
        sounddevice = _sounddevice()
        # PortAudio lists devices once, when it loads. Reload it so a cable
        # installed while the app was open is noticed.
        sounddevice._terminate()
        sounddevice._initialize()
        found = find_cable(sounddevice.query_devices(), sounddevice.query_hostapis())
        if found is None:
            raise CableMissingError("no virtual audio cable installed")
        self.name = found[1].microphone

    def destroy(self) -> None:
        """The cable belongs to the system; there is nothing to undo."""


class CableOutput:
    """Same interface as PulseOutput, playing into the cable."""

    def __init__(
        self,
        sample_rate: int,
        render: Callable[[int], bytes],
        on_error: Optional[Callable[[str], None]] = None,
    ):
        self._sample_rate = sample_rate
        self._render = render
        self._on_error = on_error
        self._stopping = False
        self._stream = None

    def start(self) -> None:
        """Connect and start playing. Raises RuntimeError if it can't."""
        sounddevice = _sounddevice()
        found = find_cable(sounddevice.query_devices(), sounddevice.query_hostapis())
        if found is None:
            raise CableMissingError("no virtual audio cable installed")
        self._stopping = False
        try:
            self._stream = sounddevice.RawOutputStream(
                device=found[0],
                samplerate=self._sample_rate,
                # Both sides: some apps only listen to one of them.
                channels=2,
                dtype="int16",
                blocksize=self._sample_rate * CHUNK_MS // 1000,
                latency=TARGET_LATENCY,
                callback=self._fill,
                finished_callback=self._finished,
                # The cable may be set to another rate, e.g. 44.1 kHz.
                extra_settings=(
                    sounddevice.WasapiSettings(auto_convert=True) if IS_WINDOWS else None
                ),
            )
            self._stream.start()
        except sounddevice.PortAudioError as exc:
            self.stop()
            raise RuntimeError(str(exc)) from exc

    def _fill(self, outdata, frames: int, _time, _status) -> None:
        mono = np.frombuffer(self._render(frames * 2), dtype=np.int16)
        outdata[:] = np.repeat(mono, 2).tobytes()

    def _finished(self) -> None:
        if not self._stopping:
            _log.error("Audio output stopped unexpectedly")
            if self._on_error is not None:
                self._on_error("audio device lost")

    def stop(self) -> None:
        self._stopping = True
        if self._stream is not None:
            self._stream.close()
            self._stream = None

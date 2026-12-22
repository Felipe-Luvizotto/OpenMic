"""Voice isolation with RNNoise, a small neural network trained to tell
speech from everything else — including noises that come and go, such as a
keyboard, which `noise_suppression` can't learn.

Only the library inside the pyrnnoise package is used; the package itself is
never imported, because it needs plotting and media packages the app doesn't.
"""

import ctypes
import importlib.util
import logging
import sys
from pathlib import Path
from typing import Optional, Union

import numpy as np

from .native_libs import find_bundled_library
from .noise_suppression import NoiseSuppressor

_log = logging.getLogger(__name__)

_FRAME_SAMPLES = 480  # 10 ms at 48 kHz, fixed by the network
_FRAME_BYTES = _FRAME_SAMPLES * 2
_LIBRARY_NAMES = {"win32": "rnnoise.dll", "darwin": "librnnoise.dylib"}


def library_path() -> Optional[str]:
    """Where the RNNoise library is, if this install has it."""
    bundled = find_bundled_library("rnnoise")
    if bundled:
        return bundled
    spec = importlib.util.find_spec("pyrnnoise")
    if spec is None or not spec.origin:
        return None
    path = Path(spec.origin).parent / _LIBRARY_NAMES.get(sys.platform, "librnnoise.so")
    return str(path) if path.exists() else None


def _load(path: str) -> ctypes.CDLL:
    library = ctypes.CDLL(path)
    samples = ctypes.POINTER(ctypes.c_float)
    library.rnnoise_get_frame_size.argtypes = []
    library.rnnoise_get_frame_size.restype = ctypes.c_int
    library.rnnoise_create.argtypes = [ctypes.c_void_p]
    library.rnnoise_create.restype = ctypes.c_void_p
    library.rnnoise_destroy.argtypes = [ctypes.c_void_p]
    library.rnnoise_destroy.restype = None
    library.rnnoise_process_frame.argtypes = [ctypes.c_void_p, samples, samples]
    library.rnnoise_process_frame.restype = ctypes.c_float
    if library.rnnoise_get_frame_size() != _FRAME_SAMPLES:
        raise OSError("unexpected RNNoise frame size")
    return library


class VoiceIsolator:
    """Same interface as ``NoiseSuppressor``."""

    def __init__(self, path: str):
        self._library = _load(path)
        self._state = None
        self.enabled = True
        self.reset()

    def reset(self) -> None:
        """Forget the previous session."""
        self._destroy()
        self._state = self._library.rnnoise_create(None)
        if not self._state:
            raise OSError("RNNoise could not start")
        self._pending = b""

    def process(self, pcm: bytes) -> bytes:
        """Feed in PCM16 bytes; returns the processed bytes ready so far."""
        if not self.enabled:
            return pcm
        self._pending += pcm
        usable = len(self._pending) // _FRAME_BYTES * _FRAME_BYTES
        # RNNoise takes floats in the int16 range, and may work in place.
        audio = np.frombuffer(self._pending[:usable], dtype=np.int16).astype(np.float32)
        self._pending = self._pending[usable:]
        for start in range(0, len(audio), _FRAME_SAMPLES):
            frame = audio[start : start + _FRAME_SAMPLES].ctypes.data_as(
                ctypes.POINTER(ctypes.c_float)
            )
            self._library.rnnoise_process_frame(self._state, frame, frame)
        return audio.clip(-32768, 32767).astype(np.int16).tobytes()

    def _destroy(self) -> None:
        if self._state:
            self._library.rnnoise_destroy(self._state)
            self._state = None

    def __del__(self):
        if hasattr(self, "_state"):
            self._destroy()


def create_suppressor(
    frame_size: int, voice_only: bool = True
) -> Union[VoiceIsolator, NoiseSuppressor]:
    """RNNoise if ``voice_only`` and available, else spectral noise reduction."""
    path = library_path() if voice_only else None
    if path:
        try:
            suppressor = VoiceIsolator(path)
            _log.info("Noise reduction: RNNoise")
            return suppressor
        except (OSError, AttributeError) as exc:
            _log.warning("RNNoise unavailable: %s", exc)
    _log.info("Noise reduction: spectral")
    return NoiseSuppressor(frame_size=frame_size)

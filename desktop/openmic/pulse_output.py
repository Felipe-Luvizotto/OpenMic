"""Low-latency playback into a named PulseAudio/PipeWire sink.

Talks to libpulse-simple directly instead of going through PortAudio, for two
reasons: PortAudio only lists the virtual sink when it was built with (and is
running on) the right backend — on a stock Ubuntu it isn't there at all, so
the app could not start — and libpulse lets us ask for a specific latency.
The library ships in the same package set as ``pactl``, which the virtual
microphone already requires.
"""

import ctypes
import ctypes.util
import logging
import threading
from typing import Callable, Optional

_log = logging.getLogger(__name__)

# Total delay requested from the audio server, and how much is written per
# call. Below ~20 ms a busy desktop starts to underrun.
TARGET_LATENCY_MS = 20
CHUNK_MS = 10

_PA_STREAM_PLAYBACK = 1
_PA_SAMPLE_S16LE = 3
_SERVER_DEFAULT = 0xFFFFFFFF
_STOP_TIMEOUT = 2.0


class _SampleSpec(ctypes.Structure):
    _fields_ = [
        ("format", ctypes.c_int),
        ("rate", ctypes.c_uint32),
        ("channels", ctypes.c_uint8),
    ]


class _BufferAttr(ctypes.Structure):
    _fields_ = [
        ("maxlength", ctypes.c_uint32),
        ("tlength", ctypes.c_uint32),
        ("prebuf", ctypes.c_uint32),
        ("minreq", ctypes.c_uint32),
        ("fragsize", ctypes.c_uint32),
    ]


def _load_library() -> ctypes.CDLL:
    name = ctypes.util.find_library("pulse-simple") or "libpulse-simple.so.0"
    try:
        lib = ctypes.CDLL(name)
    except OSError as exc:
        raise RuntimeError(f"libpulse-simple not found ({exc})") from exc
    lib.pa_simple_new.restype = ctypes.c_void_p
    lib.pa_simple_new.argtypes = [
        ctypes.c_char_p,
        ctypes.c_char_p,
        ctypes.c_int,
        ctypes.c_char_p,
        ctypes.c_char_p,
        ctypes.POINTER(_SampleSpec),
        ctypes.c_void_p,
        ctypes.POINTER(_BufferAttr),
        ctypes.POINTER(ctypes.c_int),
    ]
    lib.pa_simple_write.restype = ctypes.c_int
    lib.pa_simple_write.argtypes = [
        ctypes.c_void_p,
        ctypes.c_char_p,
        ctypes.c_size_t,
        ctypes.POINTER(ctypes.c_int),
    ]
    lib.pa_simple_free.restype = None
    lib.pa_simple_free.argtypes = [ctypes.c_void_p]
    lib.pa_strerror.restype = ctypes.c_char_p
    lib.pa_strerror.argtypes = [ctypes.c_int]
    return lib


class PulseOutput:
    """Pulls PCM16 mono from ``render`` and plays it, paced by the server."""

    def __init__(
        self,
        sink_name: str,
        sample_rate: int,
        render: Callable[[int], bytes],
        on_error: Optional[Callable[[str], None]] = None,
    ):
        self._sink_name = sink_name
        self._sample_rate = sample_rate
        self._render = render
        self._on_error = on_error
        self._stopping = threading.Event()
        self._thread: Optional[threading.Thread] = None

    def start(self) -> None:
        """Connect and start playing. Raises RuntimeError if it can't."""
        lib = _load_library()
        bytes_per_ms = self._sample_rate * 2 // 1000
        spec = _SampleSpec(_PA_SAMPLE_S16LE, self._sample_rate, 1)
        attr = _BufferAttr(
            maxlength=_SERVER_DEFAULT,
            tlength=TARGET_LATENCY_MS * bytes_per_ms,
            prebuf=_SERVER_DEFAULT,
            minreq=CHUNK_MS * bytes_per_ms,
            fragsize=_SERVER_DEFAULT,
        )
        error = ctypes.c_int(0)
        stream = lib.pa_simple_new(
            None,
            b"OpenMic",
            _PA_STREAM_PLAYBACK,
            self._sink_name.encode(),
            b"Phone microphone",
            ctypes.byref(spec),
            None,
            ctypes.byref(attr),
            ctypes.byref(error),
        )
        if not stream:
            raise RuntimeError(lib.pa_strerror(error.value).decode())
        self._stopping.clear()
        self._thread = threading.Thread(
            target=self._run,
            args=(lib, stream, CHUNK_MS * bytes_per_ms),
            name="openmic-output",
            daemon=True,
        )
        self._thread.start()

    def _run(self, lib: ctypes.CDLL, stream: int, chunk_bytes: int) -> None:
        error = ctypes.c_int(0)
        try:
            while not self._stopping.is_set():
                pcm = self._render(chunk_bytes)
                if lib.pa_simple_write(stream, pcm, len(pcm), ctypes.byref(error)) < 0:
                    message = lib.pa_strerror(error.value).decode()
                    _log.error("Audio output stopped: %s", message)
                    if self._on_error is not None and not self._stopping.is_set():
                        self._on_error(message)
                    return
        finally:
            lib.pa_simple_free(stream)

    def stop(self) -> None:
        self._stopping.set()
        if self._thread is not None:
            self._thread.join(timeout=_STOP_TIMEOUT)
            self._thread = None

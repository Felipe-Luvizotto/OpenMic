"""Adaptive, sequence-ordered playout buffer for the UDP audio stream.

The network thread ``push``es frames as they arrive; the audio output thread
``pop``s one frame every 20 ms. UDP reorders, duplicates and drops packets,
and WiFi delivers them in bursts, so some frames have to be held back — but
every held frame is 20 ms of delay the listener hears.

The amount held (the *cushion*) therefore follows the network instead of
being fixed:

- when the buffer runs dry the caller conceals the gap, which leaves playback
  one frame further behind the network, and the cushion we aim for grows;
- when more frames than the cushion sat unused for a whole second, the excess
  is squeezed out one frame at a time (``Playout.merge_with``), so a WiFi
  stall doesn't leave the microphone lagging for the rest of the call;
- after ten clean seconds the cushion shrinks again.
"""

import threading
from dataclasses import dataclass, replace
from enum import Enum
from typing import Optional

SEQ_SPACE = 1 << 32
_HALF_SPACE = SEQ_SPACE // 2

MIN_CUSHION = 1  # frames left after a pop; 1 still tolerates a swapped pair
MAX_CUSHION = 5  # 100 ms: past this, lag is worse than an occasional gap
# Frames beyond the cushion that are discarded outright rather than squeezed
# out: after a long stall the old audio is no longer worth hearing.
MAX_BACKLOG = 10
TRIM_WINDOW = 50  # pops (1 s) of proven excess before squeezing
RELAX_AFTER = 500  # pops (10 s) without running dry before shrinking
# Pops (0.5 s) without any frame before the stream counts as stopped.
IDLE_AFTER = 25

# A jump bigger than this, in either direction, is a new stream (the phone
# reconnected and restarted its counter), not a burst of loss or a very late
# packet.
DEFAULT_MAX_GAP = 100


def seq_diff(a: int, b: int) -> int:
    """Signed distance from ``b`` to ``a`` on the 32-bit sequence circle.

    Plain subtraction breaks at wraparound: sequence 0 arriving right after
    0xFFFFFFFF is the *next* frame, not four billion frames late.
    """
    return ((a - b + _HALF_SPACE) % SEQ_SPACE) - _HALF_SPACE


@dataclass(frozen=True)
class JitterStats:
    """Counters for what the buffer did with the stream so far."""

    received: int = 0
    emitted: int = 0
    lost: int = 0
    duplicates: int = 0
    late: int = 0
    reordered: int = 0
    resyncs: int = 0
    underruns: int = 0
    trimmed: int = 0

    @property
    def loss_percent(self) -> float:
        total = self.emitted + self.lost
        return (self.lost / total * 100.0) if total else 0.0


class PlayoutKind(Enum):
    FRAME = "frame"
    LOST = "lost"  # this slot never arrived, but later ones did
    EMPTY = "empty"  # nothing to play right now; the slot is still expected
    IDLE = "idle"  # no stream (not started, stopped, or still filling)


@dataclass(frozen=True)
class Playout:
    kind: PlayoutKind
    payload: Optional[bytes] = None
    # Set when playback is running behind: play both frames in the time of
    # one (crossfaded) to win back 20 ms.
    merge_with: Optional[bytes] = None


_LOST = Playout(PlayoutKind.LOST)
_EMPTY = Playout(PlayoutKind.EMPTY)
_IDLE = Playout(PlayoutKind.IDLE)


class JitterBuffer:
    """Thread-safe: one pushing thread, one popping thread."""

    def __init__(self, max_gap: int = DEFAULT_MAX_GAP):
        self._max_gap = max(1, max_gap)
        self._lock = threading.Lock()
        self._stats = JitterStats()
        self._forget_stream()

    def _forget_stream(self) -> None:
        self._frames: dict[int, bytes] = {}
        self._next: Optional[int] = None
        self._highest: Optional[int] = None
        self._playing = False
        self._cushion = MIN_CUSHION
        self._empty_run = 0
        self._clean_pops = 0
        self._to_trim = 0
        self._restart_window()

    def _restart_window(self) -> None:
        self._window_pops = 0
        self._window_min: Optional[int] = None

    @property
    def stats(self) -> JitterStats:
        return self._stats

    @property
    def pending(self) -> int:
        """Frames currently held back (each one is a frame of added latency)."""
        return len(self._frames)

    @property
    def cushion(self) -> int:
        """Frames the buffer currently wants in reserve."""
        return self._cushion

    def reset(self) -> None:
        """Forget the stream. Counters stay — they describe the whole session."""
        with self._lock:
            self._forget_stream()

    def push(self, sequence: int, payload: bytes) -> None:
        sequence &= 0xFFFFFFFF
        with self._lock:
            self._count(received=1)
            if self._next is not None and abs(seq_diff(sequence, self._next)) > self._max_gap:
                # Backwards counts too: a reconnected phone starts over at 0,
                # and treating that as "late" would mute it for as long as
                # the previous session lasted.
                self._forget_stream()
                self._count(resyncs=1)
            if self._next is None:
                self._next = sequence
                self._highest = sequence
            elif seq_diff(sequence, self._next) < 0:
                if self._playing:
                    # Its slot already played; playing it now would stutter.
                    self._count(late=1)
                    return
                # Nothing has played yet, so the stream simply starts earlier.
                self._next = sequence
            if sequence in self._frames:
                self._count(duplicates=1)
                return
            if seq_diff(sequence, self._highest) < 0:
                self._count(reordered=1)
            else:
                self._highest = sequence
            self._frames[sequence] = payload
            if self._playing:
                self._drop_stale()

    def pop(self) -> Playout:
        """The next 20 ms slot. Called once per frame of playback."""
        with self._lock:
            if not self._playing:
                if len(self._frames) <= self._cushion:
                    return _IDLE
                self._playing = True
                self._drop_stale()

            if not self._frames:
                return self._run_dry()

            self._empty_run = 0
            payload = self._take_next()
            merge_with = None
            if payload is not None and self._to_trim > 0:
                merge_with = self._frames.pop(self._next, None)
                if merge_with is not None:
                    self._next = (self._next + 1) & 0xFFFFFFFF
                    self._to_trim -= 1
                    self._count(emitted=1, trimmed=1)
            self._adapt()
            if payload is None:
                return _LOST
            return Playout(PlayoutKind.FRAME, payload, merge_with)

    # -------------------------------------------------- lock already held

    def _count(self, **increments: int) -> None:
        self._stats = replace(
            self._stats,
            **{name: getattr(self._stats, name) + n for name, n in increments.items()},
        )

    def _take_next(self) -> Optional[bytes]:
        payload = self._frames.pop(self._next, None)
        self._next = (self._next + 1) & 0xFFFFFFFF
        self._count(**({"lost": 1} if payload is None else {"emitted": 1}))
        return payload

    def _run_dry(self) -> Playout:
        self._empty_run += 1
        if self._empty_run == 1:
            self._count(underruns=1)
            self._cushion = min(MAX_CUSHION, self._cushion + 1)
            self._clean_pops = 0
            self._to_trim = 0
            self._restart_window()
        if self._empty_run >= IDLE_AFTER:
            self._playing = False
            self._empty_run = 0
            return _IDLE
        return _EMPTY

    def _adapt(self) -> None:
        left = len(self._frames)
        self._window_min = left if self._window_min is None else min(self._window_min, left)
        self._window_pops += 1
        if self._window_pops >= TRIM_WINDOW:
            self._to_trim = max(0, self._window_min - self._cushion)
            self._restart_window()
        self._clean_pops += 1
        if self._clean_pops >= RELAX_AFTER:
            self._cushion = max(MIN_CUSHION, self._cushion - 1)
            self._clean_pops = 0

    def _drop_stale(self) -> None:
        if len(self._frames) <= self._cushion + MAX_BACKLOG:
            return
        while len(self._frames) > self._cushion + 1:
            oldest = min(self._frames, key=lambda s: seq_diff(s, self._next))
            del self._frames[oldest]
            self._next = (oldest + 1) & 0xFFFFFFFF
            self._count(trimmed=1)
        self._to_trim = 0
        self._restart_window()

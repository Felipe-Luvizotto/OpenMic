"""Tests for the adaptive buffer between the network and the audio output.

Contract: frames come out in sequence order, duplicates never do, a hole is
reported as LOST so the caller can conceal it, and the delay follows the
network — it grows when the buffer runs dry and shrinks back afterwards.
"""

import unittest

from openmic.jitter_buffer import (
    IDLE_AFTER,
    MAX_BACKLOG,
    MAX_CUSHION,
    MIN_CUSHION,
    RELAX_AFTER,
    SEQ_SPACE,
    TRIM_WINDOW,
    JitterBuffer,
    PlayoutKind,
    seq_diff,
)


def fill(buffer, *sequences):
    for sequence in sequences:
        buffer.push(sequence, str(sequence).encode())


def pop_all(buffer):
    """Pop until the buffer has nothing to play; payloads, None for LOST."""
    out = []
    while True:
        slot = buffer.pop()
        if slot.kind in (PlayoutKind.IDLE, PlayoutKind.EMPTY):
            return out
        out.append(slot.payload)


class TestSeqDiff(unittest.TestCase):
    def test_plain_distance(self):
        self.assertEqual(seq_diff(10, 7), 3)
        self.assertEqual(seq_diff(7, 10), -3)

    def test_wraparound_is_a_small_forward_distance(self):
        # 0 arriving after 0xFFFFFFFF is the next frame, not 4 billion late.
        self.assertEqual(seq_diff(0, SEQ_SPACE - 1), 1)
        self.assertEqual(seq_diff(SEQ_SPACE - 1, 0), -1)


class TestOrdering(unittest.TestCase):
    def test_waits_for_the_cushion_before_starting(self):
        buffer = JitterBuffer()
        fill(buffer, 0)
        self.assertEqual(buffer.pop().kind, PlayoutKind.IDLE)
        fill(buffer, 1)
        self.assertEqual(buffer.pop().payload, b"0")

    def test_reordered_frames_come_out_in_sequence_order(self):
        buffer = JitterBuffer()
        fill(buffer, 0, 2, 1, 3)
        self.assertEqual(pop_all(buffer), [b"0", b"1", b"2", b"3"])
        self.assertEqual(buffer.stats.reordered, 1)

    def test_stream_whose_first_packets_are_swapped_loses_nothing(self):
        buffer = JitterBuffer()
        fill(buffer, 1, 0, 2)
        self.assertEqual(pop_all(buffer), [b"0", b"1", b"2"])

    def test_gap_is_reported_as_lost(self):
        buffer = JitterBuffer()
        fill(buffer, 0, 2, 3)
        self.assertEqual(pop_all(buffer), [b"0", None, b"2", b"3"])
        self.assertEqual(buffer.stats.lost, 1)

    def test_duplicate_frame_is_dropped(self):
        buffer = JitterBuffer()
        fill(buffer, 0, 1, 1)
        self.assertEqual(pop_all(buffer), [b"0", b"1"])
        self.assertEqual(buffer.stats.duplicates, 1)

    def test_frame_older_than_the_playout_point_is_dropped(self):
        buffer = JitterBuffer()
        fill(buffer, 5, 6, 7)
        buffer.pop()
        fill(buffer, 4)
        self.assertEqual(buffer.stats.late, 1)
        self.assertEqual(buffer.pop().payload, b"6")

    def test_sequence_wraparound_keeps_playing(self):
        buffer = JitterBuffer()
        fill(buffer, SEQ_SPACE - 1, 0, 1)
        self.assertEqual(len(pop_all(buffer)), 3)
        self.assertEqual(buffer.stats.lost, 0)
        self.assertEqual(buffer.stats.resyncs, 0)


class TestNewStream(unittest.TestCase):
    def test_counter_restarting_at_zero_plays_immediately(self):
        # Regression: a phone that reconnected after a long session was
        # treated as sending "late" packets and stayed mute for as long as
        # that session had lasted.
        buffer = JitterBuffer()
        for sequence in range(3000):
            fill(buffer, sequence)
            buffer.pop()
        fill(buffer, 0, 1, 2)
        self.assertEqual(buffer.pop().payload, b"0")
        self.assertEqual(buffer.stats.resyncs, 1)
        self.assertEqual(buffer.stats.late, 0)

    def test_large_forward_jump_is_not_concealed_frame_by_frame(self):
        buffer = JitterBuffer()
        fill(buffer, 0, 1, 5000, 5001)
        self.assertEqual(pop_all(buffer), [b"5000", b"5001"])
        self.assertEqual(buffer.stats.lost, 0)

    def test_reset_forgets_the_stream(self):
        buffer = JitterBuffer()
        fill(buffer, 9, 10)
        buffer.reset()
        self.assertEqual(buffer.pending, 0)
        self.assertEqual(buffer.pop().kind, PlayoutKind.IDLE)

    def test_stream_that_stops_goes_idle(self):
        buffer = JitterBuffer()
        fill(buffer, 0, 1)
        buffer.pop(), buffer.pop()
        kinds = [buffer.pop().kind for _ in range(IDLE_AFTER)]
        self.assertEqual(kinds[0], PlayoutKind.EMPTY)
        self.assertEqual(kinds[-1], PlayoutKind.IDLE)


class TestAdaptiveDelay(unittest.TestCase):
    def setUp(self):
        self.buffer = JitterBuffer()
        self.sequence = 0

    def _arrive(self, count=1):
        for _ in range(count):
            fill(self.buffer, self.sequence)
            self.sequence += 1

    def _steady(self, pops):
        merged = 0
        for _ in range(pops):
            self._arrive()
            merged += self.buffer.pop().merge_with is not None
        return merged

    def test_perfect_network_stays_at_the_minimum(self):
        self._arrive()
        self._steady(1000)
        self.assertEqual(self.buffer.pending, MIN_CUSHION)
        self.assertEqual(self.buffer.stats.underruns, 0)
        self.assertEqual(self.buffer.stats.trimmed, 0)

    def test_running_dry_raises_the_cushion(self):
        self._arrive(2)
        for _ in range(3):
            self.buffer.pop()
        self.assertEqual(self.buffer.stats.underruns, 1)
        self.assertEqual(self.buffer.cushion, MIN_CUSHION + 1)

    def test_cushion_has_a_ceiling(self):
        self._arrive(2)
        for _ in range(20):
            while self.buffer.pop().kind is not PlayoutKind.EMPTY:
                pass
            self._arrive()
        self.assertEqual(self.buffer.cushion, MAX_CUSHION)

    def test_delay_left_by_a_short_stall_is_squeezed_out(self):
        self._arrive(1)
        self._steady(10)
        for _ in range(6):  # 120 ms without packets...
            self.buffer.pop()
        self._arrive(6)  # ...which then all arrive at once
        merged = self._steady(TRIM_WINDOW * 3)
        self.assertGreater(merged, 0)
        self.assertLessEqual(self.buffer.pending, self.buffer.cushion)
        self.assertEqual(self.buffer.stats.lost, 0)

    def test_backlog_from_a_long_stall_is_dropped_at_once(self):
        self._arrive(1)
        self._steady(10)
        self._arrive(MAX_BACKLOG * 3)
        self.assertLessEqual(self.buffer.pending, self.buffer.cushion + MAX_BACKLOG)
        self.assertEqual(self.buffer.stats.lost, 0)

    def test_cushion_relaxes_after_a_clean_stretch(self):
        self._arrive(2)
        for _ in range(3):
            self.buffer.pop()
        self._arrive(2)
        self._steady(RELAX_AFTER + TRIM_WINDOW * 2)
        self.assertEqual(self.buffer.cushion, MIN_CUSHION)
        self.assertEqual(self.buffer.pending, MIN_CUSHION)


if __name__ == "__main__":
    unittest.main()

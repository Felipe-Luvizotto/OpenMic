"""Tests for AudioBridge.render: packets in, a gapless PCM stream out."""

import unittest
from unittest.mock import patch

import numpy as np

from openmic.server import MAX_CONCEALED_FRAMES, AudioBridge, crossfade

FRAME_SAMPLES = 960
FRAME_BYTES = FRAME_SAMPLES * 2


def frame(value: int) -> bytes:
    return np.full(FRAME_SAMPLES, value, dtype=np.int16).tobytes()


class _FakeDecoder:
    """Stands in for libopus: payload byte N decodes to a frame full of N."""

    def __init__(self):
        self.decoded = []
        self.concealed = 0

    def decode(self, payload):
        self.decoded.append(payload[0])
        return frame(payload[0])

    def decode_lost(self):
        self.concealed += 1
        return frame(-1)


class _BridgeCase(unittest.TestCase):
    def setUp(self):
        self.bridge = AudioBridge(sink_device_name="test")
        # The suppressor rewrites samples, which would obscure exactly what
        # came out of the codec path.
        self.bridge.noise_suppression_enabled = False
        self.decoder = _FakeDecoder()
        self.bridge._opus_decoder = self.decoder

    def _push(self, *sequences):
        for sequence in sequences:
            self.bridge.push_opus(sequence, bytes([sequence + 1]))

    def _render_frames(self, count):
        """First sample of each rendered 20 ms."""
        return [
            int(np.frombuffer(self.bridge.render(FRAME_BYTES), dtype=np.int16)[0])
            for _ in range(count)
        ]


class TestOpusPlayout(_BridgeCase):
    def test_silence_until_audio_arrives(self):
        self.assertEqual(self.bridge.render(FRAME_BYTES), b"\x00" * FRAME_BYTES)

    def test_reordered_frames_are_played_in_sequence_order(self):
        self._push(0, 2, 1, 3)
        self.assertEqual(self._render_frames(4), [1, 2, 3, 4])

    def test_lost_frame_is_concealed_instead_of_skipped(self):
        self._push(0, 1, 3, 4)
        self.assertEqual(self._render_frames(5), [1, 2, -1, 4, 5])

    def test_output_may_ask_for_less_than_a_frame(self):
        self._push(0, 1)
        chunks = [self.bridge.render(FRAME_BYTES // 4) for _ in range(8)]
        self.assertEqual(b"".join(chunks), frame(1) + frame(2))

    def test_concealment_fades_to_silence_in_a_long_gap(self):
        self._push(0, 1)
        played = self._render_frames(2 + MAX_CONCEALED_FRAMES + 3)
        self.assertEqual(self.decoder.concealed, MAX_CONCEALED_FRAMES)
        self.assertEqual(played[-3:], [0, 0, 0])

    def test_reconnected_phone_is_heard_right_away(self):
        self._push(50, 51)
        self._render_frames(2)
        self.bridge.begin_stream()
        self._push(0, 1)
        self.assertEqual(self._render_frames(1), [1])

    def test_frames_without_a_decoder_are_ignored(self):
        self.bridge._opus_decoder = None
        self._push(0, 1, 2)
        self.assertEqual(self._render_frames(1), [0])

    def test_undecodable_frame_does_not_break_the_stream(self):
        def explode(payload):
            raise RuntimeError("corrupt frame")

        self.decoder.decode = explode
        self._push(0, 1)
        self.assertEqual(self._render_frames(2), [-1, -1])


class TestPcmPlayout(_BridgeCase):
    def setUp(self):
        super().setUp()
        self.bridge._opus_decoder = None

    def test_lost_pcm_frame_becomes_silence_of_the_same_length(self):
        for sequence in (0, 1, 3, 4):
            self.bridge.push_pcm(sequence, frame(7))
        self.assertEqual(self._render_frames(5), [7, 7, 0, 7, 7])

    def test_truncated_packets_do_not_stop_the_output(self):
        for sequence, payload in enumerate((b"", b"\x01", b"\x01\x02\x03")):
            self.bridge.push_pcm(sequence, payload)
        self.assertEqual(len(self.bridge.render(FRAME_BYTES)), FRAME_BYTES)


class TestLevelsAndStats(_BridgeCase):
    def test_gain_scales_and_clips(self):
        self.bridge.push_opus(0, b"\x64")
        self.bridge.push_opus(1, b"\x64")
        self.bridge.gain = 2.0
        self.assertEqual(self._render_frames(1), [200])

    def test_level_rises_with_audio_and_decays_after(self):
        self.assertEqual(self.bridge.level, 0.0)
        with patch.object(self.decoder, "decode", return_value=frame(16384)):
            self._push(0, 1)
            self._render_frames(1)
        self.assertAlmostEqual(self.bridge.level, 0.5, places=2)
        self._render_frames(60)
        self.assertLess(self.bridge.level, 0.01)

    def test_stats_report_loss_and_buffer_depth(self):
        self._push(0, 1, 3, 4, 5)
        self._render_frames(3)
        stats = self.bridge.stats()
        self.assertEqual(stats.lost, 1)
        self.assertEqual(stats.packets, 5)
        self.assertGreater(stats.loss_percent, 0.0)
        self.assertGreater(stats.buffer_ms, 0.0)

    def test_stop_output_clears_stream_state(self):
        self._push(0)
        self.bridge.stop_output()
        self.assertEqual(self.bridge.stats().packets, 0)
        self.assertEqual(self.bridge.stats().buffer_ms, 0.0)


class TestCrossfade(unittest.TestCase):
    def test_joins_both_neighbours_without_a_jump(self):
        mixed = np.frombuffer(crossfade(frame(1000), frame(-1000)), dtype=np.int16)
        self.assertEqual(len(mixed), FRAME_SAMPLES)
        self.assertEqual(mixed[0], 1000)
        self.assertEqual(mixed[-1], -1000)


if __name__ == "__main__":
    unittest.main()

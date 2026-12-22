"""Voice isolation: what it removes, what it must keep, and the fallback."""

import os
import sys
import unittest
import wave
from pathlib import Path
from unittest.mock import patch

import numpy as np

from openmic import rnnoise
from openmic.noise_suppression import NoiseSuppressor

RATE = 48000
FRAME_BYTES = 1920
_AVAILABLE = rnnoise.library_path() is not None


def _typing(seconds: float) -> np.ndarray:
    rng = np.random.default_rng(0)
    audio = np.zeros(int(RATE * seconds))
    for start in range(0, len(audio) - 2400, RATE // 6):
        audio[start : start + 2400] += rng.normal(0, 2500, 2400) * np.exp(-np.arange(2400) / 200)
    return audio


def _speech() -> np.ndarray:
    """Three seconds of synthesized Portuguese (espeak-ng)."""
    with wave.open(str(Path(__file__).parent / "data" / "speech.wav")) as file:
        samples = np.frombuffer(file.readframes(file.getnframes()), np.int16).astype(float)
    return np.interp(np.arange(len(samples) * 3) / 3, np.arange(len(samples)), samples)


def _run(suppressor, audio: np.ndarray) -> np.ndarray:
    pcm = audio.astype(np.int16).tobytes()
    parts = [suppressor.process(pcm[i : i + FRAME_BYTES]) for i in range(0, len(pcm), FRAME_BYTES)]
    return np.frombuffer(b"".join(parts), np.int16).astype(float)


def _db(ratio_of: np.ndarray, to: np.ndarray) -> float:
    return 10 * np.log10(((ratio_of**2).mean() + 1e-9) / (to**2).mean())


class TestVoiceIsolator(unittest.TestCase):
    def setUp(self):
        if not _AVAILABLE:
            if os.environ.get("OPENMIC_REQUIRE_RNNOISE"):
                self.fail("RNNoise should be installed here")
            self.skipTest("RNNoise not installed")
        self.isolator = rnnoise.create_suppressor(960)

    def test_is_what_gets_used(self):
        self.assertIsInstance(self.isolator, rnnoise.VoiceIsolator)

    def test_removes_typing(self):
        typing = _typing(3)
        self.assertLess(_db(_run(self.isolator, typing)[RATE:], typing[RATE:]), -20)

    def test_keeps_the_voice(self):
        voice = _speech()
        for level in (1.0, 0.05):
            with self.subTest(level=level):
                self.isolator.reset()
                heard = _run(self.isolator, voice * level)
                self.assertGreater(_db(heard, voice * level), -2)

    def test_a_frame_in_is_a_frame_out(self):
        self.assertEqual(len(self.isolator.process(bytes(FRAME_BYTES))), FRAME_BYTES)

    def test_odd_sizes_are_buffered_not_lost(self):
        self.assertEqual(self.isolator.process(bytes(100)), b"")
        self.assertEqual(len(self.isolator.process(bytes(FRAME_BYTES - 100))), FRAME_BYTES)

    def test_disabled_passes_audio_through(self):
        self.isolator.enabled = False
        self.assertEqual(self.isolator.process(b"\x01\x02"), b"\x01\x02")

    def test_reset_starts_over(self):
        typing = _typing(1)
        first = _run(self.isolator, typing)
        self.isolator.reset()
        np.testing.assert_array_equal(first, _run(self.isolator, typing))

    def test_media_packages_are_not_loaded(self):
        self.assertNotIn("pyrnnoise", sys.modules)


class TestFallback(unittest.TestCase):
    def test_when_not_wanted(self):
        self.assertIsInstance(rnnoise.create_suppressor(960, voice_only=False), NoiseSuppressor)

    def test_without_the_library(self):
        with patch("openmic.rnnoise.library_path", return_value=None):
            self.assertIsInstance(rnnoise.create_suppressor(960), NoiseSuppressor)

    def test_with_a_library_that_does_not_load(self):
        with patch("openmic.rnnoise.library_path", return_value="/nonexistent.so"):
            self.assertIsInstance(rnnoise.create_suppressor(960), NoiseSuppressor)


if __name__ == "__main__":
    unittest.main()

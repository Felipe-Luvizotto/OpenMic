"""Plays into a real PulseAudio/PipeWire sink and records what comes out.

Skipped where no audio server is running.
"""

import math
import select
import shutil
import subprocess
import time
import unittest

import numpy as np

from openmic.pulse_output import PulseOutput

_RATE = 48000
_SINK = "OpenMicTestSink"


def _audio_server_running() -> bool:
    if not (shutil.which("pactl") and shutil.which("parec")):
        return False
    return subprocess.run(["pactl", "info"], capture_output=True, timeout=10).returncode == 0


@unittest.skipUnless(_audio_server_running(), "no PulseAudio/PipeWire server")
class TestPulseOutput(unittest.TestCase):
    def setUp(self):
        module = subprocess.run(
            ["pactl", "load-module", "module-null-sink", f"sink_name={_SINK}", "channels=1"],
            capture_output=True, text=True, check=True,
        ).stdout.strip()
        self.addCleanup(subprocess.run, ["pactl", "unload-module", module])

    def test_reaches_the_named_sink(self):
        position = 0

        def tone(needed: int) -> bytes:
            nonlocal position
            t = (np.arange(needed // 2) + position) / _RATE
            position += needed // 2
            return (np.sin(2 * math.pi * 440 * t) * 10000).astype(np.int16).tobytes()

        output = PulseOutput(_SINK, _RATE, tone)
        output.start()
        self.addCleanup(output.stop)
        recorder = subprocess.Popen(
            ["parec", "-d", f"{_SINK}.monitor", "--raw", "--format=s16le",
             f"--rate={_RATE}", "--channels=1", "--latency-msec=20"],
            stdout=subprocess.PIPE,
        )
        self.addCleanup(recorder.stdout.close)
        self.addCleanup(recorder.wait)
        self.addCleanup(recorder.kill)
        # PulseAudio (unlike PipeWire) leaves a brand-new null sink silent
        # for its first two seconds, so wait for sound, not for a set time.
        deadline = time.monotonic() + 10
        peak = 0
        while peak <= 8000 and time.monotonic() < deadline:
            if select.select([recorder.stdout], [], [], 0.5)[0]:
                heard = np.frombuffer(recorder.stdout.read(960), dtype=np.int16)
                peak = int(np.abs(heard.astype(np.int32)).max(initial=0))
        self.assertGreater(peak, 8000)

    def test_stop_ends_playback(self):
        output = PulseOutput(_SINK, _RATE, lambda needed: b"\x00" * needed)
        output.start()
        thread = output._thread
        output.stop()
        self.assertFalse(thread.is_alive())


class TestMissingServer(unittest.TestCase):
    def test_connection_failure_is_a_runtime_error(self):
        from unittest.mock import patch

        with patch.dict("os.environ", {"PULSE_SERVER": "unix:/nonexistent"}):
            with self.assertRaises(RuntimeError):
                PulseOutput("anything", _RATE, lambda needed: b"").start()


if __name__ == "__main__":
    unittest.main()

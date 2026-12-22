"""Finding a virtual cable, and playing real audio through one."""

import os
import sys
import threading
import unittest
from unittest.mock import patch

import numpy as np

from openmic import cable

_RATE = 48000


def device(name, outputs=2, hostapi=0):
    return {"name": name, "max_output_channels": outputs, "hostapi": hostapi}


WASAPI = [{"name": "MME"}, {"name": "Windows WASAPI"}]
CORE_AUDIO = [{"name": "Core Audio"}]


class TestFindCable(unittest.TestCase):
    def _find(self, devices, host_apis, windows):
        with patch.object(cable, "IS_WINDOWS", windows):
            return cable.find_cable(devices, host_apis)

    def test_windows_uses_the_wasapi_playback_end(self):
        devices = [
            device("CABLE Input (VB-Audio Virtual C", hostapi=0),
            device("Speakers (Realtek)", hostapi=1),
            device("CABLE Output (VB-Audio Virtual Cable)", outputs=0, hostapi=1),
            device("CABLE Input (VB-Audio Virtual Cable)", hostapi=1),
        ]
        index, found = self._find(devices, WASAPI, windows=True)
        self.assertEqual((index, found.microphone), (3, "CABLE Output"))

    def test_mac_finds_blackhole(self):
        devices = [device("MacBook Pro Speakers"), device("BlackHole 2ch")]
        self.assertEqual(self._find(devices, CORE_AUDIO, windows=False)[0], 1)

    def test_nothing_installed(self):
        self.assertIsNone(self._find([device("Speakers")], CORE_AUDIO, windows=False))


@unittest.skipUnless(os.environ.get("OPENMIC_TEST_CABLE"), "needs a virtual cable installed")
class TestRealCable(unittest.TestCase):
    """What is played into the cable arrives at the microphone end."""

    def test_tone_reaches_the_microphone(self):
        import sounddevice

        mic = cable.CableMic()
        mic.create()
        phase = 0

        def tone(needed):
            nonlocal phase
            t = np.arange(phase, phase + needed // 2)
            phase += needed // 2
            return (8000 * np.sin(2 * np.pi * 440 * t / _RATE)).astype(np.int16).tobytes()

        errors = []
        output = cable.CableOutput(_RATE, tone, errors.append)
        source = next(
            index
            for index, info in enumerate(sounddevice.query_devices())
            if info["name"].startswith(mic.name)
            and info["max_input_channels"] > 0
            and (
                sys.platform != "win32"
                or sounddevice.query_hostapis(info["hostapi"])["name"] == "Windows WASAPI"
            )
        )
        rate = int(sounddevice.query_devices(source)["default_samplerate"])
        heard = threading.Event()

        def listen(indata, frames, _time, _status):
            spectrum = np.abs(np.fft.rfft(indata[:, 0].astype(float)))
            loud = np.abs(indata).max() > 1000
            if loud and abs(np.argmax(spectrum) * rate / frames - 440) < 25:
                heard.set()

        output.start()
        self.addCleanup(output.stop)
        with sounddevice.InputStream(
            device=source, samplerate=rate, channels=2, dtype="int16",
            blocksize=rate // 10, callback=listen,
        ):
            self.assertTrue(heard.wait(15), "the tone never reached the microphone")
        output.stop()
        self.assertEqual(errors, [])


if __name__ == "__main__":
    unittest.main()

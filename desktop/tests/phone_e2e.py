"""The real mobile app, on an emulated phone, talking to the real desktop app.

Beeps are played into the phone's microphone; every check listens for them on
the virtual microphone other apps would use. Needs a booted emulator
started with ``-grpc 8554``, and the APK installed — see phone-test.yml.

    python tests/phone_e2e.py OUTPUT_DIR
"""

import base64
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
import xml.etree.ElementTree as ElementTree
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from PySide6.QtCore import QBuffer, QIODevice, Qt
from PySide6.QtGui import QImage, QPainter
from PySide6.QtWidgets import QApplication

RATE = 48000
BEEP_HZ = 440
PACKAGE = "dev.openmic.openmic_mobile"
OUT = Path(sys.argv[1])
SOAK_MINUTES = float(os.environ.get("SOAK_MINUTES", "1"))
STARTED = time.monotonic()


def log(message: str) -> None:
    print(f"[{time.monotonic() - STARTED:6.1f}s] {message}", flush=True)


def adb(*args: str, binary: bool = False):
    result = subprocess.run(["adb", *args], capture_output=True, timeout=60)
    return result.stdout if binary else result.stdout.decode(errors="replace")


class Beeper(threading.Thread):
    """Beeps, which would be lost to noise reduction if it were left on."""

    def __init__(self, folder: Path):
        super().__init__(daemon=True)
        from grpc_tools import protoc

        # The emulator ships the description of its own remote control.
        lib = Path(os.environ["ANDROID_HOME"]) / "emulator" / "lib"
        proto = next(lib.rglob("emulator_controller.proto"))
        import grpc_tools

        builtin = Path(grpc_tools.__file__).parent / "_proto"
        assert protoc.main([
            "", f"-I{proto.parent}", f"-I{builtin}", f"--python_out={folder}",
            f"--grpc_python_out={folder}", str(proto),
        ]) == 0
        sys.path.insert(0, str(folder))
        t = np.arange(RATE * 6 // 10) / RATE
        # As loud as a voice: twice that must still fit below the maximum.
        beep = 5000 * np.sin(2 * np.pi * BEEP_HZ * t) * (t < 0.3)
        self._pcm = beep.astype(np.int16).tobytes()
        self.sent = 0

    def run(self) -> None:
        import emulator_controller_pb2 as pb
        import emulator_controller_pb2_grpc as pb_grpc
        import grpc

        audio = pb.AudioFormat(
            samplingRate=RATE,
            channels=pb.AudioFormat.Mono,
            format=pb.AudioFormat.AUD_FMT_S16,
        )

        def packets():
            size = RATE * 2 // 50  # 20 ms
            begun = time.monotonic()
            count = 0
            while True:
                start = count * size % len(self._pcm)
                yield pb.AudioPacket(format=audio, audio=self._pcm[start : start + size])
                self.sent += 1
                count += 1
                time.sleep(max(0.0, begun + count * 0.02 - time.monotonic()))

        stub = pb_grpc.EmulatorControllerStub(grpc.insecure_channel("localhost:8554"))
        last = ""
        while True:
            try:
                stub.injectAudio(packets())
            except grpc.RpcError as error:
                if error.details() != last:
                    last = error.details()
                    log(f"  audio injection: {error.code()} {last}")
            time.sleep(0.5)


class Phone:
    def _nodes(self):
        adb("shell", "uiautomator", "dump", "/sdcard/ui.xml")
        try:
            tree = ElementTree.fromstring(adb("shell", "cat", "/sdcard/ui.xml"))
        except ElementTree.ParseError:
            return []
        return list(tree.iter("node"))

    @staticmethod
    def _tap(node) -> None:
        left, top, right, bottom = map(int, re.findall(r"\d+", node.get("bounds")))
        adb("shell", "input", "tap", str((left + right) // 2), str((top + bottom) // 2))

    def texts(self) -> list[str]:
        return [n.get("text") or n.get("content-desc") or "" for n in self._nodes()]

    def wait_text(self, pattern: str, timeout: float = 60):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            nodes = self._nodes()
            for node in nodes:
                # The emulator is slow to start: other apps' "isn't
                # responding" dialogs would cover ours.
                if node.get("text") == "Wait":
                    self._tap(node)
            for node in nodes:
                text = f"{node.get('text')}\n{node.get('content-desc')}"
                if re.search(pattern, text, re.MULTILINE):
                    return node
            pump(1)
        raise AssertionError(f"the phone never showed {pattern!r}; it shows {self.texts()}")

    def tap(self, pattern: str) -> None:
        self._tap(self.wait_text(pattern))
        pump(1)

    def slide(self, to_end: bool) -> None:
        """Move the only slider on screen to one of its ends."""
        self.wait_text("Microphone volume")
        slider = next(n for n in self._nodes() if n.get("class") == "android.widget.SeekBar")
        left, top, right, bottom = map(int, re.findall(r"\d+", slider.get("bounds")))
        # The node is only as big as the handle, so drag it. The slider stops
        # at its end, a little before the edge of the screen.
        width = int(re.findall(r"(\d+)x\d+", adb("shell", "wm", "size"))[-1])
        y = str((top + bottom) // 2)
        end = str(width - 40 if to_end else 40)
        adb("shell", "input", "swipe", str((left + right) // 2), y, end, y, "600")
        pump(2)

    def submit(self, index: int, value: str) -> None:
        """Type into a field and press the keyboard's action key."""
        fields = [n for n in self._nodes() if n.get("class") == "android.widget.EditText"]
        self._tap(fields[index])
        pump(1)
        adb("shell", "input", "text", value)
        adb("shell", "input", "keyevent", "KEYCODE_ENTER")
        pump(1)


def pump(seconds: float) -> None:
    """Let the desktop window work while waiting."""
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        QApplication.processEvents()
        time.sleep(0.01)


def beeps_in(pcm: bytes) -> int:
    """Number of 50 ms slices of ``pcm`` that are clearly the beep."""
    size = RATE // 20
    samples = np.frombuffer(pcm[: len(pcm) // 2 * 2], np.int16).astype(float)
    found = 0
    for start in range(0, len(samples) - size + 1, size):
        piece = samples[start : start + size]
        if np.abs(piece).max() > 300:
            peak = np.argmax(np.abs(np.fft.rfft(piece))) * RATE / size
            found += abs(peak - BEEP_HZ) <= 20
    return found


def record(seconds: float) -> bytes:
    """What an app using the virtual microphone hears."""
    with tempfile.TemporaryFile() as file:
        recorder = subprocess.Popen(
            ["parec", "--device=OpenMic_Microphone", f"--rate={RATE}", "--channels=1",
             "--format=s16le", "--latency-msec=20"],
            stdout=file, stderr=subprocess.DEVNULL,
        )
        pump(seconds)
        recorder.terminate()
        recorder.wait()
        file.seek(0)
        return file.read()


def loudness() -> float:
    """Peak of the beeps on the virtual microphone, ignoring stray samples."""
    return float(np.percentile(np.abs(np.frombuffer(record(3), np.int16).astype(float)), 95))


def wait_for_beeps(timeout: float) -> None:
    started = time.monotonic()
    while time.monotonic() - started < timeout:
        if beeps_in(record(2)) >= 5:
            log(f"  heard after {time.monotonic() - started:.0f} s")
            return
    raise AssertionError(f"no beeps on the virtual microphone in {timeout:.0f} s")


def stay_audible(seconds: float) -> None:
    """Every 5 s stretch must contain beeps."""
    deadline = time.monotonic() + seconds
    fewest = 10**9
    while time.monotonic() < deadline:
        count = beeps_in(record(5))
        fewest = min(fewest, count)
        assert count >= 10, f"the microphone went quiet ({count} slices of beep in 5 s)"
    log(f"  never quiet (worst 5 s: {fewest} of about 50 slices)")


def print_contact_sheet() -> None:
    """All screenshots side by side, in the log, for reading without a download."""
    height = 640
    images = [QImage(str(path)) for path in sorted(OUT.glob("*.png"))]
    images = [i.scaledToHeight(height, Qt.SmoothTransformation) for i in images if not i.isNull()]
    sheet = QImage(sum(i.width() + 8 for i in images), height, QImage.Format_RGB32)
    sheet.fill(Qt.gray)
    painter = QPainter(sheet)
    x = 0
    for image in images:
        painter.drawImage(x, 0, image)
        x += image.width() + 8
    painter.end()
    buffer = QBuffer()
    buffer.open(QIODevice.WriteOnly)
    sheet.save(buffer, "JPG", 80)
    encoded = base64.b64encode(buffer.data().data()).decode()
    for start in range(0, len(encoded), 4000):
        print("SHEET " + encoded[start : start + 4000])


def main() -> None:
    home = Path(tempfile.mkdtemp())
    os.environ["HOME"] = str(home)  # keep away from real settings and pairings
    import main as desktop

    app = QApplication([])
    app.setStyle("Fusion")
    window = desktop.MainWindow()
    window._noise_suppression_checkbox.setChecked(False)
    window.show()
    phone = Phone()
    shots = 0

    def screenshot(name: str) -> None:
        nonlocal shots
        shots += 1
        (OUT / f"{shots}-{name}-phone.png").write_bytes(
            adb("exec-out", "screencap", "-p", binary=True)
        )
        pump(0.2)
        window.grab().save(str(OUT / f"{shots}-{name}-desktop.png"))

    beeper = Beeper(home)
    try:
        log("Opening the app and pairing")
        adb("shell", "am", "start", "-W", "-n", f"{PACKAGE}/.MainActivity")
        phone.wait_text("Microphone off", 120)
        screenshot("start")
        window._mic_button.click()
        assert window._error == "", window._error
        phone.tap("Type the address instead")
        phone.submit(0, "10.0.2.2")  # the host, seen from the emulator
        phone.wait_text("Confirm the PIN")
        pump(1)
        assert any(window._pin in text for text in phone.texts()), "the PINs differ"
        screenshot("pairing")
        phone.tap("^Confirm$")
        phone.wait_text("On air")
        # Only now: the emulator drops sound sent before something records.
        beeper.start()
        pump(3)
        log(f"  desktop says: {window._status_label.text()}")
        log(f"  {beeper.sent} packets injected, level {window._bridge.level:.3f}, "
            f"{window._bridge.stats()}")
        wait_for_beeps(30)
        screenshot("on-air")

        log("Muting on the phone")
        phone.tap("^Mute$")
        phone.wait_text("^Muted$")
        pump(2)
        assert beeps_in(record(4)) == 0, "still audible while muted"
        screenshot("muted")
        phone.tap("^Unmute$")
        wait_for_beeps(15)

        log("Microphone volume")
        usual = loudness()
        phone.slide(to_end=False)
        phone.wait_text("^20%$")
        quiet = loudness()
        phone.slide(to_end=True)
        phone.wait_text("^200%$")
        loud = loudness()
        log(f"  20%: {quiet:.0f}, 100%: {usual:.0f}, 200%: {loud:.0f}")
        assert quiet < usual * 0.5, "lowering the volume did nothing"
        assert loud > usual * 1.3, "raising the volume did nothing"
        screenshot("volume")

        log("Screen off")
        adb("shell", "input", "keyevent", "KEYCODE_SLEEP")
        stay_audible(45)

        log("Computer's microphone turned off for 20 s and on again, screen still off")
        window._mic_button.click()
        pump(20)
        window._mic_button.click()
        wait_for_beeps(40)

        log("No network for 75 s, longer than the desktop remembers the phone")
        for radio in ("wifi", "data"):
            adb("shell", "svc", radio, "disable")
        pump(75)
        for radio in ("wifi", "data"):
            adb("shell", "svc", radio, "enable")
        wait_for_beeps(90)

        log("An alarm rings on the phone")
        adb("shell", "input", "keyevent", "KEYCODE_WAKEUP")
        adb("shell", "wm", "dismiss-keyguard")
        print(adb("shell", "am", "start", "-a", "android.intent.action.SET_TIMER",
                  "--ei", "android.intent.extra.alarm.LENGTH", "3",
                  "--ez", "android.intent.extra.alarm.SKIP_UI", "true"))
        pump(5)
        focus = adb("shell", "dumpsys", "audio")
        log("  audio focus: " + " | ".join(re.findall(r"pack: (\S+)", focus)[:4]))
        screenshot("alarm")
        stay_audible(20)
        adb("shell", "am", "start", "-W", "-n", f"{PACKAGE}/.MainActivity")

        log(f"Left alone for {SOAK_MINUTES:g} min")
        stay_audible(SOAK_MINUTES * 60)
        stats = window._bridge.stats()
        log(f"  {stats}")
        screenshot("end")
        log("Everything works")
    except Exception:
        screenshot("failure")
        log(f"  {beeper.sent} packets injected, level {window._bridge.level:.3f}")
        recording = adb("shell", "dumpsys", "audio")
        start = recording.find("RecordActivityMonitor")
        print("DIAG", recording[start : start + 2500])
        for line in adb("logcat", "-d").splitlines():
            if re.search(r"AudioRecord|audio_hw|AudioFlinger|ranchu|openmic|flutter", line):
                print("LOGCAT", line[:300])
        raise
    finally:
        (OUT / "logcat.txt").write_text(adb("logcat", "-d", "-t", "3000"))
        window._shut_down()
        print_contact_sheet()


if __name__ == "__main__":
    main()

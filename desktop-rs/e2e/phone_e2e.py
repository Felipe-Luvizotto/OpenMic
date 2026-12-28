"""The real mobile app, on an emulated phone, talking to the real desktop app.

Beeps are played into the phone's microphone; every check listens for them on
the virtual microphone other apps would use. Needs a booted emulator
started with ``-grpc 8554``, the APK installed, and a screen (Xvfb is fine) —
see phone-test.yml.

    python e2e/phone_e2e.py DESKTOP_PROGRAM OUTPUT_DIR UPDATES_DIR

UPDATES_DIR holds what the phone finds when it looks for a new version.
"""

import base64
import functools
import http.server
import io
import json
import os
import re
import socket
import subprocess
import sys
import tempfile
import threading
import time
import xml.etree.ElementTree as ElementTree
from pathlib import Path

import numpy as np
from PIL import Image

RATE = 48000
BEEP_HZ = 440
MUSIC_HZ = 1000
PACKAGE = "dev.openmic.openmic_mobile"
PROGRAM = sys.argv[1]
OUT = Path(sys.argv[2])
UPDATES = Path(sys.argv[3])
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

    @staticmethod
    def hear_phone(seconds: float) -> bytes:
        """What comes out of the phone's speaker."""
        import emulator_controller_pb2 as pb
        import emulator_controller_pb2_grpc as pb_grpc
        import grpc

        audio = pb.AudioFormat(
            samplingRate=RATE, channels=pb.AudioFormat.Mono, format=pb.AudioFormat.AUD_FMT_S16,
        )
        stub = pb_grpc.EmulatorControllerStub(grpc.insecure_channel("localhost:8554"))
        heard = b""
        try:
            for packet in stub.streamAudio(audio, timeout=seconds):
                heard += packet.audio
        except grpc.RpcError as error:
            if error.code() != grpc.StatusCode.DEADLINE_EXCEEDED:
                log(f"  listening to the phone: {error.code()} {error.details()}")
        return heard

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
            time.sleep(1)
        raise AssertionError(f"the phone never showed {pattern!r}; it shows {self.texts()}")

    def tap(self, pattern: str) -> None:
        self._tap(self.wait_text(pattern))
        time.sleep(1)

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
        time.sleep(2)

    def submit(self, index: int, value: str) -> None:
        """Type into a field and press the keyboard's action key."""
        def field():
            return [n for n in self._nodes() if n.get("class") == "android.widget.EditText"][index]

        self._tap(field())
        time.sleep(1)
        adb("shell", "input", "text", value)
        # A busy emulator takes seconds for every letter.
        deadline = time.monotonic() + 60
        while value not in f"{field().get('text')}\n{field().get('content-desc')}":
            assert time.monotonic() < deadline, f"typed {value}, but the field has {field().get('text')!r}"
            time.sleep(1)
        adb("shell", "input", "keyevent", "KEYCODE_ENTER")
        time.sleep(1)


class Desktop:
    """The desktop app. Its microphone is on for as long as it is open."""

    def __init__(self, home: Path):
        settings = home / ".config" / "openmic" / "settings.json"
        settings.parent.mkdir(parents=True)
        # Noise reduction would remove the beeps, rightly.
        settings.write_text(json.dumps({"active": True, "noise_suppression": False}))
        self._env = dict(os.environ, HOME=str(home))
        self._app = None

    def open(self) -> None:
        self._app = subprocess.Popen([PROGRAM], env=self._env)
        time.sleep(3)
        self.check()

    def check(self) -> None:
        assert self._app.poll() is None, f"the desktop app closed: {self._app.returncode}"

    def close(self) -> None:
        self._app.terminate()
        assert self._app.wait(15) == 0, "the desktop app did not close cleanly"
        modules = subprocess.check_output(["pactl", "list", "short", "modules"], text=True)
        assert "OpenMic" not in modules, "the virtual microphone was left behind"

    def command(self, name: str) -> None:
        subprocess.run([PROGRAM, name], env=self._env, check=True, timeout=10)

    def kill(self) -> None:
        if self._app is not None:
            self._app.kill()

    def screenshot(self, path: Path) -> None:
        subprocess.run(["import", "-window", "root", str(path)], check=True)

    def memory(self) -> str:
        lines = Path(f"/proc/{self._app.pid}/smaps_rollup").read_text().splitlines()
        sizes = {line.split(":")[0]: int(line.split()[1]) for line in lines[1:]}
        private = sizes["Private_Clean"] + sizes["Private_Dirty"]
        return f"{private / 1024:.0f} MB private, {sizes['Rss'] / 1024:.0f} MB in all"


def beep_slices(pcm: bytes, pitch: int = BEEP_HZ) -> list[np.ndarray]:
    """The 50 ms slices of ``pcm`` that are clearly at that pitch."""
    size = RATE // 20
    samples = np.frombuffer(pcm[: len(pcm) // 2 * 2], np.int16).astype(float)
    found = []
    for start in range(0, len(samples) - size + 1, size):
        piece = samples[start : start + size]
        if np.abs(piece).max() > 300:
            peak = np.argmax(np.abs(np.fft.rfft(piece))) * RATE / size
            if abs(peak - pitch) <= 20:
                found.append(piece)
    return found


def beeps_in(pcm: bytes) -> int:
    return len(beep_slices(pcm))


def record(seconds: float, device: str = "OpenMic_Microphone") -> bytes:
    """What an app using that recording device hears."""
    with tempfile.TemporaryFile() as file:
        recorder = subprocess.Popen(
            ["parec", f"--device={device}", f"--rate={RATE}", "--channels=1",
             "--format=s16le", "--latency-msec=20"],
            stdout=file, stderr=subprocess.DEVNULL,
        )
        time.sleep(seconds)
        recorder.terminate()
        recorder.wait()
        file.seek(0)
        return file.read()


def loudness() -> float:
    """How high the beeps on the virtual microphone reach.

    A busy emulator puts silence between the sound it is late with, so only
    the beeps count; and only the best of them, as silence may cut into some.
    """
    slices = beep_slices(record(5))
    assert slices, "no beeps to measure"
    return float(np.percentile([np.percentile(np.abs(piece), 99) for piece in slices], 75))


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


class Music:
    """A program on the computer that has been playing all along."""

    def __enter__(self):
        t = np.arange(RATE) / RATE
        second = (8000 * np.sin(2 * np.pi * MUSIC_HZ * t)).astype(np.int16).tobytes()
        self._player = subprocess.Popen(
            ["pacat", "--raw", f"--rate={RATE}", "--channels=1", "--format=s16le"], stdin=subprocess.PIPE,
        )

        def feed():
            try:
                while True:
                    self._player.stdin.write(second)
            except OSError:
                pass

        threading.Thread(target=feed, daemon=True).start()

    def __exit__(self, *_):
        self._player.kill()


def music_share(pcm: bytes) -> float:
    """How much of ``pcm`` is the music, from 0 to 1."""
    return len(beep_slices(pcm, MUSIC_HZ)) / max(1, len(pcm) // 2 // (RATE // 20))


def wait_for_music(phone: Phone, seconds: float) -> None:
    started = time.monotonic()
    while time.monotonic() - started < seconds:
        if music_share(Beeper.hear_phone(3)) > 0.5:
            log(f"  heard on the phone after {time.monotonic() - started:.0f} s")
            return
    print(adb("shell", "dumpsys", "media.audio_flinger")[:6000])
    raise AssertionError(f"the computer's sound never came out of the phone; it shows {phone.texts()}")


def listen_to_the_computer(phone: Phone, screenshot) -> None:
    def default_speakers() -> str:
        return subprocess.check_output(["pactl", "get-default-sink"], text=True).strip()

    def here() -> float:
        return music_share(record(2, "Speakers.monitor"))

    with Music():
        time.sleep(1)
        assert here() > 0.5, "the music should be playing on the computer"
        phone.tap("Listen to the computer")
        wait_for_music(phone, 40)
        phone.wait_text("Use headphones")
        screenshot("listening")
        assert here() == 0, "still playing on the computer"
        wait_for_beeps(15)  # the microphone goes on

        adb("shell", "input", "keyevent", "KEYCODE_SLEEP")
        time.sleep(5)
        share = music_share(Beeper.hear_phone(15))
        log(f"  {share:.0%} of 15 s with the screen off")
        assert share > 0.7, "the computer's sound breaks up"
        adb("shell", "input", "keyevent", "KEYCODE_WAKEUP")
        adb("shell", "wm", "dismiss-keyguard")

        phone.tap("Listen to the computer")
        time.sleep(3)
        assert default_speakers() == "Speakers", default_speakers()
        assert here() > 0.5, "the music did not come back to the computer"
        assert music_share(Beeper.hear_phone(3)) < 0.1, "still playing on the phone"
        wait_for_beeps(15)


def serve_updates() -> None:
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(UPDATES))
    server = http.server.ThreadingHTTPServer(("0.0.0.0", 8000), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()


def installed_version() -> str:
    return re.search(r"versionCode=(\d+)", adb("shell", "dumpsys", "package", PACKAGE)).group(1)


def allow_this_source(phone: Phone, label) -> None:
    """Turns the switch on, never back off, and leaves that screen."""
    def is_on() -> bool:
        return any(n.get("checkable") == "true" and n.get("checked") == "true" for n in phone._nodes())

    if not is_on():
        phone._tap(label)
        time.sleep(2)
    if is_on():
        adb("shell", "input", "keyevent", "KEYCODE_BACK")


def update_from_inside(phone: Phone, screenshot) -> None:
    """Taps the app's own button, which finds the update and starts it, and answers whatever Android asks."""
    old, new = installed_version(), (UPDATES / "version.txt").read_text().strip()
    assert old != new, "nothing to update to"
    # Its notification would cover part of the screen.
    adb("shell", "am", "force-stop", "com.google.android.deskclock")
    phone.tap("^Check for updates$")
    phone.wait_text("Updates from inside the app")
    phone.tap("^OK$")
    asked = []
    deadline = time.monotonic() + 180
    while installed_version() != new:
        assert time.monotonic() < deadline, f"still version {old}; Android asked {asked}, now {phone.texts()}"
        for node in phone._nodes():
            text = node.get("text") or ""
            assert "It did not work" not in f"{text}{node.get('content-desc')}", "the update failed"
            # Whether this app may install, and then whether to go ahead.
            if text in ("Settings", "Allow from this source", "Update", "Install"):
                screenshot(f"update-{len(asked)}")
                if text == "Allow from this source":
                    allow_this_source(phone, node)
                else:
                    phone._tap(node)
                asked.append(text)
                time.sleep(2)
                break
        time.sleep(1)
    closed = "REQUEST_INSTALL_PACKAGES changed" in adb("logcat", "-d", "-s", "ActivityManager:I")
    log(f"  Android closed the app when it was allowed: {closed}")
    log(f"  from version {old} to {new}; Android asked: {asked or 'nothing'}")


def print_contact_sheet() -> None:
    """All screenshots side by side, in the log, for reading without a download."""
    height = 640
    images = [Image.open(path).convert("RGB") for path in sorted(OUT.glob("*.png"))]
    images = [image.resize((image.width * height // image.height, height)) for image in images]
    sheet = Image.new("RGB", (sum(image.width + 8 for image in images), height), "gray")
    x = 0
    for image in images:
        sheet.paste(image, (x, 0))
        x += image.width + 8
    jpeg = io.BytesIO()
    sheet.save(jpeg, "JPEG", quality=80)
    encoded = base64.b64encode(jpeg.getvalue()).decode()
    for start in range(0, len(encoded), 4000):
        print("SHEET " + encoded[start : start + 4000])


def main() -> None:
    home = Path(tempfile.mkdtemp())  # keep away from real settings and pairings
    desktop = Desktop(home)
    phone = Phone()
    shots = 0

    def screenshot(name: str) -> None:
        nonlocal shots
        shots += 1
        (OUT / f"{shots}-{name}-phone.png").write_bytes(
            adb("exec-out", "screencap", "-p", binary=True)
        )
        time.sleep(0.2)
        desktop.screenshot(OUT / f"{shots}-{name}-desktop.png")

    beeper = Beeper(home)
    try:
        log("Opening the app and pairing")
        adb("shell", "am", "start", "-W", "-n", f"{PACKAGE}/.MainActivity")
        # Installed as a person would: nothing is allowed until asked.
        phone._tap(phone.wait_text("^Allow$", 120))
        # Why it wants to install apps, before Android asks.
        phone.wait_text("Updates from inside the app")
        screenshot("why")
        phone.tap("^Not now$")
        phone.wait_text("Microphone off")
        desktop.open()
        screenshot("start")
        phone.tap("Type the address instead")
        phone.submit(0, "10.0.2.2")  # the host, seen from the emulator
        phone.tap("^While using the app$")
        phone.wait_text("Confirm the PIN")
        time.sleep(1)
        screenshot("pairing")
        phone.tap("^Confirm$")
        phone.wait_text("On air")
        # Only now: the emulator drops sound sent before something records.
        beeper.start()
        time.sleep(3)
        log(f"  {beeper.sent} packets injected; desktop uses {desktop.memory()}")
        wait_for_beeps(30)
        screenshot("on-air")

        log("Muting on the phone")
        phone.tap("^Mute$")
        phone.wait_text("^Muted$")
        time.sleep(2)
        assert beeps_in(record(4)) == 0, "still audible while muted"
        screenshot("muted")
        phone.tap("^Unmute$")
        wait_for_beeps(15)

        log("Muting from the computer")
        desktop.command("mute")
        phone.wait_text("^Muted$", 10)
        time.sleep(1)
        assert beeps_in(record(3)) == 0, "still audible while muted from the computer"
        screenshot("muted-by-computer")
        phone.tap("^Unmute$")
        wait_for_beeps(15)
        desktop.command("mute")  # so it knows it was unmuted on the phone
        phone.wait_text("^Muted$", 10)
        desktop.command("mute")
        phone.wait_text("On air", 10)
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

        log("The computer's sound on the phone")
        listen_to_the_computer(phone, screenshot)

        log("Screen off")
        adb("shell", "input", "keyevent", "KEYCODE_SLEEP")
        stay_audible(45)

        log("Desktop app closed for 20 s and opened again, screen still off")
        desktop.close()
        time.sleep(20)
        desktop.open()
        wait_for_beeps(40)

        log("No network for 75 s, longer than the desktop remembers the phone")
        for radio in ("wifi", "data"):
            adb("shell", "svc", radio, "disable")
        time.sleep(75)
        for radio in ("wifi", "data"):
            adb("shell", "svc", radio, "enable")
        wait_for_beeps(90)

        log("An alarm rings on the phone")
        adb("shell", "input", "keyevent", "KEYCODE_WAKEUP")
        adb("shell", "wm", "dismiss-keyguard")
        print(adb("shell", "am", "start", "-a", "android.intent.action.SET_TIMER",
                  "--ei", "android.intent.extra.alarm.LENGTH", "3",
                  "--ez", "android.intent.extra.alarm.SKIP_UI", "true"))
        time.sleep(5)
        focus = adb("shell", "dumpsys", "audio")
        log("  audio focus: " + " | ".join(re.findall(r"pack: (\S+)", focus)[:4]))
        screenshot("alarm")
        stay_audible(20)
        adb("shell", "am", "start", "-W", "-n", f"{PACKAGE}/.MainActivity")

        log(f"Left alone for {SOAK_MINUTES:g} min")
        stay_audible(SOAK_MINUTES * 60)
        desktop.check()
        log(f"  desktop uses {desktop.memory()}")
        screenshot("end")

        log("Updating the phone app from inside")
        phone.tap("^Disconnect$")
        phone.tap("^Check for updates$")
        phone.wait_text("Could not check. You have version 2")
        screenshot("no-answer")
        serve_updates()
        update_from_inside(phone, screenshot)
        time.sleep(3)
        adb("shell", "am", "start", "-W", "-n", f"{PACKAGE}/.MainActivity")
        phone.wait_text("Microphone off")
        phone.wait_text("You have the latest version .3.")
        phone.tap("^Check for updates$")
        time.sleep(3)
        phone.wait_text("You have the latest version .3.")
        screenshot("latest")
        phone.tap("Type the address instead")
        phone.submit(0, "10.0.2.2")
        phone.wait_text("On air")  # without pairing or asking anything again
        wait_for_beeps(30)
        screenshot("updated")

        log("Connecting by itself")
        phone.tap("^Disconnect$")
        phone.tap(re.escape(socket.gethostname().split(".")[0]))
        phone.wait_text("On air")
        phone.tap("Listen to the computer")
        phone.wait_text("Use headphones")
        adb("shell", "am", "force-stop", PACKAGE)
        time.sleep(3)
        adb("shell", "am", "start", "-W", "-n", f"{PACKAGE}/.MainActivity")
        phone.wait_text("On air")  # nothing was tapped
        phone.wait_text("Use headphones")
        wait_for_beeps(30)
        screenshot("by-itself")
        phone.tap("^Disconnect$")
        time.sleep(8)
        assert "On air" not in phone.texts(), "connected again after disconnecting"
        desktop.close()
        log("Everything works")
    except Exception:
        screenshot("failure")
        log(f"  {beeper.sent} packets injected")
        recording = adb("shell", "dumpsys", "audio")
        start = recording.find("RecordActivityMonitor")
        print("DIAG", recording[start : start + 2500])
        for line in adb("logcat", "-d").splitlines():
            if re.search(r"AudioRecord|audio_hw|AudioFlinger|ranchu|openmic|flutter", line):
                print("LOGCAT", line[:300])
        raise
    finally:
        (OUT / "logcat.txt").write_text(adb("logcat", "-d", "-t", "3000"))
        desktop.kill()
        print_contact_sheet()


if __name__ == "__main__":
    main()

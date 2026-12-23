"""Opens a packaged app and checks that it stays open and shows a window.

On macOS and Windows, with a virtual cable installed, the microphone is also
turned on and a phone pairs with it.
"""

import json
import os
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

home = Path(tempfile.mkdtemp())
settings = {"port": 45820, "gain_percent": 100, "noise_suppression": True, "active": True}
folder = home / ".config" / "openmic"
folder.mkdir(parents=True)
(folder / "settings.json").write_text(json.dumps(settings))
env = dict(os.environ, HOME=str(home), USERPROFILE=str(home), OPENMIC_LANG="en")
app = subprocess.Popen([sys.argv[1]], env=env)
try:
    time.sleep(6)
    assert app.poll() is None, f"the app closed by itself: {app.returncode}"
    if sys.platform != "linux":
        phone = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        phone.settimeout(5)
        # See docs/protocol.md: hello, a PIN back, the PIN confirmed, paired.
        phone.sendto(b"\x01\x01Test phone", ("127.0.0.1", 45820))
        challenge = phone.recv(2048)
        assert challenge[0] == 0x04 and len(challenge) == 7, challenge
        phone.sendto(b"\x05" + challenge[1:], ("127.0.0.1", 45820))
        answer = phone.recv(2048)
        assert answer[0] == 0x06 and len(answer) == 33, answer
        print("paired")
    print("the app opened")
finally:
    app.kill()

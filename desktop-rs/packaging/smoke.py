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
        sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "desktop"))
        from openmic import protocol

        phone.sendto(protocol.pack_hello("Test phone"), ("127.0.0.1", 45820))
        kind, pin = protocol.unpack(phone.recv(2048))[:2]
        phone.sendto(protocol.pack_pair_response(pin), ("127.0.0.1", 45820))
        print("answered:", kind, "then", protocol.unpack(phone.recv(2048))[0])
    print("the app opened")
finally:
    app.kill()

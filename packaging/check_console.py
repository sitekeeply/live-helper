"""Check the installed service over HTTP while first-run provisioning is in progress."""

import json
import os
import time
from urllib.request import urlopen

for attempt in range(45):
    try:
        with urlopen("http://127.0.0.1:7860/api/status", timeout=4) as response:
            status = json.load(response)
        break
    except OSError:
        if attempt == 44:
            raise
        time.sleep(1)

assert status["version"] == os.environ["TTS_WB_RELEASE_VERSION"], status
assert [e["id"] for e in status["engines"]] == ["cosyvoice", "gpt-sovits"], status
assert status["install"] and not status["install"]["failed"], status
with urlopen("http://127.0.0.1:7860/", timeout=5) as response:
    assert "音色工作台".encode() in response.read()
with urlopen("http://127.0.0.1:7860/i18n.js", timeout=5) as response:
    assert response.headers.get_content_type() == "text/javascript"
    assert b"Voice Workbench" in response.read()
print("Installed service is available and default engines are being installed.")

"""Public WAV links and a third engine, over a real socket and worker process."""

import contextlib
import json
import os
import socket
import subprocess
import sys
import time
import unittest
from pathlib import Path
from urllib import error, parse, request

from smoke import BIN, put, service_directory

ADAPTER = """
import json, sys, wave
from pathlib import Path
print('{"loaded":true}', flush=True)
for line in sys.stdin:
    job = json.loads(line)
    Path(sys.argv[1]).write_text(json.dumps(job), encoding="utf-8")
    with wave.open(job["out"], "wb") as f:
        f.setparams((1, 2, 16000, 0, "NONE", "NONE"))
        f.writeframes(b"ab"*500)
    print('{"ok":true}', flush=True)
"""


class VoiceLinks(unittest.TestCase):
    def setUp(self):
        stack = contextlib.ExitStack()
        self.addCleanup(stack.close)
        self.root = Path(stack.enter_context(service_directory()))
        self.job = self.root / "received.json"
        script = put(self.root, "adapter demo.py", ADAPTER)
        config = [
            {
                "id": "reader",
                "name": "Reader 语音",
                "command": [sys.executable, "-u", str(script), str(self.job)],
            }
        ]
        self.config = put(self.root, "engines.json", json.dumps(config))
        put(self.root, "data/settings.json", '{"preload_cosy":false,"preload_gpt":false}')
        self.start()
        self.voice = self.api(
            "/api/voices",
            {
                "engine": "reader",
                "name": "早报",
                "speed": 1.25,
                "instruct": "早间新闻",
                "temperature": 0.65,
                "top_p": 0.7,
                "repetition_penalty": 1.2,
            },
        )
        self.path = "/api/voices/" + self.voice["id"]
        self.links = self.path + "/links"

    def start(self):
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            self.base = "http://127.0.0.1:" + str(sock.getsockname()[1])
        env = dict(os.environ, TTS_WB_HOME=str(self.root), TTS_WB_ENGINES=str(self.config))
        self.process = subprocess.Popen(
            [BIN, "--host", "127.0.0.1", "--port", self.base.rsplit(":", 1)[1]],
            env=env,
            cwd=self.root,
            stdout=subprocess.DEVNULL,
        )
        self.addCleanup(self.stop)
        for _ in range(100):
            try:
                status = self.api("/api/status")
                break
            except error.URLError:
                time.sleep(0.05)
        else:
            self.fail("Server did not start")
        self.assertEqual(
            status["engines"][-1],
            {"id": "reader", "name": "Reader 语音", "requires_reference": False, "status": "未加载"},
        )
        self.assertNotIn(str(self.root), json.dumps(status))

    def stop(self):
        if self.process.poll() is None:
            self.process.terminate()
            self.process.wait(timeout=10)

    def api(self, path, body=None, *, method=None, code=200, wav=False, origin=None):
        headers = {}
        if body is not None:
            body = json.dumps(body).encode()
            headers["Content-Type"] = "application/json"
        if origin:
            headers["Origin"] = origin
        req = request.Request(self.base + path, data=body, method=method, headers=headers)
        try:
            response = request.urlopen(req, timeout=8)
        except error.HTTPError as exc:
            response = exc
        with response:
            data = response.read()
            self.assertEqual(response.status, code, data[:80])
            if code != 200:
                return
            self.assertEqual(response.headers["Cache-Control"], "no-store")
            if wav:
                self.assertEqual(response.headers.get_content_type(), "audio/wav")
                self.assertTrue(data.startswith(b"RIFF"))
                return
            return json.loads(data)

    def test_snapshot_wav_restart_and_revocation(self):
        link = self.api(self.links, {})
        self.assertIsNone(link["expires_at"])
        url = link["url"]
        key = parse.parse_qs(parse.urlparse(url).query)["apikey"][0]
        self.assertGreaterEqual(len(key), 32)
        self.assertNotIn(key, (self.root / "data/links.json").read_text(encoding="utf-8"))
        self.assertNotIn("key_hash", json.dumps(self.api(self.links)))
        self.assertNotIn(key, json.dumps(self.api(self.links)))
        self.api("/api/voices", dict(self.voice, speed=0.95, instruct="换一种语气"))
        self.stop()
        self.start()
        text = "你好，A+B & C"
        self.api(url + "&text=" + parse.quote(text), wav=True)
        job = json.loads(self.job.read_text(encoding="utf-8"))
        self.assertEqual(job["text"], text)
        self.assertIsNone(job["ref"])
        for field in ("speed", "instruct", "temperature", "top_p", "repetition_penalty"):
            self.assertEqual(job[field], self.voice[field])
        self.assertFalse(Path(job["out"]).exists())
        self.api(url, {"text": "二次调用"}, wav=True)
        self.assertEqual(self.api("/api/history"), [])
        self.assertFalse(list((self.root / "data/outputs").glob("*.wav")))
        other = self.api(self.links, {"ttl_seconds": 3600})
        self.api(self.links + "/" + link["id"], method="DELETE")
        self.api(url, {"text": "已撤销"}, code=401)
        self.api(other["url"], {"text": "新参数"}, wav=True)
        self.assertEqual(json.loads(self.job.read_text())["speed"], 0.95)
        self.api(self.path, method="DELETE")
        self.api("/api/voices", self.voice)
        self.api(other["url"], {"text": "已删除"}, code=401)
        self.assertEqual(self.api(self.links), [])

    def test_reject_invalid_expired_and_overridden(self):
        self.api("/api/voices", dict(self.voice, engine="unconfigured"), code=400)
        self.api(self.links, {}, origin="https://other.example", code=403)
        self.api(self.links, {"ttl_seconds": 0}, code=400)
        self.api(self.links, {"ttl_seconds": -1}, code=400)
        self.api(self.links, {"expires": 42}, code=422)
        self.api("/api/voices/absent/links", {}, code=404)
        link = self.api(self.links, {"ttl_seconds": 2})
        url = link["url"]
        self.api(url.split("?")[0] + "?text=test", code=401)
        self.api(url + "1&text=test", code=401)
        self.api(url + "&text=ok&speed=1", code=400)
        self.api(url + "&text=ok", {"text": "override"}, code=400)
        self.api(url, {"text": "test", "voice_id": "opt1"}, code=422)
        self.api(url, {"text": " "}, code=400)
        self.api(url, {"text": "长" * 1001}, code=400)
        self.api(url + "&text=ok", method="HEAD", code=405)
        time.sleep(max(0, link["expires_at"] - time.time() + 0.1))
        self.api(url, {"text": "expired"}, code=401)
        self.assertTrue(self.api(self.links)[0]["expired"])
        self.assertFalse(self.job.exists())


if __name__ == "__main__":
    unittest.main()

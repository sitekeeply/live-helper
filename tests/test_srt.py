"""Opt-in loopback checks with FFmpeg's native SRT client and a synthetic voice."""
import array
import json
import os
import socket
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import patch
from urllib.parse import urlsplit

import test_obs


TONE = """
import json, math, struct, sys, wave
print('{"loaded":true}', flush=True)
for line in sys.stdin:
    job = json.loads(line)
    with wave.open(job["out"], "wb") as out:
        out.setparams((1, 2, 16000, 0, "NONE", "NONE"))
        out.writeframes(b"".join(struct.pack("<h", int(6000*math.sin(i*.2))) for i in range(16000*8)))
    print('{"ok":true}', flush=True)
"""


@unittest.skipUnless(os.name == "posix" and os.getenv("LIVE_HELPER_TEST_SRT") == "1",
                     "requires isolated Chromium, FFmpeg with SRT, ffprobe")
class SrtOutput(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        worker = self.root / "voice.py"
        worker.write_text(TONE, encoding="utf-8")
        config = self.root / "engines.json"
        config.write_text(json.dumps([dict(id="tone", name="Tone",
                                           command=[sys.executable, "-IBu", str(worker)])]), encoding="utf-8")
        self.service = test_obs.MediaSource()
        self.addCleanup(self.service.doCleanups)
        with patch.dict(os.environ, TTS_WB_ENGINES=str(config)):
            os.environ.pop("LIVE_HELPER_SRT_BIND", None)
            self.service.setUp()
        web = urlsplit(self.service.fixture.service.host)
        self.addr = (web.hostname, web.port)
        self.url = f"srt://{web.netloc}?mode=caller&latency=200000"
        self.api = self.service.api
        self.http = self.service.http
        layout = dict(width=640, height=360, x=50, y=60, size=128, fps=20, color="green")
        self.api("/pets/canvas", dict(revision=self.api("/pets")["revision"], canvas=layout))
        self.assertEqual(self.obs()["srt"]["url"], self.url)
        self.assertEqual(self.obs()["srt"]["status"], "off")

    def obs(self):
        return self.api("/assistant")["obs"]

    def wait_status(self, expected):
        deadline = time.monotonic() + 7
        while time.monotonic() < deadline:
            state = self.obs()
            if state["srt"]["status"] == expected:
                return state
            time.sleep(.06)
        self.fail(f"missing SRT state {expected}: {state}")

    def client(self, name, seconds):
        path = self.root / name
        player = subprocess.Popen([
            "ffmpeg", "-nostdin", "-v", "error", "-threads", "1", "-analyzeduration", "350000",
            "-probesize", "65536", "-f", "mpegts", "-i", self.url, "-t", str(seconds),
            "-map", "0:v:0", "-map", "0:a:0", "-c", "copy", "-f", "mpegts", str(path)
        ], stderr=subprocess.PIPE, stdout=subprocess.DEVNULL)
        self.addCleanup(player.communicate, timeout=5)
        self.addCleanup(player.kill)
        return player, path

    def complete(self, player, seconds):
        _, errors = player.communicate(timeout=seconds+6)
        self.assertEqual((player.returncode, errors), (0, b""))

    def test_srt_port_conflict_and_recovery_without_hls_restart(self):
        busy = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.addCleanup(busy.close)
        busy.bind(self.addr)
        self.service.power(True)
        self.service.wait_for_standby()
        self.assertTrue(self.wait_status("bind_failed")["encoding"])
        playlist = "/stream.m3u8?preview=1"
        before = self.http(playlist)[1]
        self.assertIn(b"stream/pet-", before)
        busy.close()
        self.wait_status("listening")
        after = self.http(playlist)[1]
        self.assertNotEqual(before, after)
        self.assertEqual(before.split(b"stream/pet-")[1].split(b"-")[0],
                         after.split(b"stream/pet-")[1].split(b"-")[0])
        self.assertFalse(self.obs()["connected"])

    def test_srt_speech_continuity_reconnect_and_power(self):
        voice = dict(engine="tone", name="fixture", speed=1, instruct="", temperature=.65,
                     top_p=.7, repetition_penalty=1.2)
        code, response = self.http("/api/voices", json.dumps(voice).encode())
        self.assertEqual(code, 200, response[:200])
        voice_id = json.loads(response)["id"]
        self.api("/preferences", dict(voice_id=voice_id, revision=self.api("/preferences")["revision"]))
        self.service.power(True)
        self.service.wait_for_standby()
        self.wait_status("listening")
        player, path = self.client("received.ts", 12)
        state = self.wait_status("connected")
        self.assertTrue(state["connected"] and state["srt"]["connected"])
        self.assertFalse(state["hls_connected"])
        # Wait past the next IDR before asking for the tone.
        time.sleep(1.4)
        self.api("/assistant/speak", dict(voice_id=voice_id, text="模拟播报"))
        self.assertEqual(self.http("/stream.m3u8?preview=1")[0], 200)
        self.complete(player, 12)
        self.assertFalse(self.wait_status("listening")["connected"])
        self.assertEqual(self.obs()["manual_speech"]["state"], "ended")
        streams = json.loads(subprocess.check_output([
            "ffprobe", "-v", "error", "-show_streams", "-of", "json", str(path)
        ]))["streams"]
        self.assertEqual([s["codec_name"] for s in streams], ["h264", "aac"])
        self.assertEqual(streams[1]["sample_rate"], "48000")
        packets = json.loads(subprocess.check_output([
            "ffprobe", "-v", "error", "-select_streams", "a:0", "-show_packets",
            "-show_entries", "packet=pts", "-of", "json", str(path)
        ]))["packets"]
        pts = [int(p["pts"]) for p in packets]
        self.assertGreater(len(pts), 500)
        self.assertEqual({b-a for a, b in zip(pts, pts[1:])}, {1920})
        def audible(file):
            raw = subprocess.check_output(["ffmpeg", "-v", "error", "-i", str(file),
                "-map", "0:a:0", "-ar", "48000", "-ac", "1", "-f", "s16le", "pipe:1"])
            samples = array.array("h", raw)
            return [i//960 for i in range(0, len(samples), 960)
                    if max(map(abs, samples[i:i+960])) > 2000]
        active = audible(path)
        self.assertTrue(396 <= len(active) <= 402, len(active))
        self.assertEqual(active, list(range(active[0], active[-1]+1)))
        print(f"SRT: {len(pts)} AAC packets, {len(active)} contiguous 20 ms tone windows")
        again, next_path = self.client("reconnect.ts", 2)
        self.wait_status("connected")
        self.complete(again, 2)
        self.assertFalse(audible(next_path))
        self.service.power(False)
        self.assertFalse(self.wait_status("off")["connected"])
        self.assertEqual(self.http("/stream.m3u8")[0], 503)
        self.assertEqual(len(self.api("/assistant")["rows"]), 1)

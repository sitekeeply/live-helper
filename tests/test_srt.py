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

    def wait_status(self, expected, view="landscape"):
        deadline = time.monotonic() + 7
        while time.monotonic() < deadline:
            state = self.obs()
            if state[view]["srt"]["status"] == expected:
                return state
            time.sleep(.06)
        self.fail(f"missing SRT state {expected}: {state}")

    def client(self, name, seconds, url=None):
        path = self.root / name
        player = subprocess.Popen([
            "ffmpeg", "-nostdin", "-v", "error", "-threads", "1", "-analyzeduration", "350000",
            "-probesize", "65536", "-f", "mpegts", "-i", url or self.url, "-t", str(seconds),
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

    def save_voice(self):
        voice = dict(engine="tone", name="fixture", speed=1, instruct="", temperature=.65,
                     top_p=.7, repetition_penalty=1.2)
        code, response = self.http("/api/voices", json.dumps(voice).encode())
        self.assertEqual(code, 200, response[:200])
        voice_id = json.loads(response)["id"]
        self.api("/preferences", dict(voice_id=voice_id, revision=self.api("/preferences")["revision"]))
        return voice_id

    def audible(self, file):
        raw = subprocess.check_output(["ffmpeg", "-v", "error", "-i", str(file),
            "-map", "0:a:0", "-ar", "48000", "-ac", "1", "-f", "s16le", "pipe:1"])
        samples = array.array("h", raw)
        return [i//960 for i in range(0, len(samples), 960)
                if max(map(abs, samples[i:i+960])) > 2000]

    def test_srt_speech_continuity_reconnect_and_power(self):
        voice_id = self.save_voice()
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
        self.check_media(path, (640, 360))
        again, next_path = self.client("reconnect.ts", 2)
        self.wait_status("connected")
        self.complete(again, 2)
        self.assertFalse(self.audible(next_path))
        self.service.power(False)
        self.assertFalse(self.wait_status("off")["connected"])
        self.assertEqual(self.http("/stream.m3u8")[0], 503)
        self.assertEqual(len(self.api("/assistant")["rows"]), 1)

    def check_media(self, path, size):
        streams = json.loads(subprocess.check_output([
            "ffprobe", "-v", "error", "-show_streams", "-of", "json", str(path)
        ]))["streams"]
        self.assertEqual((streams[0]["width"], streams[0]["height"]), size)
        self.assertEqual([s["codec_name"] for s in streams], ["h264", "aac"])
        self.assertEqual(streams[1]["sample_rate"], "48000")
        packets = json.loads(subprocess.check_output([
            "ffprobe", "-v", "error", "-select_streams", "a:0", "-show_packets",
            "-show_entries", "packet=pts", "-of", "json", str(path)
        ]))["packets"]
        pts = [int(p["pts"]) for p in packets]
        self.assertGreater(len(pts), 500)
        self.assertEqual({b-a for a, b in zip(pts, pts[1:])}, {1920})
        active = self.audible(path)
        self.assertTrue(396 <= len(active) <= 402, len(active))
        self.assertEqual(active, list(range(active[0], active[-1]+1)))
        print(f"SRT {size}: {len(pts)} AAC packets, {len(active)} contiguous 20 ms tone windows")

    def test_simultaneous_views_share_speech_and_action(self):
        from test_pets import pack
        voice_id = self.save_voice()
        self.service.fixture.upload(pack(), revision=self.api("/pets")["revision"])
        def set_view(path, **fields):
            return self.api("/pets/" + path, dict(view="portrait",
                revision=self.api("/pets")["revision"], **fields))
        portrait = dict(width=360, height=640, x=180, y=420, size=96, fps=10, color="blue")
        set_view("canvas", canvas=portrait, stream_id="phone")
        self.service.power(True)
        set_view("stream", enabled=True)
        self.wait_status("listening")
        feeds = self.wait_status("listening", "portrait")
        phone = feeds["portrait"]
        self.assertEqual(phone["srt"]["url"], self.url + "&streamid=phone")
        self.assertEqual(phone["url"], "/stream.m3u8?streamid=phone")
        def segments(view):
            url = feeds[view]["url"]
            status, body = self.http(url + ("&" if "?" in url else "?") + "preview=1")
            self.assertEqual(status, 200)
            return [s for s in body.decode().splitlines() if s.startswith("stream/")]
        wide = segments("landscape")
        tall = segments("portrait")
        self.assertTrue(wide and tall and set(wide).isdisjoint(tall))
        self.assertTrue(all(n.endswith(".ts?preview=1") for n in wide + tall))
        self.assertEqual(self.http("/" + tall[-1])[0], 200)
        self.assertFalse(self.obs()["connected"])
        self.assertEqual(self.http("/" + tall[-1].split("?")[0])[0], 200)
        self.assertTrue(self.obs()["portrait"]["hls_connected"])
        self.assertFalse(self.obs()["landscape"]["hls_connected"])
        a, horizontal = self.client("wide.ts", 13)
        self.wait_status("connected")
        self.assertFalse(self.obs()["portrait"]["srt"]["connected"])
        b, vertical = self.client("tall.ts", 13, phone["srt"]["url"])
        self.wait_status("connected", "portrait")
        time.sleep(1.5)
        self.api("/assistant/speak", dict(voice_id=voice_id, text="模拟双路播报"))
        time.sleep(1)
        pet = self.api("/pets")
        self.api("/pets/play", dict(id=pet["selected"], revision=pet["revision"], action="heart"))
        self.complete(a, 13)
        self.complete(b, 13)
        for path, size, x, y in [(horizontal, (640, 360), 112, 124), (vertical, (360, 640), 228, 468)]:
            self.check_media(path, size)
            # Actual action cells at each pet's own position, in the same order.
            rgb = subprocess.check_output(["ffmpeg", "-v", "error", "-i", str(path),
                "-vf", f"crop=4:4:{x}:{y},scale=1:1", "-pix_fmt", "rgb24",
                "-f", "rawvideo", "pipe:1"])
            samples = list(zip(*(iter(rgb),) * 3))
            for cell in [(35, 183, 148), (255, 157, 37), (209, 49, 102)]:
                first = next(i for i, pix in enumerate(samples)
                             if all(abs(a - b) < 25 for a, b in zip(cell, pix)))
                samples = samples[first + 1:]
        self.assertEqual(len(self.api("/assistant")["rows"]), 1)
        self.assertEqual(self.obs()["manual_speech"]["state"], "ended")
        self.service.power(False)
        self.assertEqual(self.http("/stream.m3u8")[0], 503)
        self.assertEqual(self.http("/" + wide[-1])[0], 404)
        self.assertTrue(self.obs()["encoding"])
        self.assertTrue(segments("portrait"))
        set_view("stream", enabled=False)
        self.assertFalse(self.obs()["enabled"])

    def test_other_view_can_restart_mid_sentence_without_replay(self):
        voice_id = self.save_voice()
        def configure(path, **settings):
            self.api("/pets/" + path, dict(revision=self.api("/pets")["revision"],
                                           view="portrait", **settings))

        canvas = dict(width=360, height=640, x=24, y=480, size=96, color="green", fps=15)
        configure("canvas", canvas=canvas)
        configure("stream", enabled=True)
        self.wait_status("listening", "portrait")
        self.service.power(True)
        self.wait_status("listening")
        player, path = self.client("uninterrupted.ts", 14)
        self.wait_status("connected")
        time.sleep(1.3)
        self.api("/assistant/speak", dict(voice_id=voice_id, text="模拟连续播报"))
        time.sleep(1.1)
        self.assertEqual(self.obs()["manual_speech"]["state"], "playing")
        configure("canvas", canvas=dict(canvas, fps=10), stream_id="standing")
        portrait = self.wait_status("listening", "portrait")["portrait"]
        self.assertEqual(self.obs()["manual_speech"]["state"], "playing")
        self.assertEqual(self.http("/stream.m3u8?streamid=portrait")[0], 404)
        other, joined = self.client("no-replay.ts", 3, portrait["srt"]["url"])
        self.wait_status("connected", "portrait")
        self.complete(other, 3)
        self.assertFalse(self.audible(joined))
        configure("stream", enabled=False)
        self.assertTrue(self.obs()["landscape"]["srt"]["connected"])
        self.complete(player, 14)
        self.check_media(path, (640, 360))
        self.assertEqual(len(self.api("/assistant")["rows"]), 1)
        self.assertEqual(self.obs()["manual_speech"]["state"], "ended")

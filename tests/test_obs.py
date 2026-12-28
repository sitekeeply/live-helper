"""OBS media-source and layout contracts against a disposable loopback server."""
import json
import os
import re
import struct
import subprocess
import time
import unittest
from concurrent.futures import ThreadPoolExecutor
from urllib import request

import test_pets


class MediaSource(unittest.TestCase):
    def setUp(self):
        self.fixture = test_pets.Pets()
        self.addCleanup(self.fixture.doCleanups)
        self.fixture.setUp()
        self.api = self.fixture.api
        self.http = self.fixture.http

    def test_media_is_the_only_output(self):
        for path in ["/overlay/pet", "/overlay/pet.js", "/overlay/pet/sync",
                     "/overlay/pet/audio", "/overlay/pet/report", "/stream/pet.m3u8",
                     "/stream/foo.ts", "/stream/private.wav"]:
            self.assertEqual(self.http(path)[0], 404, path)
        self.assertEqual(self.http("/stream.m3u8", **{"Sec-Fetch-Site": "cross-site"})[0], 403)
        # The Unix encoder registers a GET-only playlist. Other builds have no route.
        self.assertEqual(self.http("/stream.m3u8", b"{}")[0], 405 if os.name == "posix" else 404)
        self.assertFalse(self.api("/assistant")["obs"]["connected"])
        self.assertIn(b"/stream.m3u8", self.http("/live.js")[1])

    def test_manual_motion_is_a_validated_transient_command(self):
        pet = self.api("/pets")
        cmd = dict(id=pet["selected"], revision=pet["revision"], action="wave")
        self.api("/pets/play", cmd, 400)
        self.api("/pets/play", dict(cmd, id="other"), 409)
        self.api("/pets/play", dict(cmd, revision="other"), 409)
        self.api("/pets/play", dict(cmd, text="unexpected"), 422)
        self.api("/pets/play", cmd, 403, **{"X-Live-Helper": None})
        self.api("/pets/play", cmd, 403, **{"Origin": "https://other.invalid"})
        self.assertEqual(self.api("/pets")["revision"], pet["revision"])
        self.assertFalse(self.api("/assistant")["obs"]["enabled"])
        self.assertEqual(self.api("/assistant")["rows"], [])
        self.assertIsNone(self.api("/assistant")["active"])
        page = self.http("/")[1]
        self.assertIn(b'stream-preview.js?v=', page)
        self.assertIn(b'hls.light.min.js?v=', page)
        self.assertIn(b"Apache License", self.http("/hls.LICENSE.txt")[1])
        self.assertNotIn(b'requestFullscreen', self.http("/live.js")[1])

    def test_manual_speech_requires_valid_text_voice_and_controller(self):
        path = "/assistant/speak"
        cmd = dict(text="模拟播报", voice_id="missing-voice")
        for text in (" ", "字" * 121, "换\n行", "换\u2028行", "控\u0001制", "定\u202e向"):
            self.api(path, dict(cmd, text=text), 400)
        self.api(path, dict(cmd, voice_id=""), 400)
        self.api(path, cmd, 400)
        self.api(path, dict(cmd, action="wave"), 422)
        self.api(path + "/stop", dict(id="expired"), 409)
        for route, body in [(path, cmd), (path + "/stop", dict(id="expired"))]:
            for headers in ({"X-Live-Helper": None}, {"Origin": "https://other.invalid"}):
                self.api(route, body, 403, **headers)
        state = self.api("/assistant")
        self.assertIsNone(state["active"])
        self.assertIsNone(state["obs"]["manual_speech"])
        self.assertEqual(state["rows"], [])

    @staticmethod
    def caption(**patch):
        line = dict(text="模拟字幕", enabled=True, rect=dict(x=40, y=12, width=420, height=58),
                    color="#ffffff", background="dark", font_size=34, effect="still", seconds=3)
        return {**line, **patch}

    @staticmethod
    def letters(**patch):
        return {**dict(fill="gradient", width=5, stroke="#251854", direction="diagonal",
                       end_color="#4477ff", shade="shadow"), **patch}

    def test_separate_layout_ids_migration_and_restart(self):
        initial = self.api("/pets")
        legacy = self.api("/pets/canvas", dict(revision=initial["revision"], canvas=initial["canvas"],
                                               captions=[self.caption()]))
        server = self.fixture.service
        server.stop()
        path = server.root / "data" / "pets" / "library.json"
        old = json.loads(path.read_text(encoding="utf-8"))
        del old["stream_id"], old["portrait"]
        path.write_text(json.dumps(old), encoding="utf-8")
        server.start()
        state = self.api("/pets")
        self.assertFalse(state["blocked"])
        self.assertEqual((state["canvas"], state["captions"]), (legacy["canvas"], legacy["captions"]))
        self.assertEqual(state["stream_id"], "landscape")
        self.assertFalse(state["portrait"]["stream_enabled"])
        self.assertEqual(state["portrait"]["captions"], [])
        canvas = state["portrait"]["canvas"]
        self.assertEqual((canvas["width"], canvas["height"]), (1080, 1920))
        cmd = dict(view="portrait", revision=state["revision"], canvas=canvas,
                   captions=[self.caption(text="竖屏测试", vertical=True,
                                          rect=dict(x=0, y=0, width=100, height=1920))])
        for name in ["", "landscape", "1phone", "a" * 33, "a?b", "../x", "a&preview=1"]:
            self.api("/pets/canvas", dict(cmd, stream_id=name), 400)
        self.api("/pets/canvas", dict(cmd, view="other"), 422)
        self.api("/pets/stream", dict(view="other", enabled=True, revision=state["revision"]), 422)
        self.assertEqual(self.api("/pets"), state)
        changed = self.api("/pets/canvas", dict(cmd, stream_id="phone-2"))
        self.api("/pets/canvas", cmd, 409)
        self.assertEqual(changed["canvas"], legacy["canvas"])
        self.assertEqual(changed["captions"], legacy["captions"])
        changed = self.api("/pets/canvas", dict(revision=changed["revision"],
                           canvas=state["canvas"], stream_id="desk"))
        server.stop()
        server.start()
        saved = self.api("/pets")
        self.assertEqual(saved["portrait"], changed["portrait"])
        self.assertEqual(saved["portrait"]["stream_id"], "phone-2")
        self.assertEqual(saved["portrait"]["captions"], cmd["captions"])
        if os.name == "posix":
            source = self.api("/assistant")["obs"]
            self.assertEqual(source["landscape"]["url"], "/stream.m3u8?streamid=desk")
            self.assertEqual(source["portrait"]["url"], "/stream.m3u8?streamid=phone-2")
            for url in ["/stream.m3u8", source["landscape"]["url"], source["portrait"]["url"]]:
                self.assertEqual(self.http(url)[0], 503)
                self.assertEqual(self.http(url, **{"Sec-Fetch-Site": "cross-site"})[0], 403)
            self.assertEqual(self.http("/stream.m3u8?streamid=portrait")[0], 404)
            self.assertEqual(self.http("/stream.m3u8?streamid=desk&streamid=phone-2")[0], 400)

    def test_caption_validation_route_revision_and_restart(self):
        state = self.api("/pets")
        self.assertEqual(state["captions"], [])
        canvas = dict(width=640, height=360, x=0, y=150, size=64, color="green", fps=10,
                      walk_area=dict(x=0, y=0, width=640, height=360))
        line = self.caption(rect=dict(x=180, y=108, width=245, height=90))
        cmd = dict(revision=state["revision"], canvas=canvas, captions=[line])
        for path in ["/pets/canvas", "/pets/walk-preview"]:
            self.api(path, cmd, 403, **{"X-Live-Helper": None})
            self.api(path, cmd, 403, Origin="http://other.invalid")
        trial = self.api("/pets/walk-preview", cmd)
        self.assertGreater(len(trial["points"]), 2)
        self.assertEqual(self.api("/pets"), state)
        for patch in [dict(text=" "), dict(text="二"*121), dict(text="换\n行"),
                      dict(text="含\u202e控制符"), dict(font_size=4), dict(seconds=0),
                      dict(color="red;url(external)"), dict(rect=dict(x=0,y=0,width=641,height=25)),
                      dict(rect=dict(x=1,y=148,width=95,height=50))]:
            self.api("/pets/canvas", dict(cmd, captions=[{**line, **patch}]), 400)
        for patch in [dict(effect="bad"), dict(align="outside"), dict(vertical="yes"),
                      dict(url="unused"), dict(background="other")]:
            self.api("/pets/canvas", dict(cmd, captions=[{**line, **patch}]), 422)
        for patch in [dict(stroke="red"), dict(width=17), dict(width=0, fill="hollow"),
                      dict(end_color="#ff00gg")]:
            self.api("/pets/canvas", dict(cmd, captions=[self.caption(style=self.letters(**patch))]), 400)
        for patch in [dict(fill="url(bad)"), dict(width=-1), dict(direction="bad"),
                      dict(shade="unknown"), dict(css="background:lime")]:
            self.api("/pets/canvas", dict(cmd, captions=[self.caption(style=self.letters(**patch))]), 422)
        self.api("/pets/canvas", dict(cmd, captions=[line]*13), 400)
        lines=[self.caption(effect=name) for name in
               ("still","scroll","fade","typing","float","pulse","shine")]
        lines.extend([self.caption(align="left", effect="flow", style=self.letters()),
                      self.caption(align="right", effect="glitch", style=self.letters(fill="solid", shade="split")),
                      self.caption(effect="sparkle", style=self.letters(fill="hollow", shade="glow"))])
        lines.append(self.caption(enabled=False, rect=dict(x=1, y=150, width=95, height=50)))
        saved=self.api("/pets/canvas",dict(cmd,captions=lines))
        self.assertEqual(saved["captions"], lines)
        self.api("/pets/canvas",cmd,409)
        # A legacy canvas update cannot silently discard captions.
        updated=self.api("/pets/canvas",dict(revision=saved["revision"],canvas=canvas))
        self.assertEqual(updated["captions"],lines)
        self.fixture.service.stop()
        self.fixture.service.start()
        self.assertEqual(self.api("/pets")["captions"],lines)
        self.assertFalse(self.api("/assistant")["obs"]["enabled"])
        self.assertNotIn("模拟字幕",str(self.api("/assistant")))

    @unittest.skipUnless(os.getenv("LIVE_HELPER_TEST_HLS") == "1", "requires Chromium + FFmpeg")
    def test_hls_captions_change_without_reloading_static_custom_pet(self):
        chosen=self.fixture.upload(test_pets.pack())
        canvas=dict(width=640,height=360,x=476,y=188,size=144,color="green",fps=10)
        self.api("/pets/canvas",dict(revision=chosen["revision"],canvas=canvas))
        self.power(True)
        self.wait_for_standby()
        def latest():
            return [x for x in self.http("/stream.m3u8")[1].decode().splitlines()
                    if x.startswith("stream/")][-1]
        prefix=latest().rsplit("-",1)[0]
        def save(lines):
            return self.api("/pets/canvas",dict(canvas=canvas,captions=lines,
                                                revision=self.api("/pets")["revision"]))
        def frames():
            last=latest()
            self.assertEqual(prefix,last.rsplit("-",1)[0])
            data=self.http("/"+last)[1]
            decoded=subprocess.run(["ffmpeg","-v","error","-threads","1","-i","pipe:0",
                "-vf","crop=640:162:0:0,scale=320:81","-pix_fmt","rgb24","-f","rawvideo","pipe:1"],
                input=data,capture_output=True,check=True).stdout
            area=320*81*3
            self.assertGreaterEqual(len(decoded),area*8)
            return [decoded[i:i+area] for i in range(0,len(decoded),area)]
        first=self.caption()
        second=self.caption(text="测试滚动效果",effect="scroll",seconds=2,
                            rect=dict(x=20,y=88,width=580,height=62))
        save([first,second])
        time.sleep(3.3)
        recorded=frames()
        def text_x(raw,start,end):
            xs=[i//3%320 for i in range(320*3*start,320*3*end,3)
                if raw[i]>145 and raw[i+2]>145]
            return sum(xs)//len(xs) if xs else None
        top=[text_x(raw,3,37) for raw in recorded]
        moving=[text_x(raw,43,77) for raw in recorded]
        self.assertTrue(all(x is not None for x in top),top)
        self.assertLessEqual(max(top)-min(top),2)
        self.assertGreaterEqual(len(set(moving)-{None}),5,moving)
        print("HLS caption centers (synthetic)",top,moving)
        # Switch to a moving red/blue gradient, leaving the lower line hollow.
        # Look at decoded video pixels within the reserved frames.
        save([dict(first, color="#ff2444", effect="flow", seconds=2, background="none",
                   style=self.letters(direction="horizontal", end_color="#3528ff", width=0, shade="none")),
              dict(second, color="#ffffff", effect="still", font_size=44, background="none",
                   style=self.letters(fill="hollow", stroke="#ffffff", width=4, shade="none"))])
        time.sleep(3.3)
        styled=frames()
        def balance(raw):
            return sum(raw[i]-raw[i+2] for i in range(3*320*5,3*320*36,3)
                       if max(raw[i],raw[i+2]) > 115)
        colors=[balance(raw) for raw in styled]
        self.assertGreater(max(colors)-min(colors),2000,colors)
        self.assertTrue(all(text_x(raw,43,77) is not None for raw in styled))
        print("HLS gradient variation (synthetic)",max(colors)-min(colors))
        save([dict(first,enabled=False)])
        time.sleep(3.3)
        self.assertTrue(all(text_x(raw,0,80) is None for raw in frames()))
        self.assertEqual(self.api("/assistant")["rows"],[])

    def test_stream_requires_the_panel_switch(self):
        library = self.api("/pets")
        self.assertFalse(library["stream_enabled"])
        state = self.api("/assistant")["obs"]
        self.assertEqual(state["supported"], os.name == "posix")
        self.assertEqual(self.http("/stream.m3u8")[0], 503 if state["supported"] else 404)
        self.assertFalse(state["enabled"] or state["encoding"] or state["connected"])
        self.assertEqual(state["status"], "off")
        cmd = dict(revision=library["revision"], enabled=True)
        for headers in ({"X-Live-Helper": None}, {"Origin": "https://other.invalid"},
                        {"Sec-Fetch-Site": "cross-site"}):
            self.api("/pets/stream", cmd, 403, **headers)
        if state["supported"]:
            self.api("/pets/stream", dict(cmd, revision="old"), 409)
        else:
            self.api("/pets/stream", cmd, 400)
            self.api("/pets/stream", dict(cmd, revision="old"), 400)
            self.assertFalse(self.api("/pets")["stream_enabled"])
        self.api("/pets/stream", dict(cmd, enabled=1), 422)
        self.api("/pets/stream", dict(cmd, room_id="other"), 422)
        self.assertFalse(self.api("/assistant")["obs"]["enabled"])

    def power(self, enabled):
        return self.api("/pets/stream", dict(revision=self.api("/pets")["revision"], enabled=enabled))

    def wait_for_standby(self):
        # No playlist, collector, model, or player is required to produce TS.
        deadline = time.monotonic() + 14
        while time.monotonic() < deadline:
            state = self.api("/assistant")
            self.assertIsNone(state["active"])
            obs = state["obs"]
            self.assertTrue(obs["enabled"])
            self.assertFalse(obs["connected"])
            if obs["status"] == "running" and obs["encoding"]:
                return
            time.sleep(.2)
        self.fail("no unattended stream")

    def test_walk_area_round_trip_and_geometry(self):
        state = self.api("/pets")
        canvas = dict(width=640, height=480, size=140, x=100, y=120, fps=10, color="green")
        area = dict(x=60, y=100, width=500, height=270)
        for invalid in (dict(x=101), dict(y=130), dict(width=120), dict(height=130),
                        dict(x=100, y=120, width=140, height=140),
                        dict(x=2**32-1), dict(height=2**32-1), dict(width=581), dict(height=381),
                        dict(width=142), dict(height=144), dict(other=5)):
            body = dict(revision=state["revision"], canvas=dict(canvas, walk_area={**area, **invalid}))
            self.assertIn(self.http("/api/models/pets/canvas", json.dumps(body).encode())[0],
                          (400, 422), invalid)
        self.api("/pets/canvas",dict(revision=state["revision"],canvas=dict(canvas,free_walk=True)),400)
        for rect in [area, dict(x=0, y=120, width=640, height=140), None]:
            layout = dict(canvas, walk_area=rect) if rect else canvas
            if rect == area:
                layout["free_walk"] = True
            state = self.api("/pets/canvas",dict(revision=state["revision"], canvas=layout))
            self.assertEqual(self.api("/assistant")["canvas"], layout)
            self.fixture.service.stop()
            self.fixture.service.start()
            state = self.api("/pets")
            self.assertEqual(state["canvas"], layout)

    def test_feedback_needs_permission_and_a_current_session(self):
        switches = dict(speak=True, bubble=False, animate=False)
        cmd = dict(id="missing", version=0, feedback=switches)
        self.api("/assistant/feedback", cmd, 409)
        voice = dict(id="missing", version=0, voice_id="local")
        self.api("/assistant/voice", voice, 409)
        self.api("/assistant/voice", dict(voice, extra=True), 422)
        self.api("/assistant/voice", dict(voice, voice_id=None), 422)
        for headers in ({"X-Live-Helper": None}, {"Origin":"https://other.invalid"},
                        {"Sec-Fetch-Site":"cross-site"}):
            self.api("/assistant/feedback", cmd, 403, **headers)
            self.api("/assistant/voice", voice, 403, **headers)
        self.api("/assistant/feedback", dict(cmd, feedback=dict(switches, extra=True)), 422)
        self.api("/assistant/start", dict(run_id="missing", revision="old", provider="codex",
                 model="default", feedback=switches, consent=True, obs=True), 400)

    def test_canvas_revision_bounds_and_restart(self):
        library = self.api("/pets")
        base = library["canvas"]
        self.assertEqual((base["width"], base["height"]), (1920, 1080))
        self.assertEqual(base["fps"], 15)
        self.assertEqual(library["fps_options"], [5, 10, 12, 15, 20, 24, 25, 30])
        cmd = dict(revision=library["revision"], canvas=base)
        for patch in [dict(width=0), dict(height=1921), dict(width=1919),
                      dict(width=1920, height=1920), dict(size=47), dict(x=1920),
                      dict(y=1080), dict(color="white"), dict(x=-1), dict(size=2**32-1),
                      dict(fps=0), dict(fps=7), dict(fps=31), dict(url="https://invalid.invalid")]:
            status = self.http("/api/models/pets/canvas",
                               json.dumps(dict(cmd, canvas={**base, **patch})).encode())[0]
            self.assertIn(status, [400, 422], patch)
        for headers in ({"X-Live-Helper": None}, {"Origin": "https://other.invalid"},
                        {"Sec-Fetch-Site": "cross-site"}):
            self.api("/pets/canvas", cmd, 403, **headers)
        canvas = dict(width=1080, height=1920, size=400, x=680, y=1520, color="blue", fps=10)
        after = self.api("/pets/canvas", dict(cmd, canvas=canvas))
        self.api("/pets/canvas", cmd, 409)
        self.assertNotEqual(after["revision"], library["revision"])
        self.assertEqual(after["canvas"], canvas)
        self.assertEqual(self.api("/assistant")["canvas"], canvas)
        self.fixture.service.stop()
        self.fixture.service.start()
        self.assertEqual(self.api("/pets")["canvas"], canvas)
        self.assertEqual(self.api("/pets")["timing"], library["timing"])

    @unittest.skipUnless(os.getenv("LIVE_HELPER_TEST_HLS") == "1",
                         "requires isolated Chromium, FFmpeg, ffprobe")
    def test_hls_custom_pet_always_on_and_hot_swap(self):
        chosen = self.fixture.upload(test_pets.pack())
        canvas = dict(width=640, height=480, x=100, y=150, size=192, color="green")
        self.api("/pets/canvas", dict(canvas=canvas, revision=chosen["revision"]))
        self.power(True)
        self.wait_for_standby()
        host = self.fixture.service.host
        def fetch(path):
            op = request.build_opener(request.ProxyHandler({}))
            with op.open(host + path, timeout=15) as res:
                self.assertEqual(res.headers["Cache-Control"], "no-store")
                self.assertEqual(res.headers.get_content_type(),
                                 "video/mp2t" if path.endswith(".ts") else "application/vnd.apple.mpegurl")
                return res.read()
        def playlist():
            lines = fetch("/stream.m3u8").decode().splitlines()
            self.assertEqual(lines[0], "#EXTM3U")
            self.assertNotIn("#EXT-X-ENDLIST", lines)
            self.assertIn("#EXT-X-INDEPENDENT-SEGMENTS", lines)
            names = [s for s in lines if not s.startswith("#")]
            self.assertTrue(1 <= len(names) <= 4)
            for name in names:
                self.assertRegex(name, r"^stream/pet-[a-f0-9-]+-[0-9]{8,18}\.ts$")
            return names
        with ThreadPoolExecutor(3) as pool:
            first = list(pool.map(lambda _: playlist()[0], range(3)))
        self.assertEqual(len(set(first)), 1)
        self.assertFalse(self.api("/assistant")["obs"]["connected"])
        preview = self.http("/stream.m3u8?preview=1")[1].decode().splitlines()
        parts = [x for x in preview if x.startswith("stream/")]
        self.assertTrue(parts and all(x.endswith(".ts?preview=1") for x in parts))
        self.assertEqual(self.http("/"+parts[-1])[0], 200)
        self.assertFalse(self.api("/assistant")["obs"]["connected"])
        pet = self.api("/pets")
        cmd = dict(id=pet["selected"], revision=pet["revision"], action="heart")
        self.api("/pets/play", dict(cmd, action="missing"), 400)
        self.assertEqual(self.api("/pets/play", cmd)["duration_ms"], 1500)
        self.assertEqual(self.api("/assistant")["obs"]["manual_action"], "heart")
        self.assertEqual(self.api("/pets/play", dict(cmd, action="dance"))["action"], "dance")
        self.assertEqual(self.api("/assistant")["obs"]["manual_action"], "dance")
        self.assertEqual(self.api("/assistant")["rows"], [])
        self.assertEqual(self.api("/pets")["revision"], pet["revision"])
        name = "/" + first[0]
        data = fetch(name)
        self.assertTrue(self.api("/assistant")["obs"]["connected"])
        self.assertEqual(len(data) % 188, 0)
        self.assertEqual(data[0], 0x47)
        report = json.loads(subprocess.run(
            ["ffprobe", "-v", "error", "-show_streams", "-of", "json", "pipe:0"],
            input=data, capture_output=True, check=True).stdout)["streams"]
        self.assertEqual({s["codec_name"] for s in report}, {"h264", "aac"})
        video = next(s for s in report if s["codec_type"] == "video")
        self.assertEqual((video["width"], video["height"]), (640, 480))
        self.assertEqual(video["avg_frame_rate"], "15/1")
        def still(data):
            return subprocess.run(["ffmpeg", "-v", "error", "-threads", "1",
                "-i", "pipe:0", "-frames:v", "1", "-pix_fmt", "rgb24",
                "-f", "rawvideo", "pipe:1"], input=data, capture_output=True, check=True).stdout
        def pixel(rgb, x, y):
            i = (640*y+x)*3
            return tuple(rgb[i:i+3])
        rgb = still(data)
        self.assertGreater(pixel(rgb, 12, 20)[1], 230)
        self.assertGreater(pixel(rgb, 190, 292)[2], 175)
        self.assertGreater(pixel(rgb, 190, 190)[1], 230)
        for suffix in (".tmp", "%2Fsecret", ".wav"):
            self.assertEqual(self.http(name + suffix)[0], 404)
        for _ in range(30):
            if not self.api("/assistant")["obs"]["manual_action"]:
                break
            time.sleep(.1)
        self.assertIsNone(self.api("/assistant")["obs"]["manual_action"])
        moved = dict(canvas, x=370, y=50, size=180, color="blue")
        self.api("/pets/canvas", dict(canvas=moved, revision=self.api("/pets")["revision"]))
        for _ in range(12):
            time.sleep(1)
            names = playlist()
            if self.http(name)[0] == 404:
                break
        self.assertEqual(len(names), 4)
        self.assertEqual(self.http(name)[0], 404)
        self.assertEqual(re.sub(r"\d+\.ts$", "", first[0]), re.sub(r"\d+\.ts$", "", names[-1]))
        moved_rgb = still(fetch("/" + names[-1]))
        self.assertGreater(pixel(moved_rgb, 12, 20)[2], 230)
        self.assertGreater(pixel(moved_rgb, 448, 190)[0], 35)
        self.assertLess(pixel(moved_rgb, 190, 292)[0], 16)
        # Same pet and image bytes, new idle action. Old renderers may
        # otherwise keep playing the previous frame map forever.
        actions = chosen["manifest"]["actions"]
        actions[0]["frames"] = [3]
        self.api("/pets/actions", dict(revision=self.api("/pets")["revision"],
                                       id=chosen["selected"], actions=actions))
        self.assertEqual(self.http("/"+names[-1])[0], 200)
        prefix = first[0].rsplit("-", 1)[0]
        def expect_color(last, expected):
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                time.sleep(.25)
                latest = playlist()[-1]
                self.assertEqual(latest.rsplit("-", 1)[0], prefix)
                if latest == last:
                    continue
                last = latest
                color = pixel(still(fetch("/" + latest)), 448, 190)
                if all(abs(a-b) < 24 for a,b in zip(expected, color)):
                    return last
            self.fail("selected idle frame never reached the same stream")
        red = (209, 49, 102)
        last = expect_color(names[-1], red)
        other = test_pets.manifest()
        other["actions"][0]["frames"] = [1]
        new = self.fixture.upload(test_pets.pack(other), revision=self.api("/pets")["revision"])
        last = expect_color(last, (35, 183, 148))
        self.api("/pets/select", dict(revision=new["revision"], id=chosen["selected"]))
        last = expect_color(last, red)
        # Wait beyond the old viewer lease without touching the playlist.
        time.sleep(21)
        state = self.api("/assistant")["obs"]
        self.assertEqual(state["status"], "running")
        self.assertTrue(state["encoding"])
        self.assertFalse(state["connected"])
        self.assertEqual(self.http("/"+last)[0], 404)
        now = playlist()[-1]
        self.assertEqual(now.rsplit("-", 1)[0], prefix)
        self.assertGreater(int(now.rsplit("-", 1)[1][:-3]), int(last.rsplit("-", 1)[1][:-3]) + 10)
        pcm = subprocess.run(["ffmpeg", "-v", "error", "-i", "pipe:0", "-map", "0:a:0",
            "-f", "s16le", "pipe:1"], input=fetch("/"+now), capture_output=True, check=True).stdout
        self.assertGreater(len(pcm), 80000)
        self.assertLess(max(abs(i) for (i,) in struct.iter_unpack("<h", pcm)), 8)
        self.fixture.service.stop()
        self.fixture.service.start()
        self.wait_for_standby()
        self.assertEqual(self.api("/pets")["selected"], chosen["selected"])
        path = "/" + self.http("/stream.m3u8")[1].decode().splitlines()[-1]
        self.assertEqual(self.http(path)[0], 200)
        self.power(False)
        self.assertEqual(self.http(path)[0], 404)
        self.assertEqual(self.http("/stream.m3u8")[0], 503)
        self.assertFalse(self.api("/assistant")["obs"]["encoding"])
        self.fixture.service.stop()
        self.fixture.service.start()
        self.assertEqual(self.api("/assistant")["obs"]["status"], "off")
        self.assertEqual(self.http("/stream.m3u8")[0], 503)

    @unittest.skipUnless(os.getenv("LIVE_HELPER_TEST_HLS") == "1",
                         "requires isolated Chromium, FFmpeg, ffprobe")
    def test_hls_rate_changes(self):
        library = self.power(True)
        op = request.build_opener(request.ProxyHandler({}))
        host = self.fixture.service.host
        previous = None
        for fps in library["fps_options"]:
            with self.subTest(fps=fps):
                canvas = dict(width=640, height=480, x=90, y=90, size=192, color="blue", fps=fps)
                library = self.api("/pets/canvas", dict(canvas=canvas, revision=library["revision"]))
                with op.open(host + "/stream.m3u8", timeout=15) as reply:
                    name = reply.read().decode().strip().splitlines()[-1]
                self.assertNotEqual(name, previous)
                previous = name
                with op.open(host + "/" + name, timeout=5) as reply:
                    data = reply.read()
                streams = json.loads(subprocess.run([
                    "ffprobe", "-v", "error", "-count_frames", "-show_streams",
                    "-of", "json", "pipe:0"], input=data, capture_output=True,
                    timeout=6, check=True).stdout)["streams"]
                video = next(s for s in streams if s["codec_name"] == "h264")
                audio = next(s for s in streams if s["codec_name"] == "aac")
                self.assertEqual(video["r_frame_rate"], f"{fps}/1")
                self.assertEqual(int(video["nb_read_frames"]), fps)
                self.assertEqual(audio["sample_rate"], "48000")
                self.assertIn(int(audio["nb_read_frames"]), range(45, 50))

    def test_strips_are_immutable_and_scoped_to_the_selected_pet(self):
        chosen = self.fixture.upload(test_pets.pack())
        prefix = "/api/models/pets/strips/" + chosen["selected"] + "/"
        opener = request.build_opener(request.ProxyHandler({}))
        def strip(row):
            with opener.open(self.fixture.service.host + prefix + str(row), timeout=4) as reply:
                self.assertEqual(reply.headers["Cache-Control"], "private, max-age=31536000, immutable")
                data = reply.read()
                self.assertEqual(struct.unpack(">II", data[16:24]), (128, 32))
                self.assertNotIn(b"fixture-metadata", data)
                return data
        top = strip(0)
        self.assertNotEqual(top, strip(1))
        self.assertEqual(self.http(prefix + "0", **{"Sec-Fetch-Site":"cross-site"})[0], 403)
        self.assertEqual(self.http(prefix + "2")[0], 404)
        self.assertEqual(self.http("/api/models/pets/strips/builtin/0")[0], 404)
        updated = self.api("/pets/timing", dict(revision=chosen["revision"], interval=15, gap_ms=3000))
        self.assertEqual(top, strip(0))
        self.api("/pets/select", dict(revision=updated["revision"], id="builtin"))
        self.assertEqual(self.http(prefix + "0")[0], 404)

    def test_standby_is_one_current_idle_frame_and_follows_edits(self):
        rev = self.api("/pets")["revision"]
        self.assertEqual(self.http("/api/models/pets/idle/" + rev)[0], 404)
        chosen = self.fixture.upload(test_pets.pack())
        path = "/api/models/pets/idle/" + chosen["revision"]
        atlas = "/api/models/pets/atlas/" + chosen["revision"]
        opener = request.build_opener(request.ProxyHandler({}))
        with opener.open(self.fixture.service.host + atlas, timeout=3) as reply:
            self.assertEqual(reply.headers["Cache-Control"], "private, no-cache, must-revalidate")
            tag = reply.headers["ETag"]
        self.assertEqual(self.http(atlas, **{"If-None-Match": tag}), (304, b""))
        self.assertEqual(self.http(atlas, **{"If-None-Match": '"old"'})[0], 200)
        self.assertEqual(self.http(atlas, **{"If-None-Match": tag, "Sec-Fetch-Site":"cross-site"})[0], 403)
        status, poster = self.http(path)
        self.assertEqual(status, 200)
        self.assertEqual(struct.unpack(">II", poster[16:24]), (64, 32))
        self.assertNotIn(b'fixture-metadata', poster)
        self.assertEqual(self.http(path)[1], poster)
        self.assertEqual(self.http(path, **{"Sec-Fetch-Site":"cross-site"})[0], 403)
        actions = chosen["manifest"]["actions"]
        actions[0]["frames"] = [3, 1]
        modified = self.api("/pets/actions", dict(id=chosen["selected"],
            revision=chosen["revision"], actions=actions))
        self.assertEqual(self.http(path)[0], 404)
        self.assertEqual(self.http(atlas, **{"If-None-Match": tag})[0], 404)
        new_path = "/api/models/pets/idle/" + modified["revision"]
        status, next_poster = self.http(new_path)
        self.assertEqual(status, 200)
        self.assertNotEqual(next_poster, poster)
        self.assertEqual(struct.unpack(">II", next_poster[16:24]), (64, 32))

    def test_only_unlimited_assistant_starts_with_consent(self):
        cmd = dict(provider="openai", model="gpt-4.1-mini", run_id="missing",
                   revision=self.api("/assistant")["revision"], consent=True)
        self.assertNotIn("max_rounds", self.api("/assistant"))
        for old in [dict(rounds=1), dict(continuous=True), dict(rounds=10,continuous=False)]:
            self.api("/assistant/start", dict(cmd,**old), expect=422)
        for invalid in [dict(cmd, consent=False), dict(cmd, obs=False, voice_id="unknown"),
                        dict(cmd, obs=True, voice_id="unknown")]:
            self.api("/assistant/start", invalid, expect=400)
        self.api("/assistant/start", cmd, expect=409)
        # The platform check runs before the lookup of the capture session.
        if os.name == "posix":
            self.api("/assistant/start", dict(cmd, obs=True), expect=409)
        else:
            code, body = self.http("/api/models/assistant/start", json.dumps(dict(cmd, obs=True)).encode())
            self.assertEqual(code, 400)
            self.assertIn("不支持 HLS", json.loads(body)["detail"])
        self.assertIsNone(self.api("/assistant")["active"])


if __name__ == "__main__":
    unittest.main()

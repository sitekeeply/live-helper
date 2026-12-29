"""Loopback model configuration tests. No account, licensed model, or network provider."""
import contextlib
import http.client
import json
import os
import select
import socket
import subprocess
import time
import unittest
import uuid
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib import error, request

from smoke import BIN, put, service_directory


class Models(unittest.TestCase):
    def setUp(self):
        stack = contextlib.ExitStack()
        self.addCleanup(stack.close)
        self.root = Path(stack.enter_context(service_directory()))
        self.store = self.root / "data" / "model-access" / "connections.json"
        put(self.root, "data/settings.json", '{"preload_cosy":false,"preload_gpt":false}')
        self.keys = [str(uuid.uuid4()) for _ in range(10)]
        self.addCleanup(self.stop)
        self.start()

    def stop(self):
        if getattr(self, "proc", None):
            proc, self.proc = self.proc, None
            proc.terminate()
            self.check_redaction(b"".join(proc.communicate(timeout=10)))

    def start(self):
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = str(sock.getsockname()[1])
        self.host = "http://127.0.0.1:" + port
        self.proc = subprocess.Popen(
            [BIN, "--host", "127.0.0.1", "--port", port], cwd=self.root,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            env=dict(os.environ, TTS_WB_HOME=str(self.root), TTS_WB_ALLOWED_HOST="*",
                     LIVE_HELPER_MODEL_HOSTS="voice.example.com", LIVE_HELPER_AGENT_SYSTEMD="0",
                     LIVE_HELPER_BROWSER="0", LIVE_HELPER_ROOM_MONITOR=getattr(self, "monitor", "0"),
                     LIVE_HELPER_ROOM_ID=getattr(self, "room", ""), LIVE_HELPER_SOURCE_PORT=getattr(self, "source_port", "")),
        )
        for _ in range(100):
            try:
                self.state = self.api()
                return
            except error.URLError:
                time.sleep(.05)
        self.fail("Server did not start")

    def check_redaction(self, content):
        self.assertFalse(any(k.encode() in content for k in self.keys), "credential disclosed")

    def http(self, path, body=None, **headers):
        url = self.host + path
        if body is not None:
            headers = {"Content-Type": "application/json", "Origin": self.host,
                       "X-Live-Helper": "models", **headers}
        req = request.Request(url, body, {k: v for k, v in headers.items() if v is not None})
        try:
            response = request.build_opener(request.ProxyHandler({})).open(req, timeout=4)
        except error.HTTPError as exc:
            response = exc
        with response:
            raw = response.read()
            self.check_redaction(raw)
            if response.code == 200 and path.startswith("/api/"):
                expected = ("private, no-cache, must-revalidate"
                            if path.startswith("/api/models/pets/atlas/") else "no-store")
                self.assertEqual(response.headers["Cache-Control"], expected)
            return response.code, raw

    def api(self, path="", data=None, expect=200, **headers):
        body = None if data is None else json.dumps(data).encode()
        code, raw = self.http("/api/models" + path, body, **headers)
        self.assertEqual(code, expect)
        if code == 200:
            result = json.loads(raw)
            self.assertNotIn("ticket", result)
            self.assertNotIn("device", result)
            return result

    def config(self, provider="openai", model="gpt-4.1-mini", **params):
        return dict(provider=provider, model=model, params=params, revision=self.state["revision"])

    def item(self, provider):
        return next(row for row in self.state["providers"] if row["id"] == provider)

    def save(self, data):
        self.state = self.api("/configure", data)
        self.assertEqual(self.state["selected"], data["provider"])
        self.assertTrue(self.item(data["provider"])["has_key"])

    def test_all_catalog_defaults_can_be_saved_and_restored(self):
        apis = [p for p in self.state["providers"] if p["base"]]
        self.assertEqual(len(apis), 9)
        self.assertIsNone(self.state["selected"])
        for p, key in zip(apis, self.keys):
            self.assertTrue(p["base"].startswith("https://"))
            for index, model in enumerate(p["models"]):
                cmd = self.config(p["id"], model["id"])
                if not index:
                    cmd["key"] = key
                self.save(cmd)
                row = self.item(p["id"])
                self.assertEqual(row["report"]["state"], "configured")
                self.assertEqual(row["params"][model["id"]],
                                 {f["key"]: f["default"] for f in model["fields"]})
        self.assertIsNone(self.state["job"])
        self.assertEqual(self.http("/api/status")[0], 200)
        self.check_redaction((self.root / "data/settings.json").read_bytes())
        self.stop()
        if os.name == "posix":
            self.assertEqual(self.store.parent.stat().st_mode & 0o777, 0o700)
            self.assertEqual(self.store.stat().st_mode & 0o777, 0o600)
        previous = self.state
        self.start()
        self.assertNotEqual(self.state["revision"], previous["revision"])
        self.assertEqual(self.state["providers"], previous["providers"])
        self.assertEqual(self.state["selected"], previous["selected"])

    def test_select_replace_disconnect_and_per_model_isolation(self):
        first = dict(self.config(temperature=.35), key=self.keys[0])
        self.save(first)
        self.api("/configure", first, 409)
        self.save(self.config(model="gpt-5-mini", reasoning_effort="high"))
        p = self.item("openai")["params"]
        self.assertNotIn("temperature", p["gpt-5-mini"])
        self.assertEqual(p["gpt-4.1-mini"]["temperature"], .35)
        self.assertNotIn("reasoning_effort", p["gpt-4.1-mini"])
        self.save(dict(self.config("qwen", "qwen-plus"), key=self.keys[1]))
        self.save(dict(self.config(), key=self.keys[2]))
        saved = json.loads(self.store.read_bytes())["connections"]
        self.assertTrue(saved["openai"]["key"] == self.keys[2])
        self.assertTrue(saved["qwen"]["key"] == self.keys[1])
        self.assertFalse(self.keys[0].encode() in self.store.read_bytes())
        cmd = self.config()
        del cmd["params"]
        self.state = self.api("/action", dict(cmd, operation="disconnect"))
        self.assertFalse(self.item("openai")["has_key"])
        self.assertTrue(self.item("qwen")["has_key"])
        self.assertIsNone(self.state["selected"])
        self.assertFalse(self.keys[2].encode() in self.store.read_bytes())
        self.api("/configure", self.config(), 400)

    def test_malformed_inputs_and_unsupported_actions(self):
        conf = dict(self.config(), key=self.keys[0])
        for invalid in [
            dict(conf, base="https://other.invalid"), dict(conf, model="grok-4.7"),
            dict(conf, provider="unlisted"), dict(conf, key=self.keys[1] + "\n"),
            dict(conf, params={"temperature": 1.5}), dict(conf, params={"temperature": .001}),
            dict(conf, params={"temperature": "1"}), dict(conf, params={"url": self.keys[2]}),
            dict(conf, params={"max_completion_tokens": 1024.5}),
            dict(conf, provider="codex", model="default"),
        ]:
            self.api("/configure", invalid, 400)
        for name, operation, model in [
            ("codex", "login", "default"), ("grok-build", "refresh", "default"),
            ("openai", "test", "gpt-4.1-mini"), ("openai", "login", "gpt-4.1-mini"),
        ]:
            self.api("/action", dict(provider=name, model=model, operation=operation,
                                     revision=self.state["revision"]), 400)
        self.api("/configure", dict(conf, key=self.keys[2] * 500), 413)
        self.api("/cancel", {"job": "unknown"}, 409)
        self.api("/device", {"job": "unknown", "ticket": str(uuid.uuid4())}, 409)
        self.assertEqual(self.api(), self.state)
        self.assertFalse(self.store.exists())

    def test_forbidden_post_finishes_a_split_body_and_bounds_the_wait(self):
        # urllib sends headers and payload separately, with Connection: close.
        # Closing while the client is still writing can lose the 403 on Windows.
        data = json.dumps(dict(text="模拟播报", voice_id="missing")).encode()
        for send_body in (True, False):
            with self.subTest(send_body=send_body), contextlib.closing(
                http.client.HTTPConnection(self.host.removeprefix("http://"), timeout=4)
            ) as conn:
                conn.putrequest("POST", "/api/models/assistant/speak")
                conn.putheader("Connection", "close")
                conn.putheader("Content-Type", "application/json")
                conn.putheader("Content-Length", str(len(data)))
                conn.endheaders()  # Missing X-Live-Helper must still be rejected.
                if send_body:
                    self.assertFalse(select.select([conn.sock], [], [], 0.025)[0])
                    conn.send(data)
                with conn.getresponse() as response:
                    self.assertEqual(response.status, 403)
                    self.assertIn("detail", json.load(response))
        self.assertEqual(self.api("/assistant")["rows"], [])

    def test_host_origin_and_custom_header(self):
        cmd = dict(self.config(), key=self.keys[0])
        self.api(expect=403, Host="random.invalid")
        self.api(Host="voice.example.com")
        self.api("/configure", cmd, 403, Origin="https://other.invalid")
        self.api("/configure", cmd, 403, **{"X-Live-Helper": None})
        self.api("/configure", cmd, 403, **{"Sec-Fetch-Site": "cross-site"})
        self.assertEqual(self.api(), self.state)
        self.assertFalse(self.store.exists())

    def test_assistant_requires_a_live_run_consent_and_a_verified_selection(self):
        state = self.api("/assistant")
        self.assertFalse(state["ready"])
        self.assertIsNone(state["active"])
        self.assertEqual(state["rows"], [])
        self.save(dict(self.config(), key=self.keys[0]))
        state = self.api("/assistant")
        self.assertFalse(state["ready"])
        self.assertEqual(state["provider"], "openai")
        cmd = dict(run_id="missing", provider=state["provider"], model=state["model"],
                   revision=state["revision"], consent=True)
        for invalid in [dict(cmd, consent=False), dict(cmd, role="x"*2001)]:
            self.api("/assistant/start", invalid, 400)
        self.api("/assistant/start", dict(cmd, events=[]), 422)
        self.api("/assistant/start", cmd, 403, Origin="https://other.invalid")
        self.api("/assistant/start", cmd, 403, **{"X-Live-Helper": None})
        self.api("/assistant/start", cmd, 409)
        self.api("/assistant/stop", dict(id="stale"), 409)
        self.assertEqual(self.api("/assistant"), state)

    def test_observer_is_tested_separately_and_cannot_inherit_changed_credentials(self):
        self.save(dict(self.config(), key=self.keys[0]))
        self.stop()
        data = json.loads(self.store.read_bytes())
        profile = data["connections"]["openai"]
        profile["sessions"]["gpt-4.1-mini"] = {"turns": 1}
        profile["params"]["gpt-5-mini"] = {}
        profile["sessions"]["gpt-5-mini"] = {"turns": 1}
        self.store.write_text(json.dumps(data))
        self.start()

        def patch(code=200, **fields):
            return self.api("/preferences", dict(revision=self.api("/preferences")["revision"], **fields), code)

        patch(room_id="123")
        state = self.api("/assistant")
        observer = dict(provider="openai", model="gpt-5-mini")
        self.assertEqual(state["model"], "gpt-4.1-mini")
        self.assertEqual([v["model"] for v in state["vision_models"]], ["gpt-4.1-mini", "gpt-5-mini"])
        vision = dict(enabled=True, address="srt://127.0.0.1:19096?mode=listener",
                      size="1280x720", chat=True, timer=False, join=False, dedup=True,
                      observer=observer)
        rev = state["revision"]
        for bad in [dict(provider="codex", model="default"), dict(provider="unknown", model="other")]:
            patch(400, vision=dict(vision, observer=bad), model_revision=rev)
        patch(422, vision=dict(vision, observer=dict(observer, host="other")), model_revision=rev)
        patch(409, vision=vision, model_revision="stale")
        result = patch(vision=vision, model_revision=rev)
        self.assertEqual(result["settings"]["vision"], vision)
        self.assertTrue(self.api("/assistant")["vision"]["independent"])
        self.assertEqual(self.api("/assistant")["model"], "gpt-4.1-mini")
        self.stop()
        self.start()
        self.assertEqual(self.api("/preferences")["settings"]["vision"]["observer"], observer)
        self.assertTrue(self.api("/assistant")["vision"]["independent"])
        self.save(dict(self.config(), key=self.keys[1]))
        self.assertFalse(self.api("/preferences")["settings"]["vision"]["enabled"])
        self.assertEqual(self.api("/assistant")["vision"]["status"], "off")
        self.assertEqual(self.api("/assistant")["vision_models"], [])

    def test_vision_is_opt_in_bound_to_room_and_model_and_revocable(self):
        def patch(status=200, **fields):
            revision = self.api("/preferences")["revision"]
            return self.api("/preferences", dict(revision=revision, **fields), status)

        self.assertNotIn("vision", self.api("/preferences")["settings"])
        self.assertEqual(self.api("/assistant")["vision"]["status"], "off")
        patch(room_id="123")
        vision = dict(enabled=False, address="srt://127.0.0.1:19091?mode=listener",
                      size="1280x720", chat=True, timer=True, join=False, dedup=True)
        patch(vision=vision)
        for bad in ["https://example.com", "srt://127.0.0.1:19091?passphrase=no",
                    "srt://1.1.1.1:19091?mode=caller", "srt://127.0.0.1:1023"]:
            patch(400, vision=dict(vision, address=bad))
        patch(400, vision=dict(vision, size="9000x9000"))
        patch(422, vision=dict(vision, unknown=True))
        patch(422, vision_target=dict(provider="openai", model="gpt-4.1-mini"))
        patch(409, vision=dict(vision, enabled=True), model_revision="stale")
        self.assertEqual(self.api("/preferences")["settings"]["vision"], vision)

        # A local checked profile with a dummy key. No assistant or room is
        # started, and no image is sent to the provider.
        self.save(dict(self.config(), key=self.keys[0]))
        self.stop()
        data = json.loads(self.store.read_bytes())
        data["connections"]["openai"]["sessions"]["gpt-4.1-mini"] = {"turns": 1}
        self.store.write_text(json.dumps(data))
        self.start()

        payload = dict(vision, enabled=True)

        def assert_enabled_without_input(settings):
            self.assertNotIn("vision_target", settings)
            self.assertEqual(settings["vision"], payload)
            feed = self.api("/assistant")["vision"]
            # There is no SRT sender. The asynchronous decoder may still be
            # listening or may already be retrying, including after restart.
            self.assertIn(feed["status"], ("waiting", "retrying"))
            self.assertFalse(feed["independent"])
            self.assertFalse(feed["working"])
            self.assertEqual(feed["sent"], 0)

        def enable():
            revision = self.api("/assistant")["revision"]
            patch(400, vision=dict(payload, chat=False, timer=False), model_revision=revision)
            patch(409, vision=payload, model_revision=revision, room_id="456")
            result = patch(vision=payload, model_revision=revision)
            assert_enabled_without_input(result["settings"])

        enable()
        self.stop()
        self.start()
        assert_enabled_without_input(self.api("/preferences")["settings"])
        patch(vision=vision)
        self.assertEqual(self.api("/assistant")["vision"]["status"], "off")
        enable()
        patch(room_id="456")
        self.assertEqual(self.api("/assistant")["vision"]["status"], "off")
        self.assertEqual(self.api("/preferences")["settings"]["vision"], vision)
        enable()
        self.save(dict(self.config(), key=self.keys[1]))
        self.assertEqual(self.api("/assistant")["vision"]["status"], "off")
        self.assertFalse(self.api("/preferences")["settings"]["vision"]["enabled"])

    def test_live_preferences_restore_after_restart_and_keep_run_state_out(self):
        first = self.api("/preferences")
        voice = json.loads(self.http("/api/voices")[1])[0]["id"]
        saved = dict(room_id="000123", role=dict(name="小林",prompt="测试专用。"),
                     room_check_enabled=True, room_check_seconds=60, auto_collect=False, auto_assistant=None,
                     obs=True, voice_id=voice, feedback=dict(speak=True,bubble=False,animate=True,walk=False),
                     feedback_weights=dict(walk=0,animate=100,speak=6,bubble=1),instant_join=False,speech_motion="sequence",
                     pet_prompt="测试宠物草稿",key_preview=True,tab="join",audition_voice_id=voice,
                     audition_emotion="开心",voice_studio=True,preview_muted=True,preview_volume=43)
        self.assertEqual(first["settings"]["feedback_weights"],dict(walk=50,animate=30,speak=10,bubble=10))
        self.assertTrue(first["settings"]["instant_join"])
        self.assertEqual(first["settings"]["speech_motion"],"auto")
        payload = dict(saved,revision=first["revision"])
        self.api("/preferences",dict(payload,instant_join="false"),422)
        self.api("/preferences",dict(payload,speech_motion="unsupported"),422)
        for weight in (101,1001):
            self.api("/preferences",dict(payload,feedback_weights=dict(saved["feedback_weights"],walk=weight)),400)
        for invalid in (dict(walk=1), dict(saved["feedback_weights"],extra=1), dict(saved["feedback_weights"],speak=1.2), dict(saved["feedback_weights"],walk=-1)):
            self.api("/preferences",dict(payload,feedback_weights=invalid),422)
        for headers in ({"Origin":"https://other.invalid"},{"X-Live-Helper":None}):
            self.api("/preferences",payload,403,**headers)
        for invalid in (dict(room_id="x"),dict(voice_id="unknown"),dict(role=dict(name="",prompt="ok")),
                        dict(role=dict(name="演示",prompt="x"*1981)),dict(pet_prompt="x"*16001),
                        dict(audition_emotion="invalid"),dict(preview_volume=101)):
            self.api("/preferences",{**payload,**invalid},400)
        for extra in ('key','run_id','events','consent','rounds','active'):
            self.api("/preferences",{**payload,extra:True},422)
        response = self.api("/preferences",payload)
        self.assertEqual(response["settings"],saved)
        self.api("/preferences",payload,409)
        self.assertEqual(self.api("/assistant")["preferences_revision"],response["revision"])
        path=self.root/"data"/"live-settings.json"
        if os.name=="posix":
            self.assertEqual(path.stat().st_mode&0o777,0o600)
        self.assertEqual(json.loads(path.read_text()),saved)
        self.stop()
        self.start()
        self.assertEqual(self.api("/preferences")["settings"],saved)
        self.assertIsNone(self.api("/assistant")["active"])
        self.assertEqual(self.api("/assistant")["rows"],[])
        self.assertFalse(self.api("/assistant")["obs"]["enabled"])
        self.assertEqual(self.http("/api/collection/status")[1],b"null")
        self.assertFalse(self.store.exists())
        self.stop()
        old_weights=dict(walk=250,animate=500,speak=50,bubble=1)
        path.write_text(json.dumps(dict(saved,feedback_weights=old_weights)))
        self.start()
        scaled=self.api("/preferences")["settings"]
        self.assertEqual(scaled,dict(saved,feedback_weights=dict(walk=50,animate=100,speak=10,bubble=1)))
        self.stop()
        legacy = dict(saved,feedback=dict(speak=True,bubble=False,animate=False))
        del legacy["feedback_weights"]
        del legacy["instant_join"]
        for key in ("room_check_enabled","room_check_seconds","auto_collect","auto_assistant"):
            del legacy[key]
        path.write_text(json.dumps(legacy))
        self.start()
        migrated=self.api("/preferences")["settings"]
        self.assertEqual(migrated["feedback"],dict(legacy["feedback"],walk=False))
        self.assertEqual(migrated["feedback_weights"],first["settings"]["feedback_weights"])
        self.assertTrue(migrated["instant_join"])
        self.assertTrue(migrated["room_check_enabled"])
        self.assertEqual(migrated["room_check_seconds"],60)
        self.assertFalse(migrated["auto_collect"])
        self.assertIsNone(migrated["auto_assistant"])
        self.assertEqual(migrated["role"],saved["role"])
        self.stop()
        path.write_text("{")
        self.start()
        self.api("/preferences",expect=500)
        self.assertEqual(path.read_text(),"{")

    def test_parameters_can_be_saved_without_secrets_or_displacing_selected_provider(self):
        config = self.config()
        self.api("/configure",dict(config,parameters_only=True,key=self.keys[0]),400)
        result = self.api("/configure",dict(config,parameters_only=True))
        self.assertIsNone(result["selected"])
        profile = next(item for item in result["providers"] if item["id"]==config["provider"])
        self.assertFalse(profile["has_key"])
        self.assertIn(config["model"],profile["params"])
        self.assertIsNone(result["job"])

    def test_conflicting_tabs(self):
        def save(key):
            cmd = dict(self.config(), key=key)
            return self.http("/api/models/configure", json.dumps(cmd).encode())[0]
        with ThreadPoolExecutor(2) as executor:
            self.assertEqual(sorted(executor.map(save, self.keys[:2])), [200, 409])

    def test_problem_store_does_not_break_workbench(self):
        self.save(dict(self.config(), key=self.keys[0]))
        self.stop()
        if os.name == "posix":
            self.store.chmod(0o644)
        else:
            self.store.write_bytes(b"{")
        original = self.store.read_bytes()
        self.start()
        self.assertTrue(self.state["blocked"])
        self.assertEqual(self.http("/api/status")[0], 200)
        self.api("/configure", dict(self.config(), key=self.keys[1]), 500)
        self.assertTrue(self.store.read_bytes() == original)


if __name__ == "__main__":
    unittest.main()

"""Offline checks of the collection endpoints. Real platform calls are never issued."""

import contextlib
import json
import os
import socket
import subprocess
import time
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib import error, request

from smoke import BIN, put, service_directory


class Service(unittest.TestCase):
    browser = "0"
    room = ""
    source_port = ""

    def setUp(self):
        stack = contextlib.ExitStack()
        self.addCleanup(stack.close)
        root = Path(stack.enter_context(service_directory()))
        put(root, "data/settings.json", '{"preload_cosy":false,"preload_gpt":false}')
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = str(sock.getsockname()[1])
        self.base = f"http://127.0.0.1:{port}/api/collection/"
        process = subprocess.Popen(
            [BIN, "--host", "127.0.0.1", "--port", port],
            cwd=root,
            env=dict(
                os.environ,
                TTS_WB_HOME=str(root),
                LIVE_HELPER_SOURCE_PORT=self.source_port,
                LIVE_HELPER_ROOM_ID=self.room,
                LIVE_HELPER_BROWSER=self.browser,
                LIVE_HELPER_CHROMIUM_SYSTEMD="0",
                CHROMIUM_BIN="/missing-browser-for-offline-test",
            ),
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
        )
        self.process = process
        self.addCleanup(process.stderr.close)
        self.addCleanup(process.wait, 10)
        self.addCleanup(process.terminate)
        for _ in range(100):
            try:
                self.assertIsNone(self.api("status"))
                return
            except error.URLError:
                time.sleep(0.05)
        self.fail("Server failed to start")

    def api(self, action, data=None, origin=None):
        body = None if data is None else json.dumps(data).encode()
        req = request.Request(self.base + action, body, {"Content-Type": "application/json"})
        if origin:
            req.add_header("Origin", origin)
        with request.urlopen(req, timeout=3) as response:
            self.assertEqual(response.headers.get("Cache-Control"), "no-store")
            return json.load(response)


class Collection(Service):
    def test_no_source_never_claims_live(self):
        self.assertIsNone(self.api("status"))
        for room_id in ("862451309", "1234"):
            room = {"room_id": room_id}
            result = self.api("check", room)
            self.assertEqual(result["status"], "unknown")
            self.assertFalse(result["source"])
            self.assertFalse(result["browser"])
            self.assertEqual(result["capabilities"], [])
            self.assertIsNone(result["session_id"])
            with self.assertRaises(error.HTTPError) as failure:
                self.api("start", dict(room, session_id=""))
            self.assertEqual(failure.exception.code, 400)
        self.assertIsNone(self.api("status"))

    def test_invalid_and_cross_origin_requests(self):
        for invalid in ("", "https://invalid", "0" * 25):
            with self.assertRaises(error.HTTPError) as failure:
                self.api("check", {"room_id": invalid})
            self.assertEqual(failure.exception.code, 400)
        with self.assertRaises(error.HTTPError) as foreign:
            self.api("check", {"room_id": "1"}, origin="https://other.example")
        self.assertEqual(foreign.exception.code, 403)
        self.assertIsNone(self.api("status"))


@unittest.skipUnless(os.name == "posix", "headless source uses Unix pipes")
class BrowserCollection(Service):
    browser = "1"

    def test_requires_a_checked_live_session_before_launching_browser(self):
        room = {"room_id": "1"}
        self.assertFalse(self.api("check", room)["browser"])
        with self.assertRaises(error.HTTPError) as failure:
            self.api("start", dict(room, session_id="2"))
        self.assertEqual(failure.exception.code, 409)
        self.assertIsNone(self.api("status"))


class LocalProtocol(Service):
    """A loopback handshake with no viewer data, even in the test process."""

    room = "1"
    browser = "1"

    def setUp(self):
        self.source = socket.socket()
        self.addCleanup(self.source.close)
        self.source.settimeout(4)
        self.source.bind(("127.0.0.1", 0))
        self.source.listen()
        self.source_port = str(self.source.getsockname()[1])
        super().setUp()

    def handshake(self):
        scope = dict(room_id=self.room, session_id="2")
        for subscribe in (False, True):
            conn, _ = self.source.accept()
            conn.settimeout(4)
            with conn, conn.makefile("rb") as stream:
                self.assertEqual(json.loads(stream.readline()), dict(op="check", room_id=self.room))
                report = dict(scope, status="live", capabilities=["chat"])
                conn.sendall(json.dumps(report).encode() + b"\n")
                if subscribe:
                    request_data = json.loads(stream.readline())
                    self.assertEqual(request_data["op"], "subscribe")
                    self.assertEqual(request_data["session_id"], scope["session_id"])
                    ack = dict(scope, kind="heartbeat")
                    conn.sendall(json.dumps(ack).encode() + b"\n")
                self.assertEqual(stream.read(1), b"")

    def set_target(self, room):
        path = self.base.rsplit("collection/", 1)[0] + "models/preferences"
        with request.urlopen(path, timeout=3) as response:
            rev = json.load(response)["revision"]
        req = request.Request(path, json.dumps(dict(revision=rev, room_id=room)).encode(),
                              {"Content-Type": "application/json", "X-Live-Helper": "models"})
        with request.urlopen(req, timeout=3) as response:
            self.assertEqual(json.load(response)["settings"]["room_id"], room)

    def test_background_room_snapshot_never_subscribes_or_survives_room_change(self):
        self.assertIsNone(self.api("room"))
        self.set_target(self.room)
        conn, _ = self.source.accept()
        conn.settimeout(4)
        with conn, conn.makefile("rb") as stream:
            self.assertEqual(json.loads(stream.readline()), dict(op="check", room_id=self.room))
            self.assertTrue(self.api("room")["checking"])
            reply = dict(room_id=self.room, status="live", session_id="2", viewer_count=758,
                         capabilities=["join", "chat"])
            conn.sendall(json.dumps(reply).encode() + b"\n")
            self.assertEqual(stream.read(1), b"")
        for _ in range(40):
            status = self.api("room")
            if not status["checking"]:
                break
            time.sleep(.02)
        self.assertEqual((status["status"], status["viewer_count"]), ("live", 758))
        self.assertIsNone(self.api("status"))
        self.assertTrue(status["checked_at"])
        self.set_target("")
        self.assertIsNone(self.api("room"))

    def test_replacing_the_target_discards_an_inflight_result(self):
        self.set_target(self.room)
        conn, _ = self.source.accept()
        conn.settimeout(4)
        with conn, conn.makefile("rb") as stream:
            self.assertEqual(json.loads(stream.readline())["op"], "check")
            self.set_target("")
            reply = dict(room_id=self.room, status="live", session_id="2", viewer_count=999,
                         capabilities=["join"])
            conn.sendall(json.dumps(reply).encode() + b"\n")
            self.assertEqual(stream.read(1), b"")
        self.assertIsNone(self.api("room"))
        self.assertIsNone(self.api("status"))

    def test_adapter_precedence_duplicate_start_and_stop(self):
        with ThreadPoolExecutor(max_workers=1) as worker:
            done = worker.submit(self.handshake)
            checked = self.api("check", dict(room_id=self.room, check_details=True))
            self.assertTrue(checked["source"])
            self.assertFalse(checked["browser"])
            self.assertIsNone(self.api("status"))
            scope = dict(room_id=self.room, session_id=checked["session_id"])
            started = self.api("start", scope)
            self.assertIsNone(started["stopped_at"])
            self.assertEqual(started["phase"], "waiting")
            with self.assertRaises(error.HTTPError) as duplicate:
                self.api("start", scope)
            self.assertEqual(duplicate.exception.code, 409)
            self.assertEqual(self.api("status")["run_id"], started["run_id"])
            stopped = self.api("stop", dict(run_id=started["run_id"]))
            self.assertEqual(stopped["stop_reason"], "manual")
            self.assertEqual(stopped["events"], [])
            self.assertEqual(stopped["phase"], "stopped")
            done.result(timeout=5)
        self.process.terminate()
        logs = self.process.communicate(timeout=6)[1].decode("utf-8", "replace")
        self.assertIn("collection action=start source=local phase=waiting", logs)
        self.assertIn("collection action=stop source=local phase=stopped", logs)
        self.assertNotIn(started["run_id"], logs)
        self.assertNotIn("room_id", logs)
        self.assertNotIn("session_id", logs)


if __name__ == "__main__":
    unittest.main()

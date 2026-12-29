"""Room automation against a local source with no platform or inference calls."""
import json
import queue
import select
import socketserver
import threading
import time
import unittest

import test_models


class Source(socketserver.StreamRequestHandler):
    def handle(self):
        server = self.server
        self.connection.settimeout(40)
        request = json.loads(self.rfile.readline())
        if request != {"op": "check", "room_id": "12"}:
            server.invalid.set()
            return
        server.probes.append(time.monotonic())
        session = server.session
        state = dict(room_id="12", session_id=session)
        report = dict(state, status="live" if session else "offline",
                      capabilities=server.capabilities)
        self.wfile.write(json.dumps(report).encode() + b"\n")
        data = self.rfile.readline()
        if not data:
            return
        start = json.loads(data)
        if not session or start["op"] != "subscribe" or start["session_id"] != session:
            server.invalid.set()
            return
        # A stopped subscriber can still be waiting for EOF when the next
        # subscription starts. Only the new connection may consume its events.
        messages = queue.SimpleQueue()
        server.messages = messages
        server.subscriptions.append(session)
        server.subscribing.set()
        if not server.allow.wait(5):
            return
        try:
            frames = [dict(state, kind="heartbeat")]
            if server.emit_first:
                # Deliver the first events in the same write as the handshake.
                join = dict(state, kind="join", nickname="模拟观众", event_id="1",
                            occurred_at=start["since"])
                frames.extend([dict(join, event_id="old", occurred_at=start["since"] - 1),
                               join, join, dict(join, kind="chat", event_id="2", text="模拟发言")])
            self.wfile.write(b"".join(json.dumps(f).encode() + b"\n" for f in frames))
            while not server.end.wait(.05):
                # Detect a closed subscriber without sending audience messages.
                if select.select([self.connection], [], [], 0)[0]:
                    return
                if not messages.empty():
                    batch = messages.get_nowait()
                    for event in batch:
                        frame = dict(state, occurred_at=start["since"], **event)
                        self.wfile.write(json.dumps(frame).encode() + b"\n")
            self.wfile.write(json.dumps(dict(state, kind="ended")).encode() + b"\n")
        except OSError:
            pass


class RoomStart(unittest.TestCase):
    def setUp(self):
        source = self.source = socketserver.ThreadingTCPServer(("127.0.0.1", 0), Source)
        source.daemon_threads = True
        source.capabilities = ["chat", "join"]
        source.session = "101"
        source.emit_first = False
        source.probes = []
        source.subscriptions = []
        source.invalid = threading.Event()
        source.subscribing = threading.Event()
        source.allow = threading.Event()
        source.allow.set()
        source.end = threading.Event()
        threading.Thread(target=source.serve_forever, args=(.03,), daemon=True).start()
        self.addCleanup(source.server_close)
        self.addCleanup(source.shutdown)
        self.addCleanup(source.allow.set)
        self.addCleanup(source.end.set)
        client = self.client = test_models.Models()
        self.addCleanup(client.doCleanups)
        client.monitor = "1"
        client.room = "12"
        client.source_port = str(source.server_address[1])
        client.setUp()
        self.api = client.api

    def model(self):
        # Seed a successful test on disk. No channel is allowed to infer,
        # including idle turns. Never contact a provider or start an agent.
        self.patch(feedback=dict(walk=False, animate=False, speak=False, bubble=False))
        self.client.save(dict(self.client.config(), key=self.client.keys[0]))
        self.client.stop()
        data = json.loads(self.client.store.read_bytes())
        data["connections"]["openai"]["sessions"]["gpt-4.1-mini"] = {"turns": 1}
        self.client.store.write_text(json.dumps(data))
        self.client.start()
        self.assertTrue(self.api("/assistant")["ready"])

    def patch(self, expect=200, **fields):
        rev = self.api("/preferences")["revision"]
        return self.api("/preferences", dict(revision=rev, **fields), expect)

    def configure(self, collect, assistant, **fields):
        cmd = dict(room_id="12", auto_collect=collect, auto_assistant=assistant, **fields)
        if assistant:
            cmd["model_revision"] = self.api("/assistant")["revision"]
        return self.patch(**cmd)["settings"]

    def capture(self, action="status", body=None):
        code, output = self.client.http("/api/collection/" + action,
                                        None if body is None else json.dumps(body).encode())
        self.assertEqual(code, 200, (code, output))
        return json.loads(output)

    def check(self):
        return self.capture("check", dict(room_id="12", check_details=True))

    def until(self, probe, seconds=5):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            result = probe()
            if result:
                return result
            time.sleep(.04)
        self.fail("expected room transition did not occur")

    def running(self):
        status = self.capture()
        return status if status and status["stopped_at"] is None else None

    def test_automatic_capture_and_assistant_hold_across_restart(self):
        self.model()
        self.configure(True, True, room_check_seconds=15)
        run = self.until(self.running)
        task = self.until(lambda: self.api("/assistant")["active"])
        self.assertEqual(task["run_id"], run["run_id"])
        self.assertFalse(any(task["feedback"].values()))
        self.assertEqual(self.source.subscriptions, ["101"])
        self.assertFalse(self.capture("room")["checking"])
        self.api("/assistant/stop", {"id": task["id"]})
        self.assertIsNotNone(self.running())
        self.assertIsNone(self.api("/assistant")["active"])
        self.capture("stop", {"run_id": run["run_id"]})
        self.client.stop()
        self.client.start()
        self.until(lambda: self.capture("room")["auto_collect_held"])
        self.assertIsNone(self.running())
        self.check()
        self.assertEqual(self.source.subscriptions, ["101"])
        self.capture("start", dict(room_id="12", session_id="101"))
        self.assertIsNone(self.api("/assistant")["active"])
        self.source.end.set()
        self.until(lambda: not self.running())
        self.source.end.clear()
        self.source.session = "102"
        self.check()
        run2 = self.until(self.running)
        self.assertNotEqual(run["run_id"], run2["run_id"])
        self.assertEqual(self.until(lambda: self.api("/assistant")["active"])["run_id"], run2["run_id"])
        self.assertEqual(self.source.subscriptions, ["101", "101", "102"])
        self.assertFalse(self.source.invalid.is_set())
        self.source.end.set()
        self.until(lambda: not self.running())
        self.assertIsNone(self.api("/assistant")["active"])

    def test_first_join_and_chat_arrive_with_subscription(self):
        self.model()
        self.source.emit_first = True
        self.configure(True, True)
        run = self.until(self.running)
        self.until(lambda: self.capture()["chat_count"])
        status = self.capture()
        self.assertEqual([e["kind"] for e in status["events"]], ["join", "chat"])
        self.assertEqual(status["event_count"], 2)
        self.assertEqual(self.api("/assistant")["active"]["run_id"], run["run_id"])
        self.assertEqual(self.source.subscriptions, ["101"])

    def test_manual_capture_automatic_assistant_and_revocation(self):
        self.model()
        self.configure(False, True, room_check_enabled=False)
        self.check()
        self.assertIsNone(self.running())
        self.assertIsNone(self.api("/assistant")["active"])
        run = self.capture("start", dict(room_id="12", session_id="101"))
        task = self.api("/assistant")["active"]
        self.assertEqual(task["run_id"], run["run_id"])
        self.patch(auto_assistant=False)
        self.assertEqual(task["id"], self.api("/assistant")["active"]["id"])
        self.api("/assistant/stop", {"id": task["id"]})
        self.configure(False, True)
        self.assertNotEqual(self.api("/assistant")["active"]["id"], task["id"])
        self.capture("stop", {"run_id": run["run_id"]})
        self.assertIsNone(self.api("/assistant")["active"])
        self.client.state = self.api()
        self.client.save(dict(self.client.config(), key=self.client.keys[1]))
        self.assertIsNone(self.api("/preferences")["settings"]["auto_assistant"])
        self.assertEqual(self.source.subscriptions, ["101"])

    def test_timer_waits_for_live_source_and_never_duplicates(self):
        self.source.session = None
        self.configure(True, False, room_check_seconds=15)
        self.until(lambda: self.capture("room")["status"] == "offline")
        self.assertIsNone(self.running())
        self.source.session = "200"
        run = self.until(self.running, 20)
        self.assertEqual(run["session_id"], "200")
        self.assertGreaterEqual(self.source.probes[1] - self.source.probes[0], 14.9)
        self.assertIsNone(self.api("/assistant")["active"])
        self.patch(room_check_seconds=90)
        self.assertEqual(self.running()["run_id"], run["run_id"])
        self.assertEqual(self.source.subscriptions, ["200"])
        self.assertEqual(len(self.source.probes), 3)

    def test_inflight_grant_revoked_and_source_required(self):
        self.source.capabilities = []
        self.configure(True, False, room_check_enabled=False)
        self.check()
        self.assertFalse(self.source.subscriptions)
        self.source.capabilities = ["join"]
        self.source.allow.clear()
        self.check()
        self.assertTrue(self.source.subscribing.wait(2))
        self.assertTrue(self.capture("room")["starting"])
        self.patch(auto_collect=False)
        self.source.allow.set()
        self.assertFalse(self.capture("room")["starting"])
        self.check()
        self.assertIsNone(self.running())
        self.assertEqual(self.source.subscriptions, ["101"])

    def test_rules_have_explicit_scope_and_validate_before_saving(self):
        for value in [0, 14, 3601]:
            self.patch(400, room_check_seconds=value)
        for fields in [dict(room_check_enabled=1), dict(room_check_seconds=15.5),
                       dict(auto_collect="yes"), dict(auto_assistant={}), dict(assistant_hold="1")]:
            self.patch(422, **fields)
        self.patch(400, auto_collect=True)
        self.patch(400, room_id="13", auto_collect=True)
        self.patch(409, room_id="12", auto_assistant=True, model_revision="stale")
        self.patch(400, room_id="12", auto_assistant=True, model_revision=self.api("/assistant")["revision"])
        self.assertEqual(self.api("/preferences")["settings"]["room_id"], "")
        self.model()
        self.configure(True, True, room_check_enabled=False)
        settings = self.patch(room_id="")["settings"]
        self.assertFalse(settings["auto_collect"])
        self.assertIsNone(settings["auto_assistant"])
        self.assertIsNone(self.capture("room"))
        self.assertFalse(self.source.probes)


if __name__ == "__main__":
    unittest.main()

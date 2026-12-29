"""End-to-end visitor rules. Synthetic adapter only, no model or platform traffic."""
import json
import os
import unittest
from uuid import uuid4

import test_room_start


class Visitors(unittest.TestCase):
    def setUp(self):
        fixture = self.fixture = test_room_start.RoomStart()
        self.addCleanup(fixture.doCleanups)
        fixture.setUp()
        self.client = fixture.client
        self.source = fixture.source
        self.api = fixture.api
        fixture.configure(False, False, room_check_enabled=False)
        self.start()

    def start(self):
        self.fixture.check()
        self.fixture.capture("start", dict(room_id="12", session_id=self.source.session))

    def stop(self):
        run = self.fixture.running()
        self.fixture.capture("stop", {"run_id": run["run_id"]})

    def emit(self, *items):
        before = self.fixture.running()["event_count"]
        events = []
        for kind, name, account in items:
            frame = dict(event_id=uuid4().hex, kind=kind, nickname=name, viewer_id=account)
            if kind == "chat":
                frame["text"] = "模拟私有聊天正文"
            events.append(frame)
        # A replay on the wire never changes the profile counters.
        self.source.messages.put(events + [events[-1]])
        self.fixture.until(lambda: self.fixture.running()["event_count"] == before + len(items))

    def query(self, **args):
        return self.api("/visitors", args)

    def edit(self, item, expect=200, **changes):
        body = {k: item[k] for k in ("id", "revision", "alias", "is_host", "ignored", "shared")}
        body["room_id"] = "12"
        return self.api("/visitors/edit", {**body, **changes}, expect)

    def test_gifts_use_existing_aliases_but_do_not_create_or_edit_visitors(self):
        self.stop()
        self.source.capabilities = ["chat", "join", "gift"]
        self.start()
        self.emit(("chat", "模拟访客", "speaker"))
        self.edit(self.query()["rows"][0], alias="小满")
        before = self.query()["rows"]
        gift = dict(kind="gift", event_id="present", nickname="模拟访客",
                    viewer_id="speaker", text="送出了小心心 ×2")
        other = dict(gift, event_id="other", nickname="陌生访客", viewer_id="unknown")
        self.source.messages.put([gift, gift, other])
        self.fixture.until(lambda: self.fixture.running()["gift_count"] == 2)
        run = self.fixture.running()
        self.assertEqual((run["event_count"], run["chat_count"]), (3, 1))
        self.assertEqual(run["events"][-2]["visitor"]["alias"], "小满")
        self.assertEqual(run["events"][-1]["visitor"]["id"], 0)
        self.assertEqual(self.query()["rows"], before)
        self.assertEqual(self.fixture.patch(tab="gift")["settings"]["tab"], "gift")
        self.stop()
        self.assertEqual(self.fixture.capture()["events"], [])

    def test_room_history_and_rules_survive_restart(self):
        self.emit(("join", "模拟甲", "acct-private-a"), ("join", "模拟甲", "acct-private-a"),
                  ("chat", "模拟甲", "acct-private-a"), ("chat", "模拟甲", "acct-private-b"))
        rows = self.query()["rows"]
        self.assertEqual(len(rows), 2)
        person = next(r for r in rows if r["joins"])
        self.assertTrue(person["stable"])
        self.assertEqual((person["joins"], person["chats"], person["sessions"]), (2, 1, 1))
        self.edit(person, alias=" 小满 ", is_host=True)
        self.edit(person, 409, ignored=True)
        self.assertEqual(len(self.query(filter="hosts")["rows"]), 1)
        self.assertEqual(self.query(search="小满")["rows"][0]["id"], person["id"])
        current = self.fixture.running()
        self.assertFalse(current["events"][-1]["visitor"]["is_host"])
        self.assertTrue(current["events"][0]["visitor"]["is_host"])
        self.assertNotIn("acct-private", json.dumps(current))
        self.stop()
        self.assertEqual(self.query(current=True)["rows"], [])
        self.client.stop()
        self.client.start()
        self.source.session = "102"
        self.start()
        self.emit(("join", "模拟改名", "acct-private-a"), ("chat", "模拟改名", "acct-private-a"))
        person2, = self.query(search="小满")["rows"]
        self.assertEqual(person2["nickname"], "模拟改名")
        self.assertEqual((person2["joins"], person2["chats"], person2["sessions"]), (3, 2, 2))
        self.assertEqual(person2["id"], person["id"])
        self.assertEqual(self.query(current=True)["rows"][0]["joins"], 1)
        self.assertEqual(self.query(filter="spoke")["totals"]["spoke"], 2)
        self.edit(person2, ignored=True)
        self.assertTrue(self.fixture.running()["events"][0]["visitor"]["ignored"])
        self.assertEqual(self.query(filter="ignored")["totals"]["ignored"], 1)
        self.stop()
        self.client.stop()
        folder = self.client.root / "data" / "visitors"
        for path in folder.iterdir():
            data = path.read_bytes()
            self.assertNotIn("模拟私有聊天正文".encode(), data)
            self.assertNotIn(b"acct-private", data)
            if os.name == "posix":
                self.assertEqual(path.stat().st_mode & 0o077, 0)

    def test_unidentified_names_need_an_explicit_rule_across_broadcasts(self):
        self.emit(("join", "模拟同名", None), ("chat", "模拟同名", None))
        first, = self.query()["rows"]
        self.edit(first, ignored=True)
        self.stop()
        self.source.session = "103"
        self.start()
        self.emit(("join", "模拟同名", None), ("join", "模拟同名", "fixed"))
        self.assertEqual(len(self.query()["rows"]), 3)
        self.assertFalse(any(row["ignored"] for row in self.query(current=True)["rows"]))
        old, = self.query(filter="ignored")["rows"]
        self.edit(old, alias="模拟别名", shared=True)
        self.assertEqual(self.query()["totals"]["ignored"], 2)
        no_id, account = self.fixture.running()["events"]
        self.assertTrue(no_id["visitor"]["ignored"])
        self.assertFalse(account["visitor"]["ignored"])
        self.stop()
        self.source.session = "104"
        self.start()
        self.emit(("chat", "模拟同名", None))
        visitor, = self.query(current=True)["rows"]
        self.assertTrue(visitor["ignored"] and visitor["shared"])
        self.assertEqual(visitor["alias"], "模拟别名")
        self.edit(visitor, shared=False, alias="", ignored=False)
        self.assertFalse(self.query(current=True)["rows"][0]["ignored"])
        self.assertTrue(self.query(filter="ignored")["rows"][0]["id"] == first["id"])

    def test_pagination_and_validation(self):
        self.emit(*[("chat", f"模拟{i}", f"id-{i}") for i in range(62)])
        self.assertEqual(len(self.fixture.running()["events"]), 50)
        data = self.query()
        self.assertEqual(data["totals"], dict(all=62, joined=0, spoke=62, ignored=0, hosts=0))
        self.assertEqual(len(data["rows"]), 50)
        self.assertEqual(len(self.query(page=2)["rows"]), 12)
        person = data["rows"][0]
        self.edit(person, 409, room_id="999")
        self.edit(person, 400, alias="太" * 25)
        self.edit(person, 400, alias="a\nb")
        self.edit(person, 400, shared=True, alias="越界")
        self.edit(person, 422, random_field=True)
        self.api("/visitors", dict(room_id="999"), 422)
        self.api("/visitors", {}, 403, **{"X-Live-Helper": None})
        self.api("/visitors/edit", {}, 403, Origin="https://other.invalid")
        self.edit(person, alias="<b>模拟</b>")
        self.assertEqual(self.query(search="<b>")["rows"][0]["alias"], "<b>模拟</b>")
        self.stop()
        self.fixture.patch(room_id="")
        self.assertEqual(self.query()["rows"], [])
        self.edit(person, 409)


if __name__ == "__main__":
    unittest.main()

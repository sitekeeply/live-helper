"""Synthetic transparent PNGs and ZIPs on a fresh loopback-only service."""
import io
import json
import random
import stat
import struct
import unittest
import zipfile
import zlib

import test_models


def atlas(width=128, height=64, alpha=True, noise=False):
    """Four distinct test cells. No platform or user assets are needed."""
    def chunk(kind, data):
        return (struct.pack(">I", len(data)) + kind + data +
                struct.pack(">I", zlib.crc32(kind + data)))

    pixels = bytearray()
    colors = [b"\x37\x41\xcd", b"\x23\xb7\x94", b"\xff\x9d\x25", b"\xd1\x31\x66"]
    rng = random.Random(42)
    for y in range(height):
        pixels.append(0)
        for x in range(width):
            cell = (x * 2 // width) + (y * 2 // height) * 2
            pixels.extend(rng.randbytes(3) if noise else colors[cell])
            pixels.append(0 if alpha and x % (width // 2) < 5 else 255)
    return (b"\x89PNG\r\n\x1a\n" +
            chunk(b"IHDR", struct.pack(">2I5B", width, height, 8, 6, 0, 0, 0)) +
            chunk(b"tEXt", b"Origin\x00fixture-metadata") +
            chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b""))


def manifest():
    return dict(version=1, name="测试宠物", columns=2, rows=2, actions=[
        dict(id="idle", label="待机", frames=[0], frame_ms=250),
        dict(id="heart", label="比心", frames=[1, 2, 3], frame_ms=500),
        dict(id="dance", label="转圈", frames=[3, 1, 2], frame_ms=300),
    ])


def pack(config=None, png=None, folder="", extra=None, method=zipfile.ZIP_DEFLATED):
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", compression=method) as archive:
        if folder:
            archive.writestr(folder, b"")
        archive.writestr(folder+"pet.json", json.dumps(config or manifest()).encode())
        archive.writestr(folder+"sprites.png", atlas() if png is None else png)
        if extra is not None:
            archive.writestr(extra, b"unexpected")
    return buf.getvalue()


class Pets(unittest.TestCase):
    def setUp(self):
        self.service = test_models.Models()
        self.addCleanup(self.service.doCleanups)
        self.service.setUp()
        self.api = self.service.api
        self.http = self.service.http
        self.initial = self.api("/pets")

    def upload(self, payload, expect=200, revision=None, **headers):
        h = {"Content-Type": "application/zip",
             "X-Pet-Revision": revision or self.initial["revision"], **headers}
        code, data = self.http("/api/models/pets/import", payload, **h)
        self.assertEqual(code, expect, data[:160])
        if code == 200:
            return json.loads(data)

    def test_round_trip_import_select_custom_actions_save_and_restart(self):
        self.assertEqual(self.initial["selected"], "builtin")
        self.assertEqual(len(self.initial["manifest"]["actions"]), 6)
        png = atlas(noise=True)
        package = pack(png=png, folder="pet/")
        self.assertGreater(len(package), 16384)
        result = self.upload(package)
        pet = result["selected"]
        self.assertRegex(pet, r"^[0-9a-f]{64}$")
        self.assertEqual(result["manifest"]["actions"], manifest()["actions"])
        self.assertEqual(result["manifest"]["anchor"], [50, 100])
        code, image = self.http("/api/models/pets/"+pet+"/image")
        self.assertEqual(code, 200)
        self.assertTrue(image.startswith(b"\x89PNG"))
        self.assertNotIn(b"fixture-metadata", image)
        self.assertEqual(self.http("/api/models/pets/"+("0"*64)+"/image")[0], 404)
        self.assertEqual(self.http("/api/models/pets/builtin/image")[0], 404)
        actions = result["manifest"]["actions"]
        actions.append(dict(id="jump_high", label="高高跳", frames=[3, 2, 1, 0], frame_ms=250))
        edited = self.api("/pets/actions", dict(revision=result["revision"], id=pet, actions=actions))
        switched = self.api("/pets/select", dict(revision=edited["revision"], id="builtin"))
        restored = self.upload(pack(png=png, method=zipfile.ZIP_STORED), revision=switched["revision"])
        self.assertEqual(restored["selected"], pet)
        self.assertEqual(len(restored["pets"]), 2)
        self.assertEqual(restored["manifest"]["actions"], actions)
        self.service.stop()
        self.service.start()
        after = self.api("/pets")
        self.assertEqual(after["selected"], pet)
        self.assertEqual(after["manifest"], restored["manifest"])
        self.assertEqual(self.http("/api/models/pets/"+pet+"/image"), (200, image))

    def test_headers_bad_packages_and_invalid_images_leave_selection_intact(self):
        good = pack()
        self.upload(good, 403, Origin="https://other.invalid")
        self.upload(good, 403, **{"X-Live-Helper": None})
        self.upload(good, 409, revision="old")
        link = zipfile.ZipInfo("alias")
        link.create_system = 3
        link.external_attr = (stat.S_IFLNK | 0o777) << 16
        for bad in [b"broken", pack(extra="run.js"), pack(extra="../test"),
                    pack(extra="C:\\other"), pack(extra=link), pack(png=b"broken"),
                    pack(png=atlas(width=127)), pack(png=atlas(alpha=False)),
                    pack(png=atlas()[:100]), pack(png=b"x"*(16*1024*1024+1)),
                    pack(dict(manifest(), script="not allowed")),
                    pack(dict(manifest(), columns=0)), pack(dict(manifest(), bubble=[-1, 10])),
                    pack(dict(manifest(), name="<img>"))]:
            self.upload(bad, 400)
        self.assertEqual(self.api("/pets"), self.initial)
        self.assertFalse((self.service.root/"data"/"pets"/"library.json").exists())

    def test_edited_actions_and_timing_are_checked_and_versioned(self):
        rev = self.initial["revision"]
        fixed = manifest()["actions"][0]
        for changes in [dict(id="idle"), dict(id="1wave"), dict(id="a/b"), dict(label="待机"),
                        dict(label="<hi>"), dict(frames=[]), dict(frames=[6]), dict(frame_ms=39),
                        dict(frame_ms=3001), dict(frames=[1]*121), dict(frames=[1]*31),
                        dict(untrusted=True)]:
            bad = dict(manifest()["actions"][1], **changes)
            self.api("/pets/actions", dict(id="builtin", revision=rev, actions=[fixed, bad]),
                     422 if "untrusted" in changes else 400)
        self.api("/pets/actions", dict(id="builtin", revision=rev, actions=[manifest()["actions"][1]]), 400)
        for interval, gap in [(0, 3000), (601, 1000), (3, 950), (12, 30001), (3, 1750)]:
            self.api("/pets/timing", dict(revision=rev, interval=interval, gap_ms=gap), 400)
        cmd = dict(revision=rev, interval=7, gap_ms=1500)
        timing = self.api("/pets/timing", cmd)
        self.api("/pets/timing", cmd, 409)
        self.api("/pets/select", dict(id="builtin", revision=rev), 409)
        self.upload(pack(), 409)
        self.assertEqual(timing["timing"], dict(interval=7, gap_ms=1500))
        state = self.api("/assistant")
        self.assertEqual((state["interval"], state["gap_ms"]), (7, 1500))
        self.assertIsNone(state["active"])
        self.assertEqual(state["rows"], [])
        self.service.stop()
        self.service.start()
        self.assertEqual(self.api("/pets")["timing"], timing["timing"])

    def test_unreadable_store_is_left_alone(self):
        self.service.stop()
        directory = self.service.root / "data" / "pets"
        directory.mkdir(exist_ok=True)
        store = directory / "library.json"
        store.write_bytes(b"unreadable")
        self.service.start()
        state = self.api("/pets")
        self.assertTrue(state["blocked"])
        self.api("/pets/timing", dict(revision=state["revision"], interval=10, gap_ms=1000), 400)
        self.assertEqual(store.read_bytes(), b"unreadable")


if __name__ == "__main__":
    unittest.main()

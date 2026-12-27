import hashlib
import json
import re
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
import zipfile
from io import BytesIO
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "packaging/runtime"))
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "packaging"))
import install
from build_msi import NS, make_source
from build_native import assets, stage_docs


class Download(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.file = self.root / "voice.pt"
        self.sha = hashlib.sha256(b"complete").hexdigest()

    def test_resume_check_and_reuse(self):
        partial = self.root / "voice.pt.part"
        partial.write_bytes(b"com")
        response = BytesIO(b"plete")
        response.status = 206
        response.headers = {"Content-Range": "bytes 3-7/8"}
        with patch.object(install, "urlopen", return_value=response) as get:
            for _ in range(2):
                install.fetch("https://example.org/model", self.file, self.sha, 8)
        self.assertEqual(get.call_count, 1)
        self.assertEqual(get.call_args[0][0].get_header("Range"), "bytes=3-")
        self.assertEqual(self.file.read_bytes(), b"complete")
        self.assertFalse(partial.exists())

    def test_alternate_source_must_match_checksum(self):
        self.file.write_bytes(b"old")

        def invalid(*args, **kwargs):
            response = BytesIO(b"tampered")
            response.status = 200
            return response

        with (
            patch.object(install, "urlopen", side_effect=invalid) as get,
            patch.object(install.time, "sleep"),
        ):
            with self.assertRaisesRegex(OSError, "checksum"):
                install.fetch("https://first.example", self.file, self.sha, 8, "https://second.example")
        self.assertEqual(get.call_args_list[1][0][0].full_url, "https://second.example")
        self.assertEqual(self.file.read_bytes(), b"old")

    def test_zip_traversal(self):
        archive = self.root / "bad.zip"
        with zipfile.ZipFile(archive, "w") as data:
            data.writestr("top/../bad", "outside")
        with self.assertRaises(ValueError):
            install.unpack(archive, self.root / "assets")
        self.assertFalse((self.root / "bad").exists())

    def test_defaults_include_both_engines_and_matching_weights(self):
        models = json.loads((install.HERE / "models.json").read_text(encoding="utf-8"))
        self.assertEqual(len(models), 2)
        files = {key for model in models for key in model["files"]}
        self.assertTrue(
            {
                "llm.pt",
                "flow.pt",
                "s1v3.ckpt",
                "v2Pro/s2Gv2ProPlus.pth",
                "sv/pretrained_eres2netv2w24s4ep4.ckpt",
            }
            <= files
        )
        for model in models:
            self.assertRegex(model["revision"], r"^[a-f0-9]{40}$")
            for size, sha in model["files"].values():
                self.assertGreater(size, 0)
                self.assertRegex(sha, r"^[a-f0-9]{64}$")

    def test_packaged_readmes_have_working_local_links(self):
        stage_docs(self.root)
        for name in ("README.md", "README.zh-CN.md"):
            contents = (self.root / name).read_text(encoding="utf-8")
            self.assertIn("](env.example)", contents)
            self.assertIn("](system_voice.py)", contents)
            self.assertIn("https://github.com/sitekeeply/live-helper/releases/latest", contents)
            self.assertIn("https://github.com/sitekeeply/live-helper/blob/main/.github/", contents)
            for target in ("docs/model-access.md#", "docs/obs.md#", "src/models/assistant-system.txt"):
                self.assertIn("](https://github.com/sitekeeply/live-helper/blob/main/" + target, contents)
            for package in assets("0.0.1"):
                self.assertIn(package, contents)
            if name == "README.md":
                self.assertNotRegex(contents, r"[\u3400-\u9fff]")
                self.assertIn("[Chinese edition](README.zh-CN.md)", contents)
            else:
                self.assertIn("[英文版](README.md)", contents)
                for heading in re.findall(r"^#+ (.+)$", contents, re.MULTILINE):
                    self.assertRegex(heading, r"[\u3400-\u9fff]")
            for link in re.findall(r"\]\(([^)]+)\)", contents):
                if not link.startswith(("http://", "https://")):
                    self.assertTrue((self.root / link).is_file(), link)
        self.assertFalse((self.root / ".env").exists())

    def test_windows_service_and_release_assets(self):
        stage = self.root / "stage"
        stage.mkdir()
        for binary in ("uv.exe", "tts-workbench.exe"):
            (stage / binary).touch()
        source = self.root / "installer.wxs"
        make_source(stage, "1.2.3", source)
        document = ET.parse(source)
        service = document.find(f".//{{{NS}}}ServiceInstall")
        self.assertEqual(service.get("Name"), "TTSWorkbench")
        self.assertEqual(service.get("Start"), "auto")
        self.assertEqual(service.get("Arguments"), "--service")
        self.assertEqual(service.get("Account"), r"NT AUTHORITY\LocalService")
        self.assertEqual(document.find(f".//{{{NS}}}MajorUpgrade").get("AllowSameVersionUpgrades"), "yes")
        self.assertIsNone(document.find(f".//{{{NS}}}Shortcut"))
        self.assertEqual(len(set(assets("1.2.3"))), 5)

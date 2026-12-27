import hashlib
import json
import os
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
import native
from build_msi import NS, make_source
from build_native import assets, stage_docs
from build_runtime import interpreter_binaries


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

    def test_wheel_layout_and_unsafe_paths(self):
        archive = self.root / "sample.whl"
        target = self.root / "libs"
        with zipfile.ZipFile(archive, "w") as wheel:
            wheel.writestr("demo.data/platlib/module.py", "OK")
            wheel.writestr("demo.data/scripts/python", "skip")
            wheel.writestr("nested/data.txt", "hello")
        install.extract_wheel(archive, target)
        self.assertEqual((target / "module.py").read_text(), "OK")
        self.assertEqual((target / "nested/data.txt").read_text(), "hello")
        self.assertFalse(list(target.rglob("python")))
        for name in ("../bad", "a/../../bad", r"..\bad", "C:/bad", "/bad"):
            with zipfile.ZipFile(archive, "w") as wheel:
                wheel.writestr(name, "bad")
            with self.assertRaises(ValueError):
                install.extract_wheel(archive, target)
        self.assertFalse((self.root / "bad").exists())

    def test_windows_abi_forwarder_comes_from_base_interpreter(self):
        base = self.root / "base python"
        base.mkdir()
        (base / "python310.dll").touch()
        with patch.object(sys, "base_prefix", str(base)), patch.object(sys, "platform", "win32"):
            with self.assertRaisesRegex(FileNotFoundError, "python3.dll"):
                interpreter_binaries()
            abi = base / "python3.dll"
            abi.touch()
            self.assertEqual(interpreter_binaries(), ["--add-binary", f"{abi}{os.pathsep}."])
        with patch.object(sys, "platform", "darwin"):
            self.assertEqual(interpreter_binaries(), [])

    def test_private_windows_dlls_follow_the_engine_and_restore_path(self):
        archive = self.root / "mkl.whl"
        packages = self.root / "cosy"
        with zipfile.ZipFile(archive, "w") as wheel:
            wheel.writestr("mkl.data/data/Library/bin/mkl_intel_thread.1.dll", b"stub")
        install.extract_wheel(archive, packages)
        directory = packages / "Library" / "bin"
        self.assertTrue((directory / "mkl_intel_thread.1.dll").is_file())

        with (
            patch.object(native.sys, "platform", "win32"),
            patch.object(native.os, "add_dll_directory", create=True) as register,
            patch.dict(native.os.environ, PATH="ffmpeg"),
        ):
            with self.assertRaisesRegex(RuntimeError, "import failed"):
                with native.engine_dlls(packages):
                    register.assert_called_once_with(str(directory))
                    register.return_value.__exit__.assert_not_called()
                    self.assertEqual(native.os.environ["PATH"].split(native.os.pathsep),
                                     [str(directory), "ffmpeg"])
                    raise RuntimeError("import failed")
            register.return_value.__exit__.assert_called_once()
            self.assertEqual(native.os.environ["PATH"], "ffmpeg")
            with native.engine_dlls(self.root / "gpt"):
                self.assertEqual(native.os.environ["PATH"], "ffmpeg")
            register.assert_called_once()
            native.os.environ["PATH"] = ""
            with native.engine_dlls(packages):
                self.assertEqual(native.os.environ["PATH"], str(directory))
            self.assertEqual(native.os.environ["PATH"], "")

    def test_offline_packages_retry_reuse_and_atomic_activation(self):
        archive = self.root / "sample.whl"
        with zipfile.ZipFile(archive, "w") as wheel:
            wheel.writestr("torch/__init__.py", "OK")
            wheel.writestr("imageio_ffmpeg/binaries/ffmpeg-test", b"sample")
        item = {"name": archive.name, "sha256": install.digest(archive)}
        plans = {kind: {"cpu": [item]} for kind in ("cosy", "gpt")}
        with (
            patch.dict(install.os.environ, TTS_WB_DEVICE="cpu"),
            patch.object(install, "HERE", self.root),
            patch.object(install, "plans", return_value=plans),
            patch.object(install, "report"),
            patch.object(install, "urlopen", side_effect=AssertionError("Unexpected network")),
        ):
            install.install_packages(self.root)
            previous = (self.root / "packages/active.json").read_bytes()
            for kind in plans:
                site = install.package_dir(self.root, kind)
                self.assertTrue((site / "torch/__init__.py").is_file())
            with patch.object(install, "extract_wheel", side_effect=AssertionError("Unexpected reinstall")):
                install.install_packages(self.root)
            plans["gpt"]["cpu"] = [dict(item, sha256="0" * 64)]
            with self.assertRaisesRegex(ValueError, "damaged"):
                install.install_packages(self.root)
            self.assertEqual(previous, (self.root / "packages/active.json").read_bytes())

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
            self.assertIn("github.com/sitekeeply/live-helper/blob/main/examples/system_voice.py)", contents)
            self.assertTrue((self.root / "LICENSE").is_file())
            self.assertFalse(list(self.root.glob("*.py")))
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
        for binary in ("live-helper-runtime.exe", "tts-workbench.exe"):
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
        names = set(assets("1.2.3"))
        self.assertEqual(len(names), 9)
        for suffix in ("windows-x64.exe", "linux-x64.run", "macos-x64.zip", "macos-arm64.zip"):
            self.assertIn("live-helper-1.2.3-" + suffix, names)

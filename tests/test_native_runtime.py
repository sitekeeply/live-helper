"""Offline, weights-free tests of the target binary. CI runs this again after freezing."""
import json
import os
import subprocess
import tempfile
import unittest
import wave
from pathlib import Path

from smoke import PROJECT, stub_engines

BINS = Path(os.environ.get("CARGO_TARGET_DIR", PROJECT / "target")) / "release"
RUNTIME = (BINS / ("live-helper-runtime.exe" if os.name == "nt" else "live-helper-runtime")).resolve()


@unittest.skipUnless(RUNTIME.is_file(), "Build the target runtime first")
class NativeRuntime(unittest.TestCase):
    def test_json_line_worker_without_python_on_path(self):
        with tempfile.TemporaryDirectory(prefix="live helper ") as td:
            root = Path(td)
            env = {k: v for k, v in os.environ.items() if not k.startswith(
                ("TTS_WB_", "GPT_", "COSYVOICE_", "PYTHON"))}
            env.update(stub_engines(root))
            env.pop("COSYVOICE_PYTHON")
            env.pop("GPT_SOVITS_PYTHON")
            env.update(PATH="", TTS_WB_HOME=td)
            key = "a" * 64
            packages = root / "packages"
            libs = packages / "cosy" / key
            libs.mkdir(parents=True)
            if os.name == "nt":
                # The frozen worker must load a DLL by name with an empty PATH.
                # Compile a test-only library into the same prefix as Intel MKL.
                dll_dir = libs / "Library" / "bin"
                dll_dir.mkdir(parents=True)
                subprocess.run(
                    ["rustc", "--crate-type=cdylib", "--crate-name=helper_probe",
                     "-o", dll_dir / "helper_probe.dll", "-"],
                    cwd=root, check=True, timeout=60,
                    input=b'#[no_mangle] pub extern "C" fn probe_value() -> i32 { 42 }',
                )
                with (root / "cosy/torch.py").open("a", encoding="utf-8") as module:
                    module.write('\nimport ctypes\n'
                                 'if ctypes.WinDLL("helper_probe.dll").probe_value() != 42:\n'
                                 '    raise RuntimeError("Wrong private DLL")\n')
            (libs / ".ready").write_text(key)
            (packages / "active.json").write_text(json.dumps({"cosy": key}))
            output = root / "output.wav"
            job = dict(text="模拟合成", instruct="", ref=env["TTS_WB_COSY_REF"], out=str(output))
            proc = subprocess.run([RUNTIME, "worker", "cosyvoice", root], cwd=root, env=env,
                                  input=json.dumps(job) + "\n", capture_output=True, timeout=45,
                                  encoding="utf-8", errors="replace")
            self.assertEqual(proc.returncode, 0, proc.stderr)
            loaded, result = map(json.loads, proc.stdout.splitlines())
            self.assertEqual(loaded, {"loaded": True})
            self.assertTrue(result["ok"], proc.stderr)
            with wave.open(str(output)) as audio:
                self.assertEqual((audio.getframerate(), audio.getnframes()), (16000, 3200))


if __name__ == "__main__":
    if not RUNTIME.is_file():
        raise SystemExit("Expected a packaged runtime")
    unittest.main()

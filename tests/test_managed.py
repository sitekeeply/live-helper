"""The packaged server must stay available even if provisioning fails."""

import json
import os
import shutil
import socket
import subprocess
import time
import unittest
from pathlib import Path
from urllib import error, request

from smoke import BIN, service_directory


class ManagedService(unittest.TestCase):
    def test_web_console_and_retry_without_installer(self):
        with service_directory() as td:
            root = Path(td)
            binary = Path(shutil.copy(BIN, root))
            # An isolated binary without the packaged engine runtime simulates an incomplete package.
            env = {k: v for k, v in os.environ.items() if not k.startswith(("TTS_WB_", "GPT_", "COSYVOICE_"))}
            env.update(PATH=td, TTS_WB_HOME=td)
            with socket.socket() as sock:
                sock.bind(("127.0.0.1", 0))
                port = str(sock.getsockname()[1])
            base = "http://127.0.0.1:" + port
            proc = subprocess.Popen(
                [binary, "--managed", "--port", port], cwd=root, env=env, stdout=subprocess.DEVNULL
            )
            try:

                def get(path):
                    with request.urlopen(base + path, timeout=5) as res:
                        return json.load(res)

                def wait_for_failure():
                    for _ in range(100):
                        try:
                            install = get("/api/status")["install"]
                            if install and install["failed"]:
                                return
                        except error.URLError:
                            pass
                        time.sleep(0.05)
                    self.fail("Expected an installer failure with the server still running")

                wait_for_failure()
                self.assertEqual([v["engine"] for v in get("/api/voices")], ["cosyvoice", "gpt-sovits"])
                self.assertEqual(get("/api/refs"), [])
                with request.urlopen(base + "/", timeout=5) as res:
                    self.assertIn("重试安装".encode(), res.read())
                with request.urlopen(base + "/api/install/retry", data=b"", timeout=5) as res:
                    self.assertTrue(json.load(res)["ok"])
                wait_for_failure()
                self.assertTrue((root / "runtime/install.log").exists())
                self.assertFalse((root / "runtime/installed.json").exists())
            finally:
                proc.terminate()
                proc.wait(timeout=10)

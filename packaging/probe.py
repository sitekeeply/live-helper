"""Exercise the default Python installation before publishing, without downloading weights."""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent / "runtime"))
import install


def probe(root):
    for env, folder, extra, imports in [
        (
            "cosy",
            "CosyVoice",
            "third_party/Matcha-TTS",
            "from cosyvoice.cli.cosyvoice import AutoModel\n"
            "from cosyvoice.dataset import processor\n"
            "from cosyvoice.flow.DiT.dit import DiT\n"
            "from matcha.utils.audio import mel_spectrogram",
        ),
        (
            "gpt",
            "GPT-SoVITS",
            "GPT_SoVITS",
            "from GPT_SoVITS.TTS_infer_pack.TTS import TTS, TTS_Config\nfrom text.g2pw import G2PWPinyin",
        ),
    ]:
        python = root / env / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
        print(f"Checking {folder} inference imports", flush=True)
        command = (
            "import faulthandler, sys\n"
            "faulthandler.dump_traceback_later(240, exit=True)\n"
            f"sys.path.insert(0, {extra!r})\n{imports}\n"
            "faulthandler.cancel_dump_traceback_later()"
        )
        subprocess.run(
            [python, "-c", command],
            check=True,
            timeout=260,
            cwd=root / folder,
            env=dict(os.environ, HF_HUB_OFFLINE="1", TRANSFORMERS_OFFLINE="1", PYTHONUTF8="1"),
        )


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        os.environ["TTS_WB_DEVICE"] = "cpu"
        install.install_sources(root)
        install.install_packages(root, "uv")
        probe(root)

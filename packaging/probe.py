"""Exercise the default Python installation before publishing, without downloading weights."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).parent / "runtime"))
import install


def probe(root):
    for env, folder, extra, imports in [
        ("cosy", "CosyVoice", "third_party/Matcha-TTS",
         "from cosyvoice.cli.cosyvoice import AutoModel\n"
         "from cosyvoice.dataset import processor\n"
         "from cosyvoice.flow.DiT.dit import DiT\n"
         "from matcha.utils.audio import mel_spectrogram"),
        ("gpt", "GPT-SoVITS", "GPT_SoVITS",
         "from GPT_SoVITS.TTS_infer_pack.TTS import TTS, TTS_Config\n"
         "from text.g2pw import G2PWPinyin"),
    ]:
        python = root / env / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
        command = f"import sys; sys.path.insert(0, {extra!r})\n{imports}"
        subprocess.run([python, "-c", command], check=True, cwd=root / folder,
                       env=dict(os.environ, HF_HUB_OFFLINE="1", TRANSFORMERS_OFFLINE="1", PYTHONUTF8="1"))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        os.environ["TTS_WB_DEVICE"] = "cpu"
        install.install_sources(root)
        install.install_packages(root, "uv")
        probe(root)

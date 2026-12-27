"""Single platform-specific program for installation, import checks and JSON-line workers."""
import multiprocessing
import os
import site
import sys
from pathlib import Path

import certifi

import install


NAMES = {"cosyvoice": "cosy", "gpt-sovits": "gpt"}


def activate(root, kind):
    # Never import from the system user's site directory or another engine.
    packages = install.package_dir(root, NAMES[kind])
    site.addsitedir(str(packages))
    os.environ["HF_HUB_OFFLINE"] = "1"
    os.environ["TRANSFORMERS_OFFLINE"] = "1"
    os.environ["PYTHONNOUSERSITE"] = "1"
    os.environ["NLTK_DATA"] = str(root / "nltk_data")


def probe(root, kind):
    """Import the same libraries used by the worker, without weights or synthesis."""
    import faulthandler

    faulthandler.dump_traceback_later(240, exit=True)
    import numpy
    import soundfile
    import torch
    import torchaudio

    if kind == "cosyvoice":
        folder = root / "CosyVoice"
        os.chdir(folder)
        sys.path[:0] = [str(folder), str(folder / "third_party/Matcha-TTS")]
        from cosyvoice.cli.cosyvoice import AutoModel
        from cosyvoice.dataset import processor
        from cosyvoice.flow.DiT.dit import DiT
        from matcha.utils.audio import mel_spectrogram
    else:
        folder = root / "GPT-SoVITS"
        os.chdir(folder)
        sys.path[:0] = [str(folder), str(folder / "GPT_SoVITS")]
        from GPT_SoVITS.TTS_infer_pack.TTS import TTS, TTS_Config
        from text.g2pw import G2PWPinyin
    faulthandler.cancel_dump_traceback_later()
    print(f"{kind} inference libraries ready", flush=True)


def main(args):
    for stream in (sys.stdin, sys.stdout, sys.stderr):
        if stream is not None:
            stream.reconfigure(encoding="utf-8")
    os.environ.setdefault("SSL_CERT_FILE", certifi.where())
    if args == ["check"]:
        import ssl

        ssl.create_default_context()
        if set(install.plans()) != {"cosy", "gpt"} or not (install.HERE / "models.json").is_file():
            raise RuntimeError("Missing inference manifests")
        print("live-helper-runtime ready")
        return 0
    if len(args) == 2 and args[0] in ("install", "prepare"):
        root = Path(args[1]).resolve()
        if args[0] == "prepare":
            install.install_sources(root)
            install.install_packages(root)
        else:
            install.main(root)
        return 0
    if len(args) == 3 and args[0] in ("worker", "probe") and args[1] in NAMES:
        action, kind, folder = args
        root = Path(folder).resolve()
        activate(root, kind)
        if action == "probe":
            probe(root, kind)
            return 0
        sys.argv[1:] = [kind]
        import engine

        return engine.main()
    raise SystemExit("Expected check, install, prepare, probe or worker")


if __name__ == "__main__":
    multiprocessing.freeze_support()
    raise SystemExit(main(sys.argv[1:]))

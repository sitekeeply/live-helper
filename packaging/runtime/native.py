"""Single platform-specific program for installation, import checks and JSON-line workers."""
import multiprocessing
import os
import site
import sys
from contextlib import contextmanager
from pathlib import Path

import install


NAMES = {"cosyvoice": "cosy", "gpt-sovits": "gpt"}


@contextmanager
def engine_dlls(packages):
    # Windows wheels put MKL and its dependencies under the engine's prefix.
    # In a frozen worker sys.exec_prefix points at the PyInstaller bundle.
    directory = packages / "Library" / "bin"
    if sys.platform != "win32" or not directory.is_dir():
        yield
        return

    # Extension imports use AddDllDirectory. Native libraries can also use
    # LoadLibraryW for lazy dependencies, so keep both paths live until exit.
    previous = os.environ.get("PATH")
    with os.add_dll_directory(str(directory)):
        os.environ["PATH"] = str(directory) + (os.pathsep + previous if previous else "")
        try:
            yield
        finally:
            if previous is None:
                os.environ.pop("PATH", None)
            else:
                os.environ["PATH"] = previous


def probe(root, kind):
    """Import the same libraries used by the worker, without weights or synthesis."""
    import faulthandler

    faulthandler.dump_traceback_later(240, exit=True)
    import numpy
    import soundfile
    import torch
    import torchaudio

    # Exercise the CPU backend too. MKL loads some DLLs only on first use.
    matrix = torch.ones((32, 32), device="cpu")
    if (matrix @ matrix)[0, 0].item() != 32:
        raise RuntimeError("CPU matrix multiplication failed")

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
    import certifi

    if sys.platform == "win32" and getattr(sys, "frozen", False):
        # Bind abi3 extensions (e.g. tokenizers) to this interpreter. The
        # empty-PATH build check must fail before downloading engine wheels.
        import ctypes

        abi = ctypes.PyDLL(str(Path(sys._MEIPASS) / "python3.dll"))
        if not abi.Py_IsInitialized():
            raise RuntimeError("The bundled python3.dll does not forward to the running interpreter")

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
        packages = install.package_dir(root, NAMES[kind])
        with engine_dlls(packages):
            os.environ["HF_HUB_OFFLINE"] = "1"
            os.environ["TRANSFORMERS_OFFLINE"] = "1"
            os.environ["PYTHONNOUSERSITE"] = "1"
            os.environ["NLTK_DATA"] = str(root / "nltk_data")
            site.addsitedir(str(packages))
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

"""Exercise the actual target binary without a system Python, uv or model downloads."""
import os
import subprocess
import sys
from pathlib import Path


def probe(root):
    target = Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "release"
    binary = (target / ("live-helper-runtime.exe" if os.name == "nt" else "live-helper-runtime")).resolve()
    env = dict(os.environ, PATH=str(root / "bin"), TTS_WB_DEVICE="cpu", CUDA_VISIBLE_DEVICES="")
    subprocess.run([binary, "prepare", root], check=True, env=env)
    ffmpeg = root / "bin" / ("ffmpeg.exe" if os.name == "nt" else "ffmpeg")
    subprocess.run([ffmpeg, "-version"], check=True, env=env, stdout=subprocess.DEVNULL)
    for kind in ("cosyvoice", "gpt-sovits"):
        print(f"Checking {kind} inference imports", flush=True)
        subprocess.run([binary, "probe", kind, root], check=True, timeout=270, env=env)


if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
    from smoke import run_test

    run_test(prepare_runtime=probe)

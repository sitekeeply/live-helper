"""Install the public, inference-only runtimes into the service's private state directory."""

import hashlib
import json
import os
import shutil
import subprocess
import sys
import tarfile
import time
import zipfile
from http.client import HTTPException
from pathlib import Path, PurePosixPath
from urllib.parse import quote
from urllib.request import Request, urlopen

HERE = Path(__file__).resolve().parent
SOURCES = [
    (
        "CosyVoice",
        "FunAudioLLM/CosyVoice",
        "06becc8476ae40d1cb9afe8143e7311e650a301c",
        "7b311c902a4a7a0024ef23104354e690517bab13f2f7e1ab6967f2e01c74af10",
    ),
    (
        "CosyVoice/third_party/Matcha-TTS",
        "shivammehta25/Matcha-TTS",
        "dd9105b34bf2be2230f4aa1e4769fb586a3c824e",
        "59c43afae79110e4057eaa43f45b5558b556435da8fc85eab83f0c819ba3358d",
    ),
    (
        "GPT-SoVITS",
        "RVC-Boss/GPT-SoVITS",
        "d7c2210da8c013e81a94bfc7b811a477c99fd506",
        "467fc3baf29e9423d8741270b243cc78510773843db811eeafd47215c1e56d9c",
    ),
]
NLTK = {
    "corpora/cmudict": "d07cca47fd72ad32ea9d8ad1219f85301eeaf4568f8b6b73747506a71fb5afd6",
    "taggers/averaged_perceptron_tagger": "e1f13cf2532daadfd6f3bc481a49859f0b8ea6432ccdcd83e6a49a5f19008de9",
    "taggers/averaged_perceptron_tagger_eng": "6025f530624335c67d6547d44757b357b4e79bae030a0383e9887a92c1718f0b",
}
MB = 1024 * 1024


def report(message):
    print("progress:" + message, flush=True)
    print(message, file=sys.stderr, flush=True)


def digest(path):
    sha = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(MB), b""):
            sha.update(chunk)
    return sha.hexdigest()


def fetch(url, destination, sha, size=None, fallback=None):
    """Verify existing files and resume interrupted transfers before atomic promotion."""
    destination.parent.mkdir(parents=True, exist_ok=True)
    if destination.is_file() and digest(destination) == sha:
        return destination
    partial = destination.with_name(destination.name + ".part")
    for attempt in range(4):
        try:
            offset = partial.stat().st_size if partial.is_file() else 0
            if size and offset >= size:
                if offset == size and digest(partial) == sha:
                    partial.replace(destination)
                    return destination
                partial.unlink()
                offset = 0
            headers = {"Range": f"bytes={offset}-"} if offset else {}
            source = fallback if fallback and attempt % 2 else url
            with urlopen(Request(source, headers=headers), timeout=120) as response:
                if response.status == 206:
                    if not response.headers.get("Content-Range", "").startswith(f"bytes {offset}-"):
                        raise OSError("invalid range response")
                else:
                    offset = 0
                with partial.open("ab" if offset else "wb") as out:
                    announced = 0
                    for chunk in iter(lambda: response.read(MB), b""):
                        out.write(chunk)
                        if size and size > 64 * MB and out.tell() // (32 * MB) > announced:
                            announced = out.tell() // (32 * MB)
                            report(f"正在下载 {destination.name} · {out.tell() * 100 // size}%")
            if size and partial.stat().st_size < size:
                raise OSError(f"incomplete file: {destination.name}")
            if digest(partial) != sha:
                partial.unlink()
                raise OSError(f"checksum mismatch: {destination.name}")
            partial.replace(destination)
            return destination
        except (OSError, EOFError, HTTPException) as exc:
            if getattr(exc, "code", None) == 416 and partial.is_file():
                partial.unlink()
            if attempt == 3:
                raise
            print(f"Retrying {destination.name}: {exc}", file=sys.stderr)
            time.sleep(2**attempt)


def unpack(archive, directory):
    """Only copy regular files below the archive's enclosing folder. Skip symlinks."""

    def copy(name, stream):
        relative = PurePosixPath(name)
        if relative.is_absolute() or ".." in relative.parts or "\\" in name or ":" in name:
            raise ValueError(f"Unsafe archive entry: {name}")
        if len(relative.parts) < 2:
            raise ValueError(f"Expected enclosing folder: {name}")
        path = directory.joinpath(*relative.parts[1:])
        if directory.resolve() not in path.resolve().parents:
            raise ValueError(f"Invalid destination: {name}")
        path.parent.mkdir(parents=True, exist_ok=True)
        with stream, path.open("wb") as out:
            shutil.copyfileobj(stream, out, MB)

    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as files:
            for entry in files.infolist():
                if not entry.is_dir():
                    copy(entry.filename, files.open(entry))
    else:
        with tarfile.open(archive, "r:gz") as files:
            for entry in files:
                if entry.isfile():
                    copy(entry.name, files.extractfile(entry))


def adapt_sources(root):
    """Defer training/UI imports that require native build tools or another web server."""

    def edit(path, replacements):
        source = path.read_text(encoding="utf-8")
        for original, new in replacements:
            if original not in source:
                raise ValueError(f"Unexpected upstream source in {path.name}: {original}")
            source = source.replace(original, new)
        path.write_text(source, encoding="utf-8")

    edit(
        root / "CosyVoice/cosyvoice/dataset/processor.py",
        [
            ("import pyworld as pw\n", ""),
            (
                "    frame_period = hop_size * 1000 / sample_rate",
                "    import pyworld as pw\n    frame_period = hop_size * 1000 / sample_rate",
            ),
        ],
    )
    gpt = root / "GPT-SoVITS"
    edit(
        gpt / "tools/my_utils.py",
        [
            ("import gradio as gr\n", ""),
            ("import pandas as pd\n", ""),
            (
                "def check_for_existance(file_list: list = None, is_train=False, is_dataset_processing=False):",
                "def check_for_existance(file_list: list = None, is_train=False, is_dataset_processing=False):\n    import gradio as gr",
            ),
            (
                "def check_details(path_list=None, is_train=False, is_dataset_processing=False):",
                "def check_details(path_list=None, is_train=False, is_dataset_processing=False):\n    import gradio as gr\n    import pandas as pd",
            ),
        ],
    )
    # jieba has the same segmentation API without a C++ compiler dependency.
    for name in ("chinese.py", "chinese2.py", "tone_sandhi.py"):
        path = gpt / "GPT_SoVITS/text" / name
        edit(path, [("jieba_fast", "jieba")])
        if name == "tone_sandhi.py":
            edit(path, [("import jieba as jieba", "import jieba")])


def install_sources(root):
    for directory, repository, revision, sha in SOURCES:
        url = f"https://codeload.github.com/{repository}/tar.gz/{revision}"
        archive = fetch(url, root / "archives" / (Path(directory).name + ".tar.gz"), sha)
        unpack(archive, root / directory)
    adapt_sources(root)


def install_language_data(root):
    gpt = root / "GPT-SoVITS/GPT_SoVITS"
    archive = fetch(
        "https://www.modelscope.cn/models/kamiorinn/g2pw/resolve/master/G2PWModel_1.1.zip",
        root / "archives/g2pw.zip",
        "b116f6930a7ee55eef6576a8d8e14bf40c1106583439e8ae924b901512379c64",
    )
    unpack(archive, gpt / "text/G2PWModel")
    fetch(
        "https://dl.fbaipublicfiles.com/fasttext/supervised-models/lid.176.bin",
        gpt / "pretrained_models/fast_langdetect/lid.176.bin",
        "7e69ec5451bc261cc7844e49e4792a85d7f09c06789ec800fc4a44aec362764e",
        131266198,
    )
    for key, sha in NLTK.items():
        archive = fetch(
            f"https://raw.githubusercontent.com/nltk/nltk_data/gh-pages/packages/{key}.zip",
            root / "archives" / (Path(key).name + ".zip"),
            sha,
        )
        unpack(archive, root / "nltk_data" / key)


def install_models(root):
    host = os.environ.get("HF_ENDPOINT", "https://huggingface.co").rstrip("/")
    for model in json.loads((HERE / "models.json").read_text(encoding="utf-8")):
        prefix = f"{host}/{model['repository']}/resolve/{model['revision']}"
        for name, (size, sha) in model["files"].items():
            report(f"正在安装 {model['repository'].split('/')[-1]} · {name}")
            source = f"{prefix}/{quote(name)}?download=true"
            fallback = None
            if model.get("modelscope_revision") and not os.environ.get("HF_ENDPOINT"):
                fallback = source
                source = (
                    f"https://www.modelscope.cn/models/{model['repository']}/resolve/"
                    f"{model['modelscope_revision']}/{quote(name)}"
                )
            fetch(source, root / model["directory"] / name, sha, size, fallback)


def install_packages(root, uv):
    device = os.environ.get("TTS_WB_DEVICE", "auto")
    cuda = device.startswith("cuda") or (
        device == "auto"
        and shutil.which("nvidia-smi")
        and subprocess.run(["nvidia-smi", "-L"], capture_output=True).returncode == 0
    )
    for name, label, backend in [("cosy", "Fun-CosyVoice3", "cu121"), ("gpt", "GPT-SoVITS", "cu124")]:
        report(f"正在安装 {label} 的 Python 依赖")
        env = root / name
        python = env / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
        if not python.is_file():
            subprocess.run([uv, "venv", "--allow-existing", "--python", sys.executable, env], check=True)
        command = [
            uv,
            "pip",
            "install",
            "--python",
            python,
            "-b",
            HERE / "build.txt",
            "-r",
            HERE / f"{name}.txt",
        ]
        if sys.platform != "darwin":
            command.extend(["--torch-backend", backend if cuda else "cpu"])
        subprocess.run(command, check=True)
        if name == "cosy":
            path = subprocess.check_output(
                [python, "-c", "import imageio_ffmpeg as f; print(f.get_ffmpeg_exe())"], text=True
            ).strip()
            (root / "bin").mkdir(exist_ok=True)
            shutil.copy(path, root / "bin" / ("ffmpeg.exe" if os.name == "nt" else "ffmpeg"))


def main(uv, root):
    os.environ.setdefault("UV_HTTP_TIMEOUT", "180")
    os.environ["UV_NO_CONFIG"] = "1"
    os.environ["PYTHONNOUSERSITE"] = "1"
    report("正在安装 Fun-CosyVoice3 和 GPT-SoVITS v2ProPlus")
    install_sources(root)
    install_packages(root, uv)
    report("正在安装中文读音和语言识别资源")
    install_language_data(root)
    install_models(root)
    report("模型安装完成，正在准备语音引擎")


if __name__ == "__main__":
    main(sys.argv[1], Path(sys.argv[2]))

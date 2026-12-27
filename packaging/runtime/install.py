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
if getattr(sys, "frozen", False):
    HERE = HERE / "assets"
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


def plans():
    return json.loads((HERE / "wheels.json").read_text(encoding="utf-8"))


def extract_wheel(archive, destination):
    """Install libraries and data, never console scripts or build backends."""
    with zipfile.ZipFile(archive) as package:
        for member in package.infolist():
            if member.is_dir():
                continue
            name = member.filename
            rel = PurePosixPath(name)
            if (rel.is_absolute() or ".." in rel.parts or "\\" in name or ":" in name
                    or not rel.parts or (member.external_attr >> 16) & 0o170000 == 0o120000):
                raise ValueError(f"Unsafe wheel entry: {name}")
            parts = rel.parts
            if parts[0].endswith(".data") and len(parts) >= 3:
                # Python wheel layout, with a single private prefix per engine.
                if parts[1] not in ("platlib", "purelib", "data"):
                    continue
                parts = parts[2:]
            path = destination.joinpath(*parts)
            path.parent.mkdir(parents=True, exist_ok=True)
            with package.open(member) as src, path.open("wb") as dst:
                shutil.copyfileobj(src, dst, MB)
            if member.external_attr >> 16 & 0o111:
                path.chmod(0o700)


def wheel_file(item, cache):
    checksum = item["sha256"]
    if "url" in item:
        return fetch(item["url"], cache / (checksum + ".whl"), checksum, item.get("size"))
    wheel = HERE / item["name"]
    if digest(wheel) != checksum:
        raise ValueError(f"Bundled dependency is damaged: {wheel.name}")
    return wheel


def package_dir(root, name):
    package_root = root / "packages"
    index = json.loads((package_root / "active.json").read_text(encoding="utf-8"))
    key = index[name]
    if len(key) != 64 or any(c not in "0123456789abcdef" for c in key):
        raise ValueError("Invalid runtime revision")
    path = package_root / name / key
    if not (path / ".ready").is_file():
        raise ValueError(f"Incomplete {name} runtime")
    return path


def package_files_present(target, name):
    if not (target / "torch/__init__.py").is_file():
        return False
    return name != "cosy" or any((target / "imageio_ffmpeg/binaries").glob("ffmpeg-*"))


def install_packages(root):
    device = os.environ.get("TTS_WB_DEVICE", "auto")
    cuda = sys.platform != "darwin" and (device.startswith("cuda") or (
        device == "auto"
        and shutil.which("nvidia-smi")
        and subprocess.run(["nvidia-smi", "-L"], capture_output=True).returncode == 0
    ))
    variant = "cuda" if cuda else "cpu"
    locks = plans()
    active = {}
    for name, label in (("cosy", "Fun-CosyVoice3"), ("gpt", "GPT-SoVITS")):
        items = locks[name][variant]
        key = hashlib.sha256(json.dumps(items, sort_keys=True).encode()).hexdigest()
        target = root / "packages" / name / key
        active[name] = key
        if not (target / ".ready").is_file() or not package_files_present(target, name):
            target.mkdir(parents=True, exist_ok=True)
            for index, item in enumerate(items, 1):
                report(f"正在准备 {label} 依赖（{index}/{len(items)}）")
                extract_wheel(wheel_file(item, root / "cache/wheels"), target)
            if not package_files_present(target, name):
                raise ValueError(f"Incomplete {name} libraries for this platform")
            (target / ".ready").write_text(key, encoding="ascii")
        if name == "cosy":
            # imageio-ffmpeg's wheels contain a native binary for this platform.
            binary, = (target / "imageio_ffmpeg/binaries").glob("ffmpeg-*")
            dest = root / "bin" / ("ffmpeg.exe" if os.name == "nt" else "ffmpeg")
            dest.parent.mkdir(exist_ok=True)
            if not dest.is_file() or digest(dest) != digest(binary):
                temp = dest.with_suffix(".new")
                shutil.copyfile(binary, temp)
                temp.chmod(0o700)
                temp.replace(dest)
    pending = root / "packages/active.new"
    pending.write_text(json.dumps(active), encoding="utf-8")
    pending.replace(root / "packages/active.json")


def main(root):
    report("正在安装 Fun-CosyVoice3 和 GPT-SoVITS v2ProPlus")
    install_sources(root)
    install_packages(root)
    report("正在安装中文读音和语言识别资源")
    install_language_data(root)
    install_models(root)
    report("模型安装完成，正在准备语音引擎")

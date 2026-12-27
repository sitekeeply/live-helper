"""Freeze the bootstrap and inference bridge on the target OS, not on the user's machine."""

import argparse
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from urllib.parse import unquote, urlsplit

from runtime import install

HERE = Path(__file__).resolve().parent
RUNTIME = HERE / "runtime"


def native_target():
    os_id = {"darwin": "macos", "win32": "windows", "linux": "linux"}[sys.platform]
    arch = {"amd64": "x64", "x86_64": "x64", "arm64": "arm64", "aarch64": "arm64"}[
        platform.machine().lower()
    ]
    return f"{os_id}-{arch}"


def interpreter_binaries():
    if sys.platform != "win32":
        return []
    # PyInstaller sees python310.dll, but not the abi3 extensions that we
    # install later. Ship their stable ABI forwarder from the same CPython.
    abi = Path(sys.base_prefix) / "python3.dll"
    if not abi.is_file():
        raise FileNotFoundError(f"Missing CPython stable ABI library: {abi}")
    return ["--add-binary", f"{abi}{os.pathsep}."]


def wheel_name(url):
    parts = urlsplit(url)
    name = unquote(parts.path.rsplit("/", 1)[-1])
    if (parts.scheme != "https" or parts.username or parts.password or not name
            or name in {".", ".."} or any(c in name for c in "/\\:")):
        raise ValueError("Expected an HTTPS package URL with a safe filename")
    return name


def bundled_wheel(source, work, assets):
    """Build source-only packages once. Never run a build backend on the deployment host."""
    key = source["hashes"]["sha256"]
    out = work / key
    out.mkdir(exist_ok=True)
    matches = list(out.glob("*.whl"))
    if not matches:
        filename = wheel_name(source["url"])
        archive = install.fetch(source["url"], out / filename, key, source.get("size"))
        subprocess.run([
            sys.executable, "-m", "pip", "wheel", "--no-deps", "--disable-pip-version-check",
            "--build-constraint", RUNTIME / "build.txt", "--wheel-dir", out, archive,
        ], check=True)
        matches = list(out.glob("*.whl"))
    wheel, = matches
    target = assets / wheel.name
    if target.exists() and install.digest(target) != install.digest(wheel):
        raise ValueError(f"Ambiguous bundled wheel: {wheel.name}")
    shutil.copyfile(wheel, target)
    return {"name": wheel.name, "sha256": install.digest(target), "size": wheel.stat().st_size}


def resolve(name, backend, work, assets):
    import tomli
    from packaging.markers import Marker
    from packaging.tags import sys_tags
    from packaging.utils import parse_wheel_filename

    lock = work / f"pylock.{name}-{backend}.toml"
    cmd = ["uv", "pip", "compile", "--quiet", "--no-config", "--python", sys.executable,
           "--format", "pylock.toml", "--output-file", lock,
           "-b", RUNTIME / "build.txt", RUNTIME / f"{name}.txt"]
    if sys.platform != "darwin":
        cmd.extend(["--torch-backend", backend])
    subprocess.run(cmd, check=True)
    ranks = {tag: i for i, tag in enumerate(sys_tags())}
    packages = []
    for package in tomli.loads(lock.read_text(encoding="utf-8"))["packages"]:
        if package.get("marker") and not Marker(package["marker"]).evaluate():
            continue
        candidates = []
        for wheel in package.get("wheels", []):
            filename = wheel_name(wheel["url"])
            compatible = parse_wheel_filename(filename)[3] & ranks.keys()
            if compatible:
                candidates.append((min(ranks[t] for t in compatible), filename, wheel))
        if candidates:
            _, filename, wheel = min(candidates, key=lambda item: item[:2])
            item = {"name": filename, "sha256": wheel["hashes"]["sha256"],
                    "size": wheel.get("size"), "url": wheel["url"]}
        else:
            item = bundled_wheel(package["sdist"], work, assets)
        if not (parse_wheel_filename(item["name"])[3] & ranks.keys()):
            raise ValueError(f"Incompatible wheel: {item['name']}")
        if len(item["sha256"]) != 64:
            raise ValueError(f"Missing digest for {item['name']}")
        packages.append(item)
    if not packages:
        raise ValueError(f"Empty {name} dependency set")
    print(f"{name} {backend}: {len(packages)} verified wheel references", flush=True)
    return packages


def freeze(target, out, work):
    if sys.version_info[:2] != (3, 10) or native_target() != target:
        raise ValueError("Use the target platform's 64-bit CPython 3.10 build environment")
    binaries = interpreter_binaries()
    assets = work / "assets"
    assets.mkdir()
    manifests = {}
    for name, cuda in (("cosy", "cu121"), ("gpt", "cu124")):
        variants = {"cpu": resolve(name, "cpu", work, assets)}
        if sys.platform != "darwin":
            variants["cuda"] = resolve(name, cuda, work, assets)
        manifests[name] = variants
    plan = json.dumps(manifests, sort_keys=True, separators=(",", ":")).encode("utf-8")
    (assets / "wheels.json").write_bytes(plan)
    shutil.copyfile(RUNTIME / "models.json", assets / "models.json")
    copy = work / "entry"
    copy.mkdir()
    for path in (RUNTIME / "native.py", RUNTIME / "install.py", HERE.parent / "workers/engine.py"):
        shutil.copyfile(path, copy / path.name)
    # The packages are loaded dynamically from private directories. Include standard
    # library modules that static analysis of our own entry point cannot see.
    import importlib.util

    omit = {"__main__", "antigravity", "this", "idlelib", "tkinter", "_tkinter",
            "turtle", "turtledemo", "ensurepip", "venv", "test"}
    cmd = [sys.executable, "-m", "PyInstaller", "--noconfirm", "--onefile", "--noupx",
           "--name", "live-helper-runtime", "--workpath", work / "build",
           "--distpath", out, "--specpath", work, "--log-level", "WARN",
           "--add-data", str(assets) + os.pathsep + "assets", "--collect-data", "certifi",
           *binaries]
    for module in sorted(sys.stdlib_module_names - omit):
        spec = importlib.util.find_spec(module)
        if spec is None:
            continue
        cmd.extend(["--hidden-import", module])
        # Importing a package (e.g. ctypes) does not include lazy children
        # (e.g. ctypes.util, needed by soundfile during GPT-SoVITS warmup).
        if spec.submodule_search_locations:
            cmd.extend(["--collect-submodules", module])
    subprocess.run([*cmd, copy / "native.py"], cwd=work, check=True)
    binary = out / ("live-helper-runtime.exe" if os.name == "nt" else "live-helper-runtime")
    subprocess.run([binary, "check"], check=True, env=dict(os.environ, PATH=""))
    print(f"Built {binary.name} for {target} ({binary.stat().st_size} bytes)")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", required=True)
    bins = Path(os.environ.get("CARGO_TARGET_DIR", HERE.parent / "target")) / "release"
    parser.add_argument("--output", type=Path, default=bins)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temp:
        freeze(args.target, args.output.resolve(), Path(temp))

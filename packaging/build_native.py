"""Package the tested Rust binary and uv. Never package local state or Python environments."""

import argparse
import importlib.metadata
import shutil
import subprocess
import sysconfig
import tarfile
import tempfile
from pathlib import Path

from build_msi import build_msi
from semver import version_tuple

ROOT = Path(__file__).resolve().parents[1]
TARGETS = ("linux-x64", "macos-x64", "macos-arm64", "windows-x64")


def assets(version):
    archives = [f"live-helper-{version}-{target}.tar.gz" for target in TARGETS if target != "windows-x64"]
    return archives + [f"live-helper_{version}_amd64.deb", f"live-helper-{version}-windows-x64.msi"]


def stage_docs(stage):
    # Keep the MSI and archive layouts flat, with working links from either README.
    shutil.copyfile(ROOT / ".env.example", stage / "env.example")
    shutil.copyfile(ROOT / "examples/system_voice.py", stage / "system_voice.py")
    for name in ("README.md", "README.zh-CN.md"):
        text = (ROOT / name).read_text(encoding="utf-8")
        text = text.replace("](.env.example)", "](env.example)")
        text = text.replace("](examples/system_voice.py)", "](system_voice.py)")
        # Source-only links retain their paths and section anchors online.
        for folder in (".github", "docs", "src"):
            text = text.replace(
                f"]({folder}/",
                f"](https://github.com/sitekeeply/live-helper/blob/main/{folder}/",
            )
        (stage / name).write_text(text, encoding="utf-8")


def stage_binaries(stage, version, windows):
    stage.mkdir()
    exe = ".exe" if windows else ""
    binary = ROOT / "target" / "release" / ("tts-workbench" + exe)
    uv = Path(sysconfig.get_path("scripts")) / ("uv" + exe)
    if subprocess.check_output([binary, "--version"], text=True).strip() != f"tts-workbench {version}":
        raise ValueError("Build with TTS_WB_RELEASE_VERSION set to the requested version")
    for program in (binary, uv):
        shutil.copyfile(program, stage / program.name)
    dist = importlib.metadata.distribution("uv")
    for license_name in ("LICENSE-APACHE", "LICENSE-MIT"):
        path = next(f for f in dist.files if f.name == license_name)
        shutil.copyfile(dist.locate_file(path), stage / ("uv-" + license_name + ".txt"))
    stage_docs(stage)
    if not windows:
        # Metadata inherited from wheels can include world-writable license files.
        # Only the server and uv need to be executable in the system package.
        for path in stage.iterdir():
            path.chmod(0o755 if path.name in {"tts-workbench", "uv"} else 0o644)


def archive_owner(member):
    member.uid = member.gid = 0
    member.uname = member.gname = "root"
    return member


def build_deb(stage, version, work, dist):
    package = work / "deb"
    control = package / "DEBIAN"
    control.mkdir(parents=True)
    control.joinpath("control").write_text(
        f"Package: tts-workbench\nVersion: {version}\nArchitecture: amd64\n"
        "Maintainer: sitekeeply <336118877+claire202609@users.noreply.github.com>\n"
        "Depends: libc6 (>= 2.35), libgcc-s1, ca-certificates, systemd, libgomp1, libstdc++6\n"
        "Description: Local voice and speech synthesis web console\n",
        encoding="utf-8",
    )
    shutil.copytree(stage, package / "usr/lib/tts-workbench")
    services = package / "lib/systemd/system"
    services.mkdir(parents=True)
    shutil.copyfile(ROOT / "packaging/tts-workbench.service", services / "tts-workbench.service")
    for name, commands in {
        "postinst": "systemctl daemon-reload\nsystemctl enable tts-workbench.service\nsystemctl restart tts-workbench.service",
        "prerm": 'if [ "$1" = remove ]; then systemctl disable --now tts-workbench.service; fi',
        "postrm": "systemctl daemon-reload",
    }.items():
        script = control / name
        script.write_text("#!/bin/sh\nset -eu\n[ -d /run/systemd/system ] || exit 0\n" + commands + "\n")
        script.chmod(0o755)
    subprocess.run(
        ["dpkg-deb", "--build", "--root-owner-group", package, dist / f"live-helper_{version}_amd64.deb"],
        check=True,
    )


def build(target, version):
    if not version_tuple(version):
        raise ValueError("Expected a numeric release version")
    dist = ROOT / "dist"
    dist.mkdir(exist_ok=True)
    name = f"live-helper-{version}-{target}"
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        stage = work / name
        stage_binaries(stage, version, target == "windows-x64")
        if target == "windows-x64":
            build_msi(stage, version, work, dist / (name + ".msi"))
            return
        if target == "linux-x64":
            build_deb(stage, version, work, dist)
        installer = stage / ("Install.command" if target.startswith("macos") else "install.sh")
        shutil.copyfile(ROOT / "packaging/install.sh", installer)
        installer.chmod(0o755)
        with tarfile.open(dist / (name + ".tar.gz"), "w:gz") as archive:
            archive.add(stage, arcname=name, filter=archive_owner)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", required=True, choices=TARGETS)
    parser.add_argument("--version", required=True)
    args = parser.parse_args()
    build(args.target, args.version)

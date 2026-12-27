"""Package the verified, target-native server and inference runtime without local state."""

import argparse
import os
import plistlib
import shutil
import subprocess
import tarfile
import tempfile
from pathlib import Path

from build_msi import build_msi
from build_runtime import native_target
from semver import version_tuple

ROOT = Path(__file__).resolve().parents[1]
TARGETS = ("linux-x64", "macos-x64", "macos-arm64", "windows-x64")


def assets(version):
    archives = [f"live-helper-{version}-{target}.tar.gz" for target in TARGETS if target != "windows-x64"]
    return archives + [
        f"live-helper_{version}_amd64.deb", f"live-helper-{version}-windows-x64.msi",
        f"live-helper-{version}-windows-x64.exe", f"live-helper-{version}-linux-x64.run",
        f"live-helper-{version}-macos-x64.zip", f"live-helper-{version}-macos-arm64.zip",
    ]


def stage_docs(stage):
    # Keep the MSI and archive layouts flat, with working links from either README.
    shutil.copyfile(ROOT / ".env.example", stage / "env.example")
    shutil.copyfile(ROOT / "LICENSE", stage / "LICENSE")
    for name in ("README.md", "README.zh-CN.md"):
        text = (ROOT / name).read_text(encoding="utf-8")
        text = text.replace("](.env.example)", "](env.example)")
        # Source-only links retain their paths and section anchors online.
        for folder in (".github", "docs", "examples", "src"):
            text = text.replace(
                f"]({folder}/",
                f"](https://github.com/sitekeeply/live-helper/blob/main/{folder}/",
            )
        (stage / name).write_text(text, encoding="utf-8")


def stage_binaries(stage, version, windows):
    stage.mkdir()
    exe = ".exe" if windows else ""
    bins = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "release"
    binary = bins / ("tts-workbench" + exe)
    runtime = bins / ("live-helper-runtime" + exe)
    if subprocess.check_output([binary, "--version"], text=True).strip() != f"tts-workbench {version}":
        raise ValueError("Build with TTS_WB_RELEASE_VERSION set to the requested version")
    subprocess.run([runtime, "check"], check=True, env=dict(os.environ, PATH=""))
    for program in (binary, runtime):
        shutil.copyfile(program, stage / program.name)
    stage_docs(stage)
    if not windows:
        for path in stage.iterdir():
            path.chmod(0o755 if path.name in {binary.name, runtime.name} else 0o644)


def build_setup(stage, target, version, name, dist, work):
    """Embed the same tested MSI or per-user payload in a single native installer."""
    mac = target.startswith("macos")
    windows = target == "windows-x64"
    if mac:
        app = work / "Install Live Helper.app"
        contents = app / "Contents"
        setup = contents / "MacOS" / "InstallLiveHelper"
        setup.parent.mkdir(parents=True)
        (contents / "Info.plist").write_bytes(plistlib.dumps({
            "CFBundleName": "Install Live Helper",
            "CFBundleIdentifier": "io.sitekeeply.live-helper.install",
            "CFBundleExecutable": setup.name,
            "CFBundlePackageType": "APPL",
            "CFBundleVersion": version,
            "CFBundleShortVersionString": version,
        }))
    else:
        setup = work / (name + (".exe" if windows else ".run"))
    subprocess.run(
        ["rustc", "--edition=2021", "-O", ROOT / "packaging/setup.rs", "-o", setup],
        check=True, env=dict(os.environ, LIVE_HELPER_STAGE=str(stage),
                             LIVE_HELPER_MSI=str(dist / (name + ".msi"))),
    )
    if mac:
        subprocess.run(["codesign", "--force", "--sign", "-", app], check=True)
        subprocess.run(["ditto", "-c", "-k", "--keepParent", app, dist / (name + ".zip")], check=True)
    subprocess.run([setup, "--check"], check=True, timeout=60)
    if not mac:
        shutil.copy2(setup, dist / setup.name)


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


def build(target, version, dist, msi_only=False):
    if native_target() != target or (msi_only and target != "windows-x64"):
        raise ValueError("Build on the requested target OS and architecture")
    if not version_tuple(version):
        raise ValueError("Expected a numeric release version")
    dist = dist.resolve()
    dist.mkdir(parents=True, exist_ok=True)
    name = f"live-helper-{version}-{target}"
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        stage = work / name
        stage_binaries(stage, version, target == "windows-x64")
        if target == "windows-x64":
            build_msi(stage, version, work, dist / (name + ".msi"))
        if not msi_only:
            build_setup(stage, target, version, name, dist, work)
        if target == "windows-x64":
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
    parser.add_argument("--dist-dir", type=Path, default=ROOT / "dist")
    parser.add_argument("--msi-only", action="store_true", help="Rebuild the MSI for upgrade testing")
    args = parser.parse_args()
    build(args.target, args.version, args.dist_dir, args.msi_only)

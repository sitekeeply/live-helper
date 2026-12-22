"""Windows x64 per-machine service installer. Uses WiX 3.14 on the Windows runner."""

import os
import shutil
import subprocess
import xml.etree.ElementTree as ET
from pathlib import Path

NS = "http://schemas.microsoft.com/wix/2006/wi"
ET.register_namespace("", NS)


def node(parent, tag, **attrs):
    return ET.SubElement(parent, f"{{{NS}}}{tag}", attrs)


def make_source(stage, version, output):
    root = ET.Element(f"{{{NS}}}Wix")
    product = node(
        root,
        "Product",
        Id="*",
        Name="TTS Workbench",
        Language="1033",
        Version=version,
        Manufacturer="sitekeeply",
        UpgradeCode="12620A92-B350-46EE-BEE3-ECD99875183A",
    )
    node(product, "Package", InstallerVersion="500", Compressed="yes", InstallScope="perMachine")
    # Rebuilt installers can share the three-part version and have different product IDs.
    node(
        product,
        "MajorUpgrade",
        AllowSameVersionUpgrades="yes",
        DowngradeErrorMessage="A newer TTS Workbench is already installed.",
    )
    node(product, "MediaTemplate", EmbedCab="yes")
    target = node(product, "Directory", Id="TARGETDIR", Name="SourceDir")
    pf = node(target, "Directory", Id="ProgramFiles64Folder")
    dest = node(pf, "Directory", Id="INSTALLDIR", Name="TTS Workbench")
    shared = node(target, "Directory", Id="CommonAppDataFolder")
    state = node(shared, "Directory", Id="StateDir", Name="TTSWorkbench")
    data = node(
        state,
        "Component",
        Id="State",
        Win64="yes",
        KeyPath="yes",
        Guid="0ECE1EE0-4724-4322-954C-BC409B6F26A4",
    )
    # LocalService, administrators and SYSTEM. No user-writable executable paths.
    node(
        node(data, "CreateFolder"),
        "PermissionEx",
        Sddl="D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;LS)",
    )
    feature = node(product, "Feature", Id="Main", Title="TTS Workbench", Level="1")
    node(feature, "ComponentRef", Id="State")
    for index, path in enumerate(sorted(stage.iterdir())):
        cid = f"Binary{index}"
        component = node(dest, "Component", Id=cid, Win64="yes", Guid="*")
        node(component, "File", Id=f"File{index}", Source=str(path.resolve()), KeyPath="yes")
        if path.name == "tts-workbench.exe":
            node(
                component,
                "ServiceInstall",
                Id="InstallService",
                Name="TTSWorkbench",
                DisplayName="TTS Workbench",
                Description="TTS Workbench at http://127.0.0.1:7860",
                Type="ownProcess",
                Start="auto",
                Account=r"NT AUTHORITY\LocalService",
                ErrorControl="normal",
                Vital="yes",
                Arguments="--service",
            )
            node(
                component,
                "ServiceControl",
                Id="ManageService",
                Name="TTSWorkbench",
                Start="install",
                Stop="both",
                Remove="uninstall",
                Wait="yes",
            )
        node(feature, "ComponentRef", Id=cid)
    ET.ElementTree(root).write(output, encoding="utf-8", xml_declaration=True)


def build_msi(stage, version, work, output):
    def wix(name):
        return shutil.which(name) or str(Path(os.environ["WIX"]) / "bin" / (name + ".exe"))

    source, obj = work / "installer.wxs", work / "installer.wixobj"
    make_source(stage, version, source)
    subprocess.run([wix("candle"), "-nologo", "-arch", "x64", "-out", obj, source], check=True)
    subprocess.run([wix("light"), "-nologo", "-spdb", "-out", output, obj], check=True)

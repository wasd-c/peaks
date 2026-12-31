# ruff: noqa: F821
"""PyInstaller onedir spec for the Electron or Rune backend.

This is deliberately separate from Peaks.spec, which still builds the legacy
Qt application. The bridge retains working stdin/stdout pipes and decodes the
trusted Electron window bitmap without shipping Qt.
"""

from __future__ import annotations

import importlib.util
import os
import sys
from pathlib import Path

from PyInstaller.utils.hooks import (
    collect_all,
    collect_submodules,
    copy_metadata,
)

ROOT = Path(SPECPATH).resolve().parent
SRC = ROOT / "src"
# Explicit Windows trim trial; default is the original collection behavior.
# Only this opt-in uses the reviewed source/module manifest.
trim_flag = os.environ.get("PEAKS_BRIDGE_TRIM_REDUNDANT_PYTHON_SOURCES")
if trim_flag not in (None, "0", "1"):
    raise SystemExit("Unsupported bridge Python source trim opt-in value")
source_trim = None
if trim_flag == "1":
    sys.path.insert(0, str(SRC))
    sys.path.insert(0, str(ROOT / "packaging"))
    from bridge_source_trim import SourceTrim

    source_trim = SourceTrim()

target = os.environ.get("PEAKS_BRIDGE_TARGET", "electron")
daily = target == "rune-daily"
if target not in {"electron", "rune", "rune-daily"}:
    raise ValueError("Unknown Peaks bridge target")
rune = target == "rune" or daily
if rune and source_trim is not None:
    raise ValueError("The legacy source trim manifest is specific to Electron")
ENTRY = ROOT / "packaging" / ("rune_bridge_entrypoint.py" if rune else "electron_bridge_entrypoint.py")
if daily:
    ENTRY = ROOT / "packaging/rune_daily_entrypoint.py"
APP_ICON = SRC / "peaks" / "ui" / "assets" / (
    "peaks.ico" if sys.platform == "win32" else "peaks.icns"
)

datas: list[tuple[str, str]] = []
if daily:
    datas.append((str(ROOT / "scripts" / "rune_discord.json"), "scripts"))
binaries: list[tuple[str, str]] = []
hiddenimports: list[str] = []


def _append_unique(values: list[tuple[str, str]], item: tuple[str, str]) -> None:
    if item not in values:
        values.append(item)


def _collect(package: str) -> None:
    if importlib.util.find_spec(package) is None:
        return
    if source_trim is None:
        package_datas, package_binaries, package_hidden = collect_all(package)
    else:
        package_datas, package_binaries, package_hidden = source_trim.collect(package, collect_all)
    for item in package_datas:
        _append_unique(datas, item)
    for item in package_binaries:
        _append_unique(binaries, item)
    hiddenimports.extend(package_hidden)


packages = ["cryptography", "keyring", "zxingcpp"]
if not rune:
    packages.append("patchright")
for package in packages:
    _collect(package)

# Electron keeps Patchright's Node driver package data and license metadata. Rune
# bundles the Rust browser helper instead and must not collect any Python browser driver.
for package in (["keyring"] if rune else ["patchright", "keyring"]):
    try:
        for item in copy_metadata(package):
            _append_unique(datas, item)
    except Exception as error:
        print(f"[bridge-spec] metadata for {package} was not collected: {error}")

if rune:
    helper = ROOT / "native/rune/webdriver/target/release/peaks-webdriver.exe"
    if not helper.is_file():
        raise SystemExit(f"Missing Rust browser helper: {helper}")
    binaries.append((str(helper), "."))

version_info = None
if daily:
    import hashlib
    import re
    from PyInstaller.utils.win32.versioninfo import (
        FixedFileInfo, StringFileInfo, StringStruct, StringTable, VarFileInfo, VarStruct, VSVersionInfo,
    )
    version_file = ROOT / "packaging/rune.version"
    version = version_file.read_text(encoding="ascii").strip()
    parsed = re.fullmatch(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-rc\.([1-9][0-9]*))?", version)
    if not parsed:
        raise ValueError("Invalid Rune release version")
    numbers = tuple(int(part or 65535) for part in parsed.groups())
    if any(n > 65535 for n in numbers):
        raise ValueError("Windows version component out of range")
    data = {
        "CompanyName": "Peaks",
        "FileDescription": "Peaks Rune",
        "FileVersion": version,
        "InternalName": "Peaks Rune",
        "OriginalFilename": "Peaks Rune.exe",
        "ProductName": "Peaks Rune",
        "ProductVersion": version,
    }
    version_info = VSVersionInfo(
        ffi=FixedFileInfo(filevers=numbers, prodvers=numbers, flags=2 if parsed[4] else 0),
        kids=[
            StringFileInfo([StringTable("040904B0", [StringStruct(k, v) for k, v in data.items()])]),
            VarFileInfo([VarStruct("Translation", [1033, 1200])]),
        ],
    )
    _append_unique(datas, (str(version_file), "packaging"))
    for item in copy_metadata("pillow"):
        _append_unique(datas, item)
    profile = os.environ.get("PEAKS_DAILY_PROFILE", "release")
    if profile not in ("release", "daily-size"):
        raise ValueError("Unexpected Rune build profile")
    ui = ROOT / "native/rune/target/win-preview-a931/x86_64-pc-windows-msvc" / profile / "peaks-rune-daily.exe"
    # Bind this supervisor to the exact UI and browser helper it was built with.
    from PyInstaller.config import CONF
    if os.environ.get("PEAKS_RUNE_SIGNED") == "1":
        signed = Path(CONF["workpath"]) / "signed-rune"
        signed_helper = signed / helper.name
        binaries.remove((str(helper), "."))
        helper = signed_helper
        binaries.append((str(helper), "."))
        ui = signed / ui.name
    binaries.append((str(ui), "."))
    entry = Path(CONF["workpath"]) / "daily_entry.py"
    entry.write_text("UI_HASH = " + repr(hashlib.sha256(ui.read_bytes()).hexdigest()) +
                     "\nHELPER_HASH = " + repr(hashlib.sha256(helper.read_bytes()).hexdigest()) +
                     "\n" + ENTRY.read_text(encoding="utf-8"), encoding="utf-8")
    ENTRY = entry

def _is_bridge_module(name: str) -> bool:
    excluded_modules = {"peaks.__main__", "peaks.app", "peaks.application.qr_capture"}
    return name not in excluded_modules and not name.startswith("peaks.ui.") and name != "peaks.ui"


# Bridge services import providers lazily after unlock or user actions.
hiddenimports.extend(collect_submodules("peaks", filter=_is_bridge_module))
if sys.platform == "win32":
    hiddenimports.append("keyring.backends.Windows")
elif sys.platform == "darwin":
    hiddenimports.extend(["keyring.backends.macOS", "keyring.backends.macOS.api"])

for document in ("LICENSE", "SECURITY.md", "THIRD_PARTY_NOTICES.md"):
    source = ROOT / document
    if source.is_file():
        datas.append((str(source), "."))

analysis = Analysis(
    [str(ENTRY)],
    pathex=[str(SRC), str(ROOT)],
    binaries=binaries,
    datas=datas,
    hiddenimports=hiddenimports,
    hookspath=[],
    hooksconfig={},
    runtime_hooks=[],
    excludes=[
        # The Windows QR picker accepts PNG, JPEG, BMP, WebP and clipboard
        # DIB/PNG. PyInstaller's default Pillow hook pulls in AVIF as well.
        *(["PIL.AvifImagePlugin", "PIL._avif"] if daily else []),
        *(["playwright", "patchright"] if rune else ["playwright"]),
        "PySide6",
        "matplotlib",
        "peaks.app",
        "peaks.application.qr_capture",
        "peaks.ui",
        "pytest",
        "tkinter",
    ],
    noarchive=False,
)

pyz = PYZ(analysis.pure)
if source_trim is not None:
    source_trim.verify_modules(pyz)
exe = EXE(
    pyz,
    analysis.scripts,
    [],
    exclude_binaries=True,
    name="Peaks Rune" if daily else "PeaksBridge",
    debug=False,
    bootloader_ignore_signals=False,
    strip=False,
    upx=False,
    console=not daily,
    version=version_info,
    disable_windowed_traceback=False,
    icon=str(APP_ICON),
)

coll = COLLECT(
    exe,
    analysis.binaries,
    analysis.zipfiles,
    analysis.datas,
    strip=False,
    upx=False,
    name="Peaks Rune" if daily else "PeaksBridge",
)

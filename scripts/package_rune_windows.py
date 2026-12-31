"""Build the separate Rune installer and portable ZIP from one verified onedir."""

from __future__ import annotations

import argparse
import hashlib
import os
import re
import shutil
import stat
import subprocess
import tempfile
import time
import zipfile
from pathlib import Path, PureWindowsPath

from scripts.rune_release import VERSION

ROOT = Path(__file__).resolve().parents[1]
PROGRAM = "Peaks Rune.exe"
UI = "_internal/peaks-rune-daily.exe"
DRIVER = "_internal/peaks-webdriver.exe"
REQUIRED = {
    PROGRAM,
    UI,
    DRIVER,
    "_internal/LICENSE",
    "_internal/THIRD_PARTY_NOTICES.md",
    "_internal/packaging/rune.version",
}
FORBIDDEN = {
    "app.asar",
    "node.exe",
    "electron.exe",
    "chrome.exe",
    "msedge.exe",
    "ffmpeg.exe",
    "vault.json",
    ".vault-pepper.dpapi",
    "desktop.json",
    "peaks.sqlite3",
    "rune-keyring",
    "show-window",
    "connect-window",
    "quit-window",
    "smoke-error.log",
    "previous.ini",
}
BAD_PARTS = {"playwright", "patchright", "node_modules", "chromium", "_meipass", "backups"}
BAD_ENDINGS = (
    ".pfx",
    ".p12",
    ".db",
    ".sqlite",
    ".sqlite3",
    ".log",
    ".pdb",
    ".dmp",
    ".env",
    ".sqlite3-wal",
    ".sqlite3-shm",
    ".sqlite3-journal",
    ".lnk",
)
HIDDEN = getattr(subprocess, "CREATE_NO_WINDOW", 0)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def inventory(folder: Path) -> dict[str, str]:
    if not folder.is_dir() or folder.resolve() != folder:
        raise ValueError("An absolute, non-linked build directory is required")
    files = {}
    for item in sorted(folder.rglob("*")):
        name = item.relative_to(folder)
        if (
            item.is_symlink()
            or item.resolve() != item
            or (item.is_file() and item.stat().st_nlink != 1)
            or (getattr(item.stat(), "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT)
        ):
            raise ValueError(f"Unexpected link at {name}")
        lower = name.name.casefold()
        if (
            lower in FORBIDDEN
            or lower.endswith(BAD_ENDINGS)
            or any(part.casefold() in BAD_PARTS for part in name.parts)
            or re.search(r'["$!*\x00-\x1f?]', str(name))
        ):
            raise ValueError(f"Unexpected build content at {name}")
        if item.is_file():
            if item.suffix.lower() == ".exe" and name.as_posix() not in {PROGRAM, UI, DRIVER}:
                raise ValueError(f"Unexpected executable at {name}")
            files[name.as_posix()] = sha(item)
    if missing := REQUIRED.difference(files):
        raise ValueError(f"Missing release files: {sorted(missing)}")
    if (folder / "_internal/packaging/rune.version").read_text(encoding="ascii").strip() != VERSION:
        raise ValueError("Rune version mismatch. Rebuild the desktop app.")
    return files


def nsis():
    if tool := os.environ.get("PEAKS_MAKENSIS") or shutil.which("makensis.exe"):
        return Path(tool).resolve(strict=True)
    cache = Path(os.environ["LOCALAPPDATA"]) / "electron-builder/Cache"
    for path in sorted(cache.glob("nsis-3.*/nsis-*/makensis.exe"), reverse=True):
        if (path.parent / "Include/MUI2.nsh").is_file():
            return path
    raise FileNotFoundError("Set PEAKS_MAKENSIS to the path to makensis.exe")


def include(source: Path, output: Path, build: str, files: dict[str, str]) -> str:
    version = VERSION.replace("-rc.", ".")
    if version.count(".") == 2:
        version += ".65535"
    params = {
        "BUILD_ID": build,
        "VERSION": VERSION,
        "WINDOWS_VERSION": version,
        "SOURCE": source,
        "OUTPUT": output,
        "APP_ICON": ROOT / "src/peaks/ui/assets/peaks.ico",
        "SIZE_KB": (sum((source / p).stat().st_size for p in files) + 1023) // 1024,
    }
    lines = []
    for key, value in params.items():
        if re.search(r'["$!\x00-\x1f]', str(value)):
            raise ValueError("Unsafe path in release manifest")
        lines.append(f'!define {key} "{value}"')
    # Compile only audited files. A wildcard would also pick up any temporary
    # file created between the inventory check and the NSIS compression pass.
    lines.append("!macro InstallRuneFiles")
    current = None
    for path in sorted(files):
        relative = PureWindowsPath(path)
        if relative.parent != current:
            current = relative.parent
            suffix = "" if current == PureWindowsPath(".") else f"\\{current}"
            lines.append(f'  SetOutPath "$INSTDIR{suffix}"')
        lines.append(f'  File "${{SOURCE}}\\{relative}"')
    lines.append("!macroend")
    lines.append("!macro RemoveRuneFiles")
    dirs = set()
    for path in files:
        relative = PureWindowsPath(path)
        lines.append(f'  Delete "$INSTDIR\\{relative}"')
        dirs.update(p for p in relative.parents if p != PureWindowsPath("."))
    for d in sorted(dirs, key=lambda x: (len(x.parts), str(x)), reverse=True):
        lines.append(f'  RMDir "$INSTDIR\\{d}"')
    lines.append("!macroend")
    return "\n".join(lines) + "\n"


def run_hidden(*args, timeout=100, env=None):
    subprocess.run(args, check=True, creationflags=HIDDEN, timeout=timeout, env=env)


def verify_setup(exe: Path, build: str, files: dict[str, str]):
    # This switch in the actual installer only writes to a new TEMP directory.
    root = Path(os.environ["TEMP"]).resolve(strict=True)
    directory = root / f"Peaks-Rune-verify-{build}"
    if directory.exists() or directory.resolve() != directory:
        raise ValueError("Installer verification requires a new TEMP folder")
    run_hidden(exe, "/S", "/VERIFY", "/PREVIOUS")
    if directory.resolve(strict=True) != directory:
        raise ValueError("Unexpected installation path")
    for name, digest in files.items():
        if sha(directory / name) != digest:
            raise ValueError(f"Installer verification failed for {name}")
    run_hidden(
        "powershell.exe",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "$ErrorActionPreference='Stop'; $shell=New-Object -ComObject WScript.Shell; "
        "foreach ($file in 'Desktop-test.lnk','Menu-test.lnk') {"
        "$link=$shell.CreateShortcut((Join-Path $env:RUNE_TEST_DIR $file));"
        "if ($link.TargetPath -ne (Join-Path $env:RUNE_TEST_DIR 'Peaks Rune.exe') "
        "-or $link.WorkingDirectory -ne $env:RUNE_TEST_DIR) { throw 'Unexpected shortcut target' }}",
        env={**os.environ, "RUNE_TEST_DIR": str(directory)},
    )
    previous = sha(directory / "PreviousDesktop.lnk")
    run_hidden(directory / PROGRAM, "--smoke")
    marker = directory / "keep-this-user-file.txt"
    marker.write_text("test", encoding="ascii")
    run_hidden(directory / "Uninstall.exe", "/S")
    deadline = time.monotonic() + 40
    while (directory / "Uninstall.exe").exists() and time.monotonic() < deadline:
        time.sleep(0.1)
    restored = directory / "Desktop-test.lnk"
    if directory.resolve(strict=True).parent != root or set(directory.iterdir()) != {
        marker,
        restored,
    }:
        raise RuntimeError("Installer cleanup changed user files or left application files behind")
    if restored.is_symlink() or sha(restored) != previous:
        raise RuntimeError("The previous shortcut was not restored")
    if marker.read_text(encoding="ascii") != "test":
        raise RuntimeError("The user file changed during uninstall")
    marker.unlink()
    restored.unlink()
    directory.rmdir()


def package(folder: Path, *, signed=False):
    if os.name != "nt":
        raise OSError("Rune setup requires Windows")
    source = folder.absolute()
    if source.name != "Peaks Rune" or source.parent.parent != ROOT / "release":
        raise ValueError("Point to a Rune build folder under the release directory")
    files = inventory(source)
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:-rc\.[0-9]+)?", VERSION):
        raise ValueError("Invalid version")
    if not signed and "-rc." not in VERSION:
        raise ValueError("A stable build requires signing")
    if signed:
        run_hidden(
            "powershell.exe",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$ErrorActionPreference='Stop'; foreach ($f in 'Peaks Rune.exe',"
            "'_internal\\peaks-rune-daily.exe','_internal\\peaks-webdriver.exe') {"
            "if ((Get-AuthenticodeSignature -LiteralPath (Join-Path $env:RUNE_VERIFY_BUILD $f)).Status "
            "-ne 'Valid') {throw 'Expected signed package binaries'}}",
            env={**os.environ, "RUNE_VERIFY_BUILD": str(source)},
        )
    # Bind the install path to this exact app build. Leave other builds intact.
    build = (
        VERSION
        + "-"
        + hashlib.sha256(
            "".join(f"{p}={digest}\n" for p, digest in files.items()).encode()
        ).hexdigest()[:12]
    )
    dest = source.parent / "distribution"
    if dest.exists():
        raise FileExistsError("This build already has a distribution")
    run_hidden(source / PROGRAM, "--smoke")
    with tempfile.TemporaryDirectory(dir=source.parent, prefix="package-") as tmp:
        stage = Path(tmp)
        setup = stage / f"Peaks-Rune-Setup-{VERSION}-x64.exe"
        manifest = stage / "RuneFiles.nsh"
        manifest.write_text(include(source, setup, build, files), encoding="utf-8-sig")
        run_hidden(
            nsis(),
            "/V2",
            "/INPUTCHARSET",
            "UTF8",
            f"/DMANIFEST={manifest}",
            ROOT / "packaging/PeaksRune.nsi",
            timeout=600,
        )
        if signed:
            run_hidden(
                "powershell.exe",
                "-NoProfile",
                "-NonInteractive",
                "-File",
                ROOT / "packaging/sign.ps1",
                setup,
                timeout=240,
            )
        verify_setup(setup, build, files)
        portable = stage / f"Peaks-Rune-Portable-{VERSION}-x64.zip"
        with zipfile.ZipFile(
            portable, "x", compression=zipfile.ZIP_DEFLATED, compresslevel=9
        ) as archive:
            for filename in files:
                archive.write(source / filename, "Peaks Rune/" + filename)
        with zipfile.ZipFile(portable) as archive:
            if len(archive.namelist()) != len(files):
                raise ValueError("Archive entry count changed")
            for filename, digest in files.items():
                with archive.open("Peaks Rune/" + filename) as stream:
                    if hashlib.file_digest(stream, "sha256").hexdigest() != digest:
                        raise ValueError("A packaged file did not match its original")
        if files != inventory(source):
            raise ValueError("Build changed while packaging")
        checks = stage / "SHA256SUMS.txt"
        checks.write_text(
            "".join(f"{sha(p)}  {p.name}\n" for p in (setup, portable)), encoding="ascii"
        )
        manifest.unlink()
        dest.mkdir()
        for file in (setup, portable, checks):
            file.rename(dest / file.name)
    print(f"Verified installer, shortcuts, smoke and removal, ZIP and {len(files)} files")
    print(f"Install build-{build}")
    print(dest)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--signed", action="store_true")
    args = parser.parse_args()
    package(args.folder, signed=args.signed)

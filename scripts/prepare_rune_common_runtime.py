#!/usr/bin/env python3
"""Prepare the native product's existing PeaksBridge + bundled Patchright runtime.

Windows release preparation only: no installation, browser downloads, profile,
application launches, signing, or publishing. The existing Electron-code backend
entrypoint is intentional. The selected Rune system-browser helper is rejected here.
"""

from __future__ import annotations

import argparse
import ast
import hashlib
import json
import os
import platform
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import tomllib
from importlib.metadata import version
from pathlib import Path
from typing import Any, cast

from scripts.measure_windows_release_storage import _check_ancestors, _local_absolute, _plain_stat

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = Path("native/rune/target/rune-common-runtime")
PIN = {
    "patchrightVersion": "1.62.3",
    "revision": "1234",
    "browserVersion": "151.0.7922.34",
    "ffmpegRevision": "1011",
}
REVISIONS = {"chromium-1234", "ffmpeg-1011"}
BRAND = ("peaks-mark.ico", "peaks-mark.png")
SPEC = Path("packaging/PeaksBridge.spec")
ENTRY = Path("packaging/electron_bridge_entrypoint.py")
TEMPLATE = "import sys; sys.path.insert(0, sys.argv.pop(1)); from PyInstaller.__main__ import run; run(sys.argv[1:])"
LAB_ID = re.compile(r"[a-z0-9][a-z0-9_-]{0,47}", re.ASCII)


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def file(path: Path) -> Path:
    _check_ancestors(path)
    require(stat.S_ISREG(_plain_stat(path).st_mode), f"expected regular artifact: {path.name}")
    return path


def directory(path: Path) -> Path:
    _check_ancestors(path)
    require(stat.S_ISDIR(_plain_stat(path).st_mode), f"expected artifact directory: {path.name}")
    return path


def read_json(path: Path) -> dict[str, Any]:
    require(file(path).stat().st_size <= 1024**2, "runtime metadata too large")
    data = json.loads(path.read_text(encoding="utf-8-sig"))
    require(isinstance(data, dict), "runtime metadata not an object")
    return cast(dict[str, Any], data)


def digest(path: Path) -> str:
    with file(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def inventory(root: Path) -> dict[str, dict[str, Any]]:
    """Only a selected build tree, never the app's data or an installed profile."""
    pending = [directory(root)]
    entries: dict[str, dict[str, Any]] = {}
    seen: set[str] = set()
    while pending:
        current = pending.pop()
        for path in current.iterdir():
            name = path.relative_to(root).as_posix()
            require(not any(c in name for c in "\\:\0"), "not a Windows-portable resource path")
            parts = name.split("/")
            require(
                all(part and part == part.rstrip(" .") for part in parts), "ambiguous resource path"
            )
            key = name.casefold()
            require(key not in seen, "case-insensitive resource collision")
            seen.add(key)
            info = _plain_stat(path)
            if stat.S_ISDIR(info.st_mode):
                pending.append(path)
            elif stat.S_ISREG(info.st_mode):
                entries[name] = {"bytes": info.st_size, "sha256": digest(path)}
            else:
                raise ValueError("unexpected build resource type")
    return dict(sorted(entries.items()))


def declared_pins(root: Path) -> dict[str, str]:
    project = tomllib.loads(file(root / "pyproject.toml").read_text(encoding="utf-8"))
    requirements = [
        *project["project"]["dependencies"],
        *project.get("dependency-groups", {}).get("electron", []),
    ]
    requirements += [
        pin
        for pin in project.get("dependency-groups", {}).get("dev", [])
        if pin.lower().startswith("pyinstaller==")
    ]
    pins: dict[str, str] = {}
    for requirement in requirements:
        name, sep, value = requirement.partition("==")
        require(bool(name and sep and value), "expected exact dependency pins")
        key = name.lower()
        require(key not in pins or pins[key] == value, "conflicting dependency pins")
        pins[key] = value
    require(
        pins.get("patchright") == PIN["patchrightVersion"],
        "common Patchright pin changed; review runtime",
    )
    require("pyinstaller" in pins, "missing PyInstaller build pin")
    return pins


def validate_manifest(root: Path, manifest_file: Path) -> dict[str, Any]:
    declared_pins(root)
    manifest = read_json(manifest_file)
    browser = manifest.get("browser")
    require(
        manifest.get("platform") == "win32"
        and manifest.get("machine") in {"AMD64", "x86_64"}
        and manifest.get("backend") == "backend/PeaksBridge.exe"
        and isinstance(browser, dict)
        and "mode" not in browser
        and all(browser.get(k) == v for k, v in PIN.items()),
        "expected the exact common bundled Patchright runtime, not the system-browser variant",
    )
    return manifest


def validate_browser(
    root: Path, manifest_file: Path, browser_tree: Path
) -> dict[str, dict[str, Any]]:
    validate_manifest(root, manifest_file)
    require(
        {p.name for p in directory(browser_tree).iterdir()} == REVISIONS,
        "expected only the pinned headed Chromium and FFmpeg revisions",
    )
    contents = inventory(browser_tree)
    required = {
        "chromium-1234/INSTALLATION_COMPLETE",
        "chromium-1234/chrome-win64/chrome.exe",
        "chromium-1234/chrome-win64/ABOUT",
        "ffmpeg-1011/INSTALLATION_COMPLETE",
        "ffmpeg-1011/ffmpeg-win64.exe",
        "ffmpeg-1011/COPYING.LGPLv2.1",
    }
    require(required <= contents.keys(), "missing pinned browser executable or notice")
    return contents


def validate_backend(backend: Path) -> dict[str, dict[str, Any]]:
    require(
        {item.name for item in directory(backend).iterdir()} == {"PeaksBridge.exe", "_internal"},
        "unexpected frozen bridge layout",
    )
    driver = backend / "_internal/patchright/driver/package"
    browser_list = read_json(driver / "browsers.json").get("browsers")
    if not isinstance(browser_list, list):
        raise ValueError("missing frozen browser revision manifest")
    for name, revision_key in (("chromium", "revision"), ("ffmpeg", "ffmpegRevision")):
        found = [row for row in browser_list if isinstance(row, dict) and row.get("name") == name]
        require(
            len(found) == 1
            and found[0].get("revision") == PIN[revision_key]
            and (name != "chromium" or found[0].get("browserVersion") == PIN["browserVersion"]),
            "frozen driver revision does not match the common browser",
        )
    files = inventory(backend)
    required = {
        "PeaksBridge.exe",
        "_internal/base_library.zip",
        "_internal/patchright/driver/node.exe",
        "_internal/patchright/driver/package/browsers.json",
    }
    require(required <= files.keys(), "incomplete frozen common worker")
    require(
        not any(
            p.casefold() == "_internal/peaks-webdriver.exe"
            or p.casefold().startswith(("_internal/playwright/", "_internal/playwright-"))
            for p in files
        ),
        "unexpected alternate driver inside common worker",
    )
    return files


def validate_resources(root: Path, resources: Path) -> dict[str, dict[str, Any]]:
    require(
        {p.name for p in directory(resources).iterdir()}
        == {"backend", "runtime-manifest.json", "patchright-browsers", "brand"},
        "unexpected resource roots",
    )
    validate_backend(resources / "backend")
    validate_browser(root, resources / "runtime-manifest.json", resources / "patchright-browsers")
    require(
        {p.name for p in directory(resources / "brand").iterdir()} == set(BRAND),
        "unexpected branding files",
    )
    for name in BRAND:
        require(
            digest(resources / "brand" / name) == digest(root / "src/renderer/assets" / name),
            "brand drift",
        )
    return inventory(resources)


def source_inputs(root: Path, *, entry: Path = ENTRY) -> dict[str, str]:
    paths = [root / name for name in (SPEC, entry, Path("pyproject.toml"), Path("uv.lock"))]
    paths += [
        root / name
        for name in ("LICENSE", "SECURITY.md", "THIRD_PARTY_NOTICES.md")
        if (root / name).is_file()
    ]
    paths += [root / "src/renderer/assets" / name for name in BRAND]
    pending = [directory(root / "src/peaks")]
    while pending:
        for path in pending.pop().iterdir():
            info = _plain_stat(path)
            if stat.S_ISDIR(info.st_mode):
                if path.name != "__pycache__":
                    pending.append(path)
            elif stat.S_ISREG(info.st_mode) and path.suffix != ".pyc":
                paths.append(path)
    return {path.relative_to(root).as_posix(): digest(path) for path in sorted(paths)}


def check_source_resolution(root: Path, toc: Path) -> list[str]:
    require(file(toc).stat().st_size <= 8 * 1024**2, "unexpected PyInstaller TOC size")
    data = ast.literal_eval(toc.read_text(encoding="utf-8"))
    require(
        isinstance(data, tuple) and len(data) >= 2 and isinstance(data[1], list),
        "unexpected PyInstaller TOC",
    )
    modules: set[str] = set()
    for name, filename, _kind in data[1]:
        if name == "peaks" or name.startswith("peaks."):
            source = _local_absolute(Path(filename))
            require(
                source.is_relative_to(root / "src/peaks") and file(source).is_file(),
                "PyInstaller resolved Peaks code outside the current worktree",
            )
            modules.add(name)
    require(
        {"peaks.bridge", "peaks.profile_lease"} <= modules,
        "current bridge and cooperative lease not present in the frozen archive",
    )
    return sorted(modules)


def _copy_inventory(source: Path, destination: Path, expected: dict[str, dict[str, Any]]) -> None:
    destination.mkdir()
    for name in expected:
        src = file(source / name)
        dst = destination / name
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(src, dst, follow_symlinks=False)
    require(
        inventory(destination) == expected, "resource copy does not match original build inputs"
    )


def _sealed_env(work: Path) -> dict[str, str]:
    env = {
        "SYSTEMROOT": os.environ["SYSTEMROOT"],
        "PATH": str(Path(os.environ["SYSTEMROOT"]) / "System32"),
        "PEAKS_BRIDGE_TARGET": "electron",  # unchanged common worker, not alternate system driver
        "PEAKS_BRIDGE_TRIM_REDUNDANT_PYTHON_SOURCES": "0",
        "PEAKS_DEMO": "1",  # precaution in build-stage isolated imports, never a launch flag
        "PYTHONHASHSEED": "0",
        "PYTHONDONTWRITEBYTECODE": "1",
    }
    for key in (
        "LOCALAPPDATA",
        "APPDATA",
        "USERPROFILE",
        "HOME",
        "TEMP",
        "TMP",
        "PYINSTALLER_CONFIG_DIR",
    ):
        folder = work / key.lower()
        folder.mkdir()
        env[key] = str(folder)
    return env


def prepare(root: Path, name: str, browser_runtime: Path) -> Path:
    require(
        sys.platform == "win32" and platform.machine() in {"AMD64", "x86_64"},
        "Windows x64 builder required",
    )
    require(LAB_ID.fullmatch(name) is not None, "name a fresh build, not a path")
    root = directory(_local_absolute(root))
    browser_runtime = directory(_local_absolute(browser_runtime))
    require(
        browser_runtime.parts[-2:] == ("build", "electron-runtime"),
        "supply existing build/electron-runtime, not a user cache or installed app",
    )
    manifest_source = browser_runtime / "runtime-manifest.json"
    browser_source = browser_runtime / "patchright-browsers"
    browser_files = validate_browser(root, manifest_source, browser_source)
    browser_manifest_hash = digest(manifest_source)
    pins = declared_pins(root)
    for package, expected in pins.items():
        require(version(package) == expected, f"dependency version mismatch: {package}")
    inputs = source_inputs(root)
    require(shutil.disk_usage(root).free >= 3 * 1024**3, "need 3 GiB free for isolated packaging")
    base = directory(root / OUTPUT.parent) / OUTPUT.name
    base.mkdir(exist_ok=True)
    directory(base)
    destination = base / name
    require(not os.path.lexists(destination), "build already exists; choose a fresh name")
    # Keep one verified runtime materialization. The build scratch tree is fresh and
    # same-volume, outside the payload, and discarded only by its own context.
    with tempfile.TemporaryDirectory(prefix=".prepare-common-", dir=base) as scratch:
        work = Path(scratch)
        env = _sealed_env(work)
        command = [
            sys.executable,
            "-I",
            "-B",
            "-c",
            TEMPLATE,
            str(root / "src"),
            "--workpath",
            str(work / "work"),
            "--distpath",
            str(work / "dist"),
            str(root / SPEC),
        ]
        result = subprocess.run(
            command,
            cwd=root,
            env=env,
            capture_output=True,
            timeout=360,
            creationflags=subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS,
        )
        if result.returncode != 0:
            print(result.stderr.decode(encoding="utf-8", errors="replace")[-4000:], file=sys.stderr)
            raise RuntimeError("common worker freeze failed")
        modules = check_source_resolution(root, work / "work/PeaksBridge/PYZ-00.toc")
        worker = directory(work / "dist/PeaksBridge")
        worker_files = validate_backend(worker)
        require(source_inputs(root) == inputs, "source inputs changed during freeze")
        staged = work / "staged"
        resources = staged / "resources"
        resources.mkdir(parents=True)
        worker.rename(resources / "backend")
        _copy_inventory(browser_source, resources / "patchright-browsers", browser_files)
        shutil.copyfile(manifest_source, resources / "runtime-manifest.json", follow_symlinks=False)
        require(
            digest(resources / "runtime-manifest.json") == browser_manifest_hash,
            "runtime manifest drift",
        )
        (resources / "brand").mkdir()
        for image in BRAND:
            shutil.copyfile(root / "src/renderer/assets" / image, resources / "brand" / image)
        files = validate_resources(root, resources)
        require(
            validate_backend(resources / "backend") == worker_files
            and source_inputs(root) == inputs,
            "worker or source changed during staging",
        )
        evidence = {
            "schema": "peaks-rune-common-runtime-v1",
            "scope": "resources-only",
            "driver": "patchright",
            "bridge_entrypoint": ENTRY.as_posix(),
            "dependencies": pins,
            "frozen_peaks_modules": modules,
            "sources": inputs,
            "files": files,
            "logical_bytes": sum(value["bytes"] for value in files.values()),
            "root_executable_included": False,
            "product_startup_attested": False,
            "installer_payload_attested": False,
            "profile_access_exercised": False,
        }
        (staged / "build-evidence.json").write_text(
            json.dumps(evidence, indent=2, sort_keys=True) + "\n", encoding="utf-8"
        )
        require(not os.path.lexists(destination), "output name was taken during build")
        staged.rename(destination)
    return destination


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--browser-runtime",
        type=Path,
        required=True,
        help="existing build/electron-runtime artifact containing the exact bundled browser",
    )
    parser.add_argument(
        "--prepare",
        metavar="BUILD_NAME",
        help="freeze worker and materialize resource-only stage (default: inspect browser only)",
    )
    args = parser.parse_args(argv)
    try:
        if args.prepare:
            path = prepare(ROOT, args.prepare, args.browser_runtime)
            print(f"Resources prepared: {path.relative_to(ROOT)}; no product launcher or installer")
        else:
            source = directory(_local_absolute(args.browser_runtime))
            require(
                source.parts[-2:] == ("build", "electron-runtime"),
                "supply an existing build/electron-runtime artifact",
            )
            files = validate_browser(
                ROOT, source / "runtime-manifest.json", source / "patchright-browsers"
            )
            print(
                json.dumps(
                    {
                        "common_browser_files": len(files),
                        "logical_bytes": sum(v["bytes"] for v in files.values()),
                        "runtime_started": False,
                    }
                )
            )
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        parser.exit(2, f"Common runtime preparation refused: {error}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

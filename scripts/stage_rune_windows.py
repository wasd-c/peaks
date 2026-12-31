#!/usr/bin/env python3
"""Check or stage a local Rune preview from existing Windows build outputs.

No builds, downloads, launches, installers, signing, or publishing here. Use the
Rune-only worker and its pinned Rust browser helper. Browser binaries stay on the host.
"""

from __future__ import annotations

import argparse
import json
import shutil
import tempfile
import tomllib
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
BINARY = "native/rune/target/release/peaks-rune.exe"
RUNTIME = "build/rune-runtime"
WEBDRIVER_DRIVER = "peaks-webdriver"
WEBDRIVER_VERSION = "0.1.0"
WEBDRIVER_NAME = "peaks-webdriver.exe"
RESOURCES = {
    "backend": f"{RUNTIME}/backend/PeaksBridge",
    "runtime-manifest.json": f"{RUNTIME}/runtime-manifest.json",
    "brand/peaks-mark.ico": "src/renderer/assets/peaks-mark.ico",
    "brand/peaks-mark.png": "src/renderer/assets/peaks-mark.png",
}


def _plain(path: Path) -> None:
    if path.is_symlink() or path.is_junction():
        raise ValueError("links and junctions are not preview resources")


def _local(root: Path, relative: str) -> Path:
    # Only use constant paths below, never a pathname supplied by a manifest.
    for part in Path(relative).parts:
        root /= part
        _plain(root)
    return root


def _check_tree(path: Path) -> None:
    _plain(path)
    if path.is_dir():
        for child in path.iterdir():
            _check_tree(child)
    elif not path.is_file():
        raise ValueError(f"missing or invalid preview input: {path.name}")


def _json(path: Path) -> dict[str, Any]:
    value = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(value, dict):
        raise ValueError(f"invalid {path.name}")
    return value


def _check_browser(root: Path, resources: dict[str, Path]) -> None:
    manifest = _json(resources["runtime-manifest.json"])
    if (
        manifest.get("platform") != "win32"
        or manifest.get("machine") not in {"AMD64", "x86_64"}
        or manifest.get("backend") != "backend/PeaksBridge.exe"
    ):
        raise ValueError("expected the Windows x64 frozen bridge")
    requirements = tomllib.loads(_local(root, "pyproject.toml").read_text("utf-8"))
    pins = requirements["dependency-groups"]["rune"]
    if any(
        requirement.partition("==")[0].strip().casefold() in {"playwright", "patchright"}
        for requirement in pins
    ):
        raise ValueError("unexpected Playwright dependency in the Rune runtime")
    backend = resources["backend"]
    if {item.name for item in backend.iterdir()} != {"PeaksBridge.exe", "_internal"}:
        raise ValueError("unexpected frozen bridge layout")
    for required in (
        backend / "PeaksBridge.exe",
        backend / "_internal" / WEBDRIVER_NAME,
    ):
        if not required.is_file():
            raise ValueError(f"missing runtime file: {required.name}")
    if manifest.get("browser") != {
        "mode": "system",
        "driver": WEBDRIVER_DRIVER,
        "driverVersion": WEBDRIVER_VERSION,
    }:
        raise ValueError("expected the pinned Rust browser helper in system browser mode")
    forbid_bundled_browser(backend)


def forbid_bundled_browser(root: Path) -> None:
    for path in root.rglob("*"):
        name = path.name.casefold()
        if name.startswith(
            ("patchright", "playwright", "chromium-", "chromium_", "ffmpeg-", "ms-playwright")
        ) or name in {
            ".local-browsers",
            "chrome.exe",
            "msedge.exe",
            "node.exe",
            "headless_shell.exe",
            "chrome-headless-shell.exe",
            "ffmpeg.exe",
            "chromedriver.exe",
            "msedgedriver.exe",
        }:
            raise ValueError(f"unexpected bundled browser or legacy driver: {path.name}")


def check(root: Path) -> dict[str, Path]:
    """Fail on resource drift. Do not follow new paths from package.json."""
    binary = _local(root, BINARY)
    if not binary.is_file():
        raise ValueError(f"build {BINARY} first")
    resources = {name: _local(root, path) for name, path in RESOURCES.items()}
    for name, path in resources.items():
        _check_tree(path)
        if path.is_dir() != (name == "backend"):
            raise ValueError(f"unexpected resource type: {name}")
    _check_browser(root, resources)
    return {"PeaksRunePreview.exe": binary} | {
        f"resources/{name}": source for name, source in resources.items()
    }


def stage(root: Path) -> Path:
    """Materialize one fresh preview. Never overwrite an earlier build."""
    destination = _local(root, "release/rune-preview")
    if destination.exists():
        raise FileExistsError("release/rune-preview already exists; keep or move it first")
    plan = check(root)
    destination.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent, prefix=".rune-") as work:
        for relative, source in plan.items():
            output = Path(work) / relative
            output.parent.mkdir(exist_ok=True, parents=True)
            if source.is_dir():
                shutil.copytree(source, output, symlinks=True)
            else:
                shutil.copyfile(source, output, follow_symlinks=False)
        _check_tree(Path(work))
        Path(work).rename(destination)
    return destination


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--stage", action="store_true", help="copy after validation (default: check only)"
    )
    args = parser.parse_args()
    try:
        if args.stage:
            print(f"Local preview only: {stage(ROOT)}")
        else:
            check(ROOT)
            print("Preview inputs verified. No files copied.")
    except (OSError, ValueError, KeyError, TypeError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()

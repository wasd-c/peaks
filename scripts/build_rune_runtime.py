"""Build a Windows x64 Rune worker without downloading or staging a browser.

No installed browser is launched unless explicitly requested via the existing
smoke flag; --prepare-only creates a fresh named build resource tree and never
starts the worker. The existing Electron build path is not changed.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import tomllib
from importlib.metadata import version
from pathlib import Path
from typing import Any

from scripts import prepare_rune_common_runtime as evidence
from scripts.measure_windows_release_storage import _local_absolute
from scripts.stage_rune_windows import (
    ROOT,
    RUNTIME,
    WEBDRIVER_DRIVER,
    WEBDRIVER_VERSION,
    _check_browser,
    _check_tree,
)

ENTRY = Path("packaging/rune_bridge_entrypoint.py")
PREPARE_ROOT = Path("native/rune/target/rune-system-runtime")


def _system_pins(root: Path) -> dict[str, str]:
    project = tomllib.loads((root / "pyproject.toml").read_text(encoding="utf-8"))
    rows = [*project["project"]["dependencies"], *project["dependency-groups"]["rune"]]
    pins: dict[str, str] = {}
    for requirement in rows:
        name, sep, pin = requirement.partition("==")
        evidence.require(bool(name and sep and pin), "expected exact dependency pins")
        evidence.require(name not in pins or pins[name] == pin, "conflicting dependency pins")
        pins[name] = pin
    evidence.require(
        "playwright" not in pins and "patchright" not in pins,
        "expected Rune system browser helper without Playwright",
    )
    evidence.require("pyinstaller" in pins, "missing PyInstaller build pin")
    return pins


def _browser_manifest() -> dict[str, str]:
    return {
        "mode": "system",
        "driver": WEBDRIVER_DRIVER,
        "driverVersion": WEBDRIVER_VERSION,
    }


def _selected_env(work: Path) -> dict[str, str]:
    env = evidence._sealed_env(work)
    # Select the existing Rune-only spec and entry point deliberately. Neither
    # this script nor the browser selection changes any authentication code.
    env["PEAKS_BRIDGE_TARGET"] = "rune"
    return env


def _verify_prepared(root: Path, runtime: Path) -> dict[str, dict[str, Any]]:
    evidence.directory(runtime)
    evidence.require(
        {p.name for p in runtime.iterdir()} == {"backend", "runtime-manifest.json"},
        "unexpected runtime roots",
    )
    backend_dir = evidence.directory(runtime / "backend")
    evidence.require(
        {p.name for p in backend_dir.iterdir()} == {"PeaksBridge"}, "unexpected backend roots"
    )
    files = evidence.inventory(runtime)
    _check_browser(
        root,
        {
            "backend": runtime / "backend/PeaksBridge",
            "runtime-manifest.json": runtime / "runtime-manifest.json",
        },
    )
    evidence.require(
        "backend/PeaksBridge/_internal/base_library.zip" in files, "incomplete worker base library"
    )
    return files


def prepare_only(root: Path, name: str) -> Path:
    """Freeze the current selected worker into a fresh, non-installable stage."""
    evidence.require(
        sys.platform == "win32" and platform.machine() in {"AMD64", "x86_64"},
        "Windows x64 builder required",
    )
    evidence.require(evidence.LAB_ID.fullmatch(name) is not None, "name a fresh build, not a path")
    root = evidence.directory(_local_absolute(root))
    pins = _system_pins(root)
    for package, pin in pins.items():
        evidence.require(version(package) == pin, f"dependency version mismatch: {package}")
    inputs = evidence.source_inputs(root, entry=ENTRY)
    evidence.require(
        shutil.disk_usage(root).free >= 3 * 1024**3, "need 3 GiB free for isolated packaging"
    )
    base = evidence.directory(root / PREPARE_ROOT.parent) / PREPARE_ROOT.name
    base.mkdir(exist_ok=True)
    evidence.directory(base)
    destination = base / name
    evidence.require(not os.path.lexists(destination), "build already exists")
    with tempfile.TemporaryDirectory(dir=base, prefix=".prepare-system-") as temporary:
        work = Path(temporary)
        env = _selected_env(work)
        staged = work / "stage"
        runtime = staged / "runtime"
        command = [
            sys.executable,
            "-I",
            "-B",
            "-c",
            evidence.TEMPLATE,
            str(root / "src"),
            "--workpath",
            str(work / "work"),
            "--distpath",
            str(runtime / "backend"),
            str(root / evidence.SPEC),
        ]
        result = subprocess.run(
            command,
            cwd=root,
            env=env,
            capture_output=True,
            timeout=360,
            creationflags=subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS,
        )
        if result.returncode:
            print(result.stderr.decode(encoding="utf-8", errors="replace")[-4000:], file=sys.stderr)
            raise RuntimeError("Rune system worker freeze failed")
        modules = evidence.check_source_resolution(root, work / "work/PeaksBridge/PYZ-00.toc")
        (runtime / "runtime-manifest.json").write_text(
            json.dumps(
                {
                    "platform": "win32",
                    "machine": platform.machine(),
                    "backend": "backend/PeaksBridge.exe",
                    "browser": _browser_manifest(),
                },
                indent=2,
            )
            + "\n",
            encoding="utf-8",
        )
        files = _verify_prepared(root, runtime)
        evidence.require(
            evidence.source_inputs(root, entry=ENTRY) == inputs, "source changed during build"
        )
        report = {
            "schema": "peaks-rune-system-runtime-v1",
            "scope": "resources-only",
            "driver": WEBDRIVER_DRIVER,
            "driverVersion": WEBDRIVER_VERSION,
            "bridge_entrypoint": ENTRY.as_posix(),
            "dependencies": pins,
            "frozen_peaks_modules": modules,
            "files": files,
            "sources": inputs,
            "logical_bytes": sum(value["bytes"] for value in files.values()),
            "worker_started": False,
            "product_startup_attested": False,
            "installer_payload_attested": False,
        }
        (staged / "build-evidence.json").write_text(
            json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8"
        )
        evidence.require(not os.path.lexists(destination), "build was created concurrently")
        staged.rename(destination)
    return destination


def build(*, smoke_browser: bool) -> Path:
    if sys.platform != "win32" or platform.machine() not in {"AMD64", "x86_64"}:
        raise RuntimeError("Rune requires a Windows x64 builder")
    runtime = ROOT / RUNTIME
    if runtime.exists() or runtime.is_symlink() or runtime.is_junction():
        raise FileExistsError(f"Keep or move the existing build before rebuilding: {runtime}")
    runtime.parent.mkdir(exist_ok=True)
    env = dict(os.environ, PEAKS_BRIDGE_TARGET="rune", PYTHONPATH=str(ROOT / "src"))
    for key in (
        "PLAYWRIGHT_BROWSERS_PATH",
        "PLAYWRIGHT_NODEJS_PATH",
        "PEAKS_PACKAGING_BROWSER_SMOKE",
    ):
        env.pop(key, None)
    with tempfile.TemporaryDirectory(dir=runtime.parent, prefix=".rune-build-") as work:
        stage = Path(work) / "runtime"
        subprocess.run(
            [
                sys.executable,
                "-m",
                "PyInstaller",
                "--workpath",
                str(Path(work) / "work"),
                "--distpath",
                str(stage / "backend"),
                str(ROOT / "packaging/PeaksBridge.spec"),
            ],
            cwd=ROOT,
            env=env,
            check=True,
        )
        backend = stage / "backend/PeaksBridge"
        manifest = stage / "runtime-manifest.json"
        manifest.write_text(
            json.dumps(
                {
                    "platform": sys.platform,
                    "machine": platform.machine(),
                    "backend": "backend/PeaksBridge.exe",
                    "browser": _browser_manifest(),
                },
                indent=2,
            )
            + "\n",
            encoding="utf-8",
        )
        _check_tree(stage)
        _check_browser(ROOT, {"backend": backend, "runtime-manifest.json": manifest})
        exe = backend / "PeaksBridge.exe"
        env.update(
            PEAKS_DEMO="1", PEAKS_DEMO_UNLOCKED="0", PEAKS_ONBOARD_PREVIEW="0", PYTHONUTF8="1"
        )
        probe = subprocess.run(
            [str(exe)],
            env=env,
            cwd=stage,
            check=True,
            timeout=30,
            capture_output=True,
            input=b'{"id":1,"command":"state","payload":{}}\n',
        )
        response = json.loads(probe.stdout)
        if response["id"] != 1 or response["result"]["locked"] is not True:
            raise RuntimeError("Unexpected demo handshake")
        if smoke_browser:
            env["PEAKS_PACKAGING_BROWSER_SMOKE"] = "1"
            subprocess.run([str(exe)], cwd=stage, env=env, check=True, timeout=60)
        stage.rename(runtime)
    return runtime


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--smoke-browser",
        action="store_true",
        help="Test an installed browser with an in-memory page",
    )
    mode.add_argument(
        "--prepare-only",
        metavar="BUILD_NAME",
        help="isolated freeze only; no worker or browser launch",
    )
    args = parser.parse_args()
    if args.prepare_only:
        print(prepare_only(ROOT, args.prepare_only))
    else:
        print(build(smoke_browser=args.smoke_browser))

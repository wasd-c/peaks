#!/usr/bin/env python3
"""Inventory trusted, unpacked Rune and Electron Windows artifacts without launching them.

Logical file bytes, not allocated disk space, installer size, or RAM. Supply the
actual release folders, not the checkout, an installed app's data, or Cargo
target. Brand resources and updater metadata count towards the artifact total.
"""

from __future__ import annotations

import argparse
import json
import stat
from collections.abc import Iterator
from dataclasses import asdict, dataclass, field
from os import fstat, stat_result
from os.path import samestat
from pathlib import Path
from typing import Literal

Flavor = Literal["electron", "rune"]
MANIFEST_LIMIT = 64 * 1024
EXECUTABLES = {
    "electron": {"peaks.exe"},
    "rune": {
        "peaksrunepreview.exe",
        "peaks-rune.exe",
        "peaksrune.exe",
        "peaks.exe",
        "peaks rune.exe",
    },
}
LABELS = {
    "shell": "UI executable",
    "electron_runtime": "Electron runtime files (excludes main executable)",
    "electron_app": "Electron app.asar / app.asar.unpacked (UI + app code)",
    "bridge": "Frozen Python bridge (excludes browser drivers and helper)",
    "webdriver": "Rust system browser helper (peaks-webdriver.exe)",
    "patchright": "Patchright package and driver (includes Node)",
    "chromium": "Bundled Patchright browser (Chromium; includes any headless shell)",
    "ffmpeg": "Bundled Patchright FFmpeg (excludes Electron's own ffmpeg.dll)",
    "browser_other": "Other bundled browser resources",
    "other": "Other files (branding, metadata, updater, etc.)",
}


@dataclass
class Bucket:
    files: int = 0
    bytes: int = 0


@dataclass
class Inventory:
    artifact: str
    executable: str
    buckets: dict[str, Bucket] = field(default_factory=lambda: {key: Bucket() for key in LABELS})
    total_bytes: int = 0
    installer_bytes: int | None = None
    installer_format: str | None = None
    bridge_executable_bytes: int | None = None
    webdriver_executable_bytes: int | None = None
    patchright_node_bytes: int | None = None
    runtime_metadata: dict[str, str] = field(default_factory=dict)
    warnings: list[str] = field(default_factory=list)


@dataclass
class Comparison:
    unpacked_delta_bytes: int
    component_delta_bytes: dict[str, int]
    installer_delta_bytes: int | None
    runtime_pins: Literal["matching", "differ", "unavailable"]
    direction: Literal["rune_minus_electron"] = "rune_minus_electron"
    product_comparability: Literal["not_attested"] = "not_attested"


def _compare(electron: Inventory, rune: Inventory) -> Comparison:
    installer_delta = None
    if (
        electron.installer_bytes is not None
        and rune.installer_bytes is not None
        and rune.installer_format == electron.installer_format
    ):
        installer_delta = rune.installer_bytes - electron.installer_bytes
    pins: Literal["matching", "differ", "unavailable"] = "unavailable"
    required = {
        "platform",
        "machine",
        "patchrightVersion",
        "browserVersion",
        "revision",
        "ffmpegRevision",
    }
    if (
        rune.runtime_metadata.get("mode") == "system"
        and "patchrightVersion" in electron.runtime_metadata
    ):
        pins = "differ"
    elif required <= electron.runtime_metadata.keys() and required <= rune.runtime_metadata.keys():
        pins = "matching" if electron.runtime_metadata == rune.runtime_metadata else "differ"
    return Comparison(
        rune.total_bytes - electron.total_bytes,
        {name: rune.buckets[name].bytes - electron.buckets[name].bytes for name in LABELS},
        installer_delta,
        pins,
    )


def _plain_stat(path: Path) -> stat_result:
    info = path.lstat()
    if stat.S_ISLNK(info.st_mode) or (
        getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    ):
        raise ValueError(f"refusing linked artifact path: {path.name}")
    return info


def _local_absolute(path: Path) -> Path:
    # Never normalize an input via a symlink, junction, device, or UNC path.
    full = path.absolute()
    if ".." in path.parts or ".." in full.parts or full.drive.startswith("\\\\"):
        raise ValueError(
            "use a local artifact path without parent traversal or a network/device prefix"
        )
    return full


def _check_ancestors(path: Path) -> None:
    for parent in reversed(path.parents):
        if not stat.S_ISDIR(_plain_stat(parent).st_mode):
            raise ValueError(f"artifact ancestor is not a directory: {parent.name}")


def _files(folder: Path) -> Iterator[tuple[Path, stat_result]]:
    for path in folder.iterdir():
        info = _plain_stat(path)
        if stat.S_ISDIR(info.st_mode):
            yield from _files(path)
        elif stat.S_ISREG(info.st_mode):
            yield path, info
        else:
            raise ValueError(f"not a regular artifact file: {path.name}")


def _bucket(parts: tuple[str, ...], executable: str, flavor: Flavor) -> str:
    if parts == (executable,):
        return "shell"
    if parts[:2] == ("resources", "backend"):
        if parts == ("resources", "backend", "_internal", "peaks-webdriver.exe"):
            return "webdriver"
        if len(parts) >= 5 and parts[2] == "_internal":
            package = parts[3]
            if package == "patchright" or (
                package.startswith("patchright-") and package.endswith(".dist-info")
            ):
                return "patchright"
        return "bridge"
    if parts[:2] == ("resources", "patchright-browsers") and len(parts) >= 3:
        if parts[2].startswith(("chromium-", "chromium_headless_shell-")):
            return "chromium"
        if parts[2].startswith("ffmpeg-"):
            return "ffmpeg"
        return "browser_other"
    if flavor == "electron":
        if len(parts) >= 2 and parts[0] == "resources":
            if parts[1] in {"app.asar", "app.asar.unpacked"}:
                return "electron_app"
            if parts[1] == "default_app.asar":
                return "electron_runtime"
        elif parts[0] != "resources":
            return "electron_runtime"
    return "other"


def _manifest(path: Path, expected: stat_result) -> dict[str, str]:
    # Most payloads need only lstat. Read this one bounded metadata file, and
    # verify it wasn't relinked/replaced between the inventory and the open.
    if expected.st_nlink != 1 or not samestat(_plain_stat(path), expected):
        raise ValueError("runtime manifest is linked or changed")
    try:
        with path.open("rb") as stream:
            opened = fstat(stream.fileno())
            if opened.st_nlink != 1 or not samestat(opened, expected):
                raise OSError("runtime manifest changed while being opened")
            data = stream.read(MANIFEST_LIMIT + 1)
        if len(data) > MANIFEST_LIMIT:
            return {}
        raw = json.loads(data.decode("utf-8"))
    except (UnicodeError, ValueError):
        return {}
    if not isinstance(raw, dict):
        return {}
    browser = raw.get("browser")
    values = {key: raw.get(key) for key in ("platform", "machine", "backend")}
    if isinstance(browser, dict):
        values.update(
            {
                key: browser.get(key)
                for key in (
                    "mode",
                    "driver",
                    "driverVersion",
                    "patchrightVersion",
                    "browserVersion",
                    "revision",
                    "ffmpegRevision",
                )
            }
        )
    return {key: value for key, value in values.items() if isinstance(value, str)}


def measure(root: Path, flavor: Flavor, installer: Path | None = None) -> Inventory:
    root = _local_absolute(root)
    _check_ancestors(root)
    if not stat.S_ISDIR(_plain_stat(root).st_mode):
        raise ValueError(f"{flavor} input must be an unpacked artifact folder")
    roots = list(root.iterdir())
    executables = [
        path.name
        for path in roots
        if path.name.lower() in EXECUTABLES[flavor] and stat.S_ISREG(_plain_stat(path).st_mode)
    ]
    if len(executables) != 1:
        raise ValueError(f"{flavor} input must have exactly one recognized top-level executable")
    daily = flavor == "rune" and executables[0].lower() == "peaks rune.exe"
    resource_name = "_internal" if daily else "resources"
    resource = next((path for path in roots if path.name.lower() == resource_name), None)
    if resource is None or not stat.S_ISDIR(_plain_stat(resource).st_mode):
        raise ValueError(f"{flavor} input must include packaged resources, not just an executable")
    allowed_dirs = {"resources", "locales"} if flavor == "electron" else {resource_name}
    for path in roots:
        if stat.S_ISDIR(_plain_stat(path).st_mode) and path.name.lower() not in allowed_dirs:
            raise ValueError(f"unexpected {flavor} artifact directory: {path.name}")

    report = Inventory(root.name, executables[0])
    if installer is not None:
        installer = _local_absolute(installer)
        _check_ancestors(installer)
        info = _plain_stat(installer)
        if not stat.S_ISREG(info.st_mode) or installer.suffix.lower() not in {
            ".exe",
            ".msi",
            ".msix",
            ".zip",
        }:
            raise ValueError(f"{flavor} installer must be a regular .exe, .msi, .msix, or .zip")
        if installer.is_relative_to(root):
            raise ValueError("installer/archive must be outside the unpacked artifact folder")
        # A ZIP may be a portable artifact rather than an installer.
        report.installer_bytes = info.st_size
        report.installer_format = installer.suffix.lower()

    legacy_playwright = False
    for path, info in _files(root):
        parts = tuple(part.lower() for part in path.relative_to(root).parts)
        if daily:
            # The daily supervisor is the frozen bridge. Its hash-bound UI is
            # under _internal, alongside the driver and Python dependencies.
            if parts == ("peaks rune.exe",):
                parts = ("resources", "backend", "peaksbridge.exe")
            elif parts == ("_internal", "peaks-rune-daily.exe"):
                parts = ("peaks rune.exe",)
            elif parts[0] == "_internal":
                parts = ("resources", "backend", *parts)
        entry = report.buckets[_bucket(parts, report.executable.lower(), flavor)]
        entry.files += 1
        entry.bytes += info.st_size
        report.total_bytes += info.st_size
        if parts == ("resources", "backend", "peaksbridge.exe"):
            report.bridge_executable_bytes = info.st_size
        if parts == ("resources", "backend", "_internal", "peaks-webdriver.exe"):
            report.webdriver_executable_bytes = info.st_size
        if parts == ("resources", "backend", "_internal", "patchright", "driver", "node.exe"):
            report.patchright_node_bytes = info.st_size
        if len(parts) >= 4 and parts[:3] == ("resources", "backend", "_internal"):
            package = parts[3]
            if package == "playwright" or (
                package.startswith("playwright-") and package.endswith(".dist-info")
            ):
                legacy_playwright = True
        if parts == ("resources", "runtime-manifest.json") and info.st_size <= MANIFEST_LIMIT:
            report.runtime_metadata = _manifest(path, info)

    legacy = ["patchright", "chromium", "ffmpeg"]
    expected = ["bridge", *legacy]
    if daily or (flavor == "rune" and report.runtime_metadata.get("mode") == "system"):
        expected = ["bridge", "webdriver"]
        if daily:
            expected.append("shell")
        if any(report.buckets[key].files for key in (*legacy, "browser_other")):
            report.warnings.append("Unexpected legacy browser files in a system browser build.")
        if legacy_playwright:
            report.warnings.append("Legacy Playwright files in a system browser build.")
    if flavor == "electron":
        expected.append("electron_app")
    elif any(path.name.lower() in {"app.asar", "app.asar.unpacked"} for path in resource.iterdir()):
        report.warnings.append(
            "Rune folder also contains Electron app payload; check artifact scope."
        )
    if not daily and not report.runtime_metadata:
        report.warnings.append("No readable packaged runtime manifest.")
    missing = [key for key in expected if not report.buckets[key].files]
    if missing:
        report.warnings.append(f"Missing packaged components: {', '.join(missing)}.")
    if report.buckets["bridge"].files and report.bridge_executable_bytes is None:
        report.warnings.append("Frozen bridge files are present without PeaksBridge.exe.")
    return report


def _mib(size: int | None) -> str:
    return "-" if size is None else f"{size / 2**20:.2f}"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    flavors: tuple[Flavor, ...] = ("electron", "rune")
    for flavor in flavors:
        parser.add_argument(f"--{flavor}", type=Path, help="trusted unpacked artifact directory")
        parser.add_argument(
            f"--{flavor}-installer", type=Path, help="optional matched installer/archive"
        )
    parser.add_argument(
        "--json", action="store_true", help="machine-readable counts and byte sizes"
    )
    args = parser.parse_args(argv)
    reports: dict[str, Inventory] = {}
    try:
        roots: dict[Flavor, Path] = {}
        installers: dict[Flavor, Path] = {}
        for flavor in flavors:
            root = getattr(args, flavor)
            installer = getattr(args, f"{flavor}_installer")
            if root is not None:
                roots[flavor] = _local_absolute(root)
                if installer is not None:
                    installers[flavor] = _local_absolute(installer)
            elif installer is not None:
                parser.error(f"--{flavor}-installer requires --{flavor}")
        if not roots:
            parser.error("supply at least one of --electron or --rune")
        if len(roots) == 2:
            left, right = roots.values()
            if left.is_relative_to(right) or right.is_relative_to(left):
                parser.error("the two unpacked artifact folders must not overlap")
        if len(set(installers.values())) < len(installers):
            parser.error("supply a distinct installer/archive for each flavor")
        if any(
            path.is_relative_to(root) for path in installers.values() for root in roots.values()
        ):
            parser.error("installer/archive must be outside the unpacked artifact folders")
        for flavor, root in roots.items():
            reports[flavor] = measure(root, flavor, installers.get(flavor))
    except (ValueError, OSError) as exc:
        parser.error(str(exc))

    caveats = [
        "Logical file bytes only: excludes filesystem allocation, runtime-created caches and RAM.",
        "Only compare like-for-like artifacts. Confirm source revision, target architecture, build mode, "
        "features, resources and signing independently; file sizes and manifest values do not prove parity.",
        "Installer/archive bytes are independent of unpacked totals; confirm the installer matches the artifact.",
    ]
    comparison = None
    if "electron" in reports and "rune" in reports:
        comparison = _compare(reports["electron"], reports["rune"])
        if comparison.runtime_pins == "differ":
            caveats.append(
                "Runtime manifests differ; don't attribute the full size delta to the renderer."
            )
        elif comparison.runtime_pins == "unavailable":
            caveats.append("Runtime pins are too incomplete to compare.")
        if len(installers) == 2 and comparison.installer_delta_bytes is None:
            caveats.append("Installer/archive formats differ; no installer delta reported.")
        if any(report.warnings for report in reports.values()):
            caveats.append(
                "At least one artifact has incomplete or unexpected metadata/components."
            )

    if args.json:
        print(
            json.dumps(
                {
                    "artifacts": {key: asdict(value) for key, value in reports.items()},
                    "comparison": asdict(comparison) if comparison else None,
                    "caveats": caveats,
                },
                indent=2,
            )
        )
        return 0

    print(f"{'Unpacked logical MiB':<74} " + " ".join(f"{key:>10}" for key in reports))
    for key, label in LABELS.items():
        print(
            f"{label:<74} "
            + " ".join(f"{_mib(report.buckets[key].bytes):>10}" for report in reports.values())
        )
    for attr, label in (
        ("total_bytes", "TOTAL unpacked"),
        ("bridge_executable_bytes", "  of which frozen bridge executable (already counted)"),
        ("webdriver_executable_bytes", "  of which peaks-webdriver.exe (already counted)"),
        ("patchright_node_bytes", "  of which Patchright node.exe (already counted)"),
        ("installer_bytes", "Installer/archive, separate"),
    ):
        print(
            f"{label:<74} "
            + " ".join(f"{_mib(getattr(report, attr)):>10}" for report in reports.values())
        )
    for key, report in reports.items():
        print(f"\n{key}: {report.artifact} / {report.executable}")
        print(
            "  "
            + (
                ", ".join(f"{name}={value}" for name, value in report.runtime_metadata.items())
                or "No runtime pins"
            )
        )
        for warning in report.warnings:
            print(f"  WARNING: {warning}")
    if comparison:
        print(
            f"\nRaw unpacked delta (Rune minus Electron): {comparison.unpacked_delta_bytes / 2**20:+.2f} MiB."
        )
    print("\n" + "\n".join(caveats))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

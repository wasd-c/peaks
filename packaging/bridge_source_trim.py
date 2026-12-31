"""Opt-in, Windows-only removal of externally duplicated frozen source data.

The manifest is generated from a controlled full bridge A/B. It is not a
runtime permission or a generic package-pruning algorithm. A changed version,
source, collection plan, or compiled module causes the opt-in build to stop.
Default builds retain the original sources.
"""
from __future__ import annotations

import hashlib
import json
import re
import struct
import sys
import sysconfig
from collections.abc import Callable
from importlib.metadata import version
from pathlib import Path, PurePosixPath
from typing import Any

FLAG = "PEAKS_BRIDGE_TRIM_REDUNDANT_PYTHON_SOURCES"
PACKAGES = ("cryptography", "keyring", "patchright", "zxingcpp")
MANIFEST = Path(__file__).with_name("bridge_source_trim_manifest.json")
MANIFEST_SHA = "7e0cb0b492efac06ae31de85667237f198eeaf64c3956e9d9c6aefde58bdc846"
HOOKS = {
    "patchright/_impl/__pyinstaller/hook-playwright.async_api.py",
    "patchright/_impl/__pyinstaller/hook-playwright.sync_api.py",
}
EXPECTED_COUNT = 171
EXPECTED_VERSIONS = {"cryptography", "keyring", "patchright", "zxing-cpp", "pyinstaller",
                     "pyinstaller-hooks-contrib", "platformdirs", "psutil", "pyyaml", "requests"}
Collection = tuple[list[tuple[str, str]], list[tuple[str, str]], list[str]]


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(f"Bridge source trim refused: {message}")


def checked_option(value: str | None) -> bool:
    require(value in (None, "0", "1"), "unsupported opt-in value")
    return value == "1"


def sha_file(path: Path) -> str:
    with path.open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def digest(value: Any) -> bool:
    return isinstance(value, str) and re.fullmatch(r"[a-f0-9]{64}", value) is not None


def module_name(path: str) -> str:
    source = PurePosixPath(path)
    require(not source.is_absolute() and not set(source.parts) & {"..", "."} and ":" not in path
            and "\\" not in path and source.as_posix() == path and source.suffix == ".py", "invalid source path")
    parts = list(source.with_suffix("").parts)
    if parts and parts[-1] == "__init__":
        parts.pop()
    require(bool(parts) and all(part.isidentifier() for part in parts), "not an ordinary Python module")
    return ".".join(parts)


def unique_object(items: list[tuple[str, Any]]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for key, value in items:
        require(key not in out, "duplicate manifest entry")
        out[key] = value
    return out


def read_manifest(path: Path = MANIFEST) -> dict[str, Any]:
    require(path.is_file() and path.stat().st_size <= 1024 * 1024, "manifest missing or oversized")
    document = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_object)
    require(type(document) is dict and set(document) == {"format", "python_version", "platform", "machine",
                                                        "versions", "removed_sources"}
            and type(document["format"]) is int and document["format"] == 1, "unrecognized manifest")
    versions, rows = document["versions"], document["removed_sources"]
    require(type(versions) is dict and set(versions) == EXPECTED_VERSIONS
            and all(type(value) is str and value for value in versions.values()), "invalid version pins")
    require(type(rows) is dict and len(rows) == EXPECTED_COUNT, "unexpected omitted-source count")
    modules = set()
    for name, row in rows.items():
        relative = PurePosixPath(name)
        require(len(relative.parts) > 1 and relative.parts[0] in PACKAGES and name not in HOOKS,
                "omitted source outside proved package set")
        require(type(row) is dict and set(row) == {"source_sha256", "module", "module_sha256"}
                and digest(row["source_sha256"]) and digest(row["module_sha256"])
                and row["module"] == module_name(name) and row["module"] not in modules, "invalid omitted module proof")
        modules.add(row["module"])
    return document


class SourceTrim:
    def __init__(self) -> None:
        require(MANIFEST.is_file() and sha_file(MANIFEST) == MANIFEST_SHA, "manifest differs from measured proof")
        self.manifest = read_manifest()
        require(sys.platform == self.manifest["platform"] == "win32"
                and sysconfig.get_platform() == "win-amd64" and struct.calcsize("P") == 8
                and self.manifest["machine"] == "AMD64"
                and ".".join(map(str, sys.version_info[:3])) == self.manifest["python_version"], "unattested target or Python version")
        for name, expected in self.manifest["versions"].items():
            require(version(name) == expected, "unattested dependency version")
        self._seen: set[str] = set()

    def collect(self, package: str, collector: Callable[..., Collection]) -> Collection:
        """Preserve original collection order; omit only known, hashed .py data."""
        require(package in PACKAGES, "unattested package")
        baseline_data, baseline_binaries, baseline_hidden = collector(package, include_py_files=True)
        reduced_data, reduced_binaries, reduced_hidden = collector(package, include_py_files=False)
        baseline, reduced = set(baseline_data), set(reduced_data)
        require(not reduced - baseline and set(baseline_binaries) == set(reduced_binaries)
                and set(baseline_hidden) == set(reduced_hidden), "collector changed unrelated imports or data")
        difference = baseline - reduced
        allowed = {name: proof for name, proof in self.manifest["removed_sources"].items()
                   if PurePosixPath(name).parts[0] == package}
        removed = set()
        retained = []
        hooks = set()
        for item in baseline_data:
            if item not in difference:
                retained.append(item)
                continue
            source, destination = item
            absolute = Path(source)
            name = (PurePosixPath(destination.replace("\\", "/")) / absolute.name).as_posix()
            require(absolute.is_absolute() and absolute.is_file() and not absolute.is_symlink()
                    and absolute.suffix == ".py", "unexpected source data")
            if name in HOOKS:
                require(package == "patchright", "unexpected build hook package")
                hooks.add(name)
                retained.append(item)
                continue
            proof = allowed.get(name)
            require(proof is not None and name not in removed and sha_file(absolute) == proof["source_sha256"],
                    "omitted Python source differs from the measured manifest")
            removed.add(name)
        require(removed == set(allowed) and not removed.intersection(self._seen), "omitted sources changed")
        if package == "patchright":
            require(hooks == HOOKS, "build hook was not retained")
        self._seen.update(removed)
        return retained, baseline_binaries, baseline_hidden

    def verify_modules(self, pyz: Any) -> None:
        """Fail closed before EXE creation if any removed source is not backed
        by the exact attested raw compiled module at the current build."""
        from PyInstaller.loader.pyimod01_archive import ZlibArchiveReader

        self.verify_raw_modules(ZlibArchiveReader(pyz.name))

    def verify_raw_modules(self, archive: Any) -> None:
        require(self._seen == set(self.manifest["removed_sources"]), "incomplete collection of attested sources")
        for row in self.manifest["removed_sources"].values():
            module = row["module"]
            require(module in archive.toc and archive.toc[module][0] in (0, 1), "compiled module not present")
            raw = archive.extract(module, raw=True)
            require(type(raw) is bytes and hashlib.sha256(raw).hexdigest() == row["module_sha256"],
                    "compiled module does not match the measured manifest")

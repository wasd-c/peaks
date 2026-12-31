
"""Read-only preflight for an isolated native Windows update stage.

No artifacts are signed, built, installed, downloaded or published here.
The system-browser experiment retains its diagnostic check; --bundled-common
selects the ordinary Rune release preparation using the existing Peaks runtime.
Run as python -B -m scripts.verify_rune_handoff.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import stat
import struct
import sys
from pathlib import Path

from scripts import check_rune_stage_qa as qa_screen
from scripts import prepare_rune_common_runtime as common_runtime
from scripts import stage_rune_windows as preview
from scripts.verify_update_artifacts import verify as verify_metadata

ROOT = preview.ROOT
LAB = ROOT / "native/rune/target/rune-release-lab"
SCHEMA = "peaks-rune-handoff-preflight-v1"
LAB_ID = re.compile(r"[a-z0-9][a-z0-9_-]{0,47}")
FORBIDDEN = {"electron.exe", "peaksrunepreview.exe", "peaks-rune-packaged-smoke.exe",
             "app.asar", "app.asar.unpacked", "node_modules", "app-update.yml", "dev-app-update.yml"}


def require(condition: bool, why: str) -> None:
    if not condition:
        raise ValueError(why)


def version(value: str) -> tuple[int, ...]:
    require(re.fullmatch(r"(?:0|[1-9]\d{0,8})\.(?:0|[1-9]\d{0,8})\.(?:0|[1-9]\d{0,8})", value, re.ASCII),
            "stable MAJOR.MINOR.PATCH version required")
    return tuple(map(int, value.split(".")))


def sha(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def plain(path: Path) -> Path:
    metadata = path.stat(follow_symlinks=False)
    require(not path.is_symlink() and not path.is_junction()
            and not getattr(metadata, "st_file_attributes", 0) & 0x400,
            "stage contains a link, junction or Windows reparse point")
    require(stat.S_ISDIR(metadata.st_mode) or stat.S_ISREG(metadata.st_mode), "unexpected stage file type")
    return path


def files_under(root: Path) -> list[Path]:
    pending = [plain(root)]
    files = []
    while pending:
        path = pending.pop()
        if path.is_dir():
            pending.extend(plain(entry) for entry in path.iterdir())
        else:
            files.append(path)
    return sorted(files, key=lambda path: path.relative_to(root).as_posix())


def check_x64(path: Path) -> None:
    """Check PE structure and machine; cryptographic trust is a separate VM test."""
    byte_count = path.stat().st_size
    with path.open("rb") as stream:
        dos = stream.read(64)
        require(len(dos) == 64 and dos[:2] == b"MZ", f"missing DOS header: {path.name}")
        offset = struct.unpack_from("<I", dos, 60)[0]
        require(64 <= offset <= byte_count - 26 and offset <= 16*1024*1024, f"invalid PE offset: {path.name}")
        stream.seek(offset)
        pe = stream.read(26)
    require(pe[:4] == b"PE\0\0", f"missing PE header: {path.name}")
    machine = struct.unpack_from("<H", pe, 4)[0]
    magic = struct.unpack_from("<H", pe, 24)[0]
    require((machine, magic) == (0x8664, 0x20B), f"expected PE32+ x64: {path.name}")


def workspace(name: str) -> Path:
    require(LAB_ID.fullmatch(name) is not None, "pass one named release lab, not a filepath")
    for folder in (LAB, LAB/name):
        plain(folder)
        require(folder.is_dir() and folder.resolve(strict=True) == folder,
                "release lab must already exist inside the worktree")
    return LAB/name


def preflight(root: Path, lab: Path, old_version: str, new_version: str, runner_sha: str,
              *, bundled_common: bool = False) -> dict:
    require(version(new_version) > version(old_version), "new stable version must exceed the old installed version")
    require(re.fullmatch(r"[a-f0-9]{64}", runner_sha) is not None, "pass the trusted build/signing SHA-256 for Peaks.exe")
    stage = plain(lab/"win-unpacked")
    backend = stage/"resources/backend"
    runtime = {
        "backend": backend,
        "runtime-manifest.json": stage/"resources/runtime-manifest.json",
    }
    # Walk without following links and detect case-insensitive collisions even
    # when preflighting an artifact downloaded to a Linux CI workspace.
    stage_files = files_under(stage)
    filenames = [p.relative_to(stage).as_posix() for p in stage_files]
    canonical_names = {name.casefold() for name in filenames}
    require(len(canonical_names) == len(filenames), "case-insensitive file collision")
    require(not any({part.casefold() for part in Path(name).parts} & FORBIDDEN for name in filenames),
            "stage contains Electron, preview, or legacy updater resources")
    required = {"Peaks.exe", "resources/backend/PeaksBridge.exe", "resources/backend/_internal/base_library.zip",
                "resources/brand/peaks-mark.ico", "resources/brand/peaks-mark.png"}
    require(required.issubset(filenames), "stage lacks the production launcher, frozen worker or branding")
    require(not qa_screen.scan(stage), "stage contains reserved Rune QA files or lab trees")
    launcher = stage/"Peaks.exe"
    require(sha(launcher) == runner_sha, "Peaks.exe disagrees with trusted native build/signing bytes")
    driver = (
        backend/"_internal/patchright/driver/node.exe"
        if bundled_common
        else backend/"_internal/peaks-webdriver.exe"
    )
    for binary in (launcher, backend/"PeaksBridge.exe", driver):
        check_x64(binary)
    if bundled_common:
        common_runtime.validate_resources(root, stage/"resources")
        require({path.name for path in stage.iterdir()} == {"Peaks.exe", "resources"},
                "unexpected payload outside common native stage")
    else:
        preview.forbid_bundled_browser(stage)
        preview._check_browser(root, runtime)

    artifacts = plain(lab/"artifacts")
    files_under(artifacts)  # Reject redirected leaf entries before reading metadata.
    installer, blockmap, metadata = verify_metadata(artifacts, new_version)
    # The outer Electron Builder NSIS stub can legitimately be x86 even when
    # every program installed by it is x64; do not check it as native PE32+.
    return {"schema": SCHEMA, "version": new_version, "previous_version": old_version,
            "runtime_profile": "bundled-common" if bundled_common else "system-browser-candidate",
            "release_files": {p.name: sha(p) for p in (installer, blockmap, metadata)},
            "installed_files": {name:sha(stage/name) for name in filenames},
            "authenticode_verified": False, "installer_payload_verified": False,
            "blockmap_format_verified": False, "rollback_verified": False}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lab", required=True, help="existing name below native/rune/target/rune-release-lab")
    parser.add_argument("--old-version", required=True)
    parser.add_argument("--version", required=True)
    parser.add_argument("--launcher-sha256", required=True, help="trusted SHA-256 of signed native Peaks.exe")
    parser.add_argument("--bundled-common", action="store_true", help="validate the ordinary Patchright-compatible native payload")
    args = parser.parse_args()
    try:
        evidence = preflight(ROOT, workspace(args.lab), args.old_version, args.version, args.launcher_sha256.lower(),
                             bundled_common=args.bundled_common)
    except (OSError, ValueError, TypeError, KeyError) as error:
        print(f"Native handoff preflight failed: {error}",file=sys.stderr)
        return 2
    print(json.dumps(evidence,ensure_ascii=True,sort_keys=True,indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())

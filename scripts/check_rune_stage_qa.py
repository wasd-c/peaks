#!/usr/bin/env python3
"""Screen a trusted unpacked Rune stage for known, separately shipped QA files.

Do not pass an installed app, an installer, or a user profile. This is a
metadata-only candidate companion to the handoff preflight, not a release gate.
"""

from __future__ import annotations

import argparse
import json
import stat
from dataclasses import asdict, dataclass
from pathlib import Path

from scripts.measure_windows_release_storage import _check_ancestors, _local_absolute, _plain_stat

QA_EXECUTABLES = {
    "peaksrunepreview.exe",
    "peaks-rune.exe",
    "peaks-rune-packaged-smoke.exe",
    "peaks-rune-packaged-reader-smoke.exe",
    "peaks-rune-packaged-demo-archive-smoke.exe",
    "peaks-rune-dev-reader.exe",
    "peaksrunelab.exe",
    "peakswebdriverqa.exe",
    "peaks-webdriver-check.exe",
    "peaksrunelockedwire.exe",
}
QA_COMPONENTS = {
    "preview-poster-lab",
    "preview-preferences-lab",
    "preview-packaged-bridge-lab",
}
SOURCE_QA_TREE = ("native", "rune", "qa")
QA_LAB_PREFIXES = ("perf-active-run-", "b7-sandbox-vault-", "peaks-rune-auth-fixture-")
QA_FILE_NAMES = {"b7-syntheticvault.wsb", "dev_reader_supervisor.py", "dev_readonly_metadata.py", "existing_vault_auth_candidate.py"}


@dataclass(frozen=True)
class Finding:
    path: str
    reason: str


def _windows_parts(name: str) -> tuple[str, ...]:
    # Inventory names are relative POSIX-style paths. ADS, drive prefixes and
    # leading separators are not valid stage inventory entries on Windows.
    if any(char in name for char in "\\:\0"):
        raise ValueError(f"non-portable stage path: {name!r}")
    parts = tuple(part.casefold().rstrip(" .") for part in name.split("/"))
    if not all(parts):
        raise ValueError(f"non-portable stage path: {name!r}")
    return parts


def qa_finding(relative_path: str) -> Finding | None:
    """Classify reserved names only; 'demo', 'test' and 'preview' aren't rules."""
    parts = _windows_parts(relative_path)
    if QA_EXECUTABLES.intersection(parts):
        return Finding(relative_path, "reserved Peaks Rune QA executable name")
    if QA_FILE_NAMES.intersection(parts):
        return Finding(relative_path, "reserved Peaks Rune disposable lab configuration")
    if QA_COMPONENTS.intersection(parts) or any(
        part.startswith(QA_LAB_PREFIXES) for part in parts
    ):
        return Finding(relative_path, "reserved Peaks Rune disposable lab tree")
    if any(parts[i : i + len(SOURCE_QA_TREE)] == SOURCE_QA_TREE for i in range(len(parts))):
        return Finding(relative_path, "copied native/rune/qa source tree")
    return None


def scan(stage: Path) -> list[Finding]:
    """Include empty directories. Never open payload files or descend into a QA tree."""
    stage = _local_absolute(stage)
    if stage.name.casefold() != "win-unpacked":
        raise ValueError("supply the staged win-unpacked copy, not an installed app")
    _check_ancestors(stage)
    if not stat.S_ISDIR(_plain_stat(stage).st_mode):
        raise ValueError("expected an unpacked stage directory")
    for required in ("Peaks.exe", "resources/backend/PeaksBridge.exe"):
        path = stage / required
        _check_ancestors(path)
        if not stat.S_ISREG(_plain_stat(path).st_mode):
            raise ValueError(f"expected regular native stage marker: {required}")

    findings: list[Finding] = []
    pending = list(stage.iterdir())
    while pending:
        path = pending.pop()
        info = _plain_stat(path)
        relative = path.relative_to(stage).as_posix()
        finding = qa_finding(relative)
        if finding:
            findings.append(finding)
        elif stat.S_ISDIR(info.st_mode):
            pending.extend(path.iterdir())
        elif not stat.S_ISREG(info.st_mode):
            raise ValueError(f"unrecognized payload entry: {relative}")
    return sorted(findings, key=lambda finding: (finding.path.casefold(), finding.path))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stage", required=True, type=Path)
    args = parser.parse_args(argv)
    try:
        findings = scan(args.stage)
    except (OSError, ValueError) as error:
        parser.exit(2, f"QA name screen input error: {error}\n")
    print(
        json.dumps(
            {
                "schema": "peaks-rune-stage-qa-name-screen-v1",
                "known_qa_stage_names_clear": not findings,
                "findings": [asdict(finding) for finding in findings],
                "product_entrypoint_attested": False,
                "demo_absence_attested": False,
                "installer_payload_attested": False,
            },
            indent=2,
        )
    )
    return 0 if not findings else 1


if __name__ == "__main__":
    raise SystemExit(main())

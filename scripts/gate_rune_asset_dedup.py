#!/usr/bin/env python3
"""Verify exact embedded PNGs in two trusted Rune PEs without running either binary."""

from __future__ import annotations

import argparse
import hashlib
import json
import mmap
import stat
import struct
from dataclasses import dataclass
from itertools import pairwise
from os.path import samestat
from pathlib import Path
from typing import Any

from scripts import audit_rune_assets as audit

PNG_HEADER = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR"


@dataclass(frozen=True)
class Expected:
    key: str
    path: Path
    digest: str
    size: int
    dimensions: tuple[int, int]
    pinned: bool


def _read_regular(path: Path, limit: int) -> bytes:
    info = audit._check_path(path)
    if not stat.S_ISREG(info.st_mode) or info.st_size > limit:
        raise ValueError(f"not a regular or supported-size input: {path.name}")
    with path.open("rb") as stream:
        data = stream.read(limit + 1)
    if len(data) != info.st_size:
        raise ValueError(f"input changed while reading: {path.name}")
    return data


def _expected(repo: Path, entries: Any, *, limit: int, require_pinned: bool) -> list[Expected]:
    if not isinstance(entries, list) or len(entries) > limit:
        raise ValueError(f"expected a list with no more than {limit} PNG entries")
    expected = []
    for row in entries:
        if not isinstance(row, dict):
            raise ValueError("expected an object for each PNG")
        key, canonical, dimensions = (row.get(name) for name in ("key", "canonical", "dimensions"))
        if not isinstance(key, str) or not key or not isinstance(canonical, str):
            raise ValueError("expected key and canonical PNG path")
        if (
            not isinstance(dimensions, list)
            or len(dimensions) != 2
            or not all(type(value) is int and value > 0 for value in dimensions)
        ):
            raise ValueError(f"expected golden PNG dimensions for {key}")
        local = Path(canonical)
        if (
            local.is_absolute()
            or ".." in local.parts
            or not any(local.is_relative_to(scope) for scope in audit.ASSET_ROOTS)
        ):
            raise ValueError(f"out-of-scope PNG path for {key}")
        if local.suffix.lower() != ".png":
            raise ValueError(f"expected a PNG for {key}")
        data = _read_regular(repo / local, audit.MAX_ASSET_BYTES)
        if len(data) < 33 or not data.startswith(PNG_HEADER):
            raise ValueError(f"invalid PNG header for {key}")
        measured_dims = struct.unpack_from(">II", data, 16)
        if list(measured_dims) != dimensions:
            raise ValueError(f"PNG dimensions changed for {key}")
        digest = hashlib.sha256(data).hexdigest()
        if "bytes" in row and (type(row["bytes"]) is not int or row["bytes"] != len(data)):
            raise ValueError(f"PNG byte length changed for {key}")
        pinned = "sha256" in row
        if pinned and row["sha256"] != digest:
            raise ValueError(f"PNG SHA-256 changed for {key}")
        if require_pinned and not pinned:
            raise ValueError(f"missing expected PNG SHA-256 for {key}")
        expected.append(Expected(key, local, digest, len(data), measured_dims, pinned))
    return expected


def _offsets(binary: mmap.mmap, section: audit.Section, data: bytes) -> list[int]:
    end = section.offset + section.bytes
    start = section.offset
    hits = []
    while (offset := binary.find(data, start, end)) != -1:
        hits.append(offset)
        if len(hits) > 1024:
            raise ValueError("too many exact copies for the bounded gate")
        start = offset + len(data)
    return hits


def _rdata(sections: list[audit.Section]) -> audit.Section:
    sections = [section for section in sections if section.name == ".rdata" and section.bytes]
    if len(sections) != 1 or sections[0].bytes > audit.MAX_SCAN_BYTES:
        raise ValueError("expected one nonempty, bounded .rdata section in each executable")
    return sections[0]


def _overlap(occupied: list[tuple[int, int]]) -> bool:
    spans = sorted(occupied)
    return any(prior[1] > next_[0] for prior, next_ in pairwise(spans))


def verify(
    repo: Path,
    before: Path,
    after: Path,
    manifest: Path,
    *,
    protect_top: int = 18,
    require_pinned: bool = False,
    require_exe_shrink: bool = False,
) -> dict[str, Any]:
    if not 0 <= protect_top <= 32:
        raise ValueError("protection sample must be between 0 and 32")
    repo, before, after, manifest = (path.absolute() for path in (repo, before, after, manifest))
    manifest_data = json.loads(_read_regular(manifest, 1024**2))
    if not isinstance(manifest_data, dict):
        raise ValueError("expected an asset manifest object")
    targets = _expected(repo, manifest_data.get("assets"), limit=8, require_pinned=require_pinned)
    protected = _expected(
        repo, manifest_data.get("protected", []), limit=16, require_pinned=require_pinned
    )
    if not targets:
        raise ValueError("at least one expected dedup target is required")
    expected = targets + protected
    if len({item.key for item in expected}) != len(expected) or len(
        {item.digest for item in expected}
    ) != len(expected):
        raise ValueError("expected distinct keys and distinct asset contents")

    before_stat, after_stat = audit._check_path(before), audit._check_path(after)
    if any(
        path.suffix.lower() != ".exe" or not stat.S_ISREG(info.st_mode)
        for path, info in (
            (before, before_stat),
            (after, after_stat),
        )
    ):
        raise ValueError("expected two regular local .exe files")
    if samestat(before_stat, after_stat):
        raise ValueError("before and after must be distinct files")
    body = []
    failures = []
    old_spans: list[tuple[int, int]] = []
    new_spans: list[tuple[int, int]] = []
    removed = 0
    sampled = []
    missing_candidates: list[str] = []
    with before.open("rb") as old, after.open("rb") as new:
        old_machine, old_sections = audit._pe_layout(old, before_stat.st_size)
        new_machine, new_sections = audit._pe_layout(new, after_stat.st_size)
        if old_machine != new_machine:
            raise ValueError("executable architectures differ")
        old_rdata, new_rdata = _rdata(old_sections), _rdata(new_sections)
        with (
            mmap.mmap(old.fileno(), 0, access=mmap.ACCESS_READ) as old_map,
            mmap.mmap(new.fileno(), 0, access=mmap.ACCESS_READ) as new_map,
        ):
            for item in expected:
                data = _read_regular(repo / item.path, audit.MAX_ASSET_BYTES)
                if hashlib.sha256(data).hexdigest() != item.digest:
                    raise ValueError(f"PNG changed during audit: {item.key}")
                before_hits = _offsets(old_map, old_rdata, data)
                after_hits = _offsets(new_map, new_rdata, data)
                is_target = item in targets
                if not before_hits:
                    failures.append(f"{item.key}: missing exact expected PNG in baseline")
                if not after_hits:
                    failures.append(f"{item.key}: exact expected PNG disappeared from candidate")
                elif is_target and len(after_hits) != 1:
                    failures.append(
                        f"{item.key}: expected one candidate copy, found {len(after_hits)}"
                    )
                if is_target:
                    removed += (len(before_hits) - len(after_hits)) * item.size
                    old_spans.extend((offset, offset + item.size) for offset in before_hits)
                    new_spans.extend((offset, offset + item.size) for offset in after_hits)
                body.append(
                    {
                        "key": item.key,
                        "path": item.path.as_posix(),
                        "role": "dedup" if is_target else "protect",
                        "sha256": item.digest,
                        "manifest_hash_checked": item.pinned,
                        "dimensions": list(item.dimensions),
                        "before_copies": len(before_hits),
                        "after_copies": len(after_hits),
                    }
                )
            if protect_top:
                refs, _ = audit._literal_candidates(repo)
                groups, _, missing_candidates = audit._asset_groups(repo, refs)
                declared = {item.digest for item in expected}
                sample = [
                    item for item in groups if item.sha256 not in declared and item.size >= 4096
                ]
                for item_auto in sample[:protect_top]:
                    data = _read_regular(repo / item_auto.paths[0], audit.MAX_ASSET_BYTES)
                    if hashlib.sha256(data).hexdigest() != item_auto.sha256:
                        raise ValueError("candidate asset changed during audit")
                    old_hits = _offsets(old_map, old_rdata, data)
                    if not old_hits:
                        continue
                    new_hits = _offsets(new_map, new_rdata, data)
                    if not new_hits:
                        failures.append(
                            f"protected baseline sample disappeared: {item_auto.paths[0]}"
                        )
                    sampled.append(
                        {
                            "path": item_auto.paths[0],
                            "sha256": item_auto.sha256,
                            "before_copies": len(old_hits),
                            "after_copies": len(new_hits),
                        }
                    )

    if _overlap(old_spans) or _overlap(new_spans):
        failures.append("overlapping targeted ranges cannot be counted as independent copies")
    if missing_candidates:
        failures.append(
            "literal source candidates missing; baseline protection sample is incomplete"
        )
    if removed <= 0:
        failures.append("no measured reduction in registered target copies")
    exe_delta = after_stat.st_size - before_stat.st_size
    if require_exe_shrink and exe_delta >= 0:
        failures.append("the full executable did not shrink")
    return {
        "passed": not failures,
        "machine": f"0x{old_machine:04x}",
        "before": {
            "file": before.name,
            "bytes": before_stat.st_size,
            "rdata_bytes": old_rdata.bytes,
        },
        "after": {"file": after.name, "bytes": after_stat.st_size, "rdata_bytes": new_rdata.bytes},
        "exe_delta_bytes": exe_delta,
        "measured_target_reduction_bytes": removed if not failures else None,
        "registered": body,
        "protected_baseline_sample": sampled,
        "sample_requested": protect_top,
        "missing_source_candidates": missing_candidates,
        "failures": failures,
        "limits": [
            "Byte-for-byte evidence within .rdata only; not a visual or installer test.",
            "Only registered or baseline-sampled assets are guarded; other losses are not ruled out.",
            "Same architecture does not establish feature, toolchain or release provenance equivalence.",
        ],
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before", required=True, type=Path)
    parser.add_argument("--after", required=True, type=Path)
    parser.add_argument("--manifest", required=True, type=Path)
    parser.add_argument("--repo", type=Path, default=audit.ROOT)
    parser.add_argument("--protect-top", type=int, default=18)
    parser.add_argument("--require-pinned-sha", action="store_true")
    parser.add_argument("--require-exe-shrink", action="store_true")
    args = parser.parse_args(argv)
    try:
        report = verify(
            args.repo,
            args.before,
            args.after,
            args.manifest,
            protect_top=args.protect_top,
            require_pinned=args.require_pinned_sha,
            require_exe_shrink=args.require_exe_shrink,
        )
    except (OSError, ValueError) as error:
        parser.exit(1, f"PE dedup gate input error: {error}\n")
    print(json.dumps(report, indent=2))
    return 0 if report["passed"] else 2


if __name__ == "__main__":
    raise SystemExit(main())

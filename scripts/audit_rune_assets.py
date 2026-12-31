#!/usr/bin/env python3
"""Audit trusted Rune PE bytes and candidate Rust assets without executing them."""

from __future__ import annotations

import argparse
import hashlib
import json
import mmap
import os
import re
import stat
import struct
from collections import defaultdict
from collections.abc import Iterator
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import BinaryIO

ROOT = Path(__file__).resolve().parents[1]
RUST_ROOT = Path("native/rune/src")
ASSET_ROOTS = (
    Path("native/rune/fixtures"),
    Path("src/peaks/ui/assets"),
    Path("src/renderer/assets"),
)
LITERAL_INCLUDE = re.compile(r'\binclude_(?:bytes|str)!\s*\(\s*"([^"\n]+)"')
ART_INCLUDE = re.compile(r'\binclude_art!\s*\(\s*"([^"\n]+)"')
MAX_ASSET_BYTES = 16 * 1024**2
MAX_SCAN_BYTES = 256 * 1024**2


@dataclass(frozen=True)
class Section:
    name: str
    offset: int
    bytes: int


@dataclass
class Asset:
    sha256: str
    size: int
    paths: list[str]


@dataclass
class Match:
    sha256: str
    size: int
    paths: list[str]
    exact_offsets: list[int]


def _plain(file: Path) -> os.stat_result:
    info = file.lstat()
    if stat.S_ISLNK(info.st_mode) or (
        getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    ):
        raise ValueError(f"linked audit input: {file.name}")
    return info


def _check_path(path: Path) -> os.stat_result:
    if ".." in path.parts or path.drive.startswith("\\\\"):
        raise ValueError("use a local input path without parent traversal or network/device prefix")
    for parent in reversed(path.parents):
        if not stat.S_ISDIR(_plain(parent).st_mode):
            raise ValueError(f"invalid audit parent: {parent.name}")
    return _plain(path)


def _pe_layout(stream: BinaryIO, size: int) -> tuple[int, list[Section]]:
    def read_at(offset: int, length: int) -> bytes:
        if offset < 0 or offset + length > size:
            raise ValueError("PE header is out of bounds")
        stream.seek(offset)
        value = stream.read(length)
        if len(value) != length:
            raise ValueError("truncated PE header")
        return value

    dos = read_at(0, 64)
    if dos[:2] != b"MZ":
        raise ValueError("input is not a PE executable")
    pe_offset = struct.unpack_from("<I", dos, 0x3C)[0]
    if not 64 <= pe_offset <= 1024**2:
        raise ValueError("invalid PE offset")
    header = read_at(pe_offset, 24)
    if header[:4] != b"PE\0\0":
        raise ValueError("bad PE signature")
    machine, count = struct.unpack_from("<HH", header, 4)
    optional_size = struct.unpack_from("<H", header, 20)[0]
    if not 1 <= count <= 96:
        raise ValueError("invalid PE section count")
    table_offset = pe_offset + 24 + optional_size
    table_size = count * 40
    table = read_at(table_offset, table_size)
    sections = []
    for index in range(count):
        start = index * 40
        name = table[start : start + 8].rstrip(b"\0").decode("ascii", "replace")
        raw_size, raw_offset = struct.unpack_from("<II", table, start + 16)
        if raw_size and (raw_offset < table_offset + table_size or raw_offset + raw_size > size):
            raise ValueError("PE section is out of bounds")
        sections.append(Section(name, raw_offset, raw_size))
    end = 0
    for section in sorted(sections, key=lambda section: section.offset):
        if not section.bytes:
            continue
        if section.offset < end:
            raise ValueError("overlapping PE sections")
        end = section.offset + section.bytes
    return machine, sections


def _rust_files(directory: Path) -> Iterator[Path]:
    for path in sorted(directory.iterdir()):
        info = _plain(path)
        if stat.S_ISDIR(info.st_mode):
            yield from _rust_files(path)
        elif stat.S_ISREG(info.st_mode) and path.suffix == ".rs":
            yield path


def _literal_candidates(repo: Path) -> tuple[dict[Path, int], int]:
    rust = repo / RUST_ROOT
    if not stat.S_ISDIR(_check_path(rust).st_mode):
        raise ValueError("expected native/rune/src in the checkout")
    candidates: dict[Path, int] = defaultdict(int)
    skipped = 0
    for source in _rust_files(rust):
        text = source.read_text(encoding="utf-8")
        refs = [source.parent / ref for ref in LITERAL_INCLUDE.findall(text)]
        refs.extend(repo / ref for ref in ART_INCLUDE.findall(text))
        for ref in refs:
            asset = Path(os.path.abspath(ref))
            if not any(asset.is_relative_to(repo / scope) for scope in ASSET_ROOTS):
                skipped += 1
                continue
            candidates[asset] += 1
    return dict(candidates), skipped


def _asset_groups(repo: Path, refs: dict[Path, int]) -> tuple[list[Asset], int, list[str]]:
    groups: dict[str, Asset] = {}
    source_use_bytes = 0
    missing: list[str] = []
    for path, count in sorted(refs.items()):
        relative = path.relative_to(repo).as_posix()
        try:
            info = _check_path(path)
        except FileNotFoundError:
            missing.append(relative)
            continue
        if not stat.S_ISREG(info.st_mode) or info.st_size > MAX_ASSET_BYTES:
            raise ValueError(f"not a regular or supported-size asset: {relative}")
        data = path.read_bytes()
        digest = hashlib.sha256(data).hexdigest()
        entry = groups.setdefault(digest, Asset(digest, len(data), []))
        entry.paths.append(relative)
        source_use_bytes += count * len(data)
    return (
        sorted(groups.values(), key=lambda value: (-value.size, value.paths[0])),
        source_use_bytes,
        missing,
    )


def _exact_rdata(
    stream: BinaryIO, section: Section, repo: Path, groups: list[Asset], top: int
) -> list[Match]:
    if section.bytes > MAX_SCAN_BYTES:
        raise ValueError(".rdata too large for the bounded sample")
    occupied: list[tuple[int, int]] = []
    evidence: list[Match] = []
    with mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as pe:
        for asset in [group for group in groups if group.size >= 4096][:top]:
            path = repo / asset.paths[0]
            _check_path(path)
            content = path.read_bytes()
            if hashlib.sha256(content).hexdigest() != asset.sha256:
                raise ValueError("asset changed while auditing")
            end = section.offset + section.bytes
            cursor = section.offset
            offsets = []
            while (offset := pe.find(content, cursor, end)) != -1:
                cursor = offset + len(content)
                if any(offset < stop and start < cursor for start, stop in occupied):
                    continue
                occupied.append((offset, cursor))
                offsets.append(offset)
            evidence.append(Match(asset.sha256, asset.size, asset.paths, offsets))
    return evidence


def audit(repo: Path, executable: Path, top: int) -> dict[str, object]:
    repo = repo.absolute()
    executable = executable.absolute()
    if ".." in repo.parts or repo.drive.startswith("\\\\"):
        raise ValueError("use a local checkout path without traversal")
    if not 0 <= top <= 32:
        raise ValueError("asset sample count must be between 0 and 32")
    info = _check_path(executable)
    if executable.suffix.lower() != ".exe" or not stat.S_ISREG(info.st_mode):
        raise ValueError("expected a local regular .exe")
    refs, skipped = _literal_candidates(repo)
    groups, source_use_bytes, missing = _asset_groups(repo, refs)
    with executable.open("rb") as stream:
        machine, sections = _pe_layout(stream, info.st_size)
        rdata = next((section for section in sections if section.name == ".rdata"), None)
        evidence = _exact_rdata(stream, rdata, repo, groups, top) if rdata and top else []
    return {
        "executable": executable.name,
        "executable_bytes": info.st_size,
        "machine": f"0x{machine:04x}",
        "sections": [asdict(section) for section in sections],
        "bytes_outside_sections": info.st_size - sum(section.bytes for section in sections),
        "candidate_literal_references": sum(refs.values()),
        "out_of_scope_literals": skipped,
        "missing_source_inputs": missing,
        "candidate_paths": sum(len(asset.paths) for asset in groups),
        "candidate_reference_bytes": source_use_bytes,
        "candidate_distinct_content_bytes": sum(asset.size for asset in groups),
        "identical_source_file_groups": [asdict(asset) for asset in groups if len(asset.paths) > 1],
        "rdata_sample": [asdict(match) for match in evidence],
        "rdata_sample_exact_bytes": sum(
            match.size * len(match.exact_offsets) for match in evidence
        ),
        "rdata_sample_repeated_bytes": sum(
            match.size * max(0, len(match.exact_offsets) - 1) for match in evidence
        ),
        "limits": [
            "Literal source references are candidates, not a build inventory (no macro expansion or feature check).",
            "Only sampled, exact, non-overlapping .rdata byte ranges are confirmed.",
            "A repeated-byte count is not a measured package saving, nor proof that externalizing will reduce total size.",
        ],
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--repo", type=Path, default=ROOT)
    parser.add_argument(
        "--verify-top", type=int, default=18, help="sample 0 to 32 largest distinct contents"
    )
    parser.add_argument(
        "--max-exe-bytes", type=int, help="fail if this exact executable exceeds a release budget"
    )
    args = parser.parse_args(argv)
    try:
        report = audit(args.repo, args.exe, args.verify_top)
    except (OSError, ValueError) as error:
        parser.exit(1, f"PE audit failed: {error}\n")
    if args.max_exe_bytes is not None and args.max_exe_bytes <= 0:
        parser.error("--max-exe-bytes must be positive")
    observed = report["executable_bytes"]
    assert isinstance(observed, int)
    exceeded = args.max_exe_bytes is not None and observed > args.max_exe_bytes
    report["executable_budget_bytes"] = args.max_exe_bytes
    report["executable_budget_exceeded"] = exceeded
    print(json.dumps(report, indent=2))
    return 2 if exceeded else 0


if __name__ == "__main__":
    raise SystemExit(main())

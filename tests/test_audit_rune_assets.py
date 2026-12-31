"""Use synthetic PE headers and local asset bytes. Nothing is executed."""

from __future__ import annotations

import hashlib
import io
import json
import struct
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

from scripts import audit_rune_assets as audit

PAYLOAD = b"fixture image bytes, not real PNG" * 250


def _fake_pe(sections: list[tuple[str, bytes]], *, invalid_offset: bool = False) -> bytes:
    headers = bytearray(512)
    headers[:2] = b"MZ"
    pe_offset = 64
    struct.pack_into("<I", headers, 0x3C, pe_offset)
    struct.pack_into("<4sHH", headers, pe_offset, b"PE\0\0", 0x8664, len(sections))
    payloads = bytearray()
    for index, (name, payload) in enumerate(sections):
        offset = pe_offset + 24 + index * 40
        raw_offset = len(headers) + len(payloads)
        if invalid_offset:
            raw_offset += 100 * len(payload)
        struct.pack_into("<8sIIII", headers, offset, name.encode(), 0, 0, len(payload), raw_offset)
        payloads.extend(payload)
    return bytes(headers + payloads)


class RuneAssetAuditTests(unittest.TestCase):
    def setUp(self) -> None:
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.source = self.root / "native/rune/src/main.rs"
        self.source.parent.mkdir(parents=True)
        self.source.write_text(
            """static A: &[u8] = include_bytes!("../../../src/renderer/assets/a.png");
static B: &[u8] = include_bytes!("../../../src/renderer/assets/b.png");
static C: &[u8] = include_art!("src/renderer/assets/a.png");
static D: &[u8] = include_bytes!("../../../src/renderer/assets/missing.png");
static DECOY: &[u8] = include_bytes!("../../../other/not-in-assets.png");
""",
            encoding="utf-8",
        )
        self.assets = self.root / "src/renderer/assets"
        self.assets.mkdir(parents=True)
        for name in ("a.png", "b.png"):
            (self.assets / name).write_bytes(PAYLOAD)
        self.exe = self.root / "synthetic.exe"
        self.exe.write_bytes(_fake_pe([(".rdata", PAYLOAD * 2), (".text", PAYLOAD)]))

    def test_exact_rdata_repeats_are_not_source_alias_or_code_bytes(self) -> None:
        report = audit.audit(self.root, self.exe, 18)
        self.assertEqual(report["machine"], "0x8664")
        self.assertEqual(report["bytes_outside_sections"], 512)
        self.assertEqual(report["candidate_paths"], 2)
        self.assertEqual(report["out_of_scope_literals"], 1)
        self.assertEqual(report["candidate_distinct_content_bytes"], len(PAYLOAD))
        self.assertEqual(report["candidate_reference_bytes"], 3 * len(PAYLOAD))
        self.assertEqual(report["rdata_sample_exact_bytes"], 2 * len(PAYLOAD))
        self.assertEqual(report["rdata_sample_repeated_bytes"], len(PAYLOAD))
        self.assertEqual(report["missing_source_inputs"], ["src/renderer/assets/missing.png"])
        self.assertEqual(
            report["identical_source_file_groups"],
            [
                {
                    "sha256": hashlib.sha256(PAYLOAD).hexdigest(),
                    "size": len(PAYLOAD),
                    "paths": ["src/renderer/assets/a.png", "src/renderer/assets/b.png"],
                }
            ],
        )

    def test_no_double_count_for_overlapping_smaller_candidate(self) -> None:
        bigger = PAYLOAD + b"non-overlap marker"
        (self.assets / "a.png").write_bytes(bigger)
        self.exe.write_bytes(_fake_pe([(".rdata", bigger * 2)]))
        report = audit.audit(self.root, self.exe, 5)
        self.assertEqual(report["rdata_sample_exact_bytes"], 2 * len(bigger))
        self.assertEqual(report["rdata_sample_repeated_bytes"], len(bigger))

    def test_reject_out_of_bounds_pe(self) -> None:
        self.exe.write_bytes(_fake_pe([(".rdata", PAYLOAD)], invalid_offset=True))
        with self.assertRaisesRegex(ValueError, "PE section is out of bounds"):
            audit.audit(self.root, self.exe, 1)

    def test_byte_budget_and_optional_baseline_metadata_only(self) -> None:
        out = io.StringIO()
        with redirect_stdout(out):
            code = audit.main(
                [
                    "--repo",
                    str(self.root),
                    "--exe",
                    str(self.exe),
                    "--verify-top",
                    "0",
                    "--max-exe-bytes",
                    "512",
                ]
            )
        self.assertEqual(code, 2)
        report = json.loads(out.getvalue())
        self.assertTrue(report["executable_budget_exceeded"])
        self.assertEqual(report["rdata_sample"], [])


if __name__ == "__main__":
    unittest.main()

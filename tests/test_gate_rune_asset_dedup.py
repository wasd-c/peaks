"""Verify byte evidence and rejection paths using tiny synthetic PEs and PNGs."""

from __future__ import annotations

import hashlib
import io
import json
import struct
import tempfile
import unittest
import zlib
from contextlib import redirect_stdout
from pathlib import Path
from typing import Any

from scripts import gate_rune_asset_dedup as gate


def _chunk(tag: bytes, data: bytes) -> bytes:
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))


def _png(red: int, *, text: bytes = b"") -> bytes:
    return (
        b"\x89PNG\r\n\x1a\n"
        + _chunk(b"IHDR", struct.pack(">IIBBBBB", 1, 1, 8, 6, 0, 0, 0))
        + (_chunk(b"tEXt", b"fixture\0" + text) if text else b"")
        + _chunk(b"IDAT", zlib.compress(bytes((0, red, 0, 0, 255))))
        + _chunk(b"IEND", b"")
    )


def _pe(payload: bytes, *, machine: int = 0x8664, trailer: bytes = b"") -> bytes:
    header = bytearray(512)
    header[:2] = b"MZ"
    struct.pack_into("<I", header, 0x3C, 64)
    struct.pack_into("<4sHH", header, 64, b"PE\0\0", machine, 1)
    struct.pack_into("<8sIIII", header, 88, b".rdata", 0, 0, len(payload), len(header))
    return bytes(header) + payload + trailer


class PEDedupGateTests(unittest.TestCase):
    def setUp(self) -> None:
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.repo = Path(temp.name).resolve()
        self.assets = self.repo / "src/renderer/assets"
        self.assets.mkdir(parents=True)
        self.before = self.repo / "before.exe"
        self.after = self.repo / "after.exe"
        self.manifest = self.repo / "manifest.json"
        self.target_png = _png(45)
        self.other_png = _png(190)
        self.target = self.asset("target", self.target_png)
        self.other = self.asset("other", self.other_png)
        self.write_manifest([self.target], [self.other])
        self.before.write_bytes(_pe(self.target_png * 3 + self.other_png))
        self.after.write_bytes(_pe(self.target_png + self.other_png))

    def asset(self, key: str, data: bytes) -> dict[str, object]:
        path = self.assets / f"{key}.png"
        path.write_bytes(data)
        return {
            "key": key,
            "canonical": path.relative_to(self.repo).as_posix(),
            "sha256": hashlib.sha256(data).hexdigest(),
            "bytes": len(data),
            "dimensions": [1, 1],
        }

    def write_manifest(
        self, assets: list[dict[str, object]], protected: list[dict[str, object]]
    ) -> None:
        self.manifest.write_text(
            json.dumps({"assets": assets, "protected": protected}), encoding="utf-8"
        )

    def verify(self, *, protect_top: int = 0, require_pinned: bool = True) -> dict[str, Any]:
        return gate.verify(
            self.repo,
            self.before,
            self.after,
            self.manifest,
            protect_top=protect_top,
            require_pinned=require_pinned,
        )

    def test_exact_pngs_and_a_real_reduction_pass(self) -> None:
        result = self.verify()
        self.assertTrue(result["passed"])
        self.assertEqual(result["measured_target_reduction_bytes"], 2 * len(self.target_png))
        self.assertEqual(result["registered"][0]["dimensions"], [1, 1])
        self.assertEqual(result["registered"][0]["before_copies"], 3)
        self.assertEqual(result["registered"][0]["after_copies"], 1)
        self.assertTrue(result["registered"][0]["manifest_hash_checked"])

    def test_disappearance_is_not_a_saving_even_with_matching_dimensions(self) -> None:
        self.after.write_bytes(_pe(_png(46) + self.other_png))
        result = self.verify()
        self.assertFalse(result["passed"])
        self.assertIsNone(result["measured_target_reduction_bytes"])
        self.assertTrue(
            any("exact expected PNG disappeared" in entry for entry in result["failures"])
        )

    def test_not_enough_reduction_and_protected_asset_disappears(self) -> None:
        self.after.write_bytes(_pe(self.target_png * 2))
        result = self.verify()
        self.assertFalse(result["passed"])
        self.assertTrue(any("one candidate copy" in entry for entry in result["failures"]))
        self.assertTrue(
            any("other: exact expected PNG disappeared" in entry for entry in result["failures"])
        )
        self.before.write_bytes(_pe(self.target_png + self.other_png))
        self.after.write_bytes(_pe(self.target_png + self.other_png))
        self.assertIn(
            "no measured reduction in registered target copies", self.verify()["failures"]
        )

    def test_detects_loss_in_baseline_sample_without_targeting_it(self) -> None:
        sample = _png(61, text=b"fixture" * 1000)
        self.asset("sample", sample)
        source = self.repo / "native/rune/src/main.rs"
        source.parent.mkdir(parents=True)
        source.write_text(
            'static IMAGE: &[u8] = include_bytes!("../../../src/renderer/assets/sample.png");',
            encoding="utf-8",
        )
        self.before.write_bytes(_pe(self.target_png * 2 + self.other_png + sample))
        self.after.write_bytes(_pe(self.target_png + self.other_png))
        result = self.verify(protect_top=1)
        self.assertFalse(result["passed"])
        self.assertEqual(result["protected_baseline_sample"][0]["before_copies"], 1)
        self.assertEqual(result["protected_baseline_sample"][0]["after_copies"], 0)
        self.assertTrue(
            any("protected baseline sample disappeared" in entry for entry in result["failures"])
        )

    def test_declared_hash_and_dimensions_are_independent_gates(self) -> None:
        self.write_manifest([{**self.target, "dimensions": [2, 1]}], [self.other])
        with self.assertRaisesRegex(ValueError, "PNG dimensions changed"):
            self.verify()
        self.write_manifest([{**self.target, "sha256": "0" * 64}], [self.other])
        with self.assertRaisesRegex(ValueError, "PNG SHA-256 changed"):
            self.verify()
        del self.target["sha256"]
        self.write_manifest([self.target], [self.other])
        with self.assertRaisesRegex(ValueError, "missing expected PNG SHA-256"):
            self.verify()
        result = self.verify(require_pinned=False)
        self.assertTrue(result["passed"])
        self.assertFalse(result["registered"][0]["manifest_hash_checked"])

    def test_mixed_architecture_is_rejected(self) -> None:
        self.after.write_bytes(_pe(self.target_png + self.other_png, machine=0xAA64))
        with self.assertRaisesRegex(ValueError, "architectures differ"):
            self.verify()

    def test_incomplete_candidate_inventory_cannot_silently_pass(self) -> None:
        source = self.repo / "native/rune/src/main.rs"
        source.parent.mkdir(parents=True)
        source.write_text(
            'static IMAGE: &[u8] = include_bytes!("../../../src/renderer/assets/missing.png");',
            encoding="utf-8",
        )
        result = self.verify(protect_top=1)
        self.assertFalse(result["passed"])
        self.assertEqual(result["missing_source_candidates"], ["src/renderer/assets/missing.png"])
        self.assertIn(
            "literal source candidates missing; baseline protection sample is incomplete",
            result["failures"],
        )

    def test_optional_full_executable_gate_and_cli_failure_code(self) -> None:
        # Target .rdata shrinks while unrelated bytes make the whole file grow.
        self.after.write_bytes(_pe(self.target_png + self.other_png, trailer=b"x" * 1000))
        self.assertTrue(self.verify()["passed"])
        out = io.StringIO()
        with redirect_stdout(out):
            code = gate.main(
                [
                    "--repo",
                    str(self.repo),
                    "--before",
                    str(self.before),
                    "--after",
                    str(self.after),
                    "--manifest",
                    str(self.manifest),
                    "--protect-top",
                    "0",
                    "--require-exe-shrink",
                ]
            )
        self.assertEqual(code, 2)
        self.assertFalse(json.loads(out.getvalue())["passed"])


if __name__ == "__main__":
    unittest.main()

"""Use only synthetic stage entries. Fake EXEs are never opened or executed."""

from __future__ import annotations

import io
import json
import stat
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import Mock, patch

from scripts import check_rune_stage_qa as gate

CONTRACT = Path(__file__).resolve().parents[1] / "native/rune/qa/native-qa-contract.json"


class RuneStageQAScreenTests(unittest.TestCase):
    def setUp(self) -> None:
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.stage = self.root / "win-unpacked"
        self.write("Peaks.exe")
        self.write("resources/backend/PeaksBridge.exe")

    def write(self, name: str) -> Path:
        entry = self.stage / name
        entry.parent.mkdir(parents=True, exist_ok=True)
        entry.write_bytes(b"synthetic file, deliberately not a PE")
        return entry

    def test_exact_qa_names_do_not_block_product_support(self) -> None:
        for name in (
            "resources/backend/_internal/patchright/driver/node.exe",
            "resources/patchright-browsers/chromium-1/chrome-win64/chrome.exe",
            "resources/patchright-browsers/ffmpeg-2/ffmpeg-win64.exe",
            "resources/backend/_internal/pkg/demo_test_support.py",
            "resources/backend/_internal/qa/license.txt",
            "resources/brand/match-preview.png",
            "resources/brand/peaksrunepreview.exe-license.txt",
            "resources/brand/b7-syntheticvault.wsb-notes.txt",
        ):
            self.write(name)
        with patch.object(
            Path, "open", side_effect=AssertionError("attempted to open a payload file")
        ):
            self.assertEqual(gate.scan(self.stage), [])

    def test_qa_exe_tree_and_empty_dir_are_reported(self) -> None:
        self.write("resources/tools/PEAKS-RUNE-PACKAGED-SMOKE.EXE")
        self.write("resources/tools/PEAKS-RUNE-PACKAGED-READER-SMOKE.EXE")
        self.write("resources/tools/PEAKS-RUNE-PACKAGED-DEMO-ARCHIVE-SMOKE.EXE")
        self.write("resources/tools/PEAKS-RUNE.EXE")
        self.write("resources/tools/B7-SyntheticVault.wsb")
        (self.stage / "resources/b7-sandbox-vault-test").mkdir()
        self.write("resources/native/rune/QA/evidence.txt")
        (self.stage / "resources/preview-poster-lab").mkdir()
        (self.stage / "resources/perf-active-run-0123").mkdir()
        findings = gate.scan(self.stage)
        self.assertEqual(
            {finding.path for finding in findings},
            {
                "resources/tools/PEAKS-RUNE-PACKAGED-SMOKE.EXE",
                "resources/tools/PEAKS-RUNE-PACKAGED-READER-SMOKE.EXE",
                "resources/tools/PEAKS-RUNE-PACKAGED-DEMO-ARCHIVE-SMOKE.EXE",
                "resources/tools/PEAKS-RUNE.EXE",
                "resources/tools/B7-SyntheticVault.wsb",
                "resources/b7-sandbox-vault-test",
                "resources/native/rune/QA",
                "resources/preview-poster-lab",
                "resources/perf-active-run-0123",
            },
        )
        self.assertIsNotNone(gate.qa_finding("resources/PEAKSRUNEPREVIEW.EXE. "))

    def test_invalid_nonportable_inventory_paths_fail(self) -> None:
        for name in ("../Peaks.exe", "C:/Peaks.exe", "/Peaks.exe", "Peaks.exe:stream", "a\\b"):
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "non-portable"):
                gate.qa_finding(name)

    def test_directory_link_flag_rejected_without_traversal(self) -> None:
        link = self.stage / "resources/linked"
        link.mkdir()
        original = Path.lstat

        def fake_lstat(path: Path) -> object:
            if path == link:
                return Mock(
                    st_mode=stat.S_IFDIR, st_file_attributes=stat.FILE_ATTRIBUTE_REPARSE_POINT
                )
            return original(path)

        with patch.object(Path, "lstat", fake_lstat), self.assertRaisesRegex(ValueError, "linked"):
            gate.scan(self.stage)

    def test_authoritative_qa_names_cover_current_source_contract(self) -> None:
        source = json.loads(CONTRACT.read_text(encoding="utf-8"))
        for binary in source["release_exclusion_policy"]["qa_only_binaries"]:
            with self.subTest(binary=binary):
                self.assertIsNotNone(gate.qa_finding("bin/" + binary + ".exe"))
        for key in ("poster", "preferences", "packaged_smoke"):
            with self.subTest(key=key):
                name = source[key]["lab_root_relative_to_crate"]
                self.assertIsNotNone(gate.qa_finding(name))
        prefix = source["active_native_qa"]["disposable_working_directory_prefix"]
        self.assertIsNotNone(gate.qa_finding("resources/" + prefix + "test"))
        sandbox = source["sandbox_vault"]
        sandbox_prefix = sandbox["disposable_working_directory_prefix"]
        self.assertIsNotNone(gate.qa_finding("resources/" + sandbox_prefix + "test"))
        self.assertIsNotNone(gate.qa_finding("resources/" + sandbox["configuration_file"]))

    def test_cli_pass_is_never_an_attestation_of_executable_or_installer(self) -> None:
        for with_qa, expected in ((False, 0), (True, 1)):
            if with_qa:
                self.write("PeaksRuneLab.exe")
            out = io.StringIO()
            with self.subTest(with_qa=with_qa), redirect_stdout(out):
                code = gate.main(["--stage", str(self.stage)])
            self.assertEqual(code, expected)
            result = json.loads(out.getvalue())
            self.assertEqual(result["known_qa_stage_names_clear"], not with_qa)
            self.assertFalse(result["product_entrypoint_attested"])
            self.assertFalse(result["demo_absence_attested"])
            self.assertFalse(result["installer_payload_attested"])

    def test_reject_arbitrary_tree_and_missing_native_markers(self) -> None:
        with self.assertRaisesRegex(ValueError, "staged win-unpacked copy"):
            gate.scan(self.root)
        (self.stage / "Peaks.exe").unlink()
        with self.assertRaises(FileNotFoundError):
            gate.scan(self.stage)


if __name__ == "__main__":
    unittest.main()

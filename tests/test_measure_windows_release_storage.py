"""Use synthetic package fixtures; do not execute or inspect a real app or profile."""

from __future__ import annotations

import io
import json
import stat
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import Mock, patch

from scripts import measure_windows_release_storage as storage


class StorageMeasurementTests(unittest.TestCase):
    def setUp(self) -> None:
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve(strict=True)

    def touch(self, root: Path, relative: str, size: int) -> Path:
        path = root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"X" * size)
        return path

    def fixture(self, flavor: storage.Flavor, *, patchright: str = "1.62.3") -> Path:
        root = self.root / flavor
        self.touch(root, "Peaks.exe" if flavor == "electron" else "PeaksRunePreview.exe", 100)
        for path, size in (
            ("resources/backend/PeaksBridge.exe", 30),
            ("resources/backend/_internal/python313.dll", 31),
            ("resources/backend/_internal/patchright/driver/node.exe", 32),
            ("resources/backend/_internal/patchright/driver/package/browsers.json", 33),
            ("resources/backend/_internal/patchright-1.62.3.dist-info/METADATA", 34),
            ("resources/patchright-browsers/chromium-1234/chrome-win64/chrome.exe", 50),
            ("resources/patchright-browsers/ffmpeg-1011/ffmpeg-win64.exe", 51),
            ("resources/brand/peaks-mark.png", 52),
        ):
            self.touch(root, path, size)
        (root / "resources/runtime-manifest.json").write_text(
            json.dumps(
                {
                    "platform": "win32",
                    "machine": "AMD64",
                    "browser": {
                        "patchrightVersion": patchright,
                        "browserVersion": "151.0.7922.34",
                        "revision": "1234",
                        "ffmpegRevision": "1011",
                    },
                }
            ),
            encoding="utf-8",
        )
        if flavor == "electron":
            for path, size in (
                ("locales/fr.pak", 20),
                ("ffmpeg.dll", 21),
                ("resources/default_app.asar", 22),
                ("resources/app.asar", 23),
                ("resources/app.asar.unpacked/native.dll", 24),
            ):
                self.touch(root, path, size)
        return root

    def test_measure_disjoint_buckets_and_separate_installer(self) -> None:
        root = self.fixture("electron")
        installer = self.touch(self.root, "Peaks-Setup.exe", 13)
        report = storage.measure(root, "electron", installer)
        manifest_size = (root / "resources/runtime-manifest.json").stat().st_size
        amounts = {key: value.bytes for key, value in report.buckets.items()}
        self.assertEqual(
            amounts,
            {
                "shell": 100,
                "electron_runtime": 20 + 21 + 22,
                "electron_app": 23 + 24,
                "bridge": 30 + 31,
                "webdriver": 0,
                "patchright": 32 + 33 + 34,
                "chromium": 50,
                "ffmpeg": 51,
                "browser_other": 0,
                "other": 52 + manifest_size,
            },
        )
        self.assertEqual(report.total_bytes, sum(amounts.values()))
        self.assertEqual(sum(bucket.files for bucket in report.buckets.values()), 15)
        self.assertEqual(report.installer_bytes, 13)
        self.assertEqual(report.bridge_executable_bytes, 30)
        self.assertIsNone(report.webdriver_executable_bytes)
        self.assertEqual(report.patchright_node_bytes, 32)
        self.assertEqual(report.warnings, [])

    def test_rune_daily_distinguishes_ui_from_frozen_supervisor(self) -> None:
        root = self.root / "Peaks Rune"
        self.touch(root, "Peaks Rune.exe", 10)
        self.touch(root, "_internal/peaks-rune-daily.exe", 200)
        self.touch(root, "_internal/peaks-webdriver.exe", 3)
        self.touch(root, "_internal/python313.dll", 25)
        report = storage.measure(root, "rune")
        self.assertEqual(report.total_bytes, 238)
        self.assertEqual(report.buckets["shell"].bytes, 200)
        self.assertEqual(report.buckets["bridge"].bytes, 35)
        self.assertEqual(report.bridge_executable_bytes, 10)
        self.assertEqual(report.webdriver_executable_bytes, 3)
        self.assertEqual(report.warnings, [])
        self.touch(root, "_internal/patchright/driver/node.exe", 33)
        self.assertTrue(storage.measure(root, "rune").warnings)

    def test_rune_system_driver_without_browser(self) -> None:
        root = self.root / "system"
        self.touch(root, "PeaksRunePreview.exe", 100)
        self.touch(root, "resources/backend/PeaksBridge.exe", 25)
        self.touch(root, "resources/backend/_internal/peaks-webdriver.exe", 32)
        (root / "resources/runtime-manifest.json").write_text(
            json.dumps(
                {
                    "browser": {
                        "mode": "system",
                        "driver": "peaks-webdriver",
                        "driverVersion": "0.1.0",
                    }
                }
            ),
            encoding="utf-8",
        )
        report = storage.measure(root, "rune")
        self.assertEqual(report.warnings, [])
        self.assertEqual(report.buckets["webdriver"].bytes, 32)
        self.assertEqual(report.buckets["bridge"].bytes, 25)
        self.assertEqual(report.webdriver_executable_bytes, 32)
        self.assertEqual(report.runtime_metadata["driver"], "peaks-webdriver")
        self.assertEqual(report.runtime_metadata["driverVersion"], "0.1.0")

    def test_rune_system_driver_warns_on_legacy_playwright_files(self) -> None:
        root = self.root / "system-legacy"
        self.touch(root, "PeaksRunePreview.exe", 100)
        self.touch(root, "resources/backend/PeaksBridge.exe", 25)
        self.touch(root, "resources/backend/_internal/peaks-webdriver.exe", 32)
        self.touch(root, "resources/backend/_internal/playwright/driver/node.exe", 12)
        (root / "resources/runtime-manifest.json").write_text(
            json.dumps({"browser": {"mode": "system", "driver": "peaks-webdriver"}}),
            encoding="utf-8",
        )
        report = storage.measure(root, "rune")
        self.assertTrue(any("Legacy Playwright" in warning for warning in report.warnings))

    def test_compare_different_runtime_pins(self) -> None:
        electron = self.fixture("electron")
        rune = self.fixture("rune", patchright="1.60.0")
        out = io.StringIO()
        with redirect_stdout(out):
            code = storage.main(["--electron", str(electron), "--rune", str(rune), "--json"])
        self.assertEqual(code, 0)
        report = json.loads(out.getvalue())
        self.assertEqual(report["artifacts"]["rune"]["buckets"]["shell"]["bytes"], 100)
        self.assertEqual(report["artifacts"]["rune"]["buckets"]["electron_runtime"]["files"], 0)
        self.assertTrue(any("manifests differ" in warning for warning in report["caveats"]))
        delta = report["comparison"]
        self.assertEqual(delta["unpacked_delta_bytes"], -110)
        self.assertEqual(sum(delta["component_delta_bytes"].values()), -110)
        self.assertEqual(delta["component_delta_bytes"]["electron_app"], -47)
        self.assertEqual(delta["direction"], "rune_minus_electron")
        self.assertEqual(delta["runtime_pins"], "differ")
        self.assertEqual(delta["product_comparability"], "not_attested")
        self.assertIsNone(delta["installer_delta_bytes"])

    def test_installer_delta_requires_same_format(self) -> None:
        electron = self.fixture("electron")
        rune = self.fixture("rune")
        electron_artifact = self.touch(self.root, "ElectronSetup.exe", 24)
        for extension, expected in ((".exe", -11), (".zip", None)):
            with self.subTest(extension=extension):
                rune_artifact = self.touch(self.root, f"RuneSetup{extension}", 13)
                out = io.StringIO()
                with redirect_stdout(out):
                    code = storage.main(
                        [
                            "--electron",
                            str(electron),
                            "--rune",
                            str(rune),
                            "--electron-installer",
                            str(electron_artifact),
                            "--rune-installer",
                            str(rune_artifact),
                            "--json",
                        ]
                    )
                self.assertEqual(code, 0)
                delta = json.loads(out.getvalue())["comparison"]
                self.assertEqual(delta["installer_delta_bytes"], expected)
                self.assertEqual(delta["runtime_pins"], "matching")

    def test_missing_runtime_parts_warn(self) -> None:
        self.touch(self.root, "PeaksRunePreview.exe", 3)
        self.touch(self.root, "resources/brand/icon.png", 4)
        report = storage.measure(self.root, "rune")
        self.assertEqual(report.total_bytes, 7)
        self.assertEqual(len(report.warnings), 2)
        self.assertIn("chromium", report.warnings[1])

    def test_reject_bare_executable_and_mixed_directory(self) -> None:
        self.touch(self.root, "PeaksRunePreview.exe", 3)
        with self.assertRaisesRegex(ValueError, "packaged resources"):
            storage.measure(self.root, "rune")
        self.touch(self.root, "resources/brand/icon.png", 3)
        (self.root / "profiles").mkdir()
        with self.assertRaisesRegex(ValueError, "unexpected rune artifact directory"):
            storage.measure(self.root, "rune")

    def test_reject_nested_installer(self) -> None:
        root = self.fixture("rune")
        installer = self.touch(root, "Peaks-Setup.exe", 13)
        with self.assertRaisesRegex(ValueError, "outside the unpacked artifact folder"):
            storage.measure(root, "rune", installer)

    def test_refuse_links_and_windows_reparse_points(self) -> None:
        root = self.fixture("rune")
        link = root / "resources" / "link"
        link.mkdir()
        original = Path.lstat
        # Simulate both lstat results so Windows test runners do not need admin.
        for mode, flags in ((stat.S_IFLNK, 0), (stat.S_IFDIR, stat.FILE_ATTRIBUTE_REPARSE_POINT)):

            def lstat(path: Path, *, mode: int = mode, flags: int = flags) -> object:
                if path == link:
                    return Mock(st_mode=mode, st_file_attributes=flags)
                return original(path)

            with (
                self.subTest(mode=mode, flags=flags),
                patch.object(Path, "lstat", lstat),
                self.assertRaisesRegex(ValueError, "linked artifact"),
            ):
                storage.measure(root, "rune")

    def test_reject_ancestor_reparse_point_and_parent_traversal(self) -> None:
        root = self.fixture("rune")
        with self.assertRaisesRegex(ValueError, "parent traversal"):
            storage.measure(root / ".." / "rune", "rune")
        original = Path.lstat

        def lstat(path: Path) -> object:
            if path == self.root:
                return Mock(
                    st_mode=stat.S_IFDIR, st_file_attributes=stat.FILE_ATTRIBUTE_REPARSE_POINT
                )
            return original(path)

        with (
            patch.object(Path, "lstat", lstat),
            self.assertRaisesRegex(ValueError, "linked artifact"),
        ):
            storage.measure(root, "rune")

    def test_refuse_overlapping_roots_and_cross_nested_installer(self) -> None:
        electron = self.fixture("electron")
        rune = self.fixture("rune")
        installer = self.touch(rune, "fixture.exe", 13)
        for args, message in (
            (
                ["--electron", str(electron), "--rune", str(electron / "in-tree")],
                "must not overlap",
            ),
            (
                [
                    "--electron",
                    str(electron),
                    "--rune",
                    str(rune),
                    "--electron-installer",
                    str(installer),
                ],
                "must be outside",
            ),
        ):
            error = io.StringIO()
            with self.subTest(args=args), redirect_stderr(error), self.assertRaises(SystemExit):
                storage.main(args)
            self.assertIn(message, error.getvalue())

    def test_read_refuses_manifest_replaced_at_open(self) -> None:
        root = self.fixture("rune")
        manifest = root / "resources/runtime-manifest.json"
        alternate = self.touch(self.root, "alternate", 17)
        original = Path.open

        def open_path(path: Path, mode: str) -> object:
            return original(alternate if path == manifest else path, mode)

        with (
            patch.object(Path, "open", open_path),
            self.assertRaisesRegex(OSError, "runtime manifest changed"),
        ):
            storage.measure(root, "rune")

    def test_hardlinked_manifest_is_not_opened(self) -> None:
        root = self.fixture("rune")
        manifest = root / "resources/runtime-manifest.json"
        original = Path.lstat

        def lstat(path: Path) -> object:
            info = original(path)
            if path == manifest:
                return Mock(
                    st_mode=info.st_mode, st_size=info.st_size, st_nlink=2, st_file_attributes=0
                )
            return info

        with (
            patch.object(Path, "lstat", lstat),
            patch.object(Path, "open") as opener,
            self.assertRaisesRegex(ValueError, "runtime manifest is linked"),
        ):
            storage.measure(root, "rune")
        opener.assert_not_called()


if __name__ == "__main__":
    unittest.main()

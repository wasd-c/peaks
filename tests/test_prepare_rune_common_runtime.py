"""Resource staging contracts with temporary build fixtures; no subprocess launches."""

from __future__ import annotations

import json
import os
import tempfile
import unittest
from collections.abc import Callable
from os import stat_result
from pathlib import Path
from unittest.mock import patch

from scripts import prepare_rune_common_runtime as common
from scripts.measure_windows_release_storage import _plain_stat


class CommonRuntimeTests(unittest.TestCase):
    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name).resolve(strict=True)
        self.file(
            "pyproject.toml",
            b"""[project]\ndependencies = ["cryptography==1"]\n[dependency-groups]\nelectron = ["patchright==1.62.3"]\ndev = ["pyinstaller==6.22.3"]\nrune = ["pyinstaller==6.22.3"]\n""",
        )
        self.resources = self.root / "resources"
        self.backend = self.resources / "backend"
        self.browser = self.resources / "patchright-browsers"
        self.manifest_path = self.resources / "runtime-manifest.json"
        self.manifest = {
            "platform": "win32",
            "machine": "AMD64",
            "backend": "backend/PeaksBridge.exe",
            "browser": dict(common.PIN),
        }
        self.write_manifest()
        self.write_backend()
        for path in (
            "chromium-1234/INSTALLATION_COMPLETE",
            "chromium-1234/chrome-win64/chrome.exe",
            "chromium-1234/chrome-win64/ABOUT",
            "ffmpeg-1011/INSTALLATION_COMPLETE",
            "ffmpeg-1011/ffmpeg-win64.exe",
            "ffmpeg-1011/COPYING.LGPLv2.1",
        ):
            self.file("resources/patchright-browsers/" + path, b"fixture")
        for image in common.BRAND:
            self.file("src/renderer/assets/" + image, b"brand")
            self.file("resources/brand/" + image, b"brand")

    def file(self, name: str, data: bytes) -> Path:
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        return path

    def write_manifest(self) -> None:
        self.file("resources/runtime-manifest.json", json.dumps(self.manifest).encode())

    def write_backend(self) -> None:
        for name in (
            "PeaksBridge.exe",
            "_internal/base_library.zip",
            "_internal/patchright/driver/node.exe",
        ):
            self.file("resources/backend/" + name, b"fixture")
        self.file(
            "resources/backend/_internal/patchright/driver/package/browsers.json",
            json.dumps(
                {
                    "browsers": [
                        {"name": "chromium", "revision": "1234", "browserVersion": "151.0.7922.34"},
                        {"name": "ffmpeg", "revision": "1011"},
                    ]
                }
            ).encode(),
        )

    def test_exact_common_resources_and_copy(self) -> None:
        result = common.validate_resources(self.root, self.resources)
        self.assertEqual(len(result), 13)
        common._copy_inventory(self.resources, self.root / "copy", result)
        self.assertEqual(common.inventory(self.root / "copy"), result)
        self.assertEqual(common.declared_pins(self.root)["patchright"], "1.62.3")
        self.assertNotIn("playwright", common.declared_pins(self.root))

    def test_manifest_rejects_alternate_or_drifted_runtime(self) -> None:
        self.manifest["browser"] = {
            "mode": "system",
            "driver": "peaks-webdriver",
            "driverVersion": "0.1.0",
        }
        self.write_manifest()
        with self.assertRaisesRegex(ValueError, "exact common bundled Patchright"):
            common.validate_resources(self.root, self.resources)
        self.manifest["browser"] = dict(common.PIN, revision="4242")
        self.write_manifest()
        with self.assertRaisesRegex(ValueError, "exact common bundled Patchright"):
            common.validate_resources(self.root, self.resources)

    def test_rejects_partial_or_extra_browsers_and_driver_drift(self) -> None:
        (self.browser / "chromium-4242").mkdir()
        with self.assertRaisesRegex(ValueError, "only the pinned"):
            common.validate_resources(self.root, self.resources)
        (self.browser / "chromium-4242").rmdir()
        (self.browser / "chromium-1234/INSTALLATION_COMPLETE").unlink()
        with self.assertRaisesRegex(ValueError, "missing pinned browser"):
            common.validate_resources(self.root, self.resources)
        self.file("resources/patchright-browsers/chromium-1234/INSTALLATION_COMPLETE", b"fixture")
        for alternate in (
            "resources/backend/_internal/playwright/driver/node.exe",
            "resources/backend/_internal/peaks-webdriver.exe",
        ):
            with self.subTest(alternate=alternate):
                alternate_file = self.file(alternate, b"alternate")
                with self.assertRaisesRegex(ValueError, "alternate driver"):
                    common.validate_resources(self.root, self.resources)
                alternate_file.unlink()

    def test_refuses_link_or_copy_drift(self) -> None:
        with (
            patch.object(
                common,
                "_plain_stat",
                side_effect=lambda path: self._fake_redirect(path, _plain_stat),
            ),
            self.assertRaisesRegex(ValueError, "redirected fixture"),
        ):
            common.validate_resources(self.root, self.resources)
        manifest = common.inventory(self.resources)
        self.manifest_path.write_bytes(b"corrupt")
        with self.assertRaisesRegex(ValueError, "resource copy does not match"):
            common._copy_inventory(self.resources, self.root / "copy", manifest)

    def _fake_redirect(self, path: Path, original: Callable[[Path], stat_result]) -> stat_result:
        if path.name == "chromium-1234":
            raise ValueError("redirected fixture")
        return original(path)

    def test_freeze_source_receipt_requires_worker_and_shared_lease_in_current_worktree(
        self,
    ) -> None:
        worker = self.file("src/peaks/bridge.py", b"fixture")
        lease = self.file("src/peaks/profile_lease.py", b"fixture")
        toc = self.file(
            "PYZ-00.toc",
            repr(
                (
                    "fixture",
                    [
                        ("peaks.bridge", str(worker), "PYMODULE"),
                        ("peaks.profile_lease", str(lease), "PYMODULE"),
                    ],
                )
            ).encode(),
        )
        self.assertEqual(
            common.check_source_resolution(self.root, toc), ["peaks.bridge", "peaks.profile_lease"]
        )
        toc.write_text(
            repr(("fixture", [("peaks.bridge", str(worker), "PYMODULE")])), encoding="utf-8"
        )
        with self.assertRaisesRegex(ValueError, "cooperative lease not present"):
            common.check_source_resolution(self.root, toc)
        toc.write_text(
            repr(("fixture", [("peaks.bridge", str(self.root / "other/bridge.py"), "PYMODULE")])),
            encoding="utf-8",
        )
        with self.assertRaisesRegex(ValueError, "outside the current worktree"):
            common.check_source_resolution(self.root, toc)

    def test_build_environment_does_not_inherit_alternate_browser_or_profile(self) -> None:
        with patch.dict(
            os.environ,
            {
                "SYSTEMROOT": str(self.root / "windows"),
                "LOCALAPPDATA": "real-profile-not-used",
                "PLAYWRIGHT_NODEJS_PATH": "real-node-not-used",
                "PEAKS_BRIDGE_TARGET": "rune",
            },
        ):
            env = common._sealed_env(self.root)
        self.assertEqual(env["PEAKS_BRIDGE_TARGET"], "electron")
        self.assertEqual(env["PEAKS_DEMO"], "1")
        self.assertNotIn("PLAYWRIGHT_NODEJS_PATH", env)
        self.assertEqual(Path(env["LOCALAPPDATA"]), self.root / "localappdata")


if __name__ == "__main__":
    unittest.main()

"""Synthetic files only. No Cargo build, binary execution, browser, or real profile."""

from __future__ import annotations

import json
import shutil
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest.mock import patch

from scripts import build_rune_runtime as builder
from scripts import stage_rune_windows as preview


class RunePreviewTests(unittest.TestCase):
    def setUp(self) -> None:
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve(strict=True)
        self.destination = self.root / "release/rune-preview"
        for name in ("package.json", "pyproject.toml"):
            shutil.copyfile(preview.ROOT / name, self.root / name)
        self.backend = self.root / preview.RESOURCES["backend"]
        self.helper = self.backend / "_internal" / preview.WEBDRIVER_NAME
        self.manifest = self.root / preview.RESOURCES["runtime-manifest.json"]
        for path in (
            self.root / preview.BINARY,
            self.root / "src/renderer/assets/peaks-mark.png",
            self.root / "src/renderer/assets/peaks-mark.ico",
            self.backend / "PeaksBridge.exe",
            self.helper,
            self.root / "dist/index.html",
            self.root / "release/electron/Peaks.exe",
            self.root / "build/electron-runtime/unrelated.txt",
        ):
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b"fixture")
        self.metadata = {
            "platform": "win32",
            "machine": "AMD64",
            "backend": "backend/PeaksBridge.exe",
            "browser": {
                "mode": "system",
                "driver": "peaks-webdriver",
                "driverVersion": "0.1.0",
            },
        }
        self.write_manifest()

    def write_manifest(self) -> None:
        self.manifest.write_text(json.dumps(self.metadata), encoding="utf-8")

    def test_prepare_only_checks_exact_current_system_runtime(self) -> None:
        (self.backend / "_internal/base_library.zip").write_bytes(b"fixture")
        files = builder._verify_prepared(self.root, self.root / preview.RUNTIME)
        self.assertIn("backend/PeaksBridge/PeaksBridge.exe", files)
        self.assertIn("backend/PeaksBridge/_internal/peaks-webdriver.exe", files)
        pins = builder._system_pins(self.root)
        self.assertEqual(pins["pyinstaller"], "6.22.3")
        self.assertNotIn("playwright", pins)
        self.assertNotIn("patchright", pins)
        (self.backend / "_internal/base_library.zip").unlink()
        with self.assertRaisesRegex(ValueError, "incomplete worker base library"):
            builder._verify_prepared(self.root, self.root / preview.RUNTIME)

    def test_manifest_driver_constants_match_cargo_package_and_project(self) -> None:
        cargo = tomllib.loads(
            (preview.ROOT / "native/rune/webdriver/Cargo.toml").read_text(encoding="utf-8")
        )
        self.assertEqual(preview.WEBDRIVER_DRIVER, cargo["package"]["name"])
        self.assertEqual(preview.WEBDRIVER_DRIVER, cargo["bin"][0]["name"])
        self.assertEqual(preview.WEBDRIVER_VERSION, cargo["package"]["version"])
        self.assertEqual(preview.WEBDRIVER_NAME, f"{preview.WEBDRIVER_DRIVER}.exe")
        project = tomllib.loads((preview.ROOT / "pyproject.toml").read_text(encoding="utf-8"))
        rune_pins = project["dependency-groups"]["rune"]
        self.assertFalse(
            any(
                requirement.partition("==")[0].strip().casefold()
                in {"playwright", "patchright"}
                for requirement in rune_pins
            )
        )

    def test_build_and_preview_refuse_python_playwright_pins(self) -> None:
        path = self.root / "pyproject.toml"
        original = path.read_text(encoding="utf-8")
        # Keep every real Rune dependency in the fixture, including the QR codecs.
        self.assertIn("rune", tomllib.loads(original)["dependency-groups"])
        for dependency in ("playwright==1.66.0", "patchright==1.62.3"):
            with self.subTest(dependency=dependency):
                path.write_text(
                    original.replace("rune = [", f'rune = ["{dependency}", ', 1),
                    encoding="utf-8",
                )
                with self.assertRaisesRegex(ValueError, "without Playwright"):
                    builder._system_pins(self.root)
                with self.assertRaisesRegex(ValueError, "unexpected Playwright dependency"):
                    preview.check(self.root)
        path.write_text(original, encoding="utf-8")

    def test_prepare_only_selects_existing_system_entrypoint_in_isolated_environment(self) -> None:
        with patch.dict(
            "os.environ",
            {
                "SYSTEMROOT": str(self.root / "windows"),
                "LOCALAPPDATA": "must-not-inherit",
                "PEAKS_BRIDGE_TARGET": "electron",
                "PLAYWRIGHT_NODEJS_PATH": "must-not-inherit",
            },
        ):
            env = builder._selected_env(self.root)
        self.assertEqual(env["PEAKS_BRIDGE_TARGET"], "rune")
        self.assertNotIn("PLAYWRIGHT_NODEJS_PATH", env)
        self.assertEqual(Path(env["LOCALAPPDATA"]), self.root / "localappdata")

    def test_check_is_read_only_and_staging_preserves_resource_layout(self) -> None:
        self.assertEqual(len(preview.check(self.root)), 5)
        self.assertFalse(self.destination.exists())
        folder = preview.stage(self.root)
        files = {
            path.relative_to(folder).as_posix() for path in folder.rglob("*") if path.is_file()
        }
        self.assertEqual(
            files,
            {
                "PeaksRunePreview.exe",
                "resources/brand/peaks-mark.png",
                "resources/brand/peaks-mark.ico",
                "resources/backend/PeaksBridge.exe",
                "resources/backend/_internal/peaks-webdriver.exe",
                "resources/runtime-manifest.json",
            },
        )
        with self.assertRaises(FileExistsError):
            preview.stage(self.root)
        self.assertEqual((self.root / "release/electron/Peaks.exe").read_bytes(), b"fixture")

    def test_incomplete_copy_is_not_a_preview(self) -> None:
        with (
            patch.object(shutil, "copyfile", side_effect=OSError("test")),
            self.assertRaises(OSError),
        ):
            preview.stage(self.root)
        self.assertFalse(self.destination.exists())
        self.assertEqual([p.name for p in (self.root / "release").iterdir()], ["electron"])

    def test_electron_resources_cannot_enter_rune(self) -> None:
        path = self.root / "package.json"
        package = json.loads(path.read_text(encoding="utf-8"))
        package["build"]["extraResources"].append({"from": ".", "to": ".."})
        path.write_text(json.dumps(package), encoding="utf-8")
        folder = preview.stage(self.root)
        self.assertFalse((folder / "resources/patchright-browsers").exists())
        self.assertFalse((folder / "resources/unrelated.txt").exists())

    def test_manifest_cannot_select_an_interpreter_or_foreign_platform(self) -> None:
        for key, value in [
            ("backend", "../../python.exe"),
            ("platform", "darwin"),
            ("machine", "x86"),
        ]:
            with self.subTest(key=key):
                original = self.metadata[key]
                self.metadata[key] = value
                self.write_manifest()
                with self.assertRaisesRegex(ValueError, "Windows x64"):
                    preview.check(self.root)
                self.metadata[key] = original

    def test_driver_and_manifest_schema_must_match(self) -> None:
        browser = self.metadata["browser"]
        assert isinstance(browser, dict)
        original = dict(browser)
        for key, value in [
            ("mode", "bundled"),
            ("driver", "playwright"),
            ("driverVersion", "1.0"),
        ]:
            with self.subTest(key=key):
                browser[key] = value
                self.write_manifest()
                with self.assertRaisesRegex(ValueError, "Rust browser helper"):
                    preview.check(self.root)
                browser.clear()
                browser.update(original)
        self.metadata["browser"] = {**original, "playwrightVersion": "1.66.0"}
        self.write_manifest()
        with self.assertRaisesRegex(ValueError, "Rust browser helper"):
            preview.check(self.root)

    def test_no_owner_links_headless_shell_or_stale_browser(self) -> None:
        for name in [
            ".local-browsers",
            "chromium-100",
            "chromium_headless_shell-101",
            "patchright",
            "playwright",
            "playwright-1.66.0.dist-info",
            "node.exe",
        ]:
            with self.subTest(name=name):
                extra = self.backend / "_internal" / name
                if name.endswith((".exe", ".dist-info")):
                    extra.write_bytes(b"legacy")
                else:
                    extra.mkdir()
                with self.assertRaisesRegex(ValueError, "bundled browser"):
                    preview.check(self.root)
                if extra.is_dir():
                    extra.rmdir()
                else:
                    extra.unlink()

    def test_missing_helper_is_a_blocker(self) -> None:
        self.helper.unlink()
        with self.assertRaisesRegex(ValueError, "peaks-webdriver.exe"):
            preview.stage(self.root)
        self.assertFalse(self.destination.exists())

    def test_refuse_nested_junction_before_copying(self) -> None:
        junction = self.helper
        with (
            patch.object(Path, "is_junction", new=lambda path: path == junction),
            self.assertRaisesRegex(ValueError, "junctions"),
        ):
            preview.stage(self.root)
        self.assertFalse(self.destination.exists())


if __name__ == "__main__":
    unittest.main()

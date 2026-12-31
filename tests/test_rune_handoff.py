
"""Pure read-only preflight with pseudo-PEs/metadata only. No signing or execution."""
from __future__ import annotations

import base64
import hashlib
import json
import shutil
import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import yaml

from scripts import verify_rune_handoff as handoff


def executable(machine=0x8664, magic=0x20B):
    data = bytearray(128)
    data[:2] = b"MZ"
    struct.pack_into("<I", data, 60, 64)
    data[64:68] = b"PE\0\0"
    struct.pack_into("<H", data, 68, machine)
    struct.pack_into("<H", data, 88, magic)
    return bytes(data)


class TestPreflight(unittest.TestCase):
    def setUp(self):
        fixture = tempfile.TemporaryDirectory()
        self.addCleanup(fixture.cleanup)
        self.root = Path(fixture.name).resolve(strict=True)
        shutil.copyfile(handoff.ROOT/"pyproject.toml",self.root/"pyproject.toml")
        self.lab = self.root/"qa"
        self.stage = self.lab/"win-unpacked"
        self.artifacts = self.lab/"artifacts"
        self.launcher = self.file("Peaks.exe", executable())
        self.backend = self.file("resources/backend/PeaksBridge.exe", executable()+b"different")
        self.file("resources/backend/_internal/base_library.zip",b"fixture base library")
        self.file("resources/backend/_internal/peaks-webdriver.exe",executable())
        self.file("resources/brand/peaks-mark.ico",b"fixture logo")
        self.file("resources/brand/peaks-mark.png",b"fixture logo")
        self.file("resources/runtime-manifest.json",json.dumps({
            "platform":"win32","machine":"AMD64","backend":"backend/PeaksBridge.exe",
            "browser":{"mode":"system","driver":"peaks-webdriver","driverVersion":"0.1.0"},
        }).encode())
        self.artifacts.mkdir()
        # NSIS bootstrap itself may be x86. Its contents are only used as bytes.
        self.installer = self.artifacts/"Peaks Setup 0.7.7.exe"
        self.installer.write_bytes(executable(0x14C,0x10B))
        self.blockmap = self.artifacts/(self.installer.name+".blockmap")
        self.blockmap.write_bytes(b"fixture nonempty blockmap")
        checksum = base64.b64encode(hashlib.sha512(self.installer.read_bytes()).digest()).decode()
        self.metadata = {"version":"0.7.7","path":self.installer.name,"sha512":checksum,"files":[
            {"url":self.installer.name,"size":self.installer.stat().st_size,"sha512":checksum},
        ]}
        self.write_meta()
        self.checksum = handoff.sha(self.launcher)

    def file(self, name, data):
        file = self.stage/name
        file.parent.mkdir(parents=True,exist_ok=True)
        file.write_bytes(data)
        return file

    def write_meta(self):
        (self.artifacts/"latest.yml").write_text(yaml.safe_dump(self.metadata),encoding="utf-8")

    def verify(self, old="0.7.6", new="0.7.7", digest=None):
        return handoff.preflight(self.root,self.lab,old,new,digest or self.checksum)

    def test_native_stage_and_electron_metadata_are_hashed_without_writing(self):
        before = set(self.lab.rglob("*"))
        result = self.verify()
        self.assertEqual(self.verify(),result)
        self.assertFalse(result["authenticode_verified"])
        self.assertFalse(result["rollback_verified"])
        self.assertFalse(result["installer_payload_verified"])
        self.assertFalse(result["blockmap_format_verified"])
        self.assertEqual(result["installed_files"]["Peaks.exe"],self.checksum)
        self.assertEqual(result["release_files"][self.installer.name],handoff.sha(self.installer))
        self.assertEqual(before,set(self.lab.rglob("*")))

    def test_refuse_bundled_browser(self):
        for name in ("resources/patchright-browsers/NOTICE", "resources/bin/Chrome.exe",
                     "resources/backend/_internal/patchright/driver/node.exe",
                     "resources/backend/_internal/playwright/driver/node.exe"):
            file = self.file(name, b"legacy")
            with self.assertRaisesRegex(ValueError, "bundled browser"):
                self.verify()
            file.unlink()

    def test_explicit_common_runtime_keeps_the_legacy_patchright_driver(self):
        # Existing system-browser candidate check remains separate. Only the
        # explicit ordinary bundled-common contract accepts the legacy runtime.
        (self.stage/"resources/backend/_internal/peaks-webdriver.exe").unlink()
        self.file("resources/backend/_internal/patchright/driver/node.exe", executable())
        self.file("resources/backend/_internal/patchright/driver/package/browsers.json", json.dumps({
            "browsers": [
                {"name":"chromium", "revision":"1234", "browserVersion":"151.0.7922.34"},
                {"name":"ffmpeg", "revision":"1011"},
            ],
        }).encode())
        browser_paths = (
            "chromium-1234/INSTALLATION_COMPLETE", "chromium-1234/chrome-win64/chrome.exe",
            "chromium-1234/chrome-win64/ABOUT", "ffmpeg-1011/INSTALLATION_COMPLETE",
            "ffmpeg-1011/ffmpeg-win64.exe", "ffmpeg-1011/COPYING.LGPLv2.1",
        )
        for path in browser_paths:
            self.file("resources/patchright-browsers/" + path, b"fixture")
        self.file("resources/runtime-manifest.json", json.dumps({
            "platform":"win32","machine":"AMD64","backend":"backend/PeaksBridge.exe",
            "browser": {"patchrightVersion":"1.62.3", "revision":"1234", "browserVersion":"151.0.7922.34", "ffmpegRevision":"1011"},
        }).encode())
        for name in ("peaks-mark.ico", "peaks-mark.png"):
            source = self.root/"src/renderer/assets"/name
            source.parent.mkdir(parents=True, exist_ok=True)
            source.write_bytes(b"fixture logo")
        result = handoff.preflight(self.root,self.lab,"0.7.6","0.7.7",self.checksum,bundled_common=True)
        self.assertEqual(result["runtime_profile"], "bundled-common")
        self.assertEqual(result["installed_files"]["Peaks.exe"], self.checksum)
        self.assertFalse(result["installer_payload_verified"])
        with self.assertRaises((ValueError, FileNotFoundError)):
            self.verify()
        (self.stage/"resources/patchright-browsers/chromium-1234/INSTALLATION_COMPLETE").unlink()
        with self.assertRaisesRegex(ValueError, "missing pinned browser"):
            handoff.preflight(self.root,self.lab,"0.7.6","0.7.7",self.checksum,bundled_common=True)

    def test_refuse_electron_and_preview_binary(self):
        for name in ("resources/APP.ASAR", "PeaksRunePreview.exe", "resources/app-update.yml", "electron.exe"):
            file=self.file(name,b"legacy")
            with self.assertRaisesRegex(ValueError,"Electron"):
                self.verify()
            file.unlink()

    def test_refuse_qa_binaries_and_reserved_labs_in_native_stage(self):
        for name in (
            "resources/tools/Peaks-Rune.exe",
            "resources/tools/Peaks-Rune-Packaged-Reader-Smoke.exe",
            "resources/tools/Peaks-Rune-Packaged-Demo-Archive-Smoke.exe",
            "resources/tools/Peaks-Rune-Dev-Reader.exe",
            "resources/tools/dev_reader_supervisor.py",
            "resources/tools/B7-SyntheticVault.wsb",
        ):
            with self.subTest(name=name):
                file = self.file(name, b"QA fixture")
                with self.assertRaisesRegex(ValueError, "reserved Rune QA"):
                    self.verify()
                file.unlink()
        for name in ("preview-poster-lab", "b7-sandbox-vault-test"):
            directory = self.stage / "resources" / name
            directory.mkdir()
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "reserved Rune QA"):
                self.verify()
            directory.rmdir()

    def test_refuse_mutated_or_wrong_architecture_launcher(self):
        with self.assertRaisesRegex(ValueError,"trusted"):
            self.verify(digest="0"*64)
        self.launcher.write_bytes(executable(0x14C,0x10B))
        with self.assertRaisesRegex(ValueError,"PE32"):
            self.verify(digest=handoff.sha(self.launcher))

    def test_refuse_unsafe_paths_and_old_or_unstable_versions(self):
        for old,new in (("0.7.7","0.7.7"),("0.8.0","0.7.7"),("0.7.6","0.7.7-rc.1"),("0.07.6","0.7.7")):
            with self.assertRaises(ValueError):
                self.verify(old=old,new=new)
        for outside in ("../../peaks","..","win-unpacked/stage","x:y"):
            with self.assertRaisesRegex(ValueError,"named release lab"):
                handoff.workspace(outside)

    def test_refuse_changed_installer_and_missing_blockmap(self):
        old = self.installer.read_bytes()
        self.installer.write_bytes(old[::-1])
        with self.assertRaisesRegex(ValueError,"checksum"):
            self.verify()
        self.installer.write_bytes(old)
        self.blockmap.unlink()
        with self.assertRaisesRegex(ValueError,"blockmap"):
            self.verify()

    def test_refuse_redirected_and_missing_runtime_artifact(self):
        with patch.object(Path,"is_junction",new=lambda path:path==self.backend.parent), self.assertRaisesRegex(ValueError,"junction"):
            self.verify()
        self.backend.unlink()
        with self.assertRaisesRegex(ValueError,"frozen worker"):
            self.verify()


if __name__=="__main__":
    unittest.main()

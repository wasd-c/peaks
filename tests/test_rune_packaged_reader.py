"""Pure and byte-fixture tests for packaged Reader preflight; never spawn it."""
import hashlib
import json
import os
import tempfile
import unittest
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path

PATH = Path(__file__).resolve().parents[1] / "native/rune/qa/check-packaged-reader.py"
SPEC = spec_from_file_location("peaks_packaged_reader_guard", PATH)
GUARD = module_from_spec(SPEC)
SPEC.loader.exec_module(GUARD)


class Protocol(unittest.TestCase):
    def test_only_two_ordered_empty_reads_cross(self):
        for step, command in enumerate(("state", "locked_riot_status")):
            GUARD.request(json.dumps({"id": step + 1, "command": command, "payload": {}}).encode(), step)
        for data, step in (
            (b'{"id":1,"command":"account_activity","payload":{}}', 0),
            (b'{"id":1,"command":"state","payload":{"accountId":"fixture"}}', 0),
            (b'{"id":1,"command":"state","payload":{},"id":2}', 0),
            (b'{"id":true,"command":"state","payload":{}}', 0),
            (b'{"id":2,"command":"state","payload":{}}', 1),
        ):
            with self.assertRaises(ValueError):
                GUARD.request(data, step)

    def test_refuses_unlocked_nonempty_and_launching_replies(self):
        locked = {"locked": True, "hasPasscode": True, "pinMode": "unlock", "gameDetected": False,
                      "activeAccountId": None, "accounts": [], "followed": [], "searchHistory": [], "currentMatch": {},
                      "settings": {"streamerMode": False}}
        active = {"sessionState": "active", "runningGames": [], "gameLaunchPending": False}
        for key, value in (("locked", False), ("accounts", [{}]), ("currentMatch", {"id": "test"}),
                           ("activeAccountId", "test"), ("settings", {"streamerMode": True})):
            with self.assertRaises(ValueError):
                GUARD.response(json.dumps({"id": 1, "result": dict(locked, **{key: value})}).encode(), 0)
        for override in ({"gameLaunchPending": True}, {"runningGames": ["test"]}, {"sessionState": "signed_out"}):
            with self.assertRaises(ValueError):
                GUARD.response(json.dumps({"id": 2, "result": dict(active, **override)}).encode(), 1)
        for step, expected in enumerate((locked, active)):
            GUARD.response(json.dumps({"id": step + 1, "result": expected}).encode(), step)


@unittest.skipUnless(os.name == "nt", "Windows filesystem rules")
class Evidence(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="peaks-reader-guard-test-")
        self.addCleanup(self.temp.cleanup)
        self.stage = Path(self.temp.name) / ("qa-" + "0" * 32)
        self.resources = self.stage / "resources"
        self.worker = self.resources / "backend/PeaksBridge.exe"
        base = self.resources / "backend/_internal/base_library.zip"
        base.parent.mkdir(parents=True)
        self.browser = self.resources / "patchright-browsers"
        self.browser.mkdir()
        self.worker.write_bytes(b"fixture only, never executed")
        base.write_bytes(b"fixture archive")
        self.proof = {"check": "locked_snapshot_and_status", "stage": self.stage.name,
                          "native_sha256": GUARD.BASELINE, "dependencies": {"pyinstaller": "fixture-pin"},
                          "sources": dict.fromkeys(["packaging/PeaksBridge.spec", "packaging/electron_bridge_entrypoint.py", "pyproject.toml", "src/peaks/bridge.py"], "0" * 64),
                          "packaged_files": {"backend/PeaksBridge.exe": GUARD.sha(self.worker),
                                          "backend/_internal/base_library.zip": GUARD.sha(base)},
                          "profile_files": 0, "browser_resources": 0}
        self.pin = self.write_proof()

    def write_proof(self):
        text = json.dumps(self.proof).encode()
        (self.stage / "verification.json").write_bytes(text)
        return hashlib.sha256(text).hexdigest()

    def test_accepts_exact_prior_freeze_metadata_and_plain_tree(self):
        self.assertEqual(GUARD.attestation(self.stage, self.pin), (self.resources, GUARD.sha(self.worker), 2))

    def test_refuses_manifest_changes_even_with_readable_existing_tree(self):
        self.proof["profile_files"] = 1
        changed_pin = self.write_proof()
        for pin in (self.pin, changed_pin):
            with self.assertRaises(ValueError):
                GUARD.attestation(self.stage, pin)

    def test_refuses_payload_changes_or_extra_files(self):
        self.worker.write_bytes(b"changed")
        with self.assertRaises(ValueError):
            GUARD.attestation(self.stage, self.pin)
        self.worker.write_bytes(b"fixture only, never executed")
        (self.worker.parent / "unattested.dll").write_bytes(b"new")
        with self.assertRaises(ValueError):
            GUARD.attestation(self.stage, self.pin)

    def test_refuses_browser_payload_and_hardlinked_exe(self):
        change = self.browser / "browser-dummy"
        change.write_bytes(b"unwanted")
        with self.assertRaises(ValueError):
            GUARD.attestation(self.stage, self.pin)
        change.unlink()
        alias = self.stage / "hardlink"
        try:
            os.link(self.worker, alias)
        except OSError:
            self.skipTest("hard links unavailable in test filesystem")
        with self.assertRaises(ValueError):
            GUARD.attestation(self.stage, self.pin)


if __name__ == "__main__":
    unittest.main()

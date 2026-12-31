"""B7 accessibility setting parity, exact source and in-memory repository."""
from pathlib import Path
import sqlite3
import sys
import unittest

root = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(root / "src"))
from peaks.adapters.persistence.database import Database
from peaks.bridge import Bridge, _allowed_during_connection, _execute_bridge_request


class ReduceMotionContractTests(unittest.TestCase):
    def setUp(self):
        self.db = Database(":memory:")
        self.addCleanup(self.db.close)
        self.bridge = Bridge.__new__(Bridge)  # No constructor, vault, account, or sidecar.
        self.bridge.demo = False
        self.bridge._locked = False
        self.bridge._pin_mode = "unlock"
        self.bridge._pending_pin = ""
        self.bridge._repository = self.db
        self.bridge.accounts = []
        self.bridge.followed = []
        self.bridge.history = []
        self.bridge.settings = {"streamerMode": False, "reduceMotion": False,
                                "autoLockMinutes": 15, "favoriteGame": "VALORANT"}

    def send(self, value):
        return _execute_bridge_request(self.bridge, {
            "id": 9, "command": "settings", "payload": {"reduceMotion": value}
        })

    def test_exact_bool_round_trips_and_reloads_without_changing_other_fields(self):
        original = self.db.get_settings()
        for value in (True, False):
            with self.subTest(value=value):
                ack = self.send(value)
                self.assertEqual(ack["id"], 9)
                self.assertIs(ack["result"]["settings"]["reduceMotion"], value)
                self.assertEqual(ack["result"]["settings"]["autoLockMinutes"], 15)
                self.assertEqual(ack["result"]["settings"]["favoriteGame"], "VALORANT")
                self.assertIs(self.db.get_settings().reduce_motion, value)
                self.assertEqual(self.db.get_settings().lock_timeout_seconds, original.lock_timeout_seconds)

    def test_invalid_or_locked_settings_are_not_persisted(self):
        for invalid in ("true", 1, None, [], {}):
            with self.subTest(invalid=invalid):
                self.assertEqual(self.send(invalid)["errorType"], "ValueError")
                self.assertIs(self.db.get_settings().reduce_motion, False)
        self.bridge._locked = True
        self.assertEqual(self.send(True)["errorType"], "PermissionError")
        self.assertIs(self.db.get_settings().reduce_motion, False)
        self.assertFalse(_allowed_during_connection(
            "settings", {"payload": {"reduceMotion": True}}, "import_session"
        ))

    def test_fake_repository_failure_preserves_both_stored_and_presented_preference(self):
        changes = []

        def refused(update):
            changes.append(update)
            raise sqlite3.OperationalError("synthetic refused write")

        self.db.update_setting = refused
        ack = self.send(True)
        self.assertNotIn("result", ack)
        self.assertEqual(changes, [{"reduce_motion": True}])
        self.assertIs(self.bridge.settings["reduceMotion"], False)
        self.assertIs(self.db.get_settings().reduce_motion, False)

    def test_missing_repository_ack_does_not_prove_persistence(self):
        self.bridge._repository = None
        self.assertIs(self.send(True)["result"]["settings"]["reduceMotion"], True)
        self.assertIs(self.db.get_settings().reduce_motion, False)


if __name__ == "__main__":
    unittest.main()

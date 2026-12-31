"""Synthetic streams only. No path, profile, process or OS integration."""
import json
import unittest
from importlib.util import module_from_spec, spec_from_file_location
from io import BytesIO
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

HERE = Path(__file__).resolve().parents[1] / "native/rune/qa"
SPEC = spec_from_file_location("peaks_demo_archive_supervisor", HERE / "check-packaged-demo-archive.py")
QA = module_from_spec(SPEC)
SPEC.loader.exec_module(QA)
IDENTITY = QA.load_leaf("peaks_demo_identity_test", "demo-reader-identity.py")


def line(envelope):
    return json.dumps(envelope, ensure_ascii=True).encode("ascii") + b"\n"


def envelope(id_, result):
    return line({"id": id_, "result": result})


def request(id_, command, **payload):
    return line({"id": id_, "command": command, "payload": payload})


def snapshot():
    return envelope(1, {"locked": False, "hasPasscode": True, "pinMode": "unlock",
        "settings": {"streamerMode": False}, "activeAccountId": QA.ACCOUNT,
        "accounts": [{"owned": True, "id": raw, "riotId": info[0]}
                     for raw, info in IDENTITY._ROSTER.items()]})


def matches(mids=QA.REPORTS[:3]):
    return envelope(2, {"matches": [{"id": name, "game": IDENTITY._REPORTS[name][0]} for name in mids],
                         "ranks": [], "identities": [], "connectionDays": []})


class Relay(unittest.TestCase):
    def setUp(self):
        self.map = IDENTITY.DemoReaderIdentity()
        self.reader, self.bridge = (SimpleNamespace(stdin=BytesIO()) for _ in range(2))

    def outputs(self, stream):
        return [json.loads(raw) for raw in stream.stdin.getvalue().splitlines()]

    def aliases(self):
        return [row["id"] for row in self.outputs(self.reader)[0]["result"]["accounts"]]

    def drive(self, request_line, answers):
        incoming, outgoing = object(), object()

        def feed(queue, deadline):
            if queue is incoming:
                return next(answers)
            return next(request_line)

        with patch.object(QA.base, "line", new=feed):
            QA.read_plan(outgoing, incoming, self.reader, self.bridge, self.map, 0)

    def test_exact_plan_translates_only_the_account_and_masks_entire_roster(self):
        def client():
            yield request(1, "state")
            first = self.aliases()[0]
            yield request(2, "account_activity", accountId=first)
            for i, mid in enumerate(QA.REPORTS, 3):
                yield request(i, "account_match", accountId=first, matchId=mid)

        def replies():
            yield snapshot()
            yield matches()
            for i, mid in enumerate(QA.REPORTS, 3):
                row = {"id": mid, **dict(zip(IDENTITY._REPORT_FIELDS, IDENTITY._REPORTS[mid], strict=True)),
                       "teams": [{"id": "unforwarded-fixture"}]}
                yield envelope(i, row)

        self.drive(client(), replies())
        sent = self.outputs(self.bridge)
        self.assertEqual(len(sent), 6)
        self.assertTrue(all(i["payload"]["accountId"] == QA.ACCOUNT for i in sent[1:]))
        self.assertEqual([x["payload"]["matchId"] for x in sent[2:]], list(QA.REPORTS))
        self.assertNotIn(QA.ACCOUNT.encode(), self.reader.stdin.getvalue())
        self.assertNotIn(b"unforwarded-fixture", self.reader.stdin.getvalue())

    def test_valid_alias_of_a_different_fixture_never_reaches_bridge(self):
        def client():
            yield request(1, "state")
            yield request(2, "account_activity", accountId=self.aliases()[1])

        with self.assertRaises(ValueError):
            self.drive(client(), iter([snapshot()]))
        self.assertEqual([x["command"] for x in self.outputs(self.bridge)], ["state"])

    def test_reversed_archive_response_does_not_trigger_extra_reads(self):
        def client():
            yield request(1, "state")
            yield request(2, "account_activity", accountId=self.aliases()[0])

        with self.assertRaises(ValueError):
            self.drive(client(), iter([snapshot(), matches(tuple(reversed(QA.REPORTS[:3])))]))
        self.assertEqual([x["command"] for x in self.outputs(self.bridge)], ["state", "account_activity"])
        self.assertEqual(len(self.outputs(self.reader)), 1)

    def test_the_first_read_cannot_send_a_pin(self):
        with self.assertRaises(ValueError):
            self.drive(iter([request(1, "pin", invalid_fixture="not-a-code")]), iter([]))
        self.assertEqual(self.bridge.stdin.getvalue(), b"")

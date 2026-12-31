"""Loopback HTTP and temporary synthetic files only; no browser processes."""

from __future__ import annotations

import io
import json
import unittest
from contextlib import closing, redirect_stderr, redirect_stdout
from http import HTTPStatus
from http.client import HTTPConnection
from pathlib import Path
from unittest.mock import patch
from urllib.parse import urlsplit

from scripts import browser_fixture_doctor as doctor


class FixtureDoctorTests(unittest.TestCase):
    def test_outcomes_are_explicitly_synthetic(self) -> None:
        for scenario, expected in (
            (doctor.Scenario.COMPLETE, doctor.Outcome.COMPLETE),
            (doctor.Scenario.CANCEL, doctor.Outcome.CANCELLED),
            (doctor.Scenario.TIMEOUT, doctor.Outcome.TIMEOUT),
            (doctor.Scenario.UNAVAILABLE, doctor.Outcome.UNAVAILABLE),
        ):
            with self.subTest(scenario=scenario):
                report = doctor.run_doctor(doctor.Channel.CHROME, scenario)
                self.assertEqual(report.outcome, expected)
                self.assertEqual(report.transport, "loopback_http_simulation")
                self.assertTrue(report.profile_removed)
                self.assertFalse(report.browser_started)

    def test_fresh_profile_per_channel_and_retry_with_owned_files(self) -> None:
        seen: list[Path] = []

        def fake_probe(plan: doctor.FixturePlan, scenario: doctor.Scenario) -> doctor.Outcome:
            self.assertTrue(plan.profile_dir.is_dir())
            self.assertTrue(plan.profile_dir.name.startswith("peaks-synthetic-browser-"))
            self.assertEqual(list(plan.profile_dir.iterdir()), [])
            self.assertNotIn(plan.profile_dir, seen)
            self.assertNotIn(plan.profile_dir.parent, seen)
            seen.append(plan.profile_dir)
            cache = plan.profile_dir / "Synthetic Cache"
            cache.mkdir()
            (cache / "fixture.txt").write_text(plan.channel.value, encoding="utf-8")
            self.assertEqual(urlsplit(plan.url).hostname, doctor.LOOPBACK)
            self.assertEqual(urlsplit(plan.url).port, plan.port)
            return doctor.Outcome.CANCELLED

        for channel in (doctor.Channel.EDGE, doctor.Channel.CHROME, doctor.Channel.EDGE):
            report = doctor.run_doctor(channel, doctor.Scenario.CANCEL, probe=fake_probe)
            self.assertEqual(report.channel, channel)
            self.assertTrue(report.profile_removed)
            self.assertFalse(seen[-1].exists())
        self.assertEqual(len(seen), 3)

    def test_cleanup_even_if_transport_raises(self) -> None:
        plan_seen: list[doctor.FixturePlan] = []

        def transport_error(plan: doctor.FixturePlan, scenario: doctor.Scenario) -> doctor.Outcome:
            plan_seen.append(plan)
            (plan.profile_dir / "owned-fixture.txt").touch()
            raise TimeoutError("unexpected actual transport timeout")

        with self.assertRaisesRegex(TimeoutError, "unexpected actual transport timeout"):
            doctor.run_doctor(doctor.Channel.CHROME, doctor.Scenario.TIMEOUT, probe=transport_error)
        self.assertFalse(plan_seen[0].profile_dir.exists())
        with (
            closing(HTTPConnection(doctor.LOOPBACK, plan_seen[0].port, timeout=0.25)) as client,
            self.assertRaises(OSError),
        ):
            client.connect()

    def test_fixture_remains_local_and_forgets_prior_handoff(self) -> None:
        headers = {"Content-Type": "application/x-www-form-urlencoded"}
        # A numeric IPv4 listener must not need a reverse DNS name.
        with patch("socket.getfqdn", side_effect=AssertionError("unexpected reverse DNS")):
            with (
                doctor.loopback_fixture() as port,
                closing(HTTPConnection(doctor.LOOPBACK, port, timeout=1)) as client,
            ):
                client.request("GET", "/done")
                self.assertEqual(client.getresponse().status, HTTPStatus.CONFLICT)
                client.request("GET", "/fixture", headers={"Host": "unexpected.invalid"})
                self.assertEqual(client.getresponse().status, HTTPStatus.BAD_REQUEST)
                client.request(
                    "POST",
                    "/submit",
                    body=doctor.SUBMISSION,
                    headers={**headers, "Origin": "http://unexpected.invalid"},
                )
                self.assertEqual(client.getresponse().status, HTTPStatus.BAD_REQUEST)
                client.request("POST", "/submit", body=b"oversized" * 10, headers=headers)
                self.assertEqual(client.getresponse().status, HTTPStatus.BAD_REQUEST)
                client.request("POST", "/submit", body=doctor.SUBMISSION, headers=headers)
                with client.getresponse() as response:
                    self.assertEqual(response.status, HTTPStatus.SEE_OTHER)
                    self.assertEqual(response.getheader("Location"), "/done")
                    self.assertIsNone(response.getheader("Set-Cookie"))
                client.request("POST", "/submit", body=doctor.SUBMISSION, headers=headers)
                self.assertEqual(client.getresponse().status, HTTPStatus.CONFLICT)
            with (
                doctor.loopback_fixture() as next_port,
                closing(HTTPConnection(doctor.LOOPBACK, next_port, timeout=1)) as next_client,
            ):
                next_client.request("GET", "/done")
                self.assertEqual(next_client.getresponse().status, HTTPStatus.CONFLICT)

    def test_cli_no_paths_and_json_report_does_not_expose_temp_path(self) -> None:
        output = io.StringIO()
        with redirect_stdout(output):
            code = doctor.main(["--channel", "msedge", "--scenario", "cancel"])
        self.assertEqual(code, 0)
        report = json.loads(output.getvalue())
        self.assertEqual(report["channel"], "msedge")
        self.assertTrue(report["profile_removed"])
        self.assertNotIn("profile_dir", report)
        with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            doctor.main(["--channel", "unsupported"])
        with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            doctor.main(["--channel", "chrome", "--profile", "not-an-approved-input"])


if __name__ == "__main__":
    unittest.main()

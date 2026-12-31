"""Exercise the local ChromeDriver adapter against a fake HTTP driver.

The fake driver submits only the existing synthetic fixture form. No browser,
executable, Riot service, user profile, or account is touched by these tests.
"""

from __future__ import annotations

import http.client
import json
from collections.abc import Iterator
from contextlib import closing, contextmanager
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from threading import Thread
from typing import Any
from urllib.parse import urlsplit

import pytest

from peaks.adapters.chromedriver_fixture import ChromeDriverLocalFixture, FixtureDriverError
from scripts.browser_fixture_doctor import LOOPBACK, SUBMISSION, loopback_fixture

VERSION = "159.0.8154.112"
SESSION = "synthetic-session"
BASE = f"/session/{SESSION}"
ELEMENT = "element-6066-11e4-a52e-4f735466cecf"


class FakeDriver(HTTPServer):
    def __init__(self, chrome: Path, profile: Path, case: str) -> None:
        super().__init__((LOOPBACK, 0), FakeHandler)
        self.chrome = chrome
        self.profile = profile
        self.case = case
        self.commands: list[tuple[str, str]] = []
        self.origin = ""
        self.selected = ""
        self.current_url = ""
        self.submitted = False


class FakeHandler(BaseHTTPRequestHandler):
    def log_message(self, format: str, *args: object) -> None:
        pass

    @property
    def driver(self) -> FakeDriver:
        assert isinstance(self.server, FakeDriver)
        return self.server

    def send_value(self, value: Any, status: int = 200) -> None:
        body = json.dumps({"value": value}).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self) -> None:
        driver = self.driver
        driver.commands.append(("GET", self.path))
        if self.path == "/status":
            if driver.case == "bad_reply":
                self.send_response(200)
                self.send_header("Content-Length", "1")
                self.end_headers()
                self.wfile.write(b"{")
                return
            if driver.case == "oversize":
                self.send_value("x" * 262_145)
                return
            self.send_value({"ready": driver.case != "unavailable"})
        elif self.path == BASE + "/title":
            self.send_value(
                "wrong page" if driver.case == "wrong_title" else "Peaks offline fixture"
            )
        elif self.path == BASE + "/url":
            self.send_value(
                "https://out-of-scope.invalid/"
                if driver.case == "wrong_redirect"
                else driver.current_url
            )
        elif self.path == BASE + "/element/body-id/text":
            self.send_value(
                "wrong text" if driver.case == "wrong_text" else "offline fixture completed"
            )
        else:
            self.send_value({}, 404)

    def do_POST(self) -> None:
        driver = self.driver
        driver.commands.append(("POST", self.path))
        length = int(self.headers["Content-Length"])
        body = json.loads(self.rfile.read(length))
        if self.path == "/session":
            assert body == {
                "capabilities": {
                    "alwaysMatch": {
                        "browserName": "chrome",
                        "timeouts": {"implicit": 0, "pageLoad": 5000, "script": 5000},
                        "goog:chromeOptions": {
                            "binary": str(driver.chrome),
                            "args": ["--headless", f"--user-data-dir={driver.profile}"],
                        },
                    }
                }
            }
            if driver.case == "start_failure":
                self.send_value(
                    {"error": "session not created", "message": "never expose this value"}, 500
                )
                return
            self.send_value(
                {
                    "sessionId": "../other-session"
                    if driver.case == "invalid_session"
                    else SESSION,
                    "capabilities": {
                        "browserVersion": "1.0.0.0" if driver.case == "wrong_version" else VERSION,
                        "chrome": {
                            "chromedriverVersion": "1.0.0.0"
                            if driver.case == "wrong_driver"
                            else VERSION + " vendor",
                            "userDataDir": str(
                                driver.profile.parent
                                if driver.case == "wrong_profile"
                                else driver.profile
                            ),
                        },
                    },
                }
            )
        elif self.path == BASE + "/url":
            parsed = urlsplit(body["url"])
            assert parsed.scheme == "http" and parsed.hostname == LOOPBACK and parsed.port
            assert parsed.path == "/fixture" and not parsed.query and not parsed.fragment
            driver.origin = f"http://{LOOPBACK}:{parsed.port}"
            driver.current_url = body["url"]
            if driver.case == "navigation_failure":
                self.send_value({}, 500)
                return
            with closing(http.client.HTTPConnection(LOOPBACK, parsed.port, timeout=1)) as client:
                client.request("GET", "/fixture")
                with client.getresponse() as reply:
                    assert reply.status == 200 and b"Complete synthetic handoff" in reply.read()
            self.send_value(None)
        elif self.path == BASE + "/element":
            assert body["using"] == "css selector" and body["value"] in ("body", "button")
            driver.selected = body["value"]
            self.send_value(
                {
                    ELEMENT: "../../invalid"
                    if driver.case == "wrong_element"
                    else f"{driver.selected}-id"
                }
            )
        elif self.path == BASE + "/element/button-id/click":
            assert driver.selected == "button" and body == {}
            port = urlsplit(driver.origin).port
            assert port
            if driver.case != "false_completion":
                with closing(http.client.HTTPConnection(LOOPBACK, port, timeout=1)) as client:
                    client.request(
                        "POST",
                        "/submit",
                        SUBMISSION,
                        {"Content-Type": "application/x-www-form-urlencoded"},
                    )
                    with client.getresponse() as reply:
                        assert reply.status == 303 and reply.getheader("Location") == "/done"
                        reply.read()
                driver.submitted = True
            driver.current_url = driver.origin + "/done"
            self.send_value(None)
        else:
            self.send_value({}, 404)

    def do_DELETE(self) -> None:
        self.driver.commands.append(("DELETE", self.path))
        assert self.path == BASE
        self.send_value(None, 500 if self.driver.case == "close_failure" else 200)


@contextmanager
def fake_driver(tmp_path: Path, case: str) -> Iterator[tuple[FakeDriver, ChromeDriverLocalFixture]]:
    chrome = tmp_path / "not-a-real-browser.exe"
    profile = tmp_path / "new-profile"
    profile.mkdir()
    with FakeDriver(chrome, profile, case) as driver:
        thread = Thread(target=driver.serve_forever, kwargs={"poll_interval": 0.01}, daemon=True)
        thread.start()
        try:
            yield (
                driver,
                ChromeDriverLocalFixture(
                    driver_port=driver.server_port, chrome=chrome, profile=profile, version=VERSION
                ),
            )
        finally:
            driver.shutdown()
            thread.join(timeout=3)


def test_complete_uses_standard_commands_and_independent_fixture_ack(tmp_path: Path) -> None:
    with fake_driver(tmp_path, "complete") as (driver, session), loopback_fixture() as port:
        session.start()
        session.complete_fixture(port)
        session.close()
        session.close()
        assert driver.submitted
        assert driver.commands == [
            ("GET", "/status"),
            ("POST", "/session"),
            ("POST", BASE + "/url"),
            ("GET", BASE + "/title"),
            ("POST", BASE + "/element"),
            ("POST", BASE + "/element/button-id/click"),
            ("GET", BASE + "/url"),
            ("POST", BASE + "/element"),
            ("GET", BASE + "/element/body-id/text"),
            ("DELETE", BASE),
        ]
        with pytest.raises(FixtureDriverError):
            session.complete_fixture(port)
        with pytest.raises(FixtureDriverError):
            session.start()


@pytest.mark.parametrize("case", ["wrong_version", "wrong_driver", "wrong_profile"])
def test_session_mismatch_is_deleted_and_never_navigates(tmp_path: Path, case: str) -> None:
    with fake_driver(tmp_path, case) as (driver, session), loopback_fixture() as port:
        with pytest.raises(FixtureDriverError, match="mismatch"):
            session.start()
        with pytest.raises(FixtureDriverError):
            session.complete_fixture(port)
        session.close()
        assert driver.commands == [("GET", "/status"), ("POST", "/session"), ("DELETE", BASE)]


@pytest.mark.parametrize(
    "case", ["unavailable", "bad_reply", "oversize", "start_failure", "invalid_session"]
)
def test_start_failure_never_retries_or_uses_untrusted_session(tmp_path: Path, case: str) -> None:
    with fake_driver(tmp_path, case) as (driver, session):
        with pytest.raises(FixtureDriverError) as failed:
            session.start()
        assert "never expose this value" not in str(failed.value)
        with pytest.raises(FixtureDriverError):
            session.start()
        session.close()
        assert driver.commands == (
            [("GET", "/status"), ("POST", "/session")]
            if case in ("start_failure", "invalid_session")
            else [("GET", "/status")]
        )


@pytest.mark.parametrize(
    "case",
    [
        "navigation_failure",
        "wrong_title",
        "wrong_element",
        "wrong_redirect",
        "wrong_text",
        "false_completion",
    ],
)
def test_fixture_failure_is_not_success(tmp_path: Path, case: str) -> None:
    with fake_driver(tmp_path, case) as (driver, session), loopback_fixture() as port:
        session.start()
        with pytest.raises(FixtureDriverError):
            session.complete_fixture(port)
        session.close()
        assert driver.commands[-1] == ("DELETE", BASE)
        assert driver.commands.count(("POST", "/session")) == 1


def test_cancelled_before_navigation_still_closes(tmp_path: Path) -> None:
    with fake_driver(tmp_path, "complete") as (driver, session):
        session.start()
        session.close()
        assert not driver.submitted
        assert driver.commands == [("GET", "/status"), ("POST", "/session"), ("DELETE", BASE)]


def test_cleanup_error_is_reported(tmp_path: Path) -> None:
    with fake_driver(tmp_path, "close_failure") as (_driver, session):
        session.start()
        with pytest.raises(FixtureDriverError, match="cleanup failed"):
            session.close()


def test_reject_invalid_fixture_ports_without_driver_call(tmp_path: Path) -> None:
    with fake_driver(tmp_path, "complete") as (driver, session):
        session.start()
        for port in (0, 65536, -1, True, driver.server_port):
            with pytest.raises(FixtureDriverError, match="invalid fixture port"):
                session.complete_fixture(port)
        assert driver.commands == [("GET", "/status"), ("POST", "/session")]
        session.close()


def test_nonempty_profile_rejected_without_driver_call(tmp_path: Path) -> None:
    with fake_driver(tmp_path, "complete") as (driver, session):
        (driver.profile / "synthetic-existing-entry").write_text("no actual data")
        with pytest.raises(FixtureDriverError, match="empty scratch profile"):
            session.start()
        session.close()
        assert driver.commands == []


def test_handoff_cannot_be_retried_after_failure(tmp_path: Path) -> None:
    with (
        fake_driver(tmp_path, "navigation_failure") as (driver, session),
        loopback_fixture() as port,
    ):
        session.start()
        with pytest.raises(FixtureDriverError):
            session.complete_fixture(port)
        with pytest.raises(FixtureDriverError, match="already attempted"):
            session.complete_fixture(port)
        session.close()
        assert driver.commands.count(("POST", BASE + "/url")) == 1

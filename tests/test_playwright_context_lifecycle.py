"""Verify the shared browser seams with fake drivers; never use browser software."""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from collections.abc import Iterator, Mapping, Sequence
from contextlib import contextmanager
from pathlib import Path
from typing import Any, cast
from unittest.mock import patch

from peaks.adapters import playwright_context
from peaks.adapters.playwright_context import (
    SystemBrowserMissing,
    WebdriverContext,
    WebdriverError,
    _WebdriverClient,
    open_legacy_headed_context,
    open_system_fixture_context,
    open_system_headed_context,
    open_system_headless_context,
    webdriver_path,
)
from peaks.adapters.riot import browser_login


class FixtureDriver:
    def __init__(self, *, fail_launch: bool = False, fail_close: bool = False) -> None:
        self.fail_launch = fail_launch
        self.fail_close = fail_close
        self.chromium = self
        self.profile: Path | None = None
        self.launch_options: dict[str, object] = {}
        self.events: list[str] = []

    @contextmanager
    def factory(self) -> Iterator[FixtureDriver]:
        self.events.append("driver.enter")
        try:
            yield self
        finally:
            assert self.profile is None or self.profile.is_dir()
            self.events.append("driver.exit")

    def launch_persistent_context(self, directory: str, **kwargs: object) -> FixtureDriver:
        self.profile = Path(directory)
        assert self.profile.is_dir() and not list(self.profile.iterdir())
        (self.profile / "fixture-only").write_bytes(b"synthetic browser cache")
        self.launch_options = kwargs
        self.events.append("context.launch")
        if self.fail_launch:
            raise RuntimeError("opaque synthetic driver detail")
        return self

    def close(self) -> None:
        assert self.profile is not None and self.profile.is_dir()
        self.events.append("context.close")
        if self.fail_close:
            raise RuntimeError("opaque synthetic close detail")


class FakeWebdriverClient:
    """In-process stand-in for the helper process used by the system path."""

    def __init__(
        self,
        *,
        fail_launch: bool = False,
        launch_message: str = "browser helper error: launch_failed",
        fail_close: bool = False,
        cookies: Sequence[Mapping[str, Any]] = (),
        malformed_cookies: bool = False,
        close_after_navigate: bool = False,
        state_timeout: bool = False,
        command: Sequence[str] = (),
    ) -> None:
        self.command = list(command)
        self.fail_launch = fail_launch
        self.launch_message = launch_message
        self.fail_close = fail_close
        self.cookies_value = list(cookies)
        self.malformed_cookies = malformed_cookies
        self.close_after_navigate = close_after_navigate
        self.state_timeout = state_timeout
        self.calls: list[tuple[str, dict[str, Any], float]] = []
        self.profile: Path | None = None
        self.url = "https://account.riotgames.com/"
        self.title = "Riot Account"
        self.closed = False
        self.close_calls = 0
        self.added_cookies: list[Mapping[str, Any]] = []
        self._stopped = False

    @property
    def stopped(self) -> bool:
        return self._stopped

    def request(
        self,
        command: str,
        params: Mapping[str, Any] | None = None,
        *,
        timeout: float,
    ) -> dict[str, Any]:
        captured = dict(params or {})
        self.calls.append((command, captured, timeout))
        if command == "launch":
            profile = Path(str(captured["profile_dir"]))
            assert profile.is_dir() and not list(profile.iterdir())
            self.profile = profile
            (profile / "fixture-only").write_bytes(b"synthetic browser cache")
            if self.fail_launch:
                raise WebdriverError(self.launch_message, code="launch_failed")
            if captured.get("start_origin") and self.close_after_navigate:
                self.closed = True
            return {
                "channel": captured["channel"],
                "headless": captured["headless"],
                "start_origin": captured.get("start_origin"),
            }
        if command == "state":
            if self.state_timeout:
                raise WebdriverError("browser helper timed out", code="timeout")
            if self.closed:
                return {"open": False, "url": "", "title": ""}
            return {"open": True, "url": self.url, "title": self.title}
        if command == "navigate":
            self.url = str(captured["url"])
            if self.close_after_navigate:
                self.closed = True
            return {"url": self.url}
        if command == "add_cookies":
            self.added_cookies = list(captured["cookies"])
            return {"added": len(self.added_cookies)}
        if command == "cookies":
            if self.malformed_cookies:
                return {"cookies": [{"name": "only"}]}
            return {"cookies": self.cookies_value}
        if command == "wait":
            return {"open": not self.closed}
        if command == "set_content":
            return {"url": self.url, "title": self.title}
        if command == "title":
            return {"title": self.title}
        if command == "new_page":
            return {"url": "about:blank", "title": ""}
        if command == "close":
            self.close_calls += 1
            if self.fail_close:
                raise WebdriverError("browser helper error: internal_error", code="internal_error")
            self.closed = True
            return {"closed": True}
        raise AssertionError(f"unexpected command: {command}")

    def stop(self) -> None:
        self._stopped = True


HELPER_SCRIPT = """\
import json
import sys

mode = sys.argv[1]
while True:
    line = sys.stdin.readline()
    if not line:
        break
    request = json.loads(line)
    rid = request["id"]
    if mode == "ok":
        print(json.dumps({"id": rid, "ok": True, "result": {"value": "ok"}}), flush=True)
    elif mode == "bool_id":
        print(json.dumps({"id": True, "ok": True, "result": {}}), flush=True)
    elif mode == "non_json":
        print("not json", flush=True)
    elif mode == "wrong_id":
        print(json.dumps({"id": rid + 10, "ok": True, "result": {}}), flush=True)
    elif mode == "bad_result":
        print(json.dumps({"id": rid, "ok": True, "result": ["not", "a", "dict"]}), flush=True)
    elif mode == "unknown_error":
        print(json.dumps({"id": rid, "ok": False, "error": "surprise"}), flush=True)
    elif mode == "browser_closed":
        print(json.dumps({"id": rid, "ok": False, "error": "browser_closed"}), flush=True)
    elif mode == "silent":
        pass
    elif mode == "stale":
        second = sys.stdin.readline()
        if not second:
            break
        second_id = json.loads(second)["id"]
        print(json.dumps({"id": rid, "ok": True, "result": {"stale": True}}), flush=True)
        print(json.dumps({"id": second_id, "ok": True, "result": {"fresh": True}}), flush=True)
        break
    elif mode == "exit":
        break
"""


def python_helper_script(mode: str) -> list[str]:
    return [sys.executable, "-I", "-B", "-c", HELPER_SCRIPT, mode]


class PlaywrightContextLifecycleTests(unittest.TestCase):
    def test_application_mode_keeps_headed_launch_and_best_effort_close(self) -> None:
        driver = FixtureDriver(fail_close=True)
        with open_legacy_headed_context(driver.factory, profile_prefix="peaks_test_") as lease:
            self.assertIs(lease.browser_context, driver)
            self.assertEqual(lease.profile_dir, driver.profile)
            self.assertEqual(driver.launch_options, {"headless": False, "no_viewport": True})
        self.assertEqual(
            driver.events, ["driver.enter", "context.launch", "context.close", "driver.exit"]
        )
        self.assertFalse(lease.profile_dir.exists())

    def test_rune_uses_installed_channel_with_transient_profile(self) -> None:
        with (
            tempfile.TemporaryDirectory() as root,
            patch.dict(os.environ, {"ProgramFiles": root}, clear=True),
            patch.object(browser_login, "_system_browser", False),
            patch.object(playwright_context, "_webdriver_command", return_value=["fake-helper"]),
        ):
            browser_login.use_system_browser()
            driver = FixtureDriver()
            with self.assertRaises(browser_login.RiotBrowserUnavailableError):
                browser_login.login_riot_account(playwright_factory=driver.factory)
            self.assertEqual(driver.events, [])
            chrome = FakeWebdriverClient()
            def make_chrome(command: Sequence[str]) -> FakeWebdriverClient:
                chrome.command = list(command)
                return chrome
            with patch.object(
                playwright_context, "_WebdriverClient", make_chrome
            ):
                exe = Path(root) / "Google/Chrome/Application/chrome.exe"
                exe.parent.mkdir(parents=True)
                exe.touch()
                with browser_login._open_window(
                    driver.factory, profile_prefix="peaks_test_"
                ) as lease:
                    launch = chrome.calls[0]
                    self.assertEqual(launch[0], "launch")
                    self.assertEqual(launch[1]["channel"], "chrome")
                    self.assertIs(launch[1]["headless"], False)
                    self.assertIsInstance(lease.browser_context, WebdriverContext)
                    self.assertTrue(lease.profile_dir.name.startswith("peaks_test_"))
                    self.assertTrue(lease.profile_dir.is_dir())
                    self.assertEqual(chrome.command, ["fake-helper"])
                self.assertEqual(driver.events, [])
                self.assertFalse(lease.profile_dir.exists())
                self.assertTrue(chrome.stopped)

            edge = FakeWebdriverClient()
            def make_edge(command: Sequence[str]) -> FakeWebdriverClient:
                edge.command = list(command)
                return edge
            with patch.object(
                playwright_context, "_WebdriverClient", make_edge
            ):
                edge_exe = Path(root) / "Microsoft/Edge/Application/msedge.exe"
                edge_exe.parent.mkdir(parents=True)
                edge_exe.touch()
                with browser_login._open_window(
                    driver.factory, profile_prefix="peaks_test_"
                ) as lease:
                    launch = edge.calls[0]
                    self.assertEqual(launch[1]["channel"], "msedge")
                self.assertFalse(lease.profile_dir.exists())
                self.assertEqual(driver.events, [])

    def test_rune_does_not_retry_after_launch_failure(self) -> None:
        fake = FakeWebdriverClient(
            fail_launch=True,
            launch_message="secret-profile-detail",
        )
        with (
            patch.object(browser_login, "_system_browser", True),
            patch.object(playwright_context, "installed_channel", return_value="msedge"),
            patch.object(playwright_context, "_webdriver_command", return_value=["fake-helper"]),
            patch.object(playwright_context, "_WebdriverClient", lambda command: fake),
            self.assertLogs("peaks.adapters.riot.browser_login", level="WARNING") as logs,
            self.assertRaisesRegex(
                browser_login.RiotBrowserLoginError, "^Riot browser sign-in failed$"
            ),
        ):
            browser_login.login_riot_account(timeout=1, poll_interval=0.01)
        launch_calls = [call for call in fake.calls if call[0] == "launch"]
        self.assertEqual(len(launch_calls), 1)
        self.assertEqual(launch_calls[0][1]["channel"], "msedge")
        self.assertNotIn("secret-profile-detail", " ".join(logs.output))
        self.assertTrue(fake.stopped)
        assert fake.profile is not None
        self.assertFalse(fake.profile.exists())

    def test_system_fixture_only_accepts_named_channels_and_reports_close_failure(self) -> None:
        driver = FixtureDriver(fail_close=True)
        with self.assertRaisesRegex(ValueError, "unsupported system browser fixture channel"):
            open_system_fixture_context(driver.factory, channel="chromium")
        self.assertEqual(driver.events, [])
        with (
            self.assertRaisesRegex(RuntimeError, "opaque synthetic close"),
            open_system_fixture_context(driver.factory, channel="chrome") as lease,
        ):
            self.assertEqual(driver.launch_options["channel"], "chrome")
        self.assertEqual(
            driver.events, ["driver.enter", "context.launch", "context.close", "driver.exit"]
        )
        self.assertFalse(lease.profile_dir.exists())

    def test_system_helper_validation_and_close_failure(self) -> None:
        with patch.object(playwright_context, "_WebdriverClient") as client_class:
            with self.assertRaisesRegex(ValueError, "unsupported system browser channel"):
                open_system_headed_context(None, profile_prefix="peaks_test_", channel="chromium")
            with self.assertRaisesRegex(ValueError, "unsupported system browser fixture channel"):
                open_system_headless_context("chromium")
            client_class.assert_not_called()

        headed = FakeWebdriverClient(fail_close=True)
        with (
            patch.object(playwright_context, "_webdriver_command", return_value=["fake-helper"]),
            patch.object(playwright_context, "_WebdriverClient", lambda command: headed),
            open_system_headed_context(
                None, profile_prefix="peaks_test_", channel="chrome"
            ) as lease,
        ):
            self.assertIsInstance(lease.browser_context, WebdriverContext)
        self.assertEqual(headed.close_calls, 1)
        self.assertTrue(headed.stopped)
        self.assertFalse(lease.profile_dir.exists())

        headless = FakeWebdriverClient(fail_close=True)
        with (
            patch.object(playwright_context, "_webdriver_command", return_value=["fake-helper"]),
            patch.object(playwright_context, "_WebdriverClient", lambda command: headless),
            self.assertRaisesRegex(WebdriverError, "^browser helper error: internal_error$"),
            open_system_headless_context("chrome") as lease,
        ):
            self.assertIsInstance(lease.browser_context, WebdriverContext)
        self.assertEqual(headless.close_calls, 1)
        self.assertTrue(headless.stopped)
        assert headless.profile is not None
        self.assertFalse(headless.profile.exists())

    def test_system_login_uses_helper_cookie_allowlist_and_discards_account_jar(self) -> None:
        cookies: list[dict[str, Any]] = [
            {
                "name": "ssid",
                "value": "session-value",
                "domain": ".riotgames.com",
                "path": "/",
                "secure": True,
                "httpOnly": True,
            },
            {
                "name": "a12l-csrf-prod",
                "value": "csrf-value",
                "domain": "account.riotgames.com",
                "path": "/",
                "secure": True,
            },
            {
                "name": "account-only",
                "value": "discard-me",
                "domain": "account.riotgames.com",
                "path": "/",
            },
        ]
        fake = FakeWebdriverClient(cookies=cookies)
        unused = FixtureDriver()
        with (
            patch.object(browser_login, "_system_browser", True),
            patch.object(playwright_context, "installed_channel", return_value="chrome"),
            patch.object(playwright_context, "_webdriver_command", return_value=["fake-helper"]),
            patch.object(playwright_context, "_WebdriverClient", lambda command: fake),
        ):
            result = browser_login.login_riot_account(
                timeout=1, poll_interval=0.01, playwright_factory=unused.factory
            )
        self.assertIsNotNone(result)
        self.assertEqual(dict(result or {}), {"ssid": "session-value"})
        self.assertEqual(unused.events, [])
        self.assertTrue(fake.stopped)
        assert fake.profile is not None
        self.assertFalse(fake.profile.exists())
        navigate = [call[1] for call in fake.calls if call[0] == "navigate"]
        self.assertEqual(navigate, [])
        self.assertEqual(fake.calls[0][1]["start_origin"], browser_login.RIOT_ACCOUNT_URL)
        self.assertFalse(any(call[0] == "add_cookies" for call in fake.calls))

    def test_system_mfa_login_adds_reusable_cookie_and_keeps_session_in_memory(self) -> None:
        cookies: list[dict[str, Any]] = [
            {
                "name": "ssid",
                "value": "session-value",
                "domain": ".riotgames.com",
                "path": "/",
                "secure": True,
                "httpOnly": True,
            },
            {
                "name": "a12l-csrf-prod",
                "value": "csrf-value",
                "domain": "account.riotgames.com",
                "path": "/",
                "secure": True,
            },
        ]
        fake = FakeWebdriverClient(cookies=cookies)
        unused = FixtureDriver()
        with (
            patch.object(browser_login, "_system_browser", True),
            patch.object(playwright_context, "installed_channel", return_value="chrome"),
            patch.object(playwright_context, "_webdriver_command", return_value=["fake-helper"]),
            patch.object(playwright_context, "_WebdriverClient", lambda command: fake),
        ):
            session = browser_login.login_riot_account_for_mfa(
                reusable_sso_cookies={"ssid": "saved-value"},
                accept_session=lambda candidate: True,
                timeout=1,
                poll_interval=0.01,
                playwright_factory=unused.factory,
            )
        self.assertIsNotNone(session)
        assert session is not None
        self.assertNotIn("start_origin", fake.calls[0][1])
        self.assertEqual([x[0] for x in fake.calls if x[0] in ("navigate", "add_cookies")],
                         ["add_cookies", "navigate"])
        self.assertEqual(session.csrf_token, "csrf-value")
        self.assertEqual(dict(session.sso_cookies), {"ssid": "session-value"})
        self.assertEqual(fake.added_cookies, [
            {"name": "ssid", "value": "saved-value", "url": "https://auth.riotgames.com/"}
        ])
        self.assertEqual(unused.events, [])
        self.assertTrue(fake.stopped)

    def test_manual_login_waits_for_return_without_querying_sign_in_page(self) -> None:
        fake = FakeWebdriverClient()
        fake.url = ""
        with (
            patch.object(browser_login, "_system_browser", True),
            patch.object(playwright_context, "installed_channel", return_value="chrome"),
            patch.object(playwright_context, "_webdriver_command", return_value=["fake-helper"]),
            patch.object(playwright_context, "_WebdriverClient", lambda command: fake),
        ):
            result = browser_login.login_riot_account(
                timeout=1,
                poll_interval=0.01,
                cancelled=lambda: any(call[0] == "state" for call in fake.calls),
            )
        self.assertIsNone(result)
        self.assertEqual([x[0] for x in fake.calls], ["launch", "state", "close"])
        self.assertTrue(fake.stopped)

    def test_manual_login_fails_promptly_on_helper_timeout(self) -> None:
        fake = FakeWebdriverClient(state_timeout=True)
        with (
            patch.object(browser_login, "_system_browser", True),
            patch.object(playwright_context, "installed_channel", return_value="chrome"),
            patch.object(playwright_context, "_webdriver_command", return_value=["fake-helper"]),
            patch.object(playwright_context, "_WebdriverClient", lambda command: fake),
            self.assertRaises(browser_login.RiotBrowserLoginError),
        ):
            browser_login.login_riot_account(timeout=0.1, poll_interval=0.01)
        self.assertEqual([x[0] for x in fake.calls], ["launch", "state", "close"])
        self.assertTrue(fake.stopped)

    def test_system_login_window_close_returns_none(self) -> None:
        fake = FakeWebdriverClient(close_after_navigate=True)
        with (
            patch.object(browser_login, "_system_browser", True),
            patch.object(playwright_context, "installed_channel", return_value="chrome"),
            patch.object(playwright_context, "_webdriver_command", return_value=["fake-helper"]),
            patch.object(playwright_context, "_WebdriverClient", lambda command: fake),
            self.assertLogs("peaks.adapters.riot.browser_login", level="INFO") as logs,
        ):
            result = browser_login.login_riot_account(timeout=1, poll_interval=0.01)
        self.assertIsNone(result)
        self.assertIn("reason=window_closed", " ".join(logs.output))
        self.assertTrue(fake.stopped)
        assert fake.profile is not None
        self.assertFalse(fake.profile.exists())

    def test_webdriver_context_filters_cookies_and_rejects_malformed_responses(self) -> None:
        fake = FakeWebdriverClient(
            cookies=[
                {
                    "name": "ssid",
                    "value": "value",
                    "domain": ".riotgames.com",
                    "path": "/",
                    "secure": True,
                    "httpOnly": True,
                    "unexpected": "drop",
                }
            ]
        )
        context = WebdriverContext(cast(_WebdriverClient, fake))
        self.assertEqual(
            context.cookies([browser_login.RIOT_AUTH_URL]),
            [
                {
                    "name": "ssid",
                    "value": "value",
                    "domain": ".riotgames.com",
                    "path": "/",
                    "secure": True,
                    "httpOnly": True,
                }
            ],
        )
        with self.assertRaises(WebdriverError) as error:
            context.add_cookies([{}] * 129)
        self.assertEqual(error.exception.code, "invalid_cookies")
        self.assertFalse(any(call[0] == "add_cookies" for call in fake.calls))

        malformed = WebdriverContext(
            cast(_WebdriverClient, FakeWebdriverClient(malformed_cookies=True))
        )
        with self.assertRaisesRegex(WebdriverError, "^browser helper protocol error$") as error:
            malformed.cookies([browser_login.RIOT_AUTH_URL])
        self.assertEqual(error.exception.code, "protocol_error")

        timed_out_fake = FakeWebdriverClient(state_timeout=True)
        timed_out = WebdriverContext(cast(_WebdriverClient, timed_out_fake))
        self.assertEqual(timed_out.pages, [])
        self.assertIsNone(timed_out.page_state())
        self.assertEqual(
            len([call for call in timed_out_fake.calls if call[0] == "state"]), 1
        )

    def test_frozen_helper_path_is_fixed_inside_the_bundle(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            executable = Path(root) / "PeaksBridge.exe"
            executable.write_bytes(b"fixture")
            # Windows runners may expose the temporary directory through an 8.3 alias.
            helper = Path(root).resolve(strict=True) / "_internal" / "peaks-webdriver.exe"
            helper.parent.mkdir()
            helper.write_bytes(b"helper")
            with (
                patch.object(sys, "frozen", True, create=True),
                patch.object(sys, "executable", str(executable)),
            ):
                self.assertEqual(webdriver_path(), helper)
            helper.unlink()
            with (
                patch.object(sys, "frozen", True, create=True),
                patch.object(sys, "executable", str(executable)),
                self.assertRaises(SystemBrowserMissing),
            ):
                webdriver_path()

    def test_webdriver_client_frames_responses_strictly(self) -> None:
        for mode, expected_code, expected_message in (
            ("bool_id", "protocol_error", "^browser helper protocol error$"),
            ("non_json", "protocol_error", "^browser helper protocol error$"),
            ("wrong_id", "protocol_error", "^browser helper protocol error$"),
            ("bad_result", "protocol_error", "^browser helper protocol error$"),
            ("unknown_error", "protocol_error", "^browser helper protocol error$"),
            ("browser_closed", "browser_closed", "^browser helper error: browser_closed$"),
            ("exit", "helper_closed", "^browser helper is not running$"),
        ):
            with self.subTest(mode=mode):
                client = _WebdriverClient(python_helper_script(mode))
                try:
                    with self.assertRaisesRegex(WebdriverError, expected_message) as error:
                        client.request("state", {}, timeout=5)
                    self.assertEqual(error.exception.code, expected_code)
                finally:
                    client.stop()
                self.assertTrue(client.stopped)

        client = _WebdriverClient(python_helper_script("ok"))
        try:
            self.assertEqual(client.request("state", {}, timeout=5), {"value": "ok"})
        finally:
            client.stop()

        with self.assertRaisesRegex(WebdriverError, "^browser helper could not start$"):
            _WebdriverClient([str(Path(tempfile.gettempdir()) / "missing-peaks-helper.exe")])

    def test_webdriver_client_timeout_ignores_stale_response(self) -> None:
        client = _WebdriverClient(python_helper_script("stale"))
        try:
            with self.assertRaises(WebdriverError) as error:
                client.request("first", {}, timeout=0.15)
            self.assertEqual(error.exception.code, "timeout")
            self.assertEqual(client.request("second", {}, timeout=5), {"fresh": True})
        finally:
            client.stop()

        silent = _WebdriverClient(python_helper_script("silent"))
        try:
            with self.assertRaises(WebdriverError) as timeout:
                silent.request("state", {}, timeout=0.1)
            self.assertEqual(timeout.exception.code, "timeout")
        finally:
            silent.stop()
        self.assertTrue(silent.stopped)

    def test_existing_login_reports_stable_unavailable_outcome_and_cleans_failed_launch(
        self,
    ) -> None:
        driver = FixtureDriver(fail_launch=True)
        with (
            self.assertLogs("peaks.adapters.riot.browser_login", level="WARNING") as logs,
            self.assertRaisesRegex(
                browser_login.RiotBrowserLoginError, "^Riot browser sign-in failed$"
            ),
        ):
            browser_login.login_riot_account(playwright_factory=driver.factory)
        self.assertNotIn("opaque synthetic", " ".join(logs.output))
        self.assertEqual(driver.events, ["driver.enter", "context.launch", "driver.exit"])
        assert driver.profile is not None
        self.assertFalse(driver.profile.exists())

    def test_existing_account_management_does_not_retry_launch_failure(self) -> None:
        driver = FixtureDriver(fail_launch=True)
        browser = browser_login.RiotAccountBrowser()
        with patch.object(browser_login, "_default_playwright_factory", driver.factory):
            try:
                with self.assertRaisesRegex(browser_login.RiotBrowserLoginError, "^Could not open"):
                    browser.open()
            finally:
                browser.close()
        self.assertEqual(driver.events, ["driver.enter", "context.launch", "driver.exit"])
        self.assertEqual(driver.launch_options, {"headless": False, "no_viewport": True})
        assert driver.profile is not None
        self.assertFalse(driver.profile.exists())


if __name__ == "__main__":
    unittest.main()

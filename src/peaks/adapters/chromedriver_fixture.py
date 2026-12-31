"""Standard ChromeDriver lifecycle for the synthetic local browser fixture only.

This adapter never launches or discovers an executable or a user profile. The
owner diagnostic supplies its attested running driver and new scratch profile.
It offers no generic navigation, script execution, browser session extraction,
credential handling or external authorization. The localhost fixture's page
content and routes are fixed. Browser background traffic is not restricted here.
"""

from __future__ import annotations

import http.client
import json
import re
from pathlib import Path
from typing import Any

_LOOPBACK = "127.0.0.1"
_VERSION = re.compile(r"[0-9]+(?:\.[0-9]+){3}\Z")
_SESSION = re.compile(r"[A-Za-z0-9_-]{1,128}\Z")
_ELEMENT = re.compile(r"[A-Za-z0-9_.-]{1,512}\Z")
_ELEMENT_KEY = "element-6066-11e4-a52e-4f735466cecf"
_MAX_REPLY = 262_144


class FixtureDriverError(RuntimeError):
    """Fixed local-fixture failure; never exposes a raw driver reply."""


def _require(condition: bool, phase: str) -> None:
    if not condition:
        raise FixtureDriverError(phase)


def _valid_port(port: int) -> bool:
    return type(port) is int and 0 < port <= 65535


def _request(
    port: int,
    method: str,
    path: str,
    payload: dict[str, Any] | None = None,
    *,
    timeout: float = 6.0,
) -> tuple[int, Any]:
    # Use direct loopback HTTP; never honor proxy settings or follow redirects.
    _require(_valid_port(port), "invalid driver port")
    connection = http.client.HTTPConnection(_LOOPBACK, port, timeout=timeout)
    try:
        body = json.dumps(payload) if payload is not None else None
        connection.request(method, path, body, {"Content-Type": "application/json"})
        with connection.getresponse() as response:
            raw = response.read(_MAX_REPLY + 1)
            _require(len(raw) <= _MAX_REPLY, "driver reply too large")
            value = json.loads(raw)
            _require(isinstance(value, dict) and "value" in value, "invalid driver reply")
            return response.status, value["value"]
    except (OSError, UnicodeError, ValueError, http.client.HTTPException):
        # Do not include an exception's text or arbitrary server response in logs.
        raise FixtureDriverError("driver transport failure") from None
    finally:
        connection.close()


class ChromeDriverLocalFixture:
    """One fixed local fixture/session. Once started, never retries or switches browser."""

    def __init__(self, *, driver_port: int, chrome: Path, profile: Path, version: str) -> None:
        _require(_valid_port(driver_port), "invalid driver port")
        _require(chrome.is_absolute() and profile.is_absolute(), "expected absolute scratch paths")
        _require(_VERSION.fullmatch(version) is not None, "invalid expected browser version")
        self._port = driver_port
        self._chrome = chrome
        self._profile = profile
        self._version = version
        self._session: str | None = None
        self._started = False
        self._ready = False
        self._closed = False
        self._attempted_fixture = False

    def start(self) -> None:
        _require(not (self._started or self._closed), "fixture driver already started")
        self._started = True
        try:
            _require(
                self._profile.is_dir()
                and self._profile.resolve(strict=True) == self._profile
                and not self._profile.is_symlink()
                and not any(self._profile.iterdir()),
                "expected an existing empty scratch profile",
            )
        except OSError:
            raise FixtureDriverError("scratch profile unavailable") from None
        status, health = _request(self._port, "GET", "/status")
        _require(
            status == 200 and isinstance(health, dict) and health.get("ready") is True,
            "driver unavailable",
        )
        status, result = _request(
            self._port,
            "POST",
            "/session",
            {
                "capabilities": {
                    "alwaysMatch": {
                        "browserName": "chrome",
                        "timeouts": {"implicit": 0, "pageLoad": 5000, "script": 5000},
                        "goog:chromeOptions": {
                            "binary": str(self._chrome),
                            "args": ["--headless", f"--user-data-dir={self._profile}"],
                        },
                    }
                },
            },
            timeout=23,
        )
        _require(status == 200 and isinstance(result, dict), "session startup failed")
        session = result.get("sessionId")
        _require(
            isinstance(session, str) and _SESSION.fullmatch(session) is not None,
            "invalid session identifier",
        )
        # Record the handle before checking capabilities so close() can release
        # a created but mismatched session. Never use it to navigate on mismatch.
        self._session = session
        caps = result.get("capabilities")
        _require(isinstance(caps, dict), "missing session capabilities")
        reported = caps.get("chrome")
        _require(isinstance(reported, dict), "missing Chrome capabilities")
        driver = reported.get("chromedriverVersion")
        profile = reported.get("userDataDir")
        _require(
            caps.get("browserVersion") == self._version
            and isinstance(driver, str)
            and driver.split(" ")[0] == self._version
            and isinstance(profile, str)
            and Path(profile).is_absolute()
            and Path(profile).resolve() == self._profile.resolve(),
            "browser, driver or scratch profile mismatch",
        )
        self._ready = True

    def _base(self) -> str:
        _require(
            self._session is not None and self._ready and not self._closed,
            "local fixture session unavailable",
        )
        return f"/session/{self._session}"

    def _element(self, base: str, selector: str) -> str:
        status, value = _request(
            self._port,
            "POST",
            base + "/element",
            {
                "using": "css selector",
                "value": selector,
            },
        )
        _require(status == 200 and isinstance(value, dict), "local fixture element unavailable")
        identifier = value.get(_ELEMENT_KEY)
        if not isinstance(identifier, str) or _ELEMENT.fullmatch(identifier) is None:
            raise FixtureDriverError("invalid element identifier")
        return identifier

    def complete_fixture(self, fixture_port: int) -> None:
        """Open and complete the existing synthetic loopback fixture, no external URLs."""
        _require(_valid_port(fixture_port) and fixture_port != self._port, "invalid fixture port")
        base = self._base()
        _require(not self._attempted_fixture, "local fixture already attempted")
        self._attempted_fixture = True
        origin = f"http://{_LOOPBACK}:{fixture_port}"
        status, _ = _request(self._port, "POST", base + "/url", {"url": origin + "/fixture"})
        _require(
            status == 200
            and _request(self._port, "GET", base + "/title") == (200, "Peaks offline fixture"),
            "wrong fixture page",
        )
        button = self._element(base, "button")
        _require(
            _request(self._port, "POST", f"{base}/element/{button}/click", {})[0] == 200,
            "synthetic fixture action failed",
        )
        _require(
            _request(self._port, "GET", base + "/url") == (200, origin + "/done"),
            "unexpected fixture redirect",
        )
        body = self._element(base, "body")
        _require(
            _request(self._port, "GET", f"{base}/element/{body}/text")
            == (200, "offline fixture completed"),
            "wrong fixture completion text",
        )
        # Verify the handoff independently against the fixture, not merely the
        # driver's own report. The fixture accepts only its exact synthetic form.
        connection = http.client.HTTPConnection(_LOOPBACK, fixture_port, timeout=3)
        try:
            connection.request("GET", "/done")
            with connection.getresponse() as response:
                _require(
                    response.status == 200 and response.read(64) == b"offline fixture completed",
                    "fixture did not acknowledge completion",
                )
        except (OSError, http.client.HTTPException):
            raise FixtureDriverError("fixture transport failure") from None
        finally:
            connection.close()

    def close(self) -> None:
        """Delete only this session. A close failure is never reported as a successful cleanup."""
        self._closed = True
        self._ready = False
        if self._session is not None:
            status, _ = _request(self._port, "DELETE", f"/session/{self._session}", timeout=4)
            _require(status == 200, "driver session cleanup failed")
            self._session = None

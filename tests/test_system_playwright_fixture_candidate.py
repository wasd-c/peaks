"""Use driver doubles and the internal HTTP fixture only; no browser processes."""

from __future__ import annotations

import unittest
from collections.abc import Callable, Iterator
from contextlib import closing, contextmanager
from http import HTTPStatus
from http.client import HTTPConnection
from importlib.metadata import PackageNotFoundError
from pathlib import Path
from types import SimpleNamespace
from typing import Any
from unittest.mock import patch
from urllib.parse import urlsplit

from scripts import browser_fixture_doctor as local
from scripts import system_playwright_fixture_candidate as candidate

EDGE = local.Channel.EDGE
CHROME = local.Channel.CHROME
EDGE_VERSION = "146.0.0.12"
CHROME_VERSION = "146.0.0.21"
OBSERVED = {EDGE: EDGE_VERSION, CHROME: CHROME_VERSION}
ATTESTED = {EDGE: {EDGE_VERSION}, CHROME: {CHROME_VERSION}}


class FixtureRoute:
    def __init__(self, url: str) -> None:
        self.request = SimpleNamespace(url=url)
        self.result = ""

    def continue_(self) -> None:
        self.result = "continue"

    def abort(self) -> None:
        self.result = "abort"


class FixturePage:
    def __init__(self, owner: FixtureDriver) -> None:
        self.owner = owner
        self.url = ""
        self.body = ""

    def goto(self, url: str, **_kwargs: Any) -> None:
        if self.owner.fail_navigation:
            raise RuntimeError("synthetic navigation error")
        parsed = urlsplit(url)
        assert parsed.hostname == local.LOOPBACK and parsed.path == "/fixture" and parsed.port
        with closing(HTTPConnection(local.LOOPBACK, parsed.port, timeout=1)) as client:
            client.request("GET", parsed.path)
            with client.getresponse() as response:
                assert response.status == HTTPStatus.OK and response.read() == local.FORM
        self.url = url
        self.owner.route_result(url)
        self.owner.route_result(f"http://localhost:{parsed.port}/fixture")
        self.owner.route_result("https://out-of-scope.invalid/")

    def get_by_role(self, role: str, **kwargs: Any) -> FixturePage:
        assert role == "button" and kwargs == {"name": candidate.BUTTON, "exact": True}
        return self

    def click(self, **_kwargs: Any) -> None:
        parsed = urlsplit(self.url)
        with closing(HTTPConnection(local.LOOPBACK, parsed.port, timeout=1)) as client:
            client.request(
                "POST",
                "/submit",
                body=local.SUBMISSION,
                headers={"Content-Type": "application/x-www-form-urlencoded"},
            )
            with client.getresponse() as response:
                assert response.status == HTTPStatus.SEE_OTHER
                assert response.getheader("Location") == "/done"
            client.request("GET", "/done")
            with client.getresponse() as response:
                assert response.status == HTTPStatus.OK
                self.body = response.read().decode("ascii")
        self.url = f"http://{local.LOOPBACK}:{parsed.port}/done"

    def locator(self, name: str) -> FixturePage:
        assert name == "body"
        return self

    def inner_text(self) -> str:
        return self.body


class FixtureDriver:
    def __init__(self, *, fail_launch: bool = False, fail_navigation: bool = False) -> None:
        self.chromium = self
        self.fail_launch = fail_launch
        self.fail_navigation = fail_navigation
        self.launches: list[tuple[Path, dict[str, Any]]] = []
        self.routes: list[str] = []
        self.closed = 0
        self.stopped = 0
        self.route_handler: Callable[[FixtureRoute], None] | None = None

    @contextmanager
    def factory(self) -> Iterator[FixtureDriver]:
        try:
            yield self
        finally:
            self.stopped += 1

    def launch_persistent_context(self, path: str, **kwargs: Any) -> FixtureDriver:
        profile = Path(path)
        assert profile.is_dir() and not list(profile.iterdir())
        assert profile.name.startswith("peaks-system-browser-fixture-")
        (profile / "generated-fixture-cache").write_text("only synthetic", encoding="utf-8")
        self.launches.append((profile, kwargs))
        if self.fail_launch:
            raise RuntimeError("synthetic driver launch failure")
        return self

    def route(self, glob: str, handler: Callable[[FixtureRoute], None]) -> None:
        assert glob == "**/*"
        self.route_handler = handler

    def route_result(self, url: str) -> None:
        assert self.route_handler is not None
        route = FixtureRoute(url)
        self.route_handler(route)
        self.routes.append(route.result)

    def new_page(self) -> FixturePage:
        return FixturePage(self)

    def close(self) -> None:
        self.closed += 1


class SystemPlaywrightFixtureTests(unittest.TestCase):
    def test_exact_attested_version_and_edge_preferred(self) -> None:
        self.assertEqual(candidate.select_system_channel(OBSERVED, ATTESTED), (EDGE, EDGE_VERSION))
        self.assertEqual(
            candidate.select_system_channel({**OBSERVED, EDGE: "146.0.0.99"}, ATTESTED),
            (CHROME, CHROME_VERSION),
        )
        with self.assertRaises(candidate.FixtureUnavailable):
            candidate.select_system_channel(OBSERVED, {})

    def test_fixture_handshake_never_uses_default_profile_or_nonloopback(self) -> None:
        driver = FixtureDriver()
        result = candidate.rehearse_loopback(
            observed_versions=OBSERVED,
            attested_versions=ATTESTED,
            driver_factory=driver.factory,
        )
        self.assertTrue(result.fixture_completed)
        self.assertTrue(result.profile_removed)
        self.assertEqual(result.channel, EDGE)
        self.assertEqual(driver.closed, 1)
        self.assertEqual(driver.stopped, 1)
        self.assertEqual(driver.routes, ["continue", "abort", "abort"])
        profile, kwargs = driver.launches[0]
        self.assertFalse(profile.exists())
        self.assertEqual(
            kwargs,
            {
                "channel": "msedge",
                "headless": True,
                "accept_downloads": False,
                "service_workers": "block",
            },
        )

    def test_absence_or_unauthorized_version_does_not_invoke_driver(self) -> None:
        driver = FixtureDriver()
        with self.assertRaises(candidate.FixtureUnavailable):
            candidate.rehearse_loopback(
                observed_versions=OBSERVED,
                attested_versions={},
                driver_factory=driver.factory,
            )
        self.assertEqual(driver.launches, [])
        self.assertEqual(driver.stopped, 0)

    def test_launch_or_navigation_failure_cleans_profile_and_never_tries_chrome(self) -> None:
        for kwargs, closes in (({"fail_launch": True}, 0), ({"fail_navigation": True}, 1)):
            driver = FixtureDriver(**kwargs)
            with self.subTest(kwargs=kwargs), self.assertRaisesRegex(RuntimeError, "synthetic"):
                candidate.rehearse_loopback(
                    observed_versions=OBSERVED,
                    attested_versions=ATTESTED,
                    driver_factory=driver.factory,
                )
            self.assertEqual(len(driver.launches), 1)
            self.assertFalse(driver.launches[0][0].exists())
            self.assertEqual(driver.launches[0][1]["channel"], "msedge")
            self.assertEqual(driver.stopped, 1)
            self.assertEqual(driver.closed, closes)

    def test_standard_driver_pin_requires_existing_package_before_import(self) -> None:
        for installed in ("0.0.1", PackageNotFoundError()):
            with (
                self.subTest(installed=installed),
                patch.object(candidate, "version", side_effect=[installed]),
                patch(
                    "scripts.system_playwright_fixture_candidate.importlib.import_module"
                ) as loader,
                self.assertRaises(candidate.FixtureUnavailable),
            ):
                candidate.standard_driver()
            loader.assert_not_called()
        manager = object()
        with (
            patch.object(candidate, "version", return_value=candidate.DRIVER_VERSION),
            patch(
                "scripts.system_playwright_fixture_candidate.importlib.import_module",
                return_value=SimpleNamespace(sync_playwright=lambda: manager),
            ) as loader,
        ):
            self.assertIs(candidate.standard_driver(), manager)
        loader.assert_called_once_with("playwright.sync_api")


if __name__ == "__main__":
    unittest.main()

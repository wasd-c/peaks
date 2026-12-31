#!/usr/bin/env python3
"""QA candidate for standard Playwright and a browser already present on Windows.

This module only drives the synthetic loopback fixture. It has no application
entry point, Riot host, credential handling, detection bypass, or browser setup.
Real browser runs also require a lab-level egress restriction: routing page
requests is not a firewall for browser subprocesses.
"""

from __future__ import annotations

import importlib
import re
from collections.abc import Mapping, Set
from contextlib import AbstractContextManager
from dataclasses import dataclass
from importlib.metadata import PackageNotFoundError, version
from os.path import lexists
from typing import Any, cast

from peaks.adapters.playwright_context import PlaywrightFactory, open_system_fixture_context
from scripts.browser_fixture_doctor import DONE, LOOPBACK, Channel, loopback_fixture

DRIVER_VERSION = "1.66.0"
CHANNELS = (Channel.EDGE, Channel.CHROME)
VERSION = re.compile(r"[0-9]+(?:\.[0-9]+){3}\Z")
BUTTON = "Complete synthetic handoff"


class FixtureUnavailable(RuntimeError):
    """No known browser candidate; this code never installs one."""


@dataclass(frozen=True)
class FixtureEvidence:
    channel: Channel
    expected_browser_version: str
    profile_removed: bool
    fixture_completed: bool


def select_system_channel(
    observed_versions: Mapping[Channel, str], attested_versions: Mapping[Channel, Set[str]]
) -> tuple[Channel, str]:
    """Select only from independently observed, exact lab allowlist versions."""
    for channel in CHANNELS:
        found = observed_versions.get(channel, "")
        if VERSION.fullmatch(found) and found in attested_versions.get(channel, set()):
            return channel, found
    raise FixtureUnavailable("no attested system Edge or Chrome for this fixture")


def standard_driver() -> AbstractContextManager[Any]:
    """Load exactly the already-installed official driver; never install/download."""
    try:
        if version("playwright") != DRIVER_VERSION:
            raise FixtureUnavailable("standard Playwright version is not the pinned candidate")
    except PackageNotFoundError as exc:
        raise FixtureUnavailable("standard Playwright is not present in the lab") from exc
    return cast(
        "AbstractContextManager[Any]",
        importlib.import_module("playwright.sync_api").sync_playwright(),
    )


def rehearse_loopback(
    *,
    observed_versions: Mapping[Channel, str],
    attested_versions: Mapping[Channel, Set[str]],
    driver_factory: PlaywrightFactory,
) -> FixtureEvidence:
    """Run one browser/context only. No fallback after starting a transaction."""
    channel, expected = select_system_channel(observed_versions, attested_versions)
    with loopback_fixture() as port:
        origin = f"http://{LOOPBACK}:{port}"
        allowed = {origin + path for path in ("/fixture", "/submit", "/done")}
        with open_system_fixture_context(driver_factory, channel=channel.value) as lease:
            profile = lease.profile_dir
            context = lease.browser_context

            def local_only(route: Any) -> None:
                if route.request.url in allowed:
                    route.continue_()
                else:
                    route.abort()

            context.route("**/*", local_only)
            page = context.new_page()
            page.goto(origin + "/fixture", wait_until="domcontentloaded", timeout=2500)
            page.get_by_role("button", name=BUTTON, exact=True).click(timeout=2500)
            if page.url != origin + "/done" or page.locator("body").inner_text() != DONE.decode(
                "ascii"
            ):
                raise RuntimeError("offline fixture handoff did not complete")
    return FixtureEvidence(
        channel, expected, profile_removed=not lexists(profile), fixture_completed=True
    )

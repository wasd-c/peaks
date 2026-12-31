#!/usr/bin/env python3
"""Exercise a browser handoff fixture with HTTP only. Never starts Edge or Chrome."""

from __future__ import annotations

import argparse
import json
import socket
from collections.abc import Callable, Iterator
from contextlib import closing, contextmanager
from dataclasses import asdict, dataclass
from enum import StrEnum
from http import HTTPStatus
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, HTTPServer
from os.path import lexists
from pathlib import Path
from socketserver import TCPServer
from tempfile import TemporaryDirectory
from threading import Thread
from typing import cast

LOOPBACK = "127.0.0.1"
REQUEST_SECONDS = 1.0
FORM = b"""<!doctype html>
<html lang="en"><meta charset="utf-8"><title>Peaks offline fixture</title>
<form action="/submit" method="post">
<button name="choice" value="fixture-ok">Complete synthetic handoff</button>
</form></html>"""
SUBMISSION = b"choice=fixture-ok"
DONE = b"offline fixture completed"


class Channel(StrEnum):
    EDGE = "msedge"
    CHROME = "chrome"


class Scenario(StrEnum):
    COMPLETE = "complete"
    CANCEL = "cancel"
    TIMEOUT = "timeout"
    UNAVAILABLE = "unavailable"


class Outcome(StrEnum):
    COMPLETE = "complete"
    CANCELLED = "cancelled"
    TIMEOUT = "timeout"
    UNAVAILABLE = "synthetic_browser_unavailable"


class _SyntheticTimeout(TimeoutError):
    """The fixture is pending and the simulated deadline has expired."""


@dataclass(frozen=True)
class FixturePlan:
    channel: Channel
    profile_dir: Path
    port: int

    @property
    def url(self) -> str:
        return f"http://{LOOPBACK}:{self.port}/fixture"


@dataclass(frozen=True)
class DoctorReport:
    channel: Channel
    scenario: Scenario
    outcome: Outcome
    profile_removed: bool
    transport: str = "loopback_http_simulation"
    browser_started: bool = False


class _Server(HTTPServer):
    allow_reuse_address = False
    submitted = False

    def server_bind(self) -> None:
        # HTTPServer.server_bind normally resolves a host name via getfqdn.
        TCPServer.server_bind(self)
        self.server_name = LOOPBACK
        self.server_port = int(self.server_address[1])

    def get_request(self) -> tuple[socket.socket, tuple[str, int]]:
        connection, address = super().get_request()
        connection.settimeout(REQUEST_SECONDS)
        return connection, cast("tuple[str, int]", address)


class _Handler(BaseHTTPRequestHandler):
    @property
    def fixture(self) -> _Server:
        return cast("_Server", self.server)

    def log_message(self, format: str, *args: object) -> None:
        # Requests and payloads are intentionally not logged.
        return

    def _reply(
        self,
        status: HTTPStatus,
        body: bytes = b"",
        *,
        html: bool = False,
        location: str | None = None,
    ) -> None:
        self.send_response(status)
        self.send_header("Content-Type", "text/html; charset=utf-8" if html else "text/plain")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Security-Policy", "default-src 'none'; form-action 'self'")
        if location is not None:
            self.send_header("Location", location)
        self.end_headers()
        if body:
            self.wfile.write(body)

    def _local_origin(self) -> bool:
        if self.headers.get_all("Host") == [f"{LOOPBACK}:{self.fixture.server_port}"]:
            return True
        self._reply(HTTPStatus.BAD_REQUEST)
        return False

    def do_GET(self) -> None:
        if not self._local_origin():
            return
        if self.path == "/fixture":
            self._reply(HTTPStatus.OK, FORM, html=True)
        elif self.path == "/done":
            if self.fixture.submitted:
                self._reply(HTTPStatus.OK, DONE)
            else:
                self._reply(HTTPStatus.CONFLICT)
        else:
            self._reply(HTTPStatus.NOT_FOUND)

    def do_POST(self) -> None:
        if not self._local_origin():
            return
        if self.path != "/submit":
            self._reply(HTTPStatus.NOT_FOUND)
            return
        if (
            self.headers.get_all("Content-Length") != [str(len(SUBMISSION))]
            or self.headers.get("Content-Type") != "application/x-www-form-urlencoded"
            or "Transfer-Encoding" in self.headers
            or self.headers.get_all("Origin")
            not in (None, [f"http://{LOOPBACK}:{self.fixture.server_port}"])
        ):
            # Windows can reset a connection with an unread request body before
            # the client receives the 400. Consume only small, unambiguous frames.
            lengths = self.headers.get_all("Content-Length") or []
            if (len(lengths) == 1 and "Transfer-Encoding" not in self.headers
                    and lengths[0].isascii() and lengths[0].isdecimal()
                    and len(lengths[0]) <= 4 and int(lengths[0]) <= 4096):
                self.rfile.read(int(lengths[0]))
            self._reply(HTTPStatus.BAD_REQUEST)
            return
        if self.rfile.read(len(SUBMISSION)) != SUBMISSION:
            self._reply(HTTPStatus.BAD_REQUEST)
            return
        if self.fixture.submitted:
            self._reply(HTTPStatus.CONFLICT)
            return
        self.fixture.submitted = True
        self._reply(HTTPStatus.SEE_OTHER, location="/done")


@contextmanager
def loopback_fixture() -> Iterator[int]:
    """Keep a single synthetic handoff state in memory until the caller exits."""
    with _Server((LOOPBACK, 0), _Handler) as server:
        worker = Thread(target=server.serve_forever, kwargs={"poll_interval": 0.01}, daemon=True)
        worker.start()
        try:
            yield server.server_port
        finally:
            server.shutdown()
            worker.join()


def _http_probe(plan: FixturePlan, scenario: Scenario) -> Outcome:
    if scenario is Scenario.UNAVAILABLE:
        return Outcome.UNAVAILABLE
    with closing(HTTPConnection(LOOPBACK, plan.port, timeout=REQUEST_SECONDS)) as client:
        client.request("GET", "/fixture")
        with client.getresponse() as response:
            if response.status != HTTPStatus.OK or response.read() != FORM:
                raise RuntimeError("offline fixture form unavailable")
        if scenario is Scenario.CANCEL:
            return Outcome.CANCELLED
        if scenario is Scenario.TIMEOUT:
            client.request("GET", "/done")
            with client.getresponse() as response:
                if response.status != HTTPStatus.CONFLICT:
                    raise RuntimeError("offline fixture unexpectedly completed")
            # No real timeout or browser is needed to exercise this branch.
            raise _SyntheticTimeout("synthetic wait elapsed")
        client.request(
            "POST",
            "/submit",
            body=SUBMISSION,
            headers={"Content-Type": "application/x-www-form-urlencoded"},
        )
        with client.getresponse() as response:
            if response.status != HTTPStatus.SEE_OTHER or response.getheader("Location") != "/done":
                raise RuntimeError("offline fixture handoff did not return the expected redirect")
        # Intentionally do not follow a URL supplied by an HTTP response.
        client.request("GET", "/done")
        with client.getresponse() as response:
            if response.status != HTTPStatus.OK or response.read() != DONE:
                raise RuntimeError("offline fixture completion not acknowledged")
    return Outcome.COMPLETE


Probe = Callable[[FixturePlan, Scenario], Outcome]


def run_doctor(channel: Channel, scenario: Scenario, *, probe: Probe = _http_probe) -> DoctorReport:
    # No externally supplied paths or discovery of installed profiles.
    with TemporaryDirectory(prefix="peaks-synthetic-browser-") as directory:
        profile = Path(directory)
        with loopback_fixture() as port:
            try:
                outcome = probe(FixturePlan(channel, profile, port), scenario)
            except _SyntheticTimeout:
                if scenario is not Scenario.TIMEOUT:
                    raise
                outcome = Outcome.TIMEOUT
    return DoctorReport(channel, scenario, outcome, profile_removed=not lexists(profile))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--channel", choices=list(Channel), type=Channel, required=True)
    parser.add_argument(
        "--scenario", choices=list(Scenario), type=Scenario, default=Scenario.COMPLETE
    )
    args = parser.parse_args(argv)
    try:
        report = run_doctor(args.channel, args.scenario)
    except (OSError, RuntimeError) as error:
        parser.exit(1, f"offline fixture doctor failed ({type(error).__name__})\n")
    print(json.dumps(asdict(report), indent=2))
    return 0 if report.profile_removed else 1


if __name__ == "__main__":
    raise SystemExit(main())

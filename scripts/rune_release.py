"""Metadata-only checks for stable Peaks Rune builds on the project's public feed."""

import http.client
import json
import re
import threading
from pathlib import Path
from time import monotonic

VERSION = (
    (Path(__file__).resolve().parents[1] / "packaging" / "rune.version")
    .read_text(encoding="ascii")
    .strip()
)

INTERVAL = 2 * 60 * 60
MAX_FEED = 2 * 1024 * 1024
RELEASE = re.compile(r"(?:rune-)?v((?:0|[1-9][0-9]{0,4})(?:\.(?:0|[1-9][0-9]{0,4})){2})")


def _feed():
    # No account data, auth headers, renderer URLs or redirect following.
    client = http.client.HTTPSConnection("api.github.com", timeout=8)
    try:
        client.request(
            "GET",
            "/repos/wasd-c/peaks/releases?per_page=30",
            headers={"Accept": "application/vnd.github+json", "User-Agent": "Peaks-Rune"},
        )
        response = client.getresponse()
        if response.status != 200:
            raise OSError("Release metadata unavailable")
        body = response.read(MAX_FEED + 1)
        if len(body) > MAX_FEED:
            raise ValueError("Too many releases")
        return json.loads(body)
    finally:
        client.close()


def _version_key(version):
    base, _, rc = version.partition("-rc.")
    return (*map(int, base.split(".")), not rc, int(rc or "0"))


def release_status(feed, installed=VERSION):
    if not isinstance(feed, list) or len(feed) > 30:
        raise ValueError("Invalid public release list")
    latest = None
    for row in feed:
        if (
            not isinstance(row, dict)
            or row.get("prerelease") is not False
            or row.get("draft") is not False
        ):
            continue
        match = RELEASE.fullmatch(str(row.get("tag_name", "")))
        if not match or not isinstance(row.get("assets"), list):
            continue
        version = match[1]
        if max(_version_key(version)[:3]) > 65535:
            continue
        legacy = match[0].startswith("rune-")
        if legacy != (_version_key(installed)[0] == 0):
            continue
        setup = f"Peaks-{'Rune-' if legacy else ''}Setup-{version}-x64.exe"
        if not any(
            isinstance(asset, dict)
            and asset.get("name") == setup
            and asset.get("state") == "uploaded"
            and type(asset.get("size")) is int
            and 0 < asset["size"] < 2**31
            for asset in row["assets"]
        ):
            continue
        if latest is None or _version_key(version) > _version_key(latest):
            latest = version
    if latest is None:
        return "unpublished", ""
    if _version_key(latest) > _version_key(installed):
        return "available", latest
    return "current", ""


class ReleaseCheck:
    """Keep the one-shot HTTPS request off the vault and activity workers."""

    def __init__(self):
        self.lock = threading.Lock()
        self.result = ("idle", "")
        self.started = -float("inf")

    def snapshot(self):
        with self.lock:
            status, version = self.result
            return {"updateStatus": status, "updateVersion": version}

    def check(self, *, manual=False):
        with self.lock:
            now = monotonic()
            if self.result[0] == "checking" or now - self.started < (5 if manual else INTERVAL):
                return
            self.started = now
            self.result = ("checking", "")
        try:
            threading.Thread(target=self._run, name="Rune releases", daemon=True).start()
        except RuntimeError:
            with self.lock:
                self.result = ("offline", "")

    def _run(self):
        try:
            result = release_status(_feed())
        except (OSError, ValueError, RecursionError, http.client.HTTPException):
            result = ("offline", "")
        with self.lock:
            self.result = result

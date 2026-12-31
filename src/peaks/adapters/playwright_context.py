"""Own a temporary browser context without knowing any site or session data.

Rune drives a small bundled Rust helper that launches an installed Edge/Chrome
with an ephemeral profile. The legacy Electron build keeps its own Patchright
driver and the Playwright fixture seam remains available for the QA lab. Neither
path attaches to the user's regular browser profile.
"""

from __future__ import annotations

import json
import math
import os
import queue
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Callable, Iterator, Mapping, Sequence
from contextlib import AbstractContextManager, contextmanager, suppress
from dataclasses import dataclass
from pathlib import Path
from typing import Any

PlaywrightFactory = Callable[[], AbstractContextManager[Any]]
_SYSTEM_CHANNELS = frozenset({"msedge", "chrome"})
_WEBDRIVER_NAME = "peaks-webdriver.exe"
_WEBDRIVER_ENV = "PEAKS_WEBDRIVER_PATH"
_WEBDRIVER_REPO = (
    Path(__file__).resolve().parents[3]
    / "native"
    / "rune"
    / "webdriver"
    / "target"
    / "release"
    / _WEBDRIVER_NAME
)

_LAUNCH_TIMEOUT_MS = 12_000
_LAUNCH_REQUEST_TIMEOUT = 20.0
_NAVIGATION_DEFAULT_TIMEOUT_MS = 30_000
_COOKIE_REQUEST_TIMEOUT = 8.0
_STATE_REQUEST_TIMEOUT = 12.0
_WAIT_REQUEST_MARGIN = 5.0
_SET_CONTENT_REQUEST_TIMEOUT = 15.0
_TITLE_REQUEST_TIMEOUT = 10.0
_NEW_PAGE_REQUEST_TIMEOUT = 15.0
_CLOSE_REQUEST_TIMEOUT = 12.0
_MAX_RESPONSE_BYTES = 8 * 1024 * 1024

_ALLOWED_ERROR_CODES = frozenset(
    {
        "invalid_request",
        "unsupported_command",
        "unsupported_channel",
        "browser_unavailable",
        "invalid_profile",
        "launch_failed",
        "launch_timeout",
        "already_launched",
        "not_launched",
        "browser_closed",
        "navigation_failed",
        "navigation_timeout",
        "invalid_url",
        "invalid_cookies",
        "page_unavailable",
        "timeout",
        "internal_error",
    }
)
_ERROR_CODE_RE = re.compile(r"[a-z][a-z0-9_]{0,47}", re.ASCII)
_CLOSED_CODES = frozenset({"browser_closed", "not_launched", "helper_closed"})


class SystemBrowserMissing(RuntimeError):
    """No supported installed browser or bundled browser helper is available."""


class WebdriverError(RuntimeError):
    """Stable, detail-free failure from the temporary browser helper."""

    def __init__(self, message: str, *, code: str | None = None) -> None:
        super().__init__(message)
        self.code = code


def installed_channel() -> str:
    """Choose once before launching. Never retry a failed sign-in in another browser."""
    for channel, relative in (
        ("msedge", "Microsoft/Edge/Application/msedge.exe"),
        ("chrome", "Google/Chrome/Application/chrome.exe"),
    ):
        for key in ("ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"):
            root = Path(os.environ.get(key, ""))
            if root.is_absolute() and (root / relative).is_file():
                return channel
    raise SystemBrowserMissing("Microsoft Edge or Google Chrome is required for browser sign-in")


def _plain_file(path: Path) -> bool:
    try:
        info = path.lstat()
    except OSError:
        return False
    if stat.S_ISLNK(info.st_mode) or (
        getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    ):
        return False
    return stat.S_ISREG(info.st_mode)


def webdriver_path() -> Path:
    """Resolve the fixed bundled helper, or the development build outside a frozen app."""
    if getattr(sys, "frozen", False):
        path = Path(sys.executable).resolve().parent / "_internal" / _WEBDRIVER_NAME
        if not _plain_file(path):
            raise SystemBrowserMissing("Rune browser helper is unavailable")
        return path
    override = os.environ.get(_WEBDRIVER_ENV)
    path = Path(override).resolve() if override else _WEBDRIVER_REPO
    if not _plain_file(path):
        raise SystemBrowserMissing("Rune browser helper is unavailable")
    return path


def _webdriver_command() -> list[str]:
    return [str(webdriver_path())]


@dataclass(frozen=True, slots=True)
class EphemeralContext:
    browser_context: Any
    profile_dir: Path


@contextmanager
def _open_context(
    factory: PlaywrightFactory,
    *,
    profile_prefix: str,
    launch_options: dict[str, Any],
    best_effort_close: bool,
) -> Iterator[EphemeralContext]:
    # Close context, then the driver, then remove the profile. The launch
    # options come only from the fixed constructors below.
    with tempfile.TemporaryDirectory(prefix=profile_prefix) as profile_dir, factory() as driver:
        context = driver.chromium.launch_persistent_context(profile_dir, **launch_options)
        try:
            yield EphemeralContext(context, Path(profile_dir))
        finally:
            if best_effort_close:
                # Preserve the legacy app's outcome if closing an already
                # closed user window throws.
                with suppress(Exception):
                    context.close()
            else:
                # A fixture cannot claim completion if its context failed to close.
                context.close()


def open_legacy_headed_context(
    factory: PlaywrightFactory, *, profile_prefix: str
) -> AbstractContextManager[EphemeralContext]:
    """Keep the original launch options and let the existing driver select its own browser."""
    return _open_context(
        factory,
        profile_prefix=profile_prefix,
        launch_options={"headless": False, "no_viewport": True},
        best_effort_close=True,
    )


class _WebdriverClient:
    """Own one helper process and strictly frame its JSON-lines responses."""

    def __init__(self, command: Sequence[str]) -> None:
        self._next_id = 1
        self._queue: queue.Queue[str | None] = queue.Queue()
        self._stopped = False
        creationflags = (
            getattr(subprocess, "CREATE_NO_WINDOW", 0) if sys.platform == "win32" else 0
        )
        try:
            process = subprocess.Popen(
                list(command),
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
                text=True,
                encoding="utf-8",
                errors="strict",
                bufsize=1,
                close_fds=True,
                creationflags=creationflags,
            )
        except (OSError, ValueError):
            raise WebdriverError("browser helper could not start") from None
        if process.stdin is None or process.stdout is None:
            self._kill_process_tree(process)
            raise WebdriverError("browser helper could not start")
        self._process = process
        self._reader = threading.Thread(
            target=self._read_output,
            args=(process.stdout,),
            name="peaks-webdriver-reader",
            daemon=True,
        )
        self._reader.start()

    def _read_output(self, stream: Any) -> None:
        try:
            for line in stream:
                self._queue.put(line)
        except (OSError, ValueError):
            pass
        finally:
            self._queue.put(None)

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
        if self._stopped:
            raise WebdriverError("browser helper is not running", code="helper_closed")
        process = getattr(self, "_process", None)
        if process is None or process.poll() is not None:
            raise WebdriverError("browser helper is not running", code="helper_closed")
        request_id = self._next_id
        self._next_id += 1
        message: dict[str, Any] = {"id": request_id, "command": command}
        if params is not None:
            message["params"] = dict(params)
        try:
            encoded = (
                json.dumps(message, separators=(",", ":"), ensure_ascii=True, allow_nan=False)
                + "\n"
            )
            assert process.stdin is not None
            process.stdin.write(encoded)
            process.stdin.flush()
        except (OSError, ValueError, TypeError):
            raise WebdriverError("browser helper is not running", code="helper_closed") from None
        deadline = time.monotonic() + timeout
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise WebdriverError("browser helper timed out", code="timeout")
            try:
                raw = self._queue.get(timeout=remaining)
            except queue.Empty:
                raise WebdriverError("browser helper timed out", code="timeout") from None
            if raw is None:
                raise WebdriverError("browser helper is not running", code="helper_closed")
            if len(raw) > _MAX_RESPONSE_BYTES:
                raise WebdriverError("browser helper protocol error", code="protocol_error")
            try:
                response = json.loads(raw)
            except (TypeError, ValueError):
                raise WebdriverError("browser helper protocol error", code="protocol_error") from None
            if not isinstance(response, dict):
                raise WebdriverError("browser helper protocol error", code="protocol_error")
            response_id = response.get("id")
            if not isinstance(response_id, int) or isinstance(response_id, bool):
                raise WebdriverError("browser helper protocol error", code="protocol_error")
            if response_id != request_id:
                # A stale response can only belong to an earlier timed-out request.
                if 0 < response_id < request_id:
                    continue
                raise WebdriverError("browser helper protocol error", code="protocol_error")
            ok = response.get("ok")
            if ok is True:
                result = response.get("result")
                if not isinstance(result, dict):
                    raise WebdriverError(
                        "browser helper protocol error", code="protocol_error"
                    )
                return result
            if ok is False:
                code = response.get("error")
                if not isinstance(code, str) or _ERROR_CODE_RE.fullmatch(code) is None:
                    raise WebdriverError(
                        "browser helper protocol error", code="protocol_error"
                    )
                if code not in _ALLOWED_ERROR_CODES:
                    raise WebdriverError(
                        "browser helper protocol error", code="protocol_error"
                    )
                raise WebdriverError(f"browser helper error: {code}", code=code)
            raise WebdriverError("browser helper protocol error", code="protocol_error")

    def stop(self) -> None:
        if self._stopped:
            return
        self._stopped = True
        process = getattr(self, "_process", None)
        if process is None:
            return
        with suppress(OSError, ValueError):
            if process.stdin is not None:
                process.stdin.close()
        if process.poll() is None:
            try:
                process.wait(timeout=5.0)
            except subprocess.TimeoutExpired:
                self._kill_process_tree(process)
                with suppress(subprocess.TimeoutExpired):
                    process.wait(timeout=2.0)
        with suppress(OSError, ValueError):
            if process.stdout is not None:
                process.stdout.close()
        with suppress(RuntimeError):
            self._reader.join(timeout=1.0)

    @staticmethod
    def _kill_process_tree(process: Any) -> None:
        if sys.platform == "win32":
            creationflags = getattr(subprocess, "CREATE_NO_WINDOW", 0)
            with suppress(OSError, subprocess.SubprocessError):
                subprocess.run(
                    ["taskkill", "/T", "/F", "/PID", str(process.pid)],
                    stdin=subprocess.DEVNULL,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                    creationflags=creationflags,
                    timeout=5.0,
                    check=False,
                )
        with suppress(OSError):
            process.kill()


class WebdriverPage:
    """Narrow page surface used by Riot sign-in and the in-memory Rune smoke."""

    def __init__(self, context: WebdriverContext) -> None:
        self._context = context
        self._url = ""

    @property
    def url(self) -> str:
        state = self._context.page_state()
        if state is not None:
            self._url = state["url"]
        return self._url

    def goto(
        self,
        url: str,
        *,
        wait_until: str = "load",
        timeout: float | None = None,
    ) -> None:
        params: dict[str, Any] = {"url": url, "wait_until": wait_until}
        if timeout is None:
            request_timeout = _NAVIGATION_DEFAULT_TIMEOUT_MS / 1000 + 5.0
        else:
            if (
                isinstance(timeout, bool)
                or not isinstance(timeout, (int, float))
                or not math.isfinite(timeout)
                or timeout <= 0
            ):
                raise ValueError("timeout must be positive")
            timeout_ms = int(timeout)
            params["timeout_ms"] = timeout_ms
            request_timeout = timeout_ms / 1000 + 5.0
        result = self._context.request("navigate", params, timeout=request_timeout)
        self._url = self._context.require_string(result, "url")

    def wait_for_timeout(self, timeout: float) -> None:
        if (
            isinstance(timeout, bool)
            or not isinstance(timeout, (int, float))
            or not math.isfinite(timeout)
            or not 0 <= timeout <= 5000
        ):
            raise ValueError("wait timeout must be between 0 and 5000 ms")
        milliseconds = int(timeout)
        try:
            result = self._context.request(
                "wait",
                {"ms": milliseconds},
                timeout=milliseconds / 1000 + _WAIT_REQUEST_MARGIN,
            )
        except WebdriverError as exc:
            if exc.code in _CLOSED_CODES:
                self._context.mark_closed()
                return
            raise
        opened = result.get("open")
        if not isinstance(opened, bool):
            raise WebdriverError("browser helper protocol error", code="protocol_error")
        if not opened:
            self._context.mark_closed()

    def set_content(self, html: str) -> None:
        result = self._context.request(
            "set_content",
            {"html": html},
            timeout=_SET_CONTENT_REQUEST_TIMEOUT,
        )
        self._url = self._context.require_string(result, "url")
        self._context.require_string(result, "title")

    def title(self) -> str:
        result = self._context.request("title", {}, timeout=_TITLE_REQUEST_TIMEOUT)
        return self._context.require_string(result, "title")


class WebdriverContext:
    """Temporary browser context owned by one Rust helper process."""

    def __init__(self, client: _WebdriverClient) -> None:
        self._client = client
        self._page = WebdriverPage(self)
        self._closed = False
        self._alive = True

    def request(
        self,
        command: str,
        params: Mapping[str, Any] | None = None,
        *,
        timeout: float,
    ) -> dict[str, Any]:
        if self._closed:
            raise WebdriverError("browser context is closed", code="browser_closed")
        return self._client.request(command, params, timeout=timeout)

    @staticmethod
    def require_string(result: Mapping[str, Any], key: str) -> str:
        value = result.get(key)
        if not isinstance(value, str):
            raise WebdriverError("browser helper protocol error", code="protocol_error")
        return value

    def mark_closed(self) -> None:
        self._alive = False

    def page_state(self) -> dict[str, str] | None:
        if not self._alive:
            return None
        try:
            result = self.request("state", {}, timeout=_STATE_REQUEST_TIMEOUT)
        except WebdriverError as exc:
            if exc.code in _CLOSED_CODES:
                self.mark_closed()
                return None
            raise
        opened = result.get("open")
        if opened is False:
            self.mark_closed()
            return None
        if opened is not True:
            raise WebdriverError("browser helper protocol error", code="protocol_error")
        return {
            "url": self.require_string(result, "url"),
            "title": self.require_string(result, "title"),
        }

    @property
    def pages(self) -> list[WebdriverPage]:
        try:
            state = self.page_state()
        except WebdriverError as exc:
            if exc.code == "timeout":
                # An unresponsive helper means the window is no longer usable.
                self.mark_closed()
                return []
            raise
        if state is None:
            return []
        self._page._url = state["url"]
        return [self._page]

    def new_page(self) -> WebdriverPage:
        result = self.request("new_page", {}, timeout=_NEW_PAGE_REQUEST_TIMEOUT)
        self._page._url = self.require_string(result, "url")
        self.require_string(result, "title")
        self._alive = True
        return self._page

    def add_cookies(self, cookies: Sequence[Mapping[str, Any]]) -> None:
        items = list(cookies)
        if len(items) > 128:
            raise WebdriverError("browser helper error: invalid_cookies", code="invalid_cookies")
        self.request("add_cookies", {"cookies": items}, timeout=_COOKIE_REQUEST_TIMEOUT)

    def cookies(self, urls: Sequence[str]) -> list[dict[str, Any]]:
        values = list(urls)
        result = self.request("cookies", {"urls": values}, timeout=_COOKIE_REQUEST_TIMEOUT)
        raw = result.get("cookies")
        if not isinstance(raw, list):
            raise WebdriverError("browser helper protocol error", code="protocol_error")
        cookies: list[dict[str, Any]] = []
        for item in raw:
            if not isinstance(item, dict):
                raise WebdriverError("browser helper protocol error", code="protocol_error")
            cookie: dict[str, Any] = {}
            for key in ("name", "value", "domain"):
                value = item.get(key)
                if not isinstance(value, str):
                    raise WebdriverError(
                        "browser helper protocol error", code="protocol_error"
                    )
                cookie[key] = value
            if "path" in item and isinstance(item["path"], str):
                cookie["path"] = item["path"]
            if "secure" in item and isinstance(item["secure"], bool):
                cookie["secure"] = item["secure"]
            if "httpOnly" in item and isinstance(item["httpOnly"], bool):
                cookie["httpOnly"] = item["httpOnly"]
            cookies.append(cookie)
        return cookies

    def close(self) -> None:
        if self._closed:
            return
        self._closed = True
        self._alive = False
        failure: WebdriverError | None = None
        try:
            if not self._client.stopped:
                self._client.request("close", {}, timeout=_CLOSE_REQUEST_TIMEOUT)
        except WebdriverError as exc:
            if exc.code not in _CLOSED_CODES:
                failure = exc
        finally:
            self._client.stop()
        if failure is not None:
            raise failure


def _remove_profile(profile_dir: Path) -> None:
    for attempt in range(40):
        try:
            shutil.rmtree(profile_dir)
            return
        except FileNotFoundError:
            return
        except OSError:
            if attempt == 39:
                raise
            time.sleep(0.05)


@contextmanager
def _open_webdriver(
    *,
    command: Sequence[str],
    channel: str,
    headless: bool,
    profile_prefix: str,
    best_effort_close: bool,
    start_origin: str | None = None,
) -> Iterator[EphemeralContext]:
    profile_dir = Path(tempfile.mkdtemp(prefix=profile_prefix))
    client: _WebdriverClient | None = None
    context: WebdriverContext | None = None
    try:
        client = _WebdriverClient(command)
        launched = client.request(
            "launch",
            {
                "channel": channel,
                "profile_dir": str(profile_dir),
                "headless": headless,
                "timeout_ms": _LAUNCH_TIMEOUT_MS,
                **({"start_origin": start_origin} if start_origin else {}),
            },
            timeout=_LAUNCH_REQUEST_TIMEOUT,
        )
        context = WebdriverContext(client)
        if start_origin and launched.get("start_origin") != start_origin:
            raise WebdriverError("browser helper needs updating", code="unsupported_command")
        yield EphemeralContext(context, profile_dir)
    finally:
        close_error: BaseException | None = None
        if context is not None:
            try:
                if best_effort_close:
                    with suppress(Exception):
                        context.close()
                else:
                    context.close()
            except BaseException as exc:
                close_error = exc
        if client is not None:
            client.stop()
        _remove_profile(profile_dir)
        if close_error is not None:
            raise close_error


def open_system_headed_context(
    factory: PlaywrightFactory | None = None,
    *,
    profile_prefix: str,
    channel: str | None = None,
    start_origin: str | None = None,
) -> AbstractContextManager[EphemeralContext]:
    """Open the Riot sign-in window through the Rust helper, never Playwright."""
    del factory
    chosen = installed_channel() if channel is None else channel
    if chosen not in _SYSTEM_CHANNELS:
        raise ValueError("unsupported system browser channel")
    command = _webdriver_command()
    return _open_webdriver(
        command=command,
        channel=chosen,
        headless=False,
        profile_prefix=profile_prefix,
        best_effort_close=True,
        start_origin=start_origin,
    )


def open_system_headless_context(channel: str) -> AbstractContextManager[EphemeralContext]:
    """Open one in-memory headless page for the Rune packaged browser smoke."""
    if channel not in _SYSTEM_CHANNELS:
        raise ValueError("unsupported system browser fixture channel")
    command = _webdriver_command()
    return _open_webdriver(
        command=command,
        channel=channel,
        headless=True,
        profile_prefix="peaks-system-browser-fixture-",
        best_effort_close=False,
    )


def open_system_fixture_context(
    factory: PlaywrightFactory, *, channel: str
) -> AbstractContextManager[EphemeralContext]:
    """Use one supported system channel for the isolated loopback QA harness."""
    if channel not in _SYSTEM_CHANNELS:
        raise ValueError("unsupported system browser fixture channel")
    return _open_context(
        factory,
        profile_prefix="peaks-system-browser-fixture-",
        launch_options={
            "channel": channel,
            "headless": True,
            "accept_downloads": False,
            "service_workers": "block",
        },
        best_effort_close=False,
    )

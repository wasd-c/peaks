"""Profile-exclusion tests with only injected services and random QA objects."""

from __future__ import annotations

import io
import queue
import subprocess
import sys
import threading
from pathlib import Path
from uuid import uuid4

import pytest

from peaks import bridge
from peaks import profile_lease as lease


@pytest.fixture(autouse=True)
def _fake_handles(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(lease, "_live_handles", [])


def test_same_user_namespace_is_fixed_and_dacl_is_narrow() -> None:
    sid = "S-1-5-21-1-2-3-1000"
    assert lease._profile_name(sid) == "Global\\Peaks-ProfileLease-v1-" + sid
    assert lease._profile_name(sid) != lease._profile_name("S-1-5-21-1-2-3-1001")
    assert lease._descriptor(sid) == "D:P(A;;GA;;;SY)(A;;GA;;;" + sid + ")"
    for invalid in ("", "WD", "Everyone", "S-1-5-21)(A;;GA;;;WD)", "S-1-5", "S-1-5-1\\name"):
        with pytest.raises(ValueError):
            lease._profile_name(invalid)


@pytest.mark.parametrize(
    ("handle", "error", "close_ok", "expected", "retained"),
    [
        (1, 0, True, lease.LeaseResult.ACQUIRED, [1]),
        (2, 183, True, lease.LeaseResult.BUSY, []),
        (2, 183, False, lease.LeaseResult.UNAVAILABLE, []),
        (None, 5, True, lease.LeaseResult.UNAVAILABLE, []),
        (None, 6, True, lease.LeaseResult.UNAVAILABLE, []),
        (3, 5, True, lease.LeaseResult.UNAVAILABLE, []),
    ],
)
def test_only_new_named_object_is_admitted(
    handle: int | None,
    error: int,
    close_ok: bool,
    expected: lease.LeaseResult,
    retained: list[int],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    closed: list[int] = []

    class Api:
        def create(self, name: str, sid: str) -> tuple[int | None, int]:
            assert name == lease._profile_name(sid)
            return handle, error

        def close(self, handle: int) -> bool:
            closed.append(handle)
            return close_ok

    monkeypatch.setattr(lease, "_NativeObjects", Api)
    sid = "S-1-5-21-1-2-3-1000"
    assert lease._claim(Api(), lease._profile_name(sid), sid) is expected  # type: ignore[arg-type]
    assert lease._live_handles == retained
    assert closed == ([handle] if handle and error else [])


def test_native_object_unavailable_is_a_refusal(monkeypatch: pytest.MonkeyPatch) -> None:
    class BrokenIdentity:
        def current_user(self) -> str:
            raise OSError("synthetic private diagnostic")

    monkeypatch.setattr(lease, "_NativeObjects", BrokenIdentity)
    assert lease.acquire_windows_profile_lease() is lease.LeaseResult.UNAVAILABLE
    assert not lease._live_handles


@pytest.mark.parametrize(
    ("platform", "demo", "outcome", "expected", "calls"),
    [
        ("win32", "1", lease.LeaseResult.UNAVAILABLE, None, 0),
        ("darwin", "0", lease.LeaseResult.UNAVAILABLE, None, 0),
        ("win32", "0", lease.LeaseResult.ACQUIRED, None, 1),
        ("win32", "0", lease.LeaseResult.BUSY, 73, 1),
        ("win32", "0", lease.LeaseResult.UNAVAILABLE, 74, 1),
        ("win32", "false", lease.LeaseResult.BUSY, 73, 1),
    ],
)
def test_startup_admission(
    platform: str,
    demo: str,
    outcome: lease.LeaseResult,
    expected: int | None,
    calls: int,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    actual = 0

    def fake() -> lease.LeaseResult:
        nonlocal actual
        actual += 1
        return outcome

    monkeypatch.setattr(lease.sys, "platform", platform)
    monkeypatch.setenv("PEAKS_DEMO", demo)
    monkeypatch.setattr(lease, "acquire_windows_profile_lease", fake)
    assert lease.bridge_startup_exit() == expected
    assert actual == calls


@pytest.mark.parametrize("reason", [lease.PROFILE_BUSY_EXIT, lease.PROFILE_UNAVAILABLE_EXIT])
def test_bridge_main_refuses_before_service_construction(
    reason: int,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    def must_not_create() -> None:
        pytest.fail("Bridge construction must not occur without profile lease")

    monkeypatch.setattr(bridge, "Bridge", must_not_create)
    monkeypatch.setattr(bridge, "_configure_bridge_stdio", lambda: None)
    monkeypatch.setattr(bridge, "bridge_startup_exit", lambda: reason)
    assert bridge.main() == reason


def test_bridge_main_keeps_lease_for_entire_service_loop(monkeypatch: pytest.MonkeyPatch) -> None:
    events: list[str] = []

    def acquired() -> None:
        events.append("lease")

    class FixtureBridge:
        def __init__(self) -> None:
            events.append("services")

        def handle(self, command: str, payload: object) -> dict[str, bool]:
            assert command == "state" and payload == {}
            events.append("request")
            return {"ok": True}

        def _close_riot_account_browser(self) -> None:
            events.append("closed")

    monkeypatch.setattr(bridge, "Bridge", FixtureBridge)
    monkeypatch.setattr(bridge, "_configure_bridge_stdio", lambda: None)
    monkeypatch.setattr(bridge, "bridge_startup_exit", acquired)
    monkeypatch.setattr(bridge.sys, "stdin", io.StringIO('{"id":1,"command":"state"}\n'))
    monkeypatch.setattr(bridge.sys, "stdout", io.StringIO())
    assert bridge.main() == 0
    assert events == ["lease", "services", "request", "closed"]


# Actual kernel test. The worker loads only the single lease module by its
# absolute worktree path; no peaks.bridge, app startup, database or credentials.
_WORKER = """
import importlib.util
import sys
import threading
from uuid import UUID
spec = importlib.util.spec_from_file_location('fixture_lease', sys.argv[1])
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
token = UUID(sys.argv[2])
assert token.version == 4
api = module._NativeObjects()
sid = api.current_user()
name = "Global\\\\PeaksRune-QA-ProfileLease-" + token.hex
if sys.argv[3] == 'thread':
    results = []
    worker = threading.Thread(target=lambda: results.append(module._claim(api, name, sid)))
    worker.start()
    worker.join()
    assert len(results) == 1
    result = results[0]
else:
    result = module._claim(api, name, sid)
# No identity, handle, path, exception details, or other machine data.
print(result.value, flush=True)
if result is module.LeaseResult.ACQUIRED and sys.argv[3] in {'hold', 'thread'}:
    sys.stdin.readline()
"""


@pytest.mark.skipif(sys.platform != "win32", reason="Native Windows kernel lease")
@pytest.mark.parametrize(
    ("holder_mode", "force_exit"), [("hold", False), ("hold", True), ("thread", False)]
)
def test_real_process_exclusion_and_release(holder_mode: str, force_exit: bool) -> None:
    token = str(uuid4())
    other = str(uuid4())
    module = str(Path(lease.__file__).resolve())
    base = [sys.executable, "-I", "-B", "-c", _WORKER, module]
    kwargs = {"encoding": "utf-8", "creationflags": getattr(subprocess, "CREATE_NO_WINDOW", 0)}

    # Controlled helper only; a bounded command timeout also covers a failure
    # to get_token or create_mutex. Parent polls another new process for BUSY,
    # then releases itself without accessing any production profile.
    with subprocess.Popen(
        [*base, token, holder_mode],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        **kwargs,
    ) as holder:
        try:
            # Wait for the owner's first result before any contender can
            # race to create the object. Never wait indefinitely for a pipe.
            assert holder.stdout is not None
            ready: queue.Queue[str] = queue.Queue(maxsize=1)
            reader = threading.Thread(
                target=lambda: ready.put(holder.stdout.readline()), daemon=True
            )
            reader.start()
            assert ready.get(timeout=5).strip() == "acquired"
            assert holder.poll() is None
            second = subprocess.run(
                [*base, token, "once"],
                capture_output=True,
                timeout=5,
                check=True,
                **kwargs,
            )
            assert second.stdout.strip() == "busy"
            distinct = subprocess.run(
                [*base, other, "once"],
                capture_output=True,
                timeout=5,
                check=True,
                **kwargs,
            )
            assert distinct.stdout.strip() == "acquired"
            # Ensure no other unrelated same-user process has been stopped.
            if force_exit:
                holder.kill()
            output, _ = holder.communicate("\n" if not force_exit else None, timeout=5)
            assert output.strip() == ""
            if not force_exit:
                assert holder.returncode == 0
        finally:
            if holder.poll() is None:
                holder.kill()
                holder.wait(timeout=5)

    again = subprocess.run(
        [*base, token, "once"],
        capture_output=True,
        timeout=5,
        check=True,
        **kwargs,
    )
    assert again.stdout.strip() == "acquired"

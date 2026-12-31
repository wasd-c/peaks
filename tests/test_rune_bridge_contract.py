"""Reference transport for the Rune port. No account, OS client or sidecar process."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from peaks import bridge

ROOT = Path(__file__).resolve().parents[1]
CONTRACT = json.loads((ROOT / "native/rune/fixtures/bridge-contract.json").read_text("utf-8"))
CASES = CONTRACT["cases"]
DEMO_COMMANDS = {
    "state", "locked_riot_status", "launch_locked_game", "close_locked_game", "search",
    "account_match", "account_activity", "cancel_connection",
}


def test_rune_inventory() -> None:
    assert CONTRACT["version"] == 1
    backend = set(CONTRACT["bridgeCommands"])
    assert len(backend) == len(CONTRACT["bridgeCommands"])
    assert backend.isdisjoint([*CONTRACT["nativeCommands"], *CONTRACT["rejected"]])
    # Diagnostic names are not permissions. scan_qr is not exposed to the UI.
    assert backend <= bridge._DIAGNOSTIC_BRIDGE_COMMANDS
    assert {case["request"]["command"] for case in CASES} == DEMO_COMMANDS
    assert len({case["request"]["id"] for case in CASES}) == len(CASES)


def _forbidden(*_args: Any, **_kwargs: Any) -> None:
    pytest.fail("The demo contract must not access the OS client, vault or worker")


@pytest.fixture
def demo(monkeypatch: pytest.MonkeyPatch) -> bridge.Bridge:
    from peaks.adapters.riot import launcher, qr_session

    monkeypatch.setenv("PEAKS_DEMO", "1")
    monkeypatch.setenv("PEAKS_ONBOARD_PREVIEW", "0")
    monkeypatch.setenv("PEAKS_DEMO_UNLOCKED", "0")
    monkeypatch.setattr(bridge.Bridge, "_open_services", _forbidden)
    monkeypatch.setattr(bridge.Bridge, "_activity_service", _forbidden)
    monkeypatch.setattr(launcher, "launch_game", _forbidden)
    monkeypatch.setattr(qr_session, "close_running_games", _forbidden)
    monkeypatch.setattr(qr_session, "running_riot_games", _forbidden)
    service = bridge.Bridge()
    assert service.demo and service._vault is None and service._repository is None
    service.accounts = [{"id": "fixture-local", "riotId": "雪Éclair#KR", "matches": []}]
    service._renderer_account_handles = {"fixture-local": "account-synthetic"}
    service._secrets = {}
    return service


@pytest.mark.parametrize("case", CASES, ids=[case["name"] for case in CASES])
def test_rune_demo_envelope(case: dict[str, Any], demo: bridge.Bridge) -> None:
    mode = case["mode"]
    assert mode in {"locked", "streamer", "unlocked"}
    demo._locked = mode != "unlocked"
    demo.settings["streamerMode"] = mode == "streamer"
    request = case["request"]
    assert request["command"] in DEMO_COMMANDS - bridge._CONNECTION_COMMANDS
    assert set(request) == {"id", "command", "payload"}
    assert type(request["id"]) is int and request["id"] > 0
    assert request["id"] == case["response"]["id"]
    replies: list[str] = []
    dispatcher = bridge._BridgeRequestDispatcher(
        demo, lambda response: replies.append(bridge._bridge_response_line(response))
    )
    dispatcher.dispatch(json.loads(json.dumps(request, ensure_ascii=False).encode("utf-8")))
    assert len(replies) == 1 and replies[0].isascii() and "\n" not in replies[0]
    assert "fixture-local" not in replies[0]
    assert json.loads(replies[0]) == case["response"]

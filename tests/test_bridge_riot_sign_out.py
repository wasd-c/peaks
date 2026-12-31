from __future__ import annotations

from collections.abc import Iterator
from pathlib import Path
from unittest.mock import Mock

import pytest

from peaks.adapters import persistence
from peaks.adapters.persistence import InMemoryPepperProvider, SecretVault
from peaks.adapters.riot import qr_session
from peaks.bridge import Bridge
from peaks.domain.models import Account, Game


@pytest.fixture
def bridge(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Iterator[Bridge]:
    monkeypatch.delenv("PEAKS_DEMO", raising=False)
    monkeypatch.setattr("peaks.bridge.user_data_path", lambda *_args, **_kwargs: tmp_path)
    pepper = InMemoryPepperProvider(b"riot-sign-out-test-pepper-0123456789")
    monkeypatch.setattr(persistence, "SecretVault", lambda path: SecretVault(path, pepper_provider=pepper))
    instance = Bridge()
    instance.handle("pin", {"pin": "2468"})
    instance.handle("pin", {"pin": "2468"})
    instance._repository.add_account(Account("owner", "Player", "TEST", "euw1", puuid="owner-puuid"))
    instance._repository.add_account(Account("friend", "Friend", "TEST", "euw1", puuid="friend-puuid", is_owned=False))
    instance._load_database()
    try:
        yield instance
    finally:
        instance._vault.lock()
        instance._repository.close()


def _renderer_id(bridge: Bridge, internal_id: str) -> str:
    return bridge._renderer_account_id(internal_id)


def test_sign_out_ends_the_followed_riot_session(bridge: Bridge, monkeypatch: pytest.MonkeyPatch) -> None:
    sign_out = Mock(return_value=True)
    monkeypatch.setattr(qr_session, "sign_out_local_riot", sign_out)
    bridge._active_account_id = "owner"
    state = bridge.handle("sign_out_riot", {"accountId": _renderer_id(bridge, "owner")})
    sign_out.assert_called_once_with("owner-puuid", close_games=False)
    assert state["activeAccountId"] is None
    assert state["riotClient"]["sessionState"] == "signed_out"
    assert state["operationNotice"] == "Signed out of Riot Client"


def test_sign_out_during_a_game_needs_confirmation_to_close_it(
    bridge: Bridge, monkeypatch: pytest.MonkeyPatch,
) -> None:
    sign_out = Mock(return_value=True)
    monkeypatch.setattr(qr_session, "sign_out_local_riot", sign_out)
    bridge._active_account_id = "owner"
    bridge._game_detected = True
    bridge._current_match = {"game": "VALORANT"}
    account_id = _renderer_id(bridge, "owner")
    # Asking to close the game is a reply, not an error.
    for payload in ({"accountId": account_id}, {"accountId": account_id, "closeGame": "yes"}):
        asked = bridge.handle("sign_out_riot", payload)
        assert asked["confirmationRequired"] == "close_game"
        assert "operationNotice" not in asked
        assert asked["activeAccountId"] == account_id
    sign_out.assert_not_called()

    state = bridge.handle("sign_out_riot", {"accountId": account_id, "closeGame": True})
    sign_out.assert_called_once_with("owner-puuid", close_games=True)
    assert state["activeAccountId"] is None
    assert state["gameDetected"] is False


def test_sign_out_skips_watched_players(bridge: Bridge, monkeypatch: pytest.MonkeyPatch) -> None:
    sign_out = Mock(return_value=True)
    monkeypatch.setattr(qr_session, "sign_out_local_riot", sign_out)
    with pytest.raises(ValueError):
        bridge.handle("sign_out_riot", {"accountId": _renderer_id(bridge, "friend")})
    sign_out.assert_not_called()


def test_locked_sign_out_requires_confirmation_for_a_running_game(
    bridge: Bridge, monkeypatch: pytest.MonkeyPatch,
) -> None:
    sign_out = Mock(side_effect=[qr_session.GameCloseConfirmationRequired, True])
    monkeypatch.setattr(qr_session, "sign_out_local_riot", sign_out)
    bridge.handle("lock", {})
    with pytest.raises(ValueError):
        bridge.handle("sign_out_riot", {"accountId": "owner"})
    handle = _renderer_id(bridge, "owner")
    reply = bridge.handle("sign_out_riot", {"accountId": handle})
    assert reply["confirmationRequired"] == "close_game"
    assert reply["locked"] and reply["accounts"] == []
    reply = bridge.handle("sign_out_riot", {"accountId": handle, "closeGame": True})
    sign_out.assert_called_with("owner-puuid", close_games=True)
    assert reply["locked"] and reply["operationNotice"] == "Signed out of Riot Client"


def test_locked_quit_closes_only_the_requested_game(bridge: Bridge, monkeypatch: pytest.MonkeyPatch) -> None:
    close = Mock()
    monkeypatch.setattr(qr_session, "close_running_games", close)
    monkeypatch.setattr(qr_session, "running_riot_games", lambda: [Game.TFT])
    with pytest.raises(PermissionError):
        bridge.handle("close_locked_game", {"game": "VALORANT"})
    bridge.handle("lock", {})
    with pytest.raises(ValueError):
        bridge.handle("close_locked_game", {"game": "RiotClientServices.exe"})
    progress = bridge.handle("close_locked_game", {"game": "VALORANT"})
    close.assert_called_once_with(Game.VALORANT)
    assert progress["runningGames"] == ["Teamfight Tactics"]
    assert bridge.state()["locked"] is True


def test_demo_sign_out_clears_the_active_account_until_reconnect(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("PEAKS_DEMO", "1")
    demo = Bridge()
    demo.handle("pin", {"pin": "2580"})
    account_id = demo.state()["activeAccountId"]
    assert account_id
    assert demo.state()["gameDetected"] is True
    signed_out = demo.handle("sign_out_riot", {"accountId": account_id, "closeGame": True})
    assert signed_out["activeAccountId"] is None
    assert signed_out["gameDetected"] is False
    demo.handle("connect_riot_client", {"accountId": account_id})
    assert demo.state()["activeAccountId"] == account_id

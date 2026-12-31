from __future__ import annotations

import json
import subprocess
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, call

import pytest

from peaks.adapters.persistence import Database
from peaks.adapters.riot import launcher
from peaks.adapters.riot.client import (
    EXTERNAL_SESSIONS_PATH,
    RiotClientError,
    RiotClientUnavailable,
)
from peaks.adapters.riot.discovery import RiotLockfile
from peaks.bridge import Bridge
from peaks.domain.models import Game, Settings

_READY_ENTITLEMENTS = {"subject": "selected-account", "accessToken": "test-access", "token": "test-entitlements"}
_READY_SESSION = {
    "puuid": "selected-account", "loginState": "Authorized", "actionRequired": False,
    "productContext": {"productId": "league_of_legends", "patchlineId": "live"},
}
_READY_CONFIG = {"readiness": "Ready"}
_LEAGUE_EDGE_URL = "https://league.example.invalid"
_LEAGUE_CONTEXT_CALL = call.request("PUT", "/player-session-lifecycle/v1/product-context", json_body={
    "productContext": {"productId": "league_of_legends", "patchlineId": "live"},
})
_READ_PATCH_STATE = launcher._patch_state


@pytest.fixture(autouse=True)
def no_live_riot_requests(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(launcher, "discover_riot_client", lambda: SimpleNamespace(lockfile=None, executable=None, client_process_running=False))
    monkeypatch.setattr(launcher, "RiotClientHTTP", Mock(side_effect=AssertionError("Unexpected live Riot request")))
    monkeypatch.setattr(launcher, "sleep", Mock())
    monkeypatch.setattr(launcher, "_patch_state", lambda *_args: None)


@pytest.fixture
def bridge(monkeypatch: pytest.MonkeyPatch) -> Bridge:
    monkeypatch.setenv("PEAKS_DEMO", "1")
    monkeypatch.delenv("PEAKS_DEMO_UNLOCKED", raising=False)
    monkeypatch.delenv("PEAKS_ONBOARD_PREVIEW", raising=False)
    service = Bridge()
    service.handle("pin", {"pin": "2580"})
    return service


def test_favorite_preferences_survive_database_reopen(tmp_path: Path, bridge: Bridge) -> None:
    path = tmp_path / "settings.sqlite3"
    repository = Database(path)
    bridge._repository = repository
    try:
        assert repository.get_settings().favorite_game == Game.VALORANT
        assert not repository.get_settings().auto_launch_favorite_game
        bridge.handle("settings", {"favoriteGame": "Teamfight Tactics", "autoLaunchFavoriteGame": True})
    finally:
        repository.close()
    reopened = Database(path)
    try:
        settings = reopened.get_settings()
        assert settings.favorite_game == Game.TFT
        assert settings.auto_launch_favorite_game
        bridge._repository = reopened
        bridge.settings.update(favoriteGame="VALORANT", autoLaunchFavoriteGame=False)
        bridge._load_database()
        assert bridge.settings["favoriteGame"] == "Teamfight Tactics"
        assert bridge.settings["autoLaunchFavoriteGame"] is True
    finally:
        reopened.close()


@pytest.mark.parametrize("payload", [
    {"favoriteGame": "shell.exe"}, {"favoriteGame": []}, {"favoriteGame": None},
    {"autoLaunchFavoriteGame": "true"}, {"autoLaunchFavoriteGame": 1},
    {"favoriteGame": "League of Legends", "autoLaunchFavoriteGame": "false"},
])
def test_invalid_preferences_do_not_change_state(bridge: Bridge, payload: dict[str, object]) -> None:
    before = dict(bridge.settings)
    with pytest.raises(ValueError):
        bridge.handle("settings", payload)
    assert bridge.settings == before


@pytest.mark.parametrize("command", ["connect_riot_client", "connect_riot_qr_image"])
@pytest.mark.parametrize("enabled", [False, True])
def test_launch_only_follows_successful_sign_in(
    bridge: Bridge, monkeypatch: pytest.MonkeyPatch, command: str, enabled: bool,
) -> None:
    events: list[str] = []
    monkeypatch.setattr(bridge, "_connect_riot_client", lambda *_args: events.append("approved"))
    launch = Mock(side_effect=lambda **_kwargs: events.append("launch") or "Launch request sent to Riot Client.")
    monkeypatch.setattr(bridge, "_launch_favorite_game", launch)
    bridge.handle("settings", {"autoLaunchFavoriteGame": enabled})
    result = bridge.handle(command, {"accountId": bridge.accounts[0]["id"]})
    assert events == (["approved", "launch"] if enabled else ["approved"])
    assert result["openedAccountId"] == bridge.accounts[0]["id"]
    if enabled:
        launch.assert_called_once_with(after_qr_account_id=bridge.accounts[0]["id"], game=None)


@pytest.mark.parametrize("command", ["connect_riot_client", "connect_riot_qr_image"])
@pytest.mark.parametrize("enabled", [False, True])
@pytest.mark.parametrize("account_favorite", [None, "League of Legends"])
def test_automatic_launch_follows_qr_approval_and_uses_selected_identity(
    bridge: Bridge, monkeypatch: pytest.MonkeyPatch, command: str, enabled: bool, account_favorite: str | None,
) -> None:
    account = bridge.accounts[0]
    account.update(puuid="selected-account", region="pbe1", favoriteGame=account_favorite)
    account.pop("leagueRegion", None)
    events = []
    monkeypatch.setattr(bridge, "_connect_riot_client", lambda *_args: events.append("approved"))
    monkeypatch.setattr(bridge, "state", lambda: {})
    launch = Mock(side_effect=lambda *_args, **_kwargs: events.append("launch"))
    monkeypatch.setattr(launcher, "launch_game", launch)
    bridge.settings.update(autoLaunchFavoriteGame=enabled, favoriteGame="Teamfight Tactics")
    bridge.demo = False
    bridge.handle(command, {"accountId": account["id"]})
    assert events == (["approved", "launch"] if enabled else ["approved"])
    if enabled:
        launch.assert_called_once_with(
            account_favorite or "Teamfight Tactics", expected_puuid="selected-account", league_region="PBE",
        )
    else:
        launch.assert_not_called()


def test_no_launch_on_failed_sign_in_or_unrelated_actions(bridge: Bridge, monkeypatch: pytest.MonkeyPatch) -> None:
    launch = Mock()
    monkeypatch.setattr(bridge, "_launch_favorite_game", launch)
    monkeypatch.setattr(bridge, "_connect_riot_client", Mock(side_effect=RuntimeError("QR failed")))
    bridge.handle("settings", {"autoLaunchFavoriteGame": True, "favoriteGame": "League of Legends"})
    bridge.handle("state", {})
    bridge.handle("activity", {})
    bridge.handle("pin", {"pin": "2580"})
    with pytest.raises(RuntimeError, match="QR failed"):
        bridge.handle("connect_riot_client", {"accountId": bridge.accounts[0]["id"]})
    launch.assert_not_called()


def test_launch_failure_preserves_approved_connection(bridge: Bridge, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(bridge, "_launch_favorite_game", Mock(side_effect=OSError("private path")))
    bridge.handle("settings", {"autoLaunchFavoriteGame": True})
    result = bridge.handle("connect_riot_client", {"accountId": bridge.accounts[0]["id"]})
    assert result["openedAccountId"] == bridge.accounts[0]["id"]
    assert "connected" in result["operationNotice"]
    assert "could not be launched" in result["operationWarning"]
    assert "private path" not in json.dumps(result)


@pytest.mark.parametrize("account_favorite", [None, "VALORANT"])
def test_manual_launch_uses_saved_favorite_and_requires_unlock(
    bridge: Bridge, monkeypatch: pytest.MonkeyPatch, account_favorite: str | None,
) -> None:
    launch = Mock()
    monkeypatch.setattr(launcher, "launch_game", launch)
    bridge.handle("settings", {"favoriteGame": "League of Legends"})
    bridge._active_account_id = bridge.accounts[0]["id"]
    bridge.accounts[0]["favoriteGame"] = account_favorite
    bridge.demo = False
    result = bridge.handle("launch_favorite_game", {"executable": "arbitrary.exe"})
    launch.assert_called_once_with(account_favorite or "League of Legends")
    assert result["operationNotice"] == "Launch request sent to Riot Client."
    # The sidebar launches the other games directly, but only allowlisted ones.
    bridge.handle("launch_favorite_game", {"game": "Teamfight Tactics", "executable": "arbitrary.exe"})
    assert launch.call_args.args == (Game.TFT.value,)
    with pytest.raises(ValueError):
        bridge.handle("launch_favorite_game", {"game": "arbitrary.exe"})
    assert launch.call_count == 2
    bridge.handle("lock", {})
    with pytest.raises(PermissionError):
        bridge.handle("launch_favorite_game", {})
    assert launch.call_count == 2


def test_preview_never_starts_a_real_game(bridge: Bridge, monkeypatch: pytest.MonkeyPatch) -> None:
    launch = Mock()
    monkeypatch.setattr(launcher, "launch_game", launch)
    assert "preview mode" in bridge.handle("launch_favorite_game", {})["operationNotice"]
    launch.assert_not_called()
    assert Settings.from_dict({}).favorite_game == Game.VALORANT
    assert not Settings.from_dict({"auto_launch_favorite_game": "false"}).auto_launch_favorite_game


@pytest.mark.parametrize("favorite", ["Teamfight Tactics", "ask"])
def test_active_account_launch_is_bound_to_the_selected_identity(
    bridge: Bridge, monkeypatch: pytest.MonkeyPatch, favorite: str,
) -> None:
    account = bridge.accounts[0]
    account.update(puuid="selected-account", leagueRegion="PBE", favoriteGame=favorite)
    bridge.demo = False
    bridge._active_account_id = str(account["id"])
    renderer_id = bridge._renderer_account_id(bridge._active_account_id)
    launch = Mock()
    reconnect = Mock(side_effect=AssertionError("An active account must not reconnect before launch"))
    monkeypatch.setattr(bridge, "_connect_riot_client", reconnect)
    monkeypatch.setattr(launcher, "launch_game", launch)

    payload = {"accountId": renderer_id}
    if favorite == "ask":
        bridge.handle("launch_favorite_game", payload)
        launch.assert_not_called()
        payload["game"] = "Teamfight Tactics"
    bridge.handle("launch_favorite_game", payload)
    expected_game = Game.TFT.value if favorite == "ask" else favorite
    launch.assert_called_once_with(expected_game, expected_puuid="selected-account", league_region="PBE")
    bridge._active_account_id = None
    with pytest.raises(ValueError, match="no longer signed in"):
        bridge.handle("launch_favorite_game", payload)
    assert launch.call_count == 1
    reconnect.assert_not_called()


@pytest.fixture
def local_riot_client(monkeypatch: pytest.MonkeyPatch) -> Mock:
    lock = RiotLockfile("Riot Client", 42, 12345, "local-test-secret")
    monkeypatch.setattr(launcher.platform, "system", lambda: "Windows")
    monkeypatch.setattr(launcher, "discover_riot_client", lambda: SimpleNamespace(lockfile=lock, executable=None))
    client = Mock()
    client.lockfile = lock
    session = {**_READY_SESSION}
    client.get_json.side_effect = lambda path: (
        True if path.endswith("/eligibility") else _READY_ENTITLEMENTS
        if path == "/entitlements/v1/token" else session
        if path == "/player-session-lifecycle/v1/session" else _READY_CONFIG
        if path == "/client-config/v1/status/player" else _LEAGUE_EDGE_URL
        if path == "/client-config/v2/config/lol.client_settings.league_edge.url" else {"subject": "selected-account"}
    )
    client.request.return_value = SimpleNamespace(status_code=200)

    def request(method: str, _path: str, **kwargs: object) -> SimpleNamespace:
        if _path == "/player-session-lifecycle/v1/product-context":
            session["productContext"] = kwargs["json_body"]["productContext"]
        return client.request.return_value

    client.request.side_effect = request
    factory = Mock()
    factory.return_value.__enter__ = Mock(return_value=client)
    factory.return_value.__exit__ = Mock(return_value=False)
    monkeypatch.setattr(launcher, "RiotClientHTTP", factory)
    monkeypatch.setattr(launcher.subprocess, "Popen", Mock(side_effect=AssertionError("Must launch through the Play API")))
    return client


@pytest.mark.parametrize(("game", "product"), [
    (Game.VALORANT, "valorant"), (Game.LEAGUE_OF_LEGENDS, "league_of_legends"), (Game.TFT, "teamfighttactics"),
])
def test_running_client_launches_the_game_through_play_api(local_riot_client: Mock, game: Game, product: str) -> None:
    launcher.launch_game(game, expected_puuid="selected-account")
    assert local_riot_client.method_calls == [
        call.get_json("/rso-auth/v1/authorization"),
        call.get_json("/entitlements/v1/token"),
        *([call.get_json(launcher.PLAYER_SESSION_PATH)] if game != Game.VALORANT else []),
        *([
            call.request("PUT", "/player-session-lifecycle/v1/product-context", json_body={
                "productContext": {"productId": product, "patchlineId": "live"},
            }),
            call.get_json("/player-session-lifecycle/v1/session"),
        ] if game != Game.TFT else []),
        call.get_json("/client-config/v1/status/player"),
        *([call.get_json("/client-config/v2/config/lol.client_settings.league_edge.url")] if game == Game.LEAGUE_OF_LEGENDS else []),
        call.get_json(f"/product-launcher/v1/products/{product}/patchlines/live/eligibility"),
        call.request("POST", f"/product-launcher/v1/products/{product}/patchlines/live"),
    ]
    assert local_riot_client.timeout == 30.0
    launcher.sleep.assert_not_called()


@pytest.mark.parametrize(("game", "product"), [
    (Game.VALORANT, "valorant"), (Game.LEAGUE_OF_LEGENDS, "league_of_legends"), (Game.TFT, "teamfighttactics"),
])
def test_locked_launch_uses_the_existing_session_for_each_game(
    bridge: Bridge, local_riot_client: Mock, game: Game, product: str,
) -> None:
    account = bridge.accounts[0]
    account["puuid"] = "selected-account"
    bridge.demo = False
    payload = {"accountId": bridge._renderer_account_id(account["id"]), "game": game.label}
    with pytest.raises(PermissionError):
        bridge.handle("launch_locked_game", payload)
    bridge.handle("lock", {})
    with pytest.raises(ValueError, match="supported game"):
        bridge.handle("launch_locked_game", {**payload, "game": "shell.exe"})
    assert bridge.handle("launch_locked_game", payload)["operationNotice"] == "Launch request sent to Riot Client."
    local_riot_client.request.assert_any_call("POST", f"/product-launcher/v1/products/{product}/patchlines/live")
    assert bridge.state()["locked"] is True


@pytest.mark.parametrize("signed_in_subject", [None, "different-account"])
def test_locked_launch_with_stale_identity_asks_for_unlock_without_starting_anything(
    bridge: Bridge, local_riot_client: Mock, signed_in_subject: str | None,
) -> None:
    bridge.demo = False
    account = bridge.accounts[0]
    account["puuid"] = "selected-account"
    bridge.handle("lock", {})
    local_riot_client.get_json.side_effect = [{"subject": signed_in_subject}]
    reply = bridge.handle("launch_locked_game", {
        "accountId": bridge._renderer_account_id(account["id"]), "game": "VALORANT",
    })
    assert reply["gameLaunchUpdate"] == {"game": "VALORANT", "phase": "reconnect"}
    local_riot_client.request.assert_not_called()
    assert bridge.state()["locked"] is True


def test_locked_launch_retries_an_unavailable_client_without_requesting_sign_in(local_riot_client: Mock) -> None:
    read = local_riot_client.get_json.side_effect

    def interrupted_read(path: str) -> object:
        local_riot_client.get_json.side_effect = read
        raise RiotClientUnavailable("Riot restarting")

    local_riot_client.get_json.side_effect = interrupted_read
    launcher.launch_game(Game.TFT, expected_puuid="selected-account", require_existing_session=True)
    launcher.sleep.assert_called_once_with(0.5)
    local_riot_client.request.assert_called_once_with("POST", "/product-launcher/v1/products/teamfighttactics/patchlines/live")


def test_locked_launch_cannot_start_an_update_when_riot_requires_action(
    local_riot_client: Mock, monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setattr(launcher, "_patch_state", Mock(return_value={"state": "OutOfDate"}))
    local_riot_client.get_json.side_effect = [
        {"subject": "selected-account"}, _READY_ENTITLEMENTS, {**_READY_SESSION, "actionRequired": True},
    ]
    with pytest.raises(RuntimeError, match="needs attention"):
        launcher.launch_game(Game.TFT, expected_puuid="selected-account", require_existing_session=True)
    local_riot_client.request.assert_not_called()


def test_locked_badge_survives_an_unavailable_client_read_without_exposing_vault_data(bridge: Bridge) -> None:
    account = bridge.accounts[0]
    bridge.demo = False
    service = Mock(riot_session_state="active")
    service.active_riot_subject.return_value = account["puuid"]
    bridge._current_game_service = service
    bridge.handle("lock", {})

    status = bridge.handle("locked_riot_status", {})
    assert {"id", "riotId"} <= status["account"].keys() <= {"id", "riotId", "accountIcon", "equippedIcons"}
    assert status["account"]["id"] == bridge._renderer_account_id(account["id"])
    assert bridge.handle("state", {})["accounts"] == []
    with pytest.raises(PermissionError):
        bridge.handle("connect_riot_client", {"accountId": status["account"]["id"]})
    service.active_riot_subject.return_value = None
    service.riot_session_state = "unavailable"
    assert bridge.handle("locked_riot_status", {})["account"] == status["account"]
    bridge.settings["streamerMode"] = True
    assert bridge.handle("locked_riot_status", {})["account"] == {"id": status["account"]["id"]}
    service.riot_session_state = "signed_out"
    assert bridge.handle("locked_riot_status", {})["account"] is None
    service.riot_session_state = "unavailable"
    assert bridge.handle("locked_riot_status", {})["account"] is None
    service.active_riot_subject.return_value = account["puuid"]
    service.riot_session_state = "active"
    assert bridge.handle("locked_riot_status", {})["account"] == {"id": status["account"]["id"]}


@pytest.mark.parametrize(("game", "product"), [
    (Game.LEAGUE_OF_LEGENDS, "league_of_legends"), (Game.TFT, "teamfighttactics"),
])
@pytest.mark.parametrize(("userinfo", "patchline"), [
    ({"sub": "selected-account", "lol": {"cpid": "PBE1"}}, "pbe"),
    ({"sub": "previous-account", "lol": {"cpid": "PBE1"}}, "live"),
])
def test_manual_launch_routes_the_authenticated_account(
    local_riot_client: Mock, game: Game, product: str, userinfo: dict[str, object], patchline: str,
) -> None:
    get_json = local_riot_client.get_json.side_effect

    def with_userinfo(path: str) -> object:
        response = get_json(path)
        return {**response, "userInfo": userinfo} if path == launcher.PLAYER_SESSION_PATH else response

    local_riot_client.get_json.side_effect = with_userinfo
    launcher.launch_game(game)

    product_path = f"/product-launcher/v1/products/{product}/patchlines/{patchline}"
    local_riot_client.get_json.assert_any_call(f"{product_path}/eligibility")
    assert local_riot_client.request.call_args_list == [
        *([call("PUT", "/player-session-lifecycle/v1/product-context", json_body={
            "productContext": {"productId": product, "patchlineId": patchline},
        })] if game == Game.LEAGUE_OF_LEGENDS else []),
        call("POST", product_path),
    ]


def test_standalone_tft_launches_without_a_league_session(local_riot_client: Mock) -> None:
    # Riot's own Play leaves the session at PendingProductContext for TFT; Peaks
    # must neither force League's context nor wait for League's configuration.
    local_riot_client.get_json.side_effect = [
        {"subject": "selected-account"}, _READY_ENTITLEMENTS, _READY_SESSION, {"readiness": "NotReady"},
        {"subject": "selected-account"}, _READY_ENTITLEMENTS, _READY_CONFIG, True,
    ]
    launcher.launch_game(Game.TFT, expected_puuid="selected-account")
    assert launcher.sleep.call_args_list == [call(0.5)]
    assert local_riot_client.request.call_args_list == [
        call("POST", "/product-launcher/v1/products/teamfighttactics/patchlines/live"),
    ]
    requested = [entry.args[0] for entry in local_riot_client.get_json.call_args_list]
    assert requested.count(launcher.PLAYER_SESSION_PATH) == 1
    assert not any("league_edge" in route for route in requested)


def test_local_client_can_finish_its_poll_after_the_initial_delay(local_riot_client: Mock) -> None:
    local_riot_client.get_json.side_effect = [
        RiotClientError("Not authenticated", status_code=404), {}, {"subject": "previous-account"},
        {"subject": "selected-account"}, _READY_ENTITLEMENTS, _READY_SESSION, _READY_SESSION, _READY_CONFIG, _LEAGUE_EDGE_URL, True,
    ]
    launcher.launch_game(Game.LEAGUE_OF_LEGENDS, expected_puuid="selected-account")
    assert launcher.sleep.call_args_list == [call(0.5)] * 3
    assert local_riot_client.request.call_args_list == [
        _LEAGUE_CONTEXT_CALL,
        call("POST", "/product-launcher/v1/products/league_of_legends/patchlines/live"),
    ]


def test_pending_or_wrong_identity_never_launches_a_game(local_riot_client: Mock) -> None:
    local_riot_client.get_json.side_effect = None
    local_riot_client.get_json.return_value = {"subject": "previous-account"}
    with pytest.raises(RuntimeError, match="has not finished signing in"):
        launcher.launch_game(Game.VALORANT, expected_puuid="selected-account")
    assert local_riot_client.get_json.call_count == launcher._READINESS_POLLS
    assert launcher.sleep.call_count == launcher._READINESS_POLLS - 1
    local_riot_client.request.assert_not_called()


def test_signed_in_identity_waits_until_riot_allows_play(local_riot_client: Mock) -> None:
    local_riot_client.get_json.side_effect = [
        {"subject": "selected-account"}, _READY_ENTITLEMENTS, _READY_SESSION, _READY_SESSION, _READY_CONFIG, _LEAGUE_EDGE_URL, RiotClientError("initializing", status_code=464),
        {"subject": "selected-account"}, _READY_ENTITLEMENTS, _READY_SESSION, _READY_CONFIG, _LEAGUE_EDGE_URL, False,
        {"subject": "selected-account"}, _READY_ENTITLEMENTS, _READY_SESSION, _READY_CONFIG, _LEAGUE_EDGE_URL, True,
    ]
    launcher.launch_game(Game.LEAGUE_OF_LEGENDS, expected_puuid="selected-account")
    assert launcher.sleep.call_args_list == [call(0.5)] * 2
    assert local_riot_client.request.call_count == 2


def test_old_or_missing_game_credentials_are_not_enough_to_launch(local_riot_client: Mock) -> None:
    local_riot_client.get_json.side_effect = [
        {"subject": "selected-account"}, {**_READY_ENTITLEMENTS, "subject": "previous-account"},
        {"subject": "selected-account"}, {**_READY_ENTITLEMENTS, "token": ""},
        {"subject": "selected-account"}, _READY_ENTITLEMENTS, _READY_SESSION, _READY_SESSION, _READY_CONFIG, _LEAGUE_EDGE_URL, True,
    ]
    launcher.launch_game(Game.LEAGUE_OF_LEGENDS, expected_puuid="selected-account")
    assert launcher.sleep.call_count == 2
    assert local_riot_client.request.call_count == 2


def test_waits_for_league_session_after_qr_before_play(local_riot_client: Mock) -> None:
    local_riot_client.get_json.side_effect = [
        {"subject": "selected-account"}, _READY_ENTITLEMENTS, _READY_SESSION, {**_READY_SESSION, "loginState": "PendingProductContext"},
        {"subject": "selected-account"}, _READY_ENTITLEMENTS, {**_READY_SESSION, "loginState": "PendingAffinityData"},
        {"subject": "selected-account"}, _READY_ENTITLEMENTS, _READY_SESSION, _READY_CONFIG, _LEAGUE_EDGE_URL, True,
    ]
    launcher.launch_game(Game.LEAGUE_OF_LEGENDS, expected_puuid="selected-account")
    assert launcher.sleep.call_args_list == [call(0.5)] * 2
    assert local_riot_client.request.call_args_list == [
        _LEAGUE_CONTEXT_CALL,
        call("POST", "/product-launcher/v1/products/league_of_legends/patchlines/live"),
    ]


def test_waits_for_player_config_before_league_reads_it_once_at_startup(local_riot_client: Mock) -> None:
    local_riot_client.get_json.side_effect = [
        {"subject": "selected-account"}, _READY_ENTITLEMENTS, _READY_SESSION, _READY_SESSION, {"readiness": "NotReady"},
        {"subject": "selected-account"}, _READY_ENTITLEMENTS, _READY_SESSION, _READY_CONFIG, None,
        {"subject": "selected-account"}, _READY_ENTITLEMENTS, _READY_SESSION, _READY_CONFIG, _LEAGUE_EDGE_URL, True,
    ]
    launcher.launch_game(Game.LEAGUE_OF_LEGENDS, expected_puuid="selected-account")
    assert launcher.sleep.call_args_list == [call(0.5)] * 2
    assert local_riot_client.request.call_args_list == [
        _LEAGUE_CONTEXT_CALL,
        call("POST", "/product-launcher/v1/products/league_of_legends/patchlines/live"),
    ]


@pytest.mark.parametrize("session_change", [
    {"puuid": "previous-account"}, {"actionRequired": True},
    {"loginState": "PendingEulaAcceptance"}, {"productContext": {"productId": "valorant", "patchlineId": "live"}},
])
def test_unready_game_session_never_launches(local_riot_client: Mock, session_change: dict[str, object]) -> None:
    unready = {**_READY_SESSION, **session_change}
    local_riot_client.get_json.side_effect = [
        {"subject": "selected-account"}, _READY_ENTITLEMENTS, _READY_SESSION, unready,
        *([{"subject": "selected-account"}, _READY_ENTITLEMENTS, unready] * (launcher._READINESS_POLLS - 1)),
    ]
    with pytest.raises(RuntimeError, match="has not finished signing in"):
        launcher.launch_game(Game.LEAGUE_OF_LEGENDS, expected_puuid="selected-account")
    assert local_riot_client.request.call_args_list == [_LEAGUE_CONTEXT_CALL]


def test_rejected_product_context_does_not_start_an_empty_client(local_riot_client: Mock) -> None:
    local_riot_client.request.return_value = SimpleNamespace(status_code=400)
    with pytest.raises(RuntimeError, match="could not prepare the game session"):
        launcher.launch_game(Game.LEAGUE_OF_LEGENDS, expected_puuid="selected-account")
    assert local_riot_client.request.call_args_list == [_LEAGUE_CONTEXT_CALL]


def test_slow_play_is_never_retried_and_does_not_use_short_readiness_timeout(local_riot_client: Mock) -> None:
    def play(method: str, *_args: object, **_kwargs: object) -> SimpleNamespace:
        if method == "PUT":
            return SimpleNamespace(status_code=201)
        assert local_riot_client.timeout == 30.0
        raise RiotClientError("timed out")
    local_riot_client.request.side_effect = play
    with pytest.raises(RuntimeError, match="could not start the game"):
        launcher.launch_game(Game.LEAGUE_OF_LEGENDS, expected_puuid="selected-account")
    assert local_riot_client.request.call_count == 2


def test_play_timeout_checks_riot_running_session_without_sending_play_again(local_riot_client: Mock) -> None:
    read = local_riot_client.get_json.side_effect
    sessions = iter([{}, {}, {}, {
        "launch-session": {"productId": "valorant", "patchlineId": "live", "phase": "Idle"},
    }])

    def get_json(path: str) -> object:
        if path == EXTERNAL_SESSIONS_PATH:
            return next(sessions)
        if path == "/product-launcher/v1/is-launch-request-pending":
            return True
        if path == launcher.PLAYER_SESSION_PATH:
            return {**_READY_SESSION, "productContext": {"productId": "valorant", "patchlineId": "live"}}
        return read(path)

    local_riot_client.get_json.side_effect = get_json
    local_riot_client.request.side_effect = [SimpleNamespace(status_code=200), RiotClientUnavailable("slow Play")]

    assert launcher.launch_game(Game.VALORANT, expected_puuid="selected-account") is None
    assert [entry.args[0] for entry in local_riot_client.request.call_args_list] == ["PUT", "POST"]
    local_riot_client.get_json.assert_any_call(EXTERNAL_SESSIONS_PATH)
    local_riot_client.get_json.assert_any_call("/product-launcher/v1/is-launch-request-pending")


def test_launch_reacquires_client_before_play(local_riot_client: Mock, monkeypatch: pytest.MonkeyPatch) -> None:
    old = local_riot_client.lockfile
    new = RiotLockfile("Riot Client", 43, 12346, "new-local-test-secret")
    factory = launcher.RiotClientHTTP
    current = Mock()
    current.lockfile = new
    current.get_json.side_effect = local_riot_client.get_json.side_effect
    current.request.side_effect = local_riot_client.request.side_effect
    factory.return_value.__enter__.side_effect = [local_riot_client, current]
    local_riot_client.get_json.side_effect = RiotClientUnavailable("Riot restarting")
    monkeypatch.setattr(launcher, "discover_riot_client", Mock(side_effect=[
        SimpleNamespace(lockfile=old), SimpleNamespace(lockfile=None), SimpleNamespace(lockfile=new),
    ]))

    launcher.launch_game(Game.LEAGUE_OF_LEGENDS, expected_puuid="selected-account")

    assert [entry.args[0] for entry in factory.call_args_list] == [old, new]
    local_riot_client.request.assert_not_called()
    current.request.assert_any_call("POST", "/product-launcher/v1/products/league_of_legends/patchlines/live")


@pytest.mark.parametrize(("initial", "start_update"), [("OutOfDate", True), ("Updating", False), ("Paused", False)])
@pytest.mark.parametrize("locked", [False, True])
def test_game_update_resumes_only_matching_account_and_game(
    local_riot_client: Mock, monkeypatch: pytest.MonkeyPatch, initial: str, start_update: bool, locked: bool,
) -> None:
    monkeypatch.setattr(launcher, "_patch_state", _READ_PATCH_STATE)
    target = "/products/teamfighttactics/patchlines/pbe"
    patch = {"state": initial, "launchable": False, "error": None}
    read = local_riot_client.get_json.side_effect

    def get_json(path: str) -> object:
        if path == f"/patch-proxy/v2/patch-states{target}":
            return patch
        if path == EXTERNAL_SESSIONS_PATH:
            return {}
        return read(path)

    local_riot_client.get_json.side_effect = get_json
    pending = launcher.launch_game(
        Game.TFT, expected_puuid="selected-account", league_region="PBE", require_existing_session=locked,
    )
    assert pending == launcher.PendingGameLaunch(Game.TFT, "selected-account", "pbe", locked)
    assert local_riot_client.request.call_args_list == (
        [call("PUT", f"/patch-proxy/v2/priority-patch{target}", json_body={})] if start_update else []
    )
    local_riot_client.request.reset_mock()
    patch["state"] = "Updating"
    assert launcher.resume_game_launch(pending) is pending
    local_riot_client.request.assert_not_called()
    patch.update(state="UpToDate", launchable=True)
    assert launcher.resume_game_launch(pending) is None
    local_riot_client.request.assert_called_once_with("POST", f"/product-launcher/v1{target}")


def test_locked_update_can_wait_out_a_temporary_failure_but_stops_on_sign_out(
    bridge: Bridge, local_riot_client: Mock, monkeypatch: pytest.MonkeyPatch,
) -> None:
    bridge.demo = False
    bridge.handle("lock", {})
    monkeypatch.setattr(bridge, "_poll_activity", Mock())
    bridge._pending_game_launch = launcher.PendingGameLaunch(Game.TFT, "selected-account", "live", True)
    local_riot_client.get_json.side_effect = RiotClientUnavailable("Riot restarting")
    assert bridge.handle("activity", {})["gameLaunchPending"] is True
    local_riot_client.get_json.side_effect = [{}]
    assert bridge.handle("activity", {})["gameLaunchPending"] is False
    assert bridge._game_update_notice == {"game": "Teamfight Tactics", "phase": "reconnect"}
    local_riot_client.request.assert_not_called()


def test_bridge_advances_queued_launch_once_on_activity_poll(bridge: Bridge, monkeypatch: pytest.MonkeyPatch) -> None:
    account = bridge.accounts[0]
    account["puuid"] = "selected-account"
    bridge.demo = False
    monkeypatch.setattr(bridge, "_connect_riot_client", Mock())
    monkeypatch.setattr(bridge, "_poll_activity", Mock())
    pending = launcher.PendingGameLaunch(Game.VALORANT, "selected-account", "live")
    monkeypatch.setattr(launcher, "launch_game", Mock(return_value=pending))
    resume = Mock(side_effect=[pending, None])
    monkeypatch.setattr(launcher, "resume_game_launch", resume)
    bridge.settings["autoLaunchFavoriteGame"] = True

    reply = bridge.handle("connect_riot_client", {"accountId": bridge._renderer_account_id(account["id"])})
    assert reply["gameLaunchUpdate"] == {"game": "VALORANT", "phase": "waiting"}
    assert reply["gameLaunchPending"] is True
    assert "Launch request sent" not in reply["operationNotice"]
    assert bridge.handle("activity", {})["gameLaunchUpdate"]["phase"] == "waiting"
    assert bridge.handle("activity", {})["gameLaunchUpdate"]["phase"] == "launched"
    assert bridge.handle("activity", {})["gameLaunchPending"] is False
    assert resume.call_args_list == [call(pending), call(pending)]


def test_game_update_does_not_launch_for_a_different_account(local_riot_client: Mock) -> None:
    pending = launcher.PendingGameLaunch(Game.VALORANT, "other-account", "live")
    with pytest.raises(RuntimeError, match="changed accounts"):
        launcher.resume_game_launch(pending)
    local_riot_client.request.assert_not_called()


def test_play_that_races_an_update_queues_the_game(local_riot_client: Mock, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(launcher, "_patch_state", Mock(side_effect=[
        {"state": "UpToDate", "launchable": True}, {"state": "OutOfDate", "launchable": False},
    ]))
    local_riot_client.request.side_effect = [SimpleNamespace(status_code=424), SimpleNamespace(status_code=204)]

    assert launcher.launch_game(Game.TFT, expected_puuid="selected-account") == launcher.PendingGameLaunch(Game.TFT, "selected-account", "live")
    assert local_riot_client.request.call_args_list == [
        call("POST", "/product-launcher/v1/products/teamfighttactics/patchlines/live"),
        call("PUT", "/patch-proxy/v2/priority-patch/products/teamfighttactics/patchlines/live", json_body={}),
    ]


def test_failed_update_never_sends_play(local_riot_client: Mock, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(launcher, "_patch_state", Mock(return_value={
        "state": "OutOfDate", "error": {"message": "private error"},
    }))
    pending = launcher.PendingGameLaunch(Game.VALORANT, "selected-account", "live")
    with pytest.raises(RuntimeError, match="could not update the game"):
        launcher.resume_game_launch(pending)
    local_riot_client.request.assert_not_called()


@pytest.mark.parametrize("status", [400, 401, 409, 500])
def test_rejected_play_is_not_reported_as_a_success(local_riot_client: Mock, status: int) -> None:
    local_riot_client.request.side_effect = [SimpleNamespace(status_code=201), SimpleNamespace(status_code=status)]
    with pytest.raises(RuntimeError, match="could not start the game"):
        launcher.launch_game(Game.LEAGUE_OF_LEGENDS, expected_puuid="selected-account")
    assert local_riot_client.request.call_count == 2


def test_auto_launch_does_not_fall_back_to_a_product_page(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(launcher.platform, "system", lambda: "Windows")
    spawn = Mock()
    monkeypatch.setattr(launcher.subprocess, "Popen", spawn)
    with pytest.raises(RuntimeError, match="not ready after sign-in"):
        launcher.launch_game(Game.TFT, expected_puuid="selected-account")
    spawn.assert_not_called()


@pytest.mark.parametrize(("game", "product"), [
    (Game.VALORANT, "valorant"), (Game.LEAGUE_OF_LEGENDS, "league_of_legends"), (Game.TFT, "teamfighttactics"),
])
def test_launch_uses_riot_shortcut_arguments(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, game: Game, product: str,
) -> None:
    executable = tmp_path / "Riot Client" / "RiotClientServices.exe"
    monkeypatch.setattr(launcher.platform, "system", lambda: "Windows")
    monkeypatch.setattr(launcher, "find_riot_executable", lambda: executable)
    spawn = Mock()
    monkeypatch.setattr(launcher.subprocess, "Popen", spawn)
    launcher.launch_game(game)
    assert spawn.call_args.args[0] == [str(executable), f"--launch-product={product}", "--launch-patchline=live"]
    assert spawn.call_args.kwargs["cwd"] == executable.parent
    assert spawn.call_args.kwargs.get("shell", False) is False
    assert spawn.call_args.kwargs["stdout"] == subprocess.DEVNULL


def test_manifest_discovery_handles_custom_install_and_ignores_other_executables(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch,
) -> None:
    executable = tmp_path / "Custom Games" / "Riot Client" / "RiotClientServices.exe"
    executable.parent.mkdir(parents=True)
    executable.touch()
    unrelated = tmp_path / "other.exe"
    unrelated.touch()
    manifest = tmp_path / "Riot Games" / "RiotClientInstalls.json"
    manifest.parent.mkdir()
    manifest.write_text(json.dumps({"rc_default": str(unrelated), "rc_live": str(executable)}))
    monkeypatch.setenv("PROGRAMDATA", str(tmp_path))
    monkeypatch.delenv("ALLUSERSPROFILE", raising=False)
    monkeypatch.setattr(launcher, "discover_riot_client", lambda: SimpleNamespace(executable=None))
    monkeypatch.setattr(launcher, "default_paths", lambda: SimpleNamespace(executables=()))
    assert launcher.find_riot_executable() == executable
    executable.unlink()
    assert launcher.find_riot_executable() is None


def test_launch_failures_are_actionable_and_hide_local_paths(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(launcher.platform, "system", lambda: "Windows")
    monkeypatch.setattr(launcher, "find_riot_executable", lambda: None)
    spawn = Mock(side_effect=OSError("private path"))
    monkeypatch.setattr(launcher.subprocess, "Popen", spawn)
    with pytest.raises(RuntimeError, match="not found"):
        launcher.launch_game(Game.TFT)
    spawn.assert_not_called()
    with pytest.raises(ValueError):
        launcher.launch_game("arbitrary.exe")
    monkeypatch.setattr(launcher, "find_riot_executable", lambda: Path("C:/Riot Client/RiotClientServices.exe"))
    with pytest.raises(RuntimeError, match="could not start") as failure:
        launcher.launch_game(Game.VALORANT)
    assert "private path" not in str(failure.value)
    monkeypatch.setattr(launcher.platform, "system", lambda: "Linux")
    with pytest.raises(RuntimeError, match="Windows only"):
        launcher.launch_game(Game.VALORANT)


def test_game_launch_mode_persists_and_derives_legacy_flag() -> None:
    assert Settings.from_dict({"auto_launch_favorite_game": True}).game_launch_mode == "favorite"
    assert Settings.from_dict({}).game_launch_mode == "off"
    ask = Settings.from_dict({"game_launch_mode": "ask", "auto_launch_favorite_game": True})
    assert ask.game_launch_mode == "ask" and not ask.auto_launch_favorite_game


@pytest.mark.parametrize(("mode", "account_favorite", "game", "expected"), [
    ("ask", None, "League of Legends", "League of Legends"),
    ("ask", None, None, None),
    ("ask", None, "shell.exe", None),
    ("off", None, "VALORANT", None),
    ("favorite", None, "VALORANT", "Teamfight Tactics"),
    ("off", "ask", "VALORANT", "VALORANT"),
    ("favorite", "ask", "League of Legends", "League of Legends"),
    ("favorite", "ask", None, None),
    ("favorite", "ask", "shell.exe", None),
])
def test_launch_mode_decides_the_game_after_sign_in(
    bridge: Bridge, monkeypatch: pytest.MonkeyPatch, mode: str, account_favorite: str | None,
    game: str | None, expected: str | None,
) -> None:
    monkeypatch.setattr(bridge, "_connect_riot_client", lambda *_args: None)
    launched: list[object] = []
    monkeypatch.setattr(
        bridge, "_launch_favorite_game",
        lambda **kwargs: launched.append(kwargs.get("game") or bridge.settings["favoriteGame"]) or "sent",
    )
    bridge.handle("settings", {"gameLaunchMode": mode, "favoriteGame": "Teamfight Tactics"})
    assert bridge.settings["autoLaunchFavoriteGame"] is (mode == "favorite")
    account = bridge.accounts[0]
    account["favoriteGame"] = account_favorite
    payload = {"accountId": account["id"]} | ({"game": game} if game else {})
    bridge.handle("connect_riot_client", payload)
    assert launched == ([expected] if expected else [])


def test_invalid_launch_mode_is_rejected(bridge: Bridge) -> None:
    with pytest.raises(ValueError):
        bridge.handle("settings", {"gameLaunchMode": "always"})

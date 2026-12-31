from __future__ import annotations

from unittest.mock import Mock

import pytest

from peaks.adapters.persistence import Database, InMemoryPepperProvider, SecretVault
from peaks.domain import Account
from scripts.run_rune_dev import Workspace


@pytest.fixture
def workspace(tmp_path, monkeypatch):
    monkeypatch.delenv("PEAKS_DEMO", raising=False)
    vault = SecretVault(tmp_path / "vault.json", pepper_provider=InMemoryPepperProvider())
    vault.setup_pin("0123")
    vault.lock()
    with Database(tmp_path / "peaks.sqlite3") as db:
        db.add_account(Account("first", "One", "TEST", puuid="one"))
        session = Workspace(db, vault)
        session._poll_activity = Mock()
        session._locked_running_games = Mock(return_value=[])
        session._connect_riot_client = Mock()
        session._launch_favorite_game = Mock(return_value="")
        session._import_riot_session = Mock()
        try:
            yield session
        finally:
            session.shutdown()


def target(session):
    view = session.read("pin", {"pin": "0123"})
    return {"accountId": view["accounts"][0]["id"]}


def finish(session):
    session.work.result(timeout=3)
    return session.read("activity", {})


def test_refresh_is_scoped_to_the_chosen_profile_and_cannot_fallback_to_everyone(workspace):
    session = workspace
    session._refresh_owned_accounts = Mock(return_value=1)
    with pytest.raises(PermissionError):
        session.read("refresh", {"accountId": "first"})
    selected = target(session)
    for invalid in (
        {"accountId": "first"}, {"accountId": ""}, {**selected, "background": True},
        {**selected, "priorityMatchId": "other"},
    ):
        with pytest.raises(PermissionError):
            session.read("refresh", invalid)
    session._refresh_owned_accounts.assert_not_called()
    session.read("refresh", selected)
    assert finish(session)["devStatus"] == "updated"
    session._refresh_owned_accounts.assert_called_once_with(
        account_id="first", priority_match_id=None, fail_if_unavailable=True,
    )
    session.read("refresh", {})
    assert finish(session)["devStatus"] == "updated"
    assert not session._refresh_owned_accounts.call_args.kwargs["account_id"]


def test_pin_and_issued_handle_required(workspace):
    with pytest.raises(PermissionError):
        workspace.read("add_account", {})
    target(workspace)
    with pytest.raises(PermissionError):
        workspace.read("connect_riot_client", {"accountId": "first"})
    with pytest.raises(PermissionError):
        workspace.read("settings", {"streamerMode": True})
    with pytest.raises(PermissionError):
        workspace.read("reset_application", {})


def test_active_launch_skips_connection(workspace):
    account = target(workspace)
    workspace._active_account_id = "first"
    workspace.read("launch_favorite_game", {**account, "game": "VALORANT"})
    assert finish(workspace)["devStatus"] == "launched"
    workspace._connect_riot_client.assert_not_called()
    workspace._import_riot_session.assert_not_called()
    workspace._launch_favorite_game.assert_called_once_with(
        active_account_id="first", game="VALORANT"
    )


def test_web_then_connect_and_launch(workspace):
    account = target(workspace)
    workspace._active_account_id = None
    workspace.read("launch_favorite_game", {**account, "game": "Teamfight Tactics"})
    assert finish(workspace)["devStatus"] == "launched"
    workspace._import_riot_session.assert_called_once_with("first", force_sign_in=True)
    workspace._connect_riot_client.assert_called_once_with("first", None, "automatic")
    workspace._launch_favorite_game.assert_called_once_with(
        after_qr_account_id="first", game="Teamfight Tactics"
    )


def test_active_game_stops_switch(workspace):
    account = target(workspace)
    workspace._active_account_id = None
    workspace._locked_running_games.return_value = ["VALORANT"]
    workspace.read("connect_riot_client", account)
    assert finish(workspace)["devStatus"] == "game"
    workspace._connect_riot_client.assert_not_called()
    workspace._import_riot_session.assert_not_called()


def test_save_and_reopen_profile(workspace):
    account = target(workspace)
    workspace.read("settings", {"gameLaunchMode": "favorite"})
    workspace.read("settings", {"favoriteGame": "VALORANT"})
    icon = {"game": "League of Legends", "characterId": "Ahri"}
    workspace.read(
        "set_account_icon", {**account, "nickname": "Alt", "icon": icon, "favoriteGame": "ask"}
    )
    workspace.read(
        "set_account_icon", {**account, "nickname": "Main", "favoriteGame": "Teamfight Tactics"}
    )
    workspace.read("lock", {})
    with Database(workspace.repository.path) as db:
        reopened = Workspace(db, workspace.vault)
        try:
            state = reopened.read("pin", {"pin": "0123"})
            assert state["settings"]["gameLaunchMode"] == "favorite"
            row = state["accounts"][0]
            assert row["accountIcon"] == icon and row["nickname"] == "Main"
            assert row["favoriteGame"] == "Teamfight Tactics"
        finally:
            reopened.shutdown()


def test_live_detection_and_update(workspace):
    account = target(workspace)
    workspace._poll_activity = Workspace._poll_activity.__get__(workspace)
    service = Mock(active_account_puuid="one", client_status={}, riot_session_state="active")
    service.active_riot_subject.return_value = "one"
    service.detect.side_effect = [
        {"game": "VALORANT", "phase": "live", "score": score, "teams": []} for score in (1, 2)
    ]
    workspace._current_game_service = service
    workspace._refresh_completed_match_if_due = Mock()
    workspace._refresh_local_tft_history_if_due = Mock()
    for score in (1, 2):
        workspace.detect_after = 0
        workspace.read("activity", {})
        state = finish(workspace)
        assert (
            state["activeAccountId"] == account["accountId"] == state["currentMatch"]["accountId"]
        )
        assert state["currentMatch"]["score"] == score


def test_slow_connect_does_not_block_history_or_cancel(workspace):
    import threading
    from time import perf_counter

    account = target(workspace)
    waiting = threading.Event()
    release = threading.Event()

    def delayed(*_, **kwargs):
        waiting.set()
        release.wait(5)
        workspace._check_connection_cancelled()

    workspace._active_account_id = None
    workspace._import_riot_session = delayed
    try:
        workspace.read("connect_riot_client", account)
        assert waiting.wait(2)
        start = perf_counter()
        assert "matches" in workspace.read("account_activity", account)
        assert workspace.read("activity", {})["devStatus"] == "browser"
        workspace.read("cancel_connection", {})
        assert workspace._is_connection_cancelled()
        assert perf_counter() - start < 0.3
    finally:
        release.set()
    assert workspace.finish() == "cancelled"


def test_slow_detection_does_not_stall_or_swallow_a_launch(workspace):
    import threading
    from time import perf_counter

    account = target(workspace)
    workspace._active_account_id = "first"
    release = threading.Event()
    workspace.detect = lambda: release.wait(5)
    try:
        start = perf_counter()
        workspace.read("activity", {})
        workspace.read("launch_favorite_game", {**account, "game": "VALORANT"})
        assert perf_counter() - start < 0.3
    finally:
        release.set()
    assert finish(workspace)["devStatus"] == "launched"
    workspace._launch_favorite_game.assert_called_once()


def test_locked_status_does_not_send_account_or_launch_details(workspace):
    workspace._locked_riot_status = Mock(
        return_value={"sessionState": "active", "account": {"id": "first"}, "runningGames": []}
    )
    assert workspace.read("locked_riot_status", {}) == {"sessionState": "active", "runningGames": []}
    target(workspace)
    with pytest.raises(PermissionError):
        workspace.read("locked_riot_status", {})


def test_dev_entry_routes_riot_windows_to_webdriver(monkeypatch):
    from peaks.adapters.riot import browser_login
    from scripts import run_rune_dev

    monkeypatch.delenv("PEAKS_DEMO", raising=False)
    monkeypatch.setattr(browser_login, "_system_browser", False)
    system = Mock()
    legacy = Mock()
    monkeypatch.setattr(browser_login, "open_system_headed_context", system)
    monkeypatch.setattr(browser_login, "open_legacy_headed_context", legacy)

    monkeypatch.setattr(run_rune_dev, "webdriver_path", Mock())
    run_rune_dev.configure_browser()
    browser_login._open_window(
        browser_login._default_playwright_factory, profile_prefix="peaks_riot_login_"
    )
    system.assert_called_once_with(None, profile_prefix="peaks_riot_login_", start_origin=None)
    legacy.assert_not_called()


@pytest.mark.parametrize("subject, status", [("other", "mismatch"), ("one", "local_only")])
def test_local_account_choice_is_bound_to_selected_profile(workspace, subject, status):
    from types import SimpleNamespace

    account = target(workspace)
    service = Mock()
    service.add_account.return_value = SimpleNamespace(
        source="local_client", cookies=None,
        identity=SimpleNamespace(puuid=subject, game_name="One", tag_line="TEST"),
    )
    workspace._account_onboarding_factory = lambda: service
    workspace._persist_authenticated_account = Mock(wraps=workspace._persist_authenticated_account)
    workspace.read("add_account", {"source": "local_client", **account})
    result = finish(workspace)
    assert result["devStatus"] == status
    service.add_account.assert_called_once_with(source="local_client")
    if subject != "one":
        workspace._persist_authenticated_account.assert_not_called()
    else:
        workspace._persist_authenticated_account.assert_called_once()
        assert result["activeAccountId"] == account["accountId"]
    assert len(result["accounts"]) == 1
    workspace._import_riot_session.assert_not_called()


def test_local_source_reports_success_only_for_verified_session(workspace):
    from types import SimpleNamespace

    target(workspace)
    service = Mock()
    service.add_account.return_value = SimpleNamespace(
        source="local_client",
        identity=SimpleNamespace(puuid="one", game_name="One", tag_line="TEST"),
        cookies={"ssid": "placeholder", "clid": "fixture", "sub": "one"},
    )
    workspace._account_onboarding_factory = lambda: service
    workspace.read("add_account", {"source": "local_client"})
    result = finish(workspace)
    assert result["devStatus"] == "renewed"
    assert len(result["accounts"]) == 1
    assert result["accounts"][0]["canConnectQr"]
    assert "placeholder" not in str(result)


def test_equipped_and_automatic_portraits_survive_compact_state(workspace):
    account = target(workspace)
    workspace.accounts[0]["matches"] = [
        {"game": "VALORANT", "playedAtTimestamp": 10, "agent": "Waylay"},
        {"game": "Teamfight Tactics", "playedAtTimestamp": 30, "agent": "ignored"},
        {"game": "League of Legends", "playedAtTimestamp": 20, "teams": [{"players": [
            {"hidden": True, "agent": "hidden", "self": True},
            {"self": True, "agent": "17"},
        ]}]},
    ]
    row = workspace.state()["accounts"][0]
    assert row["autoPortrait"] == {"game": "League of Legends", "characterId": "17"}
    assert "matches" not in row
    workspace._refresh_equipped_icons = Mock()
    workspace.read("refresh_equipped_icons", account)
    assert finish(workspace)["devStatus"] == "updated"
    workspace._refresh_equipped_icons.assert_called_once_with(workspace.accounts[0])
    for game in ("VALORANT", "League of Legends"):
        icon = {"game": game, "characterId": "@equipped"}
        result = workspace.read("set_account_icon", {**account, "icon": icon})
        assert result["accounts"][0]["accountIcon"] == icon
    assert workspace.read("lock", {})["accounts"] == []


def test_daily_privacy_preferences(workspace):
    target(workspace)
    for minutes in (0, 1, 5, 15, 30, 60):
        result = workspace.read("settings", {"autoLockMinutes": minutes})
        assert result["settings"]["autoLockMinutes"] == minutes
    assert workspace.read("settings", {"reduceMotion": True})["settings"]["reduceMotion"]
    with pytest.raises(ValueError):
        workspace.read("settings", {"autoLockMinutes": 2})

from __future__ import annotations

import sqlite3
from unittest.mock import Mock

import pytest

from peaks.adapters.persistence import Database, InMemoryPepperProvider, SecretVault
from peaks.domain import Account
from scripts import run_rune_dev_vault as snapshot
from scripts.rune_daily import DB, VAULT, DailyWorkspace, prepare


@pytest.fixture
def daily(tmp_path, monkeypatch):
    monkeypatch.delenv("PEAKS_DEMO", raising=False)
    folder = tmp_path / "Rune"
    prepare(folder, None)
    vault = SecretVault(folder / VAULT, pepper_provider=InMemoryPepperProvider())
    with Database(folder / DB) as db:
        app = DailyWorkspace(db, vault)
        try:
            yield app
        finally:
            app.shutdown()


def pin(app, value):
    return app.read("pin", {"pin": value})


def create(app):
    assert pin(app, "4612")["pinMode"] == "confirm"
    assert not pin(app, "4612")["locked"]


def test_default_on_close_and_explicit_timeout(daily):
    create(daily)
    assert daily.state()["settings"]["autoLockMinutes"] == 0
    assert daily.read("settings", {"autoLockMinutes": 60})["settings"]["autoLockMinutes"] == 60
    daily.read("lock", {})
    assert pin(daily, "4612")["settings"]["autoLockMinutes"] == 60


@pytest.fixture
def locked_client(daily):
    from types import SimpleNamespace

    create(daily)
    daily.repository.add_account(Account("first", "Aspen", "EUW", puuid="fixture-person"))
    daily.repository.add_account(Account("second", "Beech", "EUW", puuid="other-person"))
    daily._load_database()
    daily.read("lock", {})
    daily.tracking = False
    daily._locked_running_games = Mock(return_value=[])
    daily._current_game_service = SimpleNamespace(
        active_riot_subject=Mock(return_value="fixture-person"),
        active_account_puuid="fixture-person",
        riot_session_state="active",
        client_status={},
        detection_available=True,
        detect=Mock(return_value={}),
    )
    daily.detect()
    daily.detect_after = float("inf")
    return daily


def _lock_done(app):
    app.lock_task.result(timeout=3)
    reply = app.read("locked_riot_status", {})
    assert "accounts" not in reply and "Beech" not in repr(reply)
    assert app._locked and not app.vault.is_unlocked
    return reply


def test_locked_launch_rechecks_identity_without_a_reusable_handle(locked_client, monkeypatch):
    from peaks.adapters.riot import launcher

    app = locked_client
    start = Mock(return_value=None)
    monkeypatch.setattr(launcher, "launch_game", start)
    preview = app.read("locked_riot_status", {})
    assert preview["recognized"] and "fixture-person" not in repr(preview)
    assert app._renderer_account_handles["first"] not in repr(preview)
    body = {"lockTarget": preview["lockTarget"], "game": "VALORANT"}
    for bad in [{"accountId": "first"}, {"game": "Other"}, {"closeGame": True}]:
        with pytest.raises(PermissionError):
            app.read("launch_locked_game", {**body, **bad})
    assert app.read("launch_locked_game", {**body, "lockTarget": "a" * 32})["lockNotice"] == "changed"
    assert not start.called
    assert app.read("launch_locked_game", body)["lockBusy"]
    assert _lock_done(app)["lockNotice"] == "launched"
    assert start.call_count == 1
    assert start.call_args.kwargs["require_existing_session"] is True
    assert start.call_args.kwargs["expected_puuid"] == "fixture-person"
    assert app.read("launch_locked_game", body)["lockNotice"] == "changed"
    assert start.call_count == 1


def test_locked_session_change_never_targets_a_different_player(locked_client, monkeypatch):
    from peaks.adapters.riot import qr_session

    app = locked_client
    sign_out = Mock()
    monkeypatch.setattr(qr_session, "sign_out_local_riot", sign_out)
    target = app.read("locked_riot_status", {})["lockTarget"]
    app._current_game_service.active_riot_subject.return_value = "other-person"
    app.read("sign_out_riot", {"lockTarget": target, "closeGame": False})
    assert _lock_done(app)["lockNotice"] == "changed"
    sign_out.assert_not_called()


def test_locked_late_game_warning_can_only_confirm_same_account(locked_client, monkeypatch):
    from peaks.adapters.riot import qr_session

    app = locked_client
    sign_out = Mock(side_effect=[qr_session.GameCloseConfirmationRequired, None])
    monkeypatch.setattr(qr_session, "sign_out_local_riot", sign_out)
    target = app.read("locked_riot_status", {})["lockTarget"]
    app.read("sign_out_riot", {"lockTarget": target, "closeGame": False})
    assert _lock_done(app)["lockNotice"] == "confirm_close"
    app.work.result(timeout=3)
    app.detect_after = float("inf")
    confirmed = app.read("locked_riot_status", {})
    assert confirmed["lockTarget"] != target and confirmed["signOutClosesGame"]
    app.read("sign_out_riot", {"lockTarget": confirmed["lockTarget"], "closeGame": True})
    assert _lock_done(app)["lockNotice"] == "logout"
    sign_out.assert_called_with("fixture-person", close_games=True)


def test_locked_process_inventory_failure_expires_previous_controls(locked_client):
    app = locked_client
    target = app.read("locked_riot_status", {})["lockTarget"]
    app._locked_running_games.side_effect = OSError("fixture")
    app.detect()
    assert "lockTarget" not in app.read("locked_riot_status", {})
    assert app.read("sign_out_riot", {"lockTarget": target, "closeGame": True})["lockNotice"] == "changed"
    assert not pin(app, "4612")["locked"]


def test_locked_close_game_and_sign_out_require_explicit_scope(locked_client, monkeypatch):
    from peaks.adapters.riot import qr_session

    app = locked_client
    sign_out, close = Mock(), Mock()
    monkeypatch.setattr(qr_session, "sign_out_local_riot", sign_out)
    monkeypatch.setattr(qr_session, "close_running_games", close)
    app._locked_running_games.return_value = ["VALORANT"]
    app.detect()
    target = app.read("locked_riot_status", {})["lockTarget"]
    body = {"lockTarget": target, "closeGame": False}
    assert app.read("sign_out_riot", body)["lockNotice"] == "confirm_close"
    sign_out.assert_not_called()
    with pytest.raises(PermissionError):
        app.read("close_locked_game", {"lockTarget": target, "game": "League of Legends"})
    close.assert_not_called()
    app.read("close_locked_game", {"lockTarget": target, "game": "VALORANT"})
    assert _lock_done(app)["lockNotice"] == "closed"
    assert close.call_args.args[0].label == "VALORANT"
    app.work.result(timeout=3)
    app.detect_after = float("inf")
    again = app.read("locked_riot_status", {})["lockTarget"]
    assert again != target
    app.read("sign_out_riot", {"lockTarget": again, "closeGame": True})
    assert _lock_done(app)["lockNotice"] == "logout"
    sign_out.assert_called_once_with("fixture-person", close_games=True)


def test_locked_actions_hidden_during_pin_change_and_unavailable_session(locked_client):
    app = locked_client
    target = app.read("locked_riot_status", {})["lockTarget"]
    app._current_game_service.riot_session_state = "unavailable"
    app._current_game_service.active_riot_subject.return_value = None
    app.detect()
    assert "lockTarget" not in app.read("locked_riot_status", {})
    assert app.read("launch_locked_game", {"lockTarget": target, "game": "VALORANT"})["lockNotice"] == "changed"
    assert not pin(app, "4612")["locked"]
    app.read("change_pin", {})
    with pytest.raises(PermissionError):
        app.read("sign_out_riot", {"lockTarget": target, "closeGame": False})


def test_unlocked_sign_out_requires_new_confirmation_for_game(locked_client, monkeypatch):
    from peaks.adapters.riot import qr_session

    app = locked_client
    assert not pin(app, "4612")["locked"]
    sign_out = Mock()
    monkeypatch.setattr(qr_session, "sign_out_local_riot", sign_out)
    app._locked_running_games.return_value = ["VALORANT"]
    body = {"accountId": app._renderer_account_id("first")}
    assert app.execute("sign_out_riot", body) == "confirm_logout"
    sign_out.assert_not_called()
    assert app.execute("sign_out_riot", {**body, "closeGame": True}) == "logout"
    sign_out.assert_called_once_with("fixture-person", close_games=True)


def _play_frame(app, frame):
    app._current_game_service.detect.return_value = frame
    app._poll_activity()
    app.detect_after = float("inf")
    return app.read("activity", {})


def _active_frame():
    return {
        "id": "test-live-42", "game": "VALORANT", "phase": "live",
        "teams": [{"players": [{"self": True, "name": "Aspen"}, {"name": "Other player"}]}],
    }


def test_daily_live_brief_empty_and_lobby_do_not_reopen_or_end_match(locked_client):
    app = locked_client
    assert not pin(app, "4612")["locked"]
    frame = _active_frame()
    first = _play_frame(app, frame)
    assert first["dailyOpenLive"]
    gap = _play_frame(app, {**frame, "teams": []})
    assert gap["currentMatch"]["isStale"]
    assert gap["currentMatch"]["teams"] == first["currentMatch"]["teams"]
    assert gap["liveRosterGeneration"] == first["liveRosterGeneration"]
    assert not app.pending_review
    recovered = _play_frame(app, frame)
    assert not recovered["currentMatch"].get("isStale")
    assert "dailyOpenLive" not in recovered
    assert not _play_frame(app, None)["currentMatch"]
    assert not app.pending_review
    assert "dailyOpenLive" not in _play_frame(app, frame)
    lobby = _play_frame(app, {"game": "VALORANT", "phase": "lobby"})
    assert lobby["currentMatch"]["phase"] == "lobby"
    assert "Other player" not in repr(lobby)
    assert "dailyOpenLive" not in _play_frame(app, frame)
    _play_frame(app, None)
    empty = _play_frame(app, None)
    assert not empty["gameDetected"] and empty["currentMatch"] == {}
    assert "dailyOpenLive" not in _play_frame(app, frame)
    assert _play_frame(app, {**frame, "id": "next-match"})["dailyOpenLive"]


def test_unavailable_telemetry_expires_even_while_a_probe_is_busy(locked_client, monkeypatch):
    from concurrent.futures import Future

    from scripts import rune_daily

    app = locked_client
    assert not pin(app, "4612")["locked"]
    clock = Mock(return_value=100.0)
    monkeypatch.setattr(rune_daily, "monotonic", clock)
    frame = _active_frame()
    _play_frame(app, frame)
    app._current_game_service.detection_available = False
    clock.return_value = 104.0
    assert _play_frame(app, None)["currentMatch"]["isStale"]
    app.previous = app.state()
    app.detecting = True
    app.work = Future()
    try:
        clock.return_value = 109.0
        assert not app.read("activity", {})["currentMatch"]
    finally:
        app.work = None
        app.detecting = False
    stale = _play_frame(app, None)
    assert not stale["gameDetected"] and stale["currentMatch"] == {}
    assert not app.pending_review and app._observed_live_match
    app._current_game_service.detection_available = True
    assert "dailyOpenLive" not in _play_frame(app, frame)
    assert not _play_frame(app, {**frame, "completed": True})["currentMatch"]


@pytest.mark.parametrize("next_frame", ["end", "lobby", "new", "same", "other_account"])
def test_busy_history_fetch_cannot_replay_the_previous_board(locked_client, next_frame):
    from threading import Event

    app = locked_client
    assert not pin(app, "4612")["locked"]
    first = _active_frame()
    _play_frame(app, first)
    if next_frame == "other_account":
        app._current_game_service.active_riot_subject.return_value = "other-person"
        app._current_game_service.active_account_puuid = "other-person"
    app._current_game_service.detect.return_value = {
        "end": None,
        "lobby": {"game": "VALORANT", "phase": "lobby"},
        "new": {**first, "id": "next-match"},
        "same": first,
        "other_account": first,
    }[next_frame]
    fetching, release = Event(), Event()

    def slow_history():
        fetching.set()
        assert release.wait(5)

    app._refresh_local_tft_history_if_due = Mock()
    app._refresh_completed_match_if_due = slow_history
    app.detect_after = 0.0
    try:
        app.read("activity", {})
        assert fetching.wait(3)
        busy = app.read("activity", {})
        assert busy["devStatus"] == "detecting"
        assert busy["gameDetected"] == (next_frame == "same")
        assert ("Other player" in repr(busy)) == (next_frame == "same")
        assert "dailyReview" not in busy
    finally:
        release.set()
    app.work.result(timeout=3)
    after = app.read("activity", {})
    if next_frame == "new":
        assert after["currentMatch"]["id"] == "next-match"
        assert after["dailyOpenLive"]


def test_hidden_screens_cannot_renew_or_restore_old_live_frames(locked_client, monkeypatch):
    from scripts import rune_daily

    app = locked_client
    assert not pin(app, "4612")["locked"]
    clock = Mock(return_value=100.0)
    monkeypatch.setattr(rune_daily, "monotonic", clock)
    board = _play_frame(app, _active_frame())
    assert board["liveFreshForMs"] == 8000
    clock.return_value += 6.5
    assert app.read("state", {})["liveFreshForMs"] == 1500
    clock.return_value += 2
    for command in ("state", "activity"):
        idle = app.read(command, {})
        assert not idle["gameDetected"] and not idle["currentMatch"]
        assert "liveFreshForMs" not in idle
    resumed = _play_frame(app, _active_frame())
    assert resumed["liveFreshForMs"] == 8000 and "dailyOpenLive" not in resumed


def test_completed_game_and_late_frame_during_new_agent_select(locked_client):
    app = locked_client
    assert not pin(app, "4612")["locked"]
    old = _active_frame()
    _play_frame(app, old)
    _play_frame(app, {**old, "completed": True})
    for _ in range(3):
        assert not _play_frame(app, old)["currentMatch"]
    running = {**old, "id": "second-game"}
    _play_frame(app, running)
    next_match = {**old, "id": "third-game", "phase": "pregame"}
    _play_frame(app, next_match)
    stale = _play_frame(app, running)
    assert stale["currentMatch"]["id"] == "third-game"
    assert stale["currentMatch"]["phase"] == "pregame"
    assert _play_frame(app, {**next_match, "phase": "live"})["dailyOpenLive"]


def _saved_frame(app, frame, owner="first", *, saved_id=None):
    from datetime import UTC, datetime

    from peaks.domain import Game, MatchRecord, MatchResult

    app.repository.add_match(MatchRecord(
        saved_id or frame["id"], owner, Game.parse(frame["game"]), datetime.now(UTC), MatchResult.WIN,
        metadata={"teams": [{"players": [{"self": True, "stats": {"placement": 1}}]}]},
    ))


@pytest.mark.parametrize(("game", "current_id", "saved_id"), [
    ("VALORANT", "test-live-42", "test-live-42"),
    ("League", "123456789", "EUW1_123456789"),
    ("TFT", "tft-123456789", "EUW1_123456789"),
])
def test_saved_match_can_never_reopen_on_restart_or_outside_loaded_history(
    locked_client, game, current_id, saved_id
):
    app = locked_client
    assert not pin(app, "4612")["locked"]
    app._owned_account_by_id("first")["region"] = "EUW1"
    frame = {**_active_frame(), "game": game, "id": current_id}
    _saved_frame(app, frame, saved_id=saved_id)
    assert not app._owned_account_by_id("first").get("matches")
    no_phase = {k: v for k, v in frame.items() if k != "phase"}
    for data in (frame, None, frame, {**frame, "phase": "pregame"}, no_phase, None):
        state = _play_frame(app, data)
        assert not state.get("dailyReview") and not state.get("dailyOpenLive")
        assert not state["currentMatch"] and not state["gameDetected"]
    assert not app._observed_live_match and not app._post_match_refresh
    assert app.repository.get_account_match("first", saved_id)


def test_final_record_retires_lingering_live_board_and_delivers_one_recap(locked_client):
    app = locked_client
    assert not pin(app, "4612")["locked"]
    first = _active_frame()
    _saved_frame(app, first, "second")
    assert _play_frame(app, first)["dailyOpenLive"]
    for frame in (first, {**first, "id": "new-game"}):
        _play_frame(app, frame)
        _saved_frame(app, frame)
        end = _play_frame(app, frame)
        assert not end["currentMatch"]
        assert end["dailyReview"]["id"] == frame["id"]
        for replay in (None, frame, first):
            stale = _play_frame(app, replay)
            assert not stale["currentMatch"] and "dailyReview" not in stale
    assert not app._observed_live_match and not app.pending_review


def test_delayed_old_result_does_not_interrupt_a_new_game(locked_client):
    app = locked_client
    assert not pin(app, "4612")["locked"]
    frame = _active_frame()
    _play_frame(app, frame)
    _play_frame(app, {"game": "VALORANT", "phase": "lobby"})
    assert app.pending_review
    _saved_frame(app, frame)
    newer = _play_frame(app, {**frame, "id": "next", "phase": "pregame"})
    assert not app.pending_review and "dailyReview" not in newer
    assert "dailyReview" not in _play_frame(app, None)


@pytest.mark.parametrize("exit_phase", ["lobby", "matchmaking", "idle"])
def test_one_late_live_reply_after_returning_to_the_client_cannot_reopen_the_board(
    locked_client, exit_phase
):
    app = locked_client
    assert not pin(app, "4612")["locked"]
    frame = _active_frame()
    _play_frame(app, frame)
    if exit_phase == "idle":
        _play_frame(app, None)
        _play_frame(app, None)
    else:
        _play_frame(app, {"game": "VALORANT", "phase": exit_phase})
    pending = app.pending_review
    assert pending
    late = _play_frame(app, frame)
    assert not late["currentMatch"] and "Other player" not in repr(late)
    assert "dailyOpenLive" not in late and app.pending_review == pending
    _saved_frame(app, frame)
    result = _play_frame(app, frame)
    assert not result["currentMatch"]
    assert result["dailyReview"]["id"] == frame["id"]
    assert "dailyReview" not in _play_frame(app, frame)


def test_resume_requires_two_fresh_consecutive_replies_for_the_same_game(locked_client, monkeypatch):
    from scripts import rune_daily

    app = locked_client
    assert not pin(app, "4612")["locked"]
    now = rune_daily.monotonic()
    monkeypatch.setattr(rune_daily, "monotonic", lambda: now)
    frame = _active_frame()
    _play_frame(app, frame)
    lobby = {"game": "VALORANT", "phase": "lobby"}
    _play_frame(app, lobby)
    assert not _play_frame(app, frame)["currentMatch"]
    _play_frame(app, lobby)
    assert not _play_frame(app, frame)["currentMatch"]
    now += rune_daily.FRESH_ACTIVITY_SECONDS + 1
    assert not _play_frame(app, frame)["currentMatch"]
    restored = _play_frame(app, frame)
    assert restored["currentMatch"]["id"] == frame["id"]
    assert "dailyOpenLive" not in restored and not app.pending_review
    _play_frame(app, lobby)
    assert _play_frame(app, {**frame, "id": "next-match"})["dailyOpenLive"]


def test_prior_frame_cannot_end_or_replace_a_new_live_match(locked_client):
    app = locked_client
    assert not pin(app, "4612")["locked"]
    first = _active_frame()
    second = {**first, "id": "next-match"}
    _play_frame(app, first)
    _play_frame(app, second)
    regression = _play_frame(app, first)
    assert regression["currentMatch"]["id"] == second["id"]
    assert not regression.get("dailyReview") and not regression.get("dailyOpenLive")
    assert app._observed_live_match[1] == second["id"]
    assert "dailyOpenLive" not in _play_frame(app, second)


@pytest.mark.parametrize("extra", [{"result":"Recent match"}, {"result":"Win","enrichmentPending":True}])
def test_incomplete_history_is_neither_a_live_match_nor_a_recap(locked_client, extra):
    app = locked_client
    assert not pin(app, "4612")["locked"]
    frame = _active_frame()
    app._owned_account_by_id("first")["matches"] = [{**frame, **extra}]
    assert not _play_frame(app, frame)["currentMatch"]
    assert "dailyReview" not in _play_frame(app, None)
    assert not app._observed_live_match


def test_daily_live_never_holds_an_old_owner_or_hidden_player(locked_client):
    app = locked_client
    assert not pin(app, "4612")["locked"]
    frame = _active_frame()
    first = _play_frame(app, frame)
    private = {**frame, "teams": [{"players": [{"self": True}, {"name": "Other player", "hidden": True}]}]}
    second = _play_frame(app, private)
    assert "Other player" not in repr(second)
    assert first["liveRosterGeneration"] != second["liveRosterGeneration"]
    app._current_game_service.active_riot_subject.return_value = "other-person"
    assert not _play_frame(app, None)["currentMatch"]
    app._current_game_service.active_riot_subject.return_value = "fixture-person"
    _play_frame(app, frame)
    app._current_game_service.active_riot_subject.return_value = None
    app._current_game_service.riot_session_state = "signed_out"
    assert not _play_frame(app, None)["currentMatch"]


def test_toolbar_never_switches_after_account_changed(locked_client):
    app = locked_client
    assert not pin(app, "4612")["locked"]
    app._connect_riot_client = Mock()
    app._launch_favorite_game = Mock()
    app._current_game_service.active_riot_subject.return_value = "other-person"
    payload = {"game": "VALORANT", "accountId": app._renderer_account_id("first"), "activeOnly": True}
    assert app.execute("launch_favorite_game", payload) == "mismatch"
    app._connect_riot_client.assert_not_called()
    app._launch_favorite_game.assert_not_called()


def test_import_window_preferences_once(tmp_path, monkeypatch):
    from scripts import rune_desktop as desktop

    monkeypatch.setenv("APPDATA", str(tmp_path))
    monkeypatch.setattr(desktop, "login_entry", lambda: "")
    monkeypatch.setattr(desktop, "Diagnostics", Mock())
    source = tmp_path / "peaks-desktop" / "window-behavior.json"
    source.parent.mkdir()
    source.write_text('{"minimizeOnClose":false,"startMinimized":false,"shareDiscord":true}')
    flags = desktop.Desktop(tmp_path, installed=True).snapshot()
    assert not flags["minimizeOnClose"] and not flags["startMinimized"]
    assert not flags["shareDiscord"] and not flags["shareDiagnostics"]
    source.write_text("{}")
    assert desktop.Desktop(tmp_path, installed=True).snapshot() == flags


def test_create_mismatch_lock_and_rotate(daily):
    assert daily.state()["pinMode"] == "create"
    pin(daily, "7451")
    with pytest.raises(ValueError):
        pin(daily, "1234")
    assert not daily.vault.has_pin
    create(daily)
    daily.vault.put("test", "example")
    assert daily.read("change_pin", {})["locked"]
    assert not daily.vault.is_unlocked
    assert pin(daily, "1739")["pinMode"] == "confirm"
    assert pin(daily, "1739")["devStatus"] == "current_pin"
    assert not pin(daily, "4612")["locked"]
    daily.read("lock", {})
    assert not pin(daily, "1739")["locked"]
    assert daily.vault.get("test") == "example"
    assert "1739" not in repr(daily.state())


def test_failed_rotation_keeps_vault_locked_and_original_pin(daily):
    create(daily)
    daily.vault.base_backoff_seconds = 0
    daily.read("change_pin", {})
    pin(daily, "3287")
    pin(daily, "3287")
    with pytest.raises(ValueError):
        pin(daily, "3129")
    assert daily._locked and not daily.vault.is_unlocked
    assert not daily._pending_pin
    assert not pin(daily, "4612")["locked"]


def test_change_expiry(daily):
    create(daily)
    daily.read("change_pin", {})
    pin(daily, "9973")
    daily.deadline = 0
    with pytest.raises(ValueError):
        pin(daily, "9973")
    assert daily._locked and not daily._pending_pin
    assert not pin(daily, "4612")["locked"]


def test_lock_boundary(daily):
    for cmd in (
        "change_pin",
        "enable_riot_mfa",
        "connect_riot_client",
        "reset_application",
        "search",
        "account_match",
        "launch_favorite_game",
    ):
        with pytest.raises(PermissionError):
            daily.read(cmd, {})


def test_one_time_import_and_rollback(tmp_path, monkeypatch):
    source, folder = tmp_path / "Peaks", tmp_path / "Rune"
    source.mkdir()
    key = InMemoryPepperProvider()
    vault = SecretVault(source / VAULT, pepper_provider=key)
    vault.setup_pin("4612")
    with Database(source / DB) as db:
        db.add_account(Account("first", "One", "TEST", puuid="one"))
        db.update_setting({"lock_timeout_seconds": 3600, "reduce_motion": True,
                           "game_launch_mode": "ask", "favorite_game": "league"})
        db.connection.execute("CREATE TABLE example_history (id INTEGER PRIMARY KEY)")
        db.connection.executemany(
            "INSERT INTO example_history VALUES (?)", ((i,) for i in range(500))
        )
    before = {p.name: p.read_bytes() for p in source.iterdir()}

    class Provider(InMemoryPepperProvider):
        def get_existing_peppers(self):
            return (key.get_pepper(),)

    def fake_vault(path):
        return SecretVault(path, pepper_provider=Provider(key.get_pepper()))

    monkeypatch.setattr(snapshot, "SecretVault", fake_vault)
    prepare(folder, source)
    with Database(folder / DB) as db:
        assert db.connection.execute("SELECT COUNT(*) FROM example_history").fetchone()[0] == 500
        app = DailyWorkspace(db, fake_vault(folder / VAULT))
        try:
            state = pin(app, "4612")
            assert len(state["accounts"]) == 1
            settings = state["settings"]
            assert settings["autoLockMinutes"] == 60 and settings["reduceMotion"]
            assert settings["gameLaunchMode"] == "ask"
            assert settings["favoriteGame"] == "League of Legends"
            app.read("settings", {"favoriteGame": "Teamfight Tactics"})
            app.read("lock", {})
        finally:
            app.shutdown()
    prepare(folder, source)
    with Database(folder / DB) as db:
        assert db.get_settings().favorite_game.value == "tft"
    assert {p.name: p.read_bytes() for p in source.iterdir()} == before
    assert vault.unlock("4612")


def test_partial_or_future_profile_is_never_reseeded(tmp_path):
    folder = tmp_path / "Rune"
    prepare(folder, None)
    (folder / "awaiting-first-pin").unlink()
    with pytest.raises(RuntimeError):
        prepare(folder, None)
    (folder / VAULT).write_bytes(b"untouched")
    with sqlite3.connect(folder / DB) as db:
        db.execute("UPDATE schema_meta SET value=999 WHERE key='version'")
    with pytest.raises(RuntimeError):
        prepare(folder, None)
    assert (folder / VAULT).read_bytes() == b"untouched"


def test_invalid_source_leaves_no_partial_profile(tmp_path):
    source, target = tmp_path / "Peaks", tmp_path / "Rune"
    source.mkdir()
    (source / VAULT).write_bytes(b"invalid")
    with pytest.raises(RuntimeError):
        prepare(target, source)
    assert not target.exists()


@pytest.mark.parametrize("game", ["VALORANT", "League of Legends", "Teamfight Tactics"])
def test_expired_session_recovers_once_then_launches(daily, game):
    create(daily)
    daily.repository.add_account(Account("first", "One", "TEST", puuid="one"))
    daily._load_database()
    row = daily.accounts[0]
    row["connected"] = True
    daily._poll_activity = Mock()
    daily._active_account_id = None
    daily._locked_running_games = Mock(return_value=[])
    daily._import_riot_session = Mock()
    daily._launch_favorite_game = Mock()

    def expired(*args):
        row["sessionStatus"] = "reauth_required"
        daily._connect_riot_client.side_effect = None
        raise RuntimeError

    daily._connect_riot_client = Mock(side_effect=expired)
    account = daily.state()["accounts"][0]
    daily.read("launch_favorite_game", {"accountId": account["id"], "game": game})
    assert daily.work.result(timeout=3) == "launched"
    daily._import_riot_session.assert_called_once_with("first", force_sign_in=True)
    daily._launch_favorite_game.assert_called_once_with(after_qr_account_id="first", game=game)


@pytest.mark.parametrize(
    ("reply", "status"),
    [
        ({"seedSaved": True, "verified": True}, "mfa_enabled"),
        ({"seedSaved": True, "verified": False}, "mfa_saved"),
        ({"nextStep": "email"}, "mfa_email"),
        ({"nextStep": "cancelled"}, "cancelled"),
    ],
)
def test_mfa_same_account_and_one_browser_fallback(daily, reply, status):
    create(daily)
    daily.repository.add_account(Account("first", "One", "TEST", puuid="one"))
    daily._load_database()
    account = daily.state()["accounts"][0]
    daily._enable_riot_mfa = Mock(side_effect=[{"nextStep": "browser"}, reply])
    with pytest.raises(PermissionError):
        daily.read("enable_riot_mfa", {"accountId": "first"})
    daily.read("enable_riot_mfa", {"accountId": account["id"]})
    assert daily.work.result(timeout=3) == status
    assert daily._enable_riot_mfa.call_count == 2
    daily._enable_riot_mfa.assert_called_with("first", use_browser=True)
    assert daily.read("activity", {})["devStatus"] == status


def test_recovery_archives_without_resetting_source(tmp_path):
    from scripts.rune_daily import recover

    folder = tmp_path / "Rune"
    prepare(folder, None)
    (folder / VAULT).write_bytes(b"old")
    with pytest.raises((OSError, RuntimeError)):
        recover(folder, tmp_path / "missing")
    assert (folder / VAULT).read_bytes() == b"old"
    backup = recover(folder, None)
    assert (backup / VAULT).read_bytes() == b"old"
    assert (backup / DB).is_file()
    assert not (folder / VAULT).exists()
    assert (folder / "awaiting-first-pin").exists()


def test_windows_dpapi_import_roundtrip(tmp_path, monkeypatch):
    import os

    from peaks.adapters.persistence.secret_vault import (
        KeyringPepperProvider,
        WindowsDpapiPepperProvider,
    )

    if os.name != "nt":
        pytest.skip("Windows required")
    source, folder = tmp_path / "Peaks", tmp_path / "Rune"
    source.mkdir()
    with Database(source / DB) as db:
        db.add_account(Account("first", "One", "TEST", puuid="one"))

    def isolated(path):
        # A temporary user-bound DPAPI file, never the existing OS keyring.
        keyring = Mock()
        keyring.get_password.return_value = None
        keyring.set_password.side_effect = OSError
        return SecretVault(
            path,
            pepper_provider=KeyringPepperProvider(
                backend=keyring,
                dpapi_provider=WindowsDpapiPepperProvider(path.with_name(".vault-pepper.dpapi")),
            ),
        )

    vault = isolated(source / VAULT)
    vault.setup_pin("4612")
    assert vault.unlock("4612")
    vault.put("test", "example")
    vault.lock()
    monkeypatch.setattr(snapshot, "SecretVault", isolated)
    prepare(folder, source)
    imported = isolated(folder / VAULT)
    assert imported.unlock("4612")
    assert imported.get("test") == "example"
    imported.change_pin("4612", "1739")
    imported.lock()
    assert isolated(folder / VAULT).unlock("1739")
    assert isolated(source / VAULT).unlock("4612")


def test_code_stays_out_of_ui_and_expiry_only_clears_own_copy(daily):
    from scripts.rune_clipboard import CodeClipboard

    create(daily)
    daily.repository.add_account(Account("first", "One", "TEST", puuid="one"))
    daily._load_database()
    target = {"accountId": daily.state()["accounts"][0]["id"]}
    backend = Mock()
    backend.write.side_effect = [11, 12]
    daily.clipboard = CodeClipboard(backend)
    with pytest.raises(PermissionError):
        daily.read("copy_totp", {"accountId": "first"})
    daily.handle = Mock(return_value={"code": "135790"})
    reply = daily.read("copy_totp", target)
    assert reply["devStatus"] == "copied" and "135790" not in repr(reply)
    daily.read("copy_totp", target)
    daily.clipboard.clear(11)
    backend.clear_if_unchanged.assert_not_called()
    daily.clipboard.clear(12)
    backend.clear_if_unchanged.assert_called_once_with(12)


def test_locked_capture_after_unlock_is_redacted(daily):
    create(daily)
    daily.read("lock", {})
    daily.detect = Mock(return_value="")
    stop = Mock()
    stop.wait.side_effect = [False, True]
    daily.track(stop)
    daily.work.result(timeout=3)
    daily.detect.assert_called_once()
    assert daily.read("state", {})["accounts"] == []
    assert daily._locked and not daily.vault.is_unlocked
    assert not pin(daily, "4612")["locked"]


def test_profile_icon_cache_only_fetches_bounded_public_images(tmp_path, monkeypatch):
    from scripts.rune_daily import cache_league_icon

    response = Mock(status_code=200)
    response.__enter__ = Mock(return_value=response)
    response.__exit__ = Mock(return_value=False)
    get = Mock(return_value=response)
    monkeypatch.setattr("requests.get", get)
    for number in (-1, True, "../image", 100000):
        cache_league_icon(tmp_path, number)
    get.assert_not_called()
    for data in ([b"html"], [b"\xff\xd8\xff", b"x" * 524288]):
        response.iter_content.return_value = data
        cache_league_icon(tmp_path, 42)
        assert not list(tmp_path.iterdir())
    response.iter_content.return_value = [b"\xff\xd8\xffimage"]
    cache_league_icon(tmp_path, 42)
    assert get.call_args.args[0].endswith("/profile-icons/42.jpg")
    assert not get.call_args.kwargs["allow_redirects"]
    assert (tmp_path / "42.jpg").read_bytes() == b"\xff\xd8\xffimage"


def test_daily_private_mode_and_desktop_settings(daily):
    from scripts.rune_daily import private_view, roster_view
    from scripts.rune_desktop import Desktop

    create(daily)
    daily.repository.add_account(Account("first", "Private", "TEST", puuid="one"))
    daily._load_database()
    assert not daily.state()["desktop"]["shareDiscord"]
    daily.read("settings", {"minimizeOnClose": False})
    daily.read("settings", {"startMinimized": False})
    restored = Desktop(daily.vault.path.parent)
    assert not restored.flags["minimizeOnClose"] and not restored.flags["startMinimized"]
    assert daily.read("settings", {"startMinimized": "false"})["devStatus"] == "failed"
    daily.read("settings", {"streamerMode": True})
    private = daily.read("state", {})
    assert "Private" not in repr(private)
    assert private["accounts"][0]["nickname"] == "Joueur 1"
    assert not private["followed"] and not private["searchHistory"]
    roster = roster_view(
        {"teams": [{"players": [{"riotId": "Public#EUW"}, {"hidden": True, "name": "Hidden"}]}]}
    )
    assert roster["teams"][0]["players"][0]["dailyName"] == "Public#EUW"
    assert not roster["teams"][0]["players"][1]["dailyName"]
    assert "Public" not in repr(private_view(roster))
    assert (
        daily.read("settings", {"streamerMode": False})["accounts"][0]["riotId"] == "Private#TEST"
    )


def test_daily_secret_stays_in_vault_and_follow_is_bound_to_search(daily):
    create(daily)
    saved = daily.read("api_key", {"key": "RGAPI-synthetic-marker"})
    assert daily.vault.get("configuration:riot_api_key") == "RGAPI-synthetic-marker"
    assert "synthetic-marker" not in repr(saved)
    follow = {"riotId": "Example#EUW", "follow": True}
    assert daily.read("toggle_follow", follow)["devStatus"] == "failed"
    daily.search = Mock(return_value=[{"riotId": "Example#EUW", "game": "VALORANT"}])
    daily.read("search", {"query": "Example#EUW"})
    assert daily.read("toggle_follow", follow)["followed"][0]["riotId"] == "Example#EUW"
    assert daily.read("toggle_follow", follow)["devStatus"] == "failed"
    assert not daily.read("toggle_follow", {**follow, "follow": False})["followed"]
    daily.read("lock", {})
    assert not daily.last_results
    with pytest.raises(PermissionError):
        daily.read("api_key", {"key": "other"})


@pytest.mark.parametrize("game", ["VALORANT", "League of Legends", "Teamfight Tactics"])
def test_review_waits_for_correct_final_match_once(daily, game):
    create(daily)
    daily.repository.add_account(Account("first", "One", "TEST", puuid="one"))
    daily._load_database()
    owner = daily.accounts[0]
    daily._active_account_id = owner["id"]
    owner["region"] = "EUW1"
    daily._current_match = {"game": game, "phase": "live", "id": "123456789"}
    daily._observe_match_transition(owner["id"])
    daily._current_match = {}
    daily._observe_match_transition(owner["id"])
    assert daily.pending_review
    player = {"self": True, "stats": {"placement": 3}}
    target = {"game": game, "result": "Win", "id": "123456789", "teams": [{"players": [player]}]}
    owner["matches"] = [{**target, "id": "123456790"}]
    result = {}
    daily._review(result)
    assert not result
    owner["matches"].append(target)
    target["enrichmentPending"] = True
    daily._review(result)
    assert not result
    target["enrichmentPending"] = False
    daily._review(result)
    assert result["dailyReview"] == target
    daily._observe_match_transition(owner["id"])
    second = {}
    daily._review(second)
    assert not second


def test_login_launch_is_scoped_to_rune(monkeypatch, tmp_path):
    import sys
    from unittest.mock import MagicMock

    from scripts import rune_desktop as shell

    registry = MagicMock()
    registry.REG_SZ = 1
    value = {}

    def read(handle, name):
        if name not in value:
            raise FileNotFoundError
        return value[name], 1

    registry.QueryValueEx.side_effect = read
    registry.SetValueEx.side_effect = lambda handle, name, zero, kind, data: value.update(
        {name: data}
    )
    registry.DeleteValue.side_effect = lambda handle, name: value.pop(name)
    monkeypatch.setitem(sys.modules, "winreg", registry)
    exe = tmp_path / "Peaks Rune.exe"
    shell.set_login(True, exe)
    assert value == {"Peaks Rune": f'"{exe}" --peaks-startup'}
    shell.set_login(False, exe)
    assert not value


def test_discord_local_protocol_and_privacy():
    import asyncio
    import json

    from scripts.rune_discord import Presence, build_activity, frame

    state = {
        "locked": False,
        "gameDetected": True,
        "settings": {},
        "currentMatch": {
            "game": "VALORANT",
            "phase": "live",
            "map": "Ascent",
            "teams": [
                {
                    "score": 12,
                    "players": [{"self": True, "agent": "Jett", "name": "private-marker"}],
                },
                {"score": 6, "players": [{"agent": "Sage"}]},
            ],
        },
    }
    display = build_activity(state)
    assert "12:6" in display["state"] and "private-marker" not in repr(display)
    assert not build_activity({**state, "locked": True})
    assert not build_activity({**state, "settings": {"streamerMode": True}})
    for game in ("League of Legends", "Teamfight Tactics"):
        assert build_activity({**state, "currentMatch": {"game": game, "phase": "live"}})

    async def run():
        client = Presence()
        client.thread = Mock()
        client.observe(state, True)
        reader = asyncio.StreamReader()
        sent = []

        class Writer:
            def write(self, packet):
                msg = json.loads(packet[8:])
                sent.append(msg)
                if len(sent) == 1:
                    reader.feed_data(frame(1, {"evt": "READY"}))
                elif len(sent) == 2:
                    reader.feed_data(frame(1, {"cmd": "SET_ACTIVITY", "nonce": msg["nonce"]}))

            async def drain(self):
                return

            def close(self):
                pass

        async def disable():
            while client.status != "connected":
                await asyncio.sleep(0.01)
            client.observe({"locked": True}, False)

        await asyncio.wait_for(asyncio.gather(client.session(reader, Writer()), disable()), 2)
        assert sent[1]["args"]["activity"]["details"] == display["details"]
        assert sent[-1]["args"]["activity"] is None

    asyncio.run(run())


def test_recent_accounts_sorted_until_lock_and_streamer(daily):
    create(daily)
    state = {
        "accounts": [
            {"id": str(n), "riotId": f"Name{n}#EUW", "canConnectQr": True, "lastConnectedAt": n}
            for n in range(5)
        ]
    }
    daily._shortcuts(state)
    rows = state["dailyShortcuts"]
    assert [row["index"] for row in rows] == [4, 3, 2]
    daily._shortcuts(state)
    assert rows == state["dailyShortcuts"]
    daily.read("lock", {})
    assert not daily.shortcut_tokens
    daily._shortcuts(state)
    assert rows != state["dailyShortcuts"]


def test_diagnostics_are_opt_in_bounded_and_revoke_pending_events(monkeypatch):
    import json

    from scripts import rune_diagnostics as metrics

    server = Mock()
    monkeypatch.setattr(metrics.http.client, "HTTPSConnection", server)
    d = metrics.Diagnostics()
    try:
        d.record("settings", True, 0.2)
        d.flush()
        server.assert_not_called()
        d.consent(True)
        d.record("settings", True, 0.93)
        d.record("settings", True, 0.1)
        d.record("PRIVATE#EUW", True, 1.5)
        d.flush()
        body = json.loads(server.return_value.request.call_args.args[2])
        assert len(body["events"]) == 1 and body["events"][0]["duration_ms"] == 900
        assert "PRIVATE" not in repr(body)
        d.record("search", False, 1)
        d.consent(False)
        assert not d.pending
        d.flush()
        assert server.call_count == 1
    finally:
        d.close()


def test_all_public_match_types_remain_reachable(daily):
    create(daily)
    games = ["VALORANT", "League of Legends", "Teamfight Tactics"]
    player = {
        "riotId": "Name#EUW",
        "games": games,
        "matches": [
            {
                "id": f"{g}{i}",
                "game": g,
                "playedAtTimestamp": i,
                "teams": [{"players": [{"name": "visible", "self": True}]}],
            }
            for g in games
            for i in range(25)
        ],
    }
    daily.search = Mock(return_value=[player])
    rows = daily.read("search", {"query": "Name#EUW"})[0]["matches"]
    assert len(rows) == 60 and rows[0]["playedAtTimestamp"] == 24
    assert rows[0]["teams"][0]["players"][0]["dailyName"] == "visible"
    daily.repository.cached_player_profile = Mock(return_value=player)
    saved = daily._saved_profile({"riotId": "Name#EUW"})
    assert [sum(m["game"] == g for m in saved["matches"]) for g in games] == [5, 5, 5]
    assert "visible" not in repr(saved)


@pytest.mark.skipif(__import__("sys").platform != "win32", reason="Windows named pipe")
def test_discord_windows_transport_connects_only_to_test_pipe(monkeypatch):
    import asyncio
    import uuid

    from scripts import rune_discord as rpc

    async def run():
        loop = asyncio.get_running_loop()
        address = r"\\.\pipe\peaks-test-" + uuid.uuid4().hex

        class Server(asyncio.Protocol):
            def connection_made(self, transport):
                self.transport = transport

            def data_received(self, data):
                self.transport.write(rpc.frame(1, {"evt": "READY"}))
                self.transport.close()

        servers = await loop.start_serving_pipe(Server, address)
        connect = loop.create_pipe_connection

        async def local(factory, path):
            assert path.endswith("discord-ipc-0")
            return await connect(factory, address)

        monkeypatch.setattr(loop, "create_pipe_connection", local)
        try:
            reader, writer = await rpc.connect()
            writer.write(rpc.frame(0, {"client_id": "synthetic"}))
            await writer.drain()
            assert await asyncio.wait_for(rpc.read_frame(reader), 2) == (1, {"evt": "READY"})
            writer.close()
            await writer.wait_closed()
        finally:
            for server in servers:
                server.close()

    asyncio.run(run())


@pytest.mark.parametrize(
    "code,name",
    [
        ("Plummet", "Summit"),
        ("Duality", "Bind"),
        ("Rook", "Corrode"),
        ("/Game/Maps/Juliett/Juliett", "Sunset"),
        ("Jam", "Lotus"),
        ("Triad", "Haven"),
    ],
)
def test_history_labels_legacy_maps(code, name):
    from scripts.rune_daily import history_labels

    source = {"game": "VALORANT", "map": code, "mode": "competitive"}
    assert history_labels(source) == {"game": "VALORANT", "map": name, "mode": "Competitive"}
    assert source["map"] == code


def test_league_and_tft_history_labels():
    from scripts.rune_daily import history_labels

    assert history_labels({"game": "League of Legends", "map": "35", "mode": "2300"}) == {
        "game": "League of Legends",
        "map": "The Bandlewood",
        "mode": "Brawl",
    }
    assert history_labels({"game": "Teamfight Tactics", "mode": "1100"})["mode"] == "Ranked"


def test_valorant_performance_never_substitutes_combat_score():
    from peaks.adapters.riot.valorant import _performance_scores
    from peaks.bridge import _match_stats

    match = {"matchInfo": {"queueID": "competitive"}, "hasTempValues": True, "matchMvp": "b"}
    players = [
        {"subject": "a", "scores": {"TempValueF": 0}, "stats": {"score": 2500}},
        {"subject": "b", "scores": {"TempValueF": 500}},
    ]
    assert _performance_scores(match, players) == {"a": 0, "b": 500}
    assert _performance_scores({**match, "matchMvp": "a"}, players) == {}
    assert _performance_scores({**match, "hasTempValues": False}, players) == {}
    assert _performance_scores({**match, "matchInfo": {"queueID": "deathmatch"}}, players) == {}
    assert (
        _performance_scores(match, [{"subject": "b", "stats": {"score": 1500, "roundsPlayed": 5}}])
        == {}
    )
    players[0]["scores"]["performanceScore"] = 381.6
    assert _performance_scores(match, players) == {"a": 381.6}
    assert _match_stats({"performanceScore": 381.6})["performanceScore"] == 381.6
    for bad in [-1, 500.1, True, "499", float("nan")]:
        assert "performanceScore" not in _match_stats({"performanceScore": bad})


def test_daily_remove_only_confirmed_account_and_keep_running_game(daily):
    from peaks.domain.models import SecretEntry

    create(daily)
    for key in ("first", "second"):
        daily.repository.add_account(Account(key, key, "TEST", puuid=key))
        daily.vault.put_entry(SecretEntry(key, cookies={"ssid": "fixture"}))
    daily._load_database()
    daily._active_account_id = "first"
    daily._locked_running_games = Mock(return_value=["VALORANT"])
    target = {"accountId": daily._renderer_account_id("second")}
    assert daily.read("remove_account", target)["devStatus"] == "busy"
    assert daily.work.result(timeout=5) == "removed"
    result = daily.read("activity", {})
    assert len(result["accounts"]) == 1 and result["activeAccountId"] == result["accounts"][0]["id"]
    assert daily.repository.get_account("second") is None and not daily.vault.get_entry("second")
    assert daily.vault.get_entry("first")
    assert daily.read("remove_account", target)["devStatus"] == "failed"
    active = {"accountId": result["activeAccountId"]}
    daily.read("remove_account", active)
    assert daily.work.result(timeout=5) == "remove_game"
    assert daily.read("activity", {})["devStatus"] == "remove_game"
    assert daily.repository.get_account("first")
    daily._locked_running_games.return_value = []
    daily.read("remove_account", active)
    assert daily.work.result(timeout=5) == "removed"
    result = daily.read("activity", {})
    assert not result["accounts"] and result["activeAccountId"] is None


@pytest.mark.parametrize("source", ["file", "clipboard"])
def test_qr_uses_selected_profile_and_bounded_local_image(daily, monkeypatch, tmp_path, source):
    import zxingcpp
    from PIL import Image, ImageGrab

    from peaks.domain.models import SecretEntry
    from scripts.rune_qr import read_capture

    create(daily)
    daily.repository.add_account(Account("first", "One", "TEST", puuid="one"))
    daily.vault.put_entry(SecretEntry("first", cookies={"ssid": "fixture"}))
    daily._load_database()
    daily._refresh_account_secret_flags()
    daily._locked_running_games = Mock(return_value=[])
    payload = {"accountId": daily.state()["accounts"][0]["id"], "source": source}
    qr = zxingcpp.create_barcode("synthetic-qr", zxingcpp.BarcodeFormat.QRCode)
    pixels = zxingcpp.write_barcode_to_image(qr, scale=4)
    image = Image.frombytes("L", (pixels.shape[1], pixels.shape[0]), memoryview(pixels).tobytes())
    if source == "file":
        path = tmp_path / "fixture.png"
        image.save(path)
        payload["path"] = str(path)
    else:
        monkeypatch.setattr(ImageGrab, "grabclipboard", lambda: image.copy())

    def connect(key, captures, status):
        assert key == "first" and status == "ready"
        assert daily._decode_riot_client_qr(captures) == "synthetic-qr"
        with pytest.raises(ValueError):
            daily._captured_riot_qr(captures, status)

    daily._connect_riot_client = Mock(side_effect=connect)
    with pytest.raises(ValueError):
        daily.read("connect_riot_qr_image", {**payload, "qrCaptures": []})
    with pytest.raises(PermissionError):
        daily.read("connect_riot_qr_image", {**payload, "accountId": "first"})
    reply = daily.read("connect_riot_qr_image", payload)
    assert reply["devStatus"] == "busy"
    assert daily.work.result(timeout=5) == "connected"
    result = daily.read("activity", {})
    assert result["devStatus"] == "connected"
    assert "synthetic-qr" not in repr(result) and "pixels" not in repr(result)
    daily._connect_riot_client.assert_called_once()
    oversized = tmp_path / "wide.png"
    Image.new("L", (4097,1)).save(oversized)
    with pytest.raises(ValueError):
        read_capture("file", str(oversized))
    daily.read("lock", {})
    with pytest.raises(PermissionError):
        daily.read("connect_riot_qr_image", payload)

def test_locked_preview_follows_verified_session_without_opening_vault(daily):
    from types import SimpleNamespace

    with pytest.raises(PermissionError):
        daily.read("locked_riot_status", {})
    create(daily)
    daily.repository.add_account(Account("first", "Aspen", "EUW", puuid="one"))
    daily._load_database()
    with pytest.raises(PermissionError):
        daily.read("locked_riot_status", {})
    daily.read("lock", {})
    daily.tracking = False  # Also works before the first unlock of the day.
    match = {
        "game": "VALORANT", "phase": "live", "map": "Ascent", "id": "private-match",
        "teams": [{"score": 7, "players": [
            {"self": True, "name": "Aspen", "puuid": "secret-subject",
             "stats": {"kills": 14, "private": "ignore"}, "overallStats": {"games": 45}},
            {"hidden": True, "name": "hidden-name", "agent": "hidden-agent"},
        ]}],
    }
    service = SimpleNamespace(
        active_riot_subject=lambda: "one", active_account_puuid="one",
        riot_session_state="active", client_status={}, detection_available=True,
        detect=Mock(return_value=match),
    )
    daily._current_game_service = service

    def poll():
        daily.detect_after = 0
        daily.read("locked_riot_status", {})
        daily.work.result(timeout=3)
        daily.detect_after = float("inf")
        return daily.read("locked_riot_status", {})

    preview = poll()
    assert preview["riotId"] == "Aspen#EUW"
    team = preview["currentMatch"]["teams"][0]
    assert team["score"] == 7
    assert team["players"] == [
        {"self": True, "dailyName": "Aspen", "stats": {"kills": 14}}, {"hidden": True}
    ]
    assert "private-match" not in repr(preview) and "accounts" not in preview
    assert daily.state()["currentMatch"] == {} and not daily.vault.is_unlocked
    daily.settings["streamerMode"] = True
    assert "Aspen" not in repr(daily.read("locked_riot_status", {}))
    daily.settings["streamerMode"] = False
    for game, expected in (("TFT", "Teamfight Tactics"), ("League", "League of Legends")):
        service.detect.return_value = {**match, "game": game}
        assert poll()["currentMatch"]["game"] == expected
    service.active_account_puuid = "other"
    assert "currentMatch" not in poll()
    service.active_account_puuid = "one"
    service.detection_available = False
    assert "currentMatch" not in poll()
    service.detection_available = True
    service.detect.return_value = {"game": "VALORANT", "phase": "lobby"}
    assert "currentMatch" not in poll()
    service.active_riot_subject = lambda: None
    service.riot_session_state = "signed_out"
    signed_out = poll()
    assert "riotId" not in signed_out and signed_out["sessionState"] == "signed_out"
    assert not pin(daily, "4612")["locked"] and daily.lock_preview is None

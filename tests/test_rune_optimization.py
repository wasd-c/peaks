"""Exercise the daily settings pipe with a temporary Rune vault and synthetic INIs."""

import sqlite3
import sys
from unittest.mock import Mock

import pytest
import test_rune_daily

from peaks.adapters.riot import launcher
from peaks.domain import Account, Game
from scripts.rune_optimization import SYNC_KEY

daily = test_rune_daily.daily
FIRST, SECOND, MISSING, FOREIGN = (f"00000000-0000-4000-8000-{i:012d}" for i in range(4))
READ = {"valorantOptimization": "read"}
BEFORE = {"material": 2, "vsync": 1}
AFTER = {"material": 0, "vsync": 0}


def profile(root, subject, quality=2):
    folder = root / f"{subject}-eu"
    riot = folder / "Windows" / "RiotUserSettings.ini"
    game = folder / "WindowsClient" / "GameUserSettings.ini"
    for path in (riot, game):
        path.parent.mkdir(parents=True, exist_ok=True)
    riot.write_text(f"[Settings]\nEAresIntSettingName::MaterialQuality={quality}\n")
    game.write_text("[/Script/ShooterGame.ShooterGameUserSettings]\nbUseVSync=True\n")


def contents(root, subject):
    return {path.name: path.read_bytes() for path in (root / f"{subject}-eu").rglob("*.ini")}


@pytest.fixture
def root(tmp_path, monkeypatch):
    monkeypatch.setenv("LOCALAPPDATA", str(tmp_path))
    return tmp_path / "VALORANT" / "Saved" / "Config"


@pytest.fixture
def app(root, daily, monkeypatch):
    monkeypatch.setattr(launcher, "launch_game", Mock(return_value=None))
    monkeypatch.setattr(daily, "_locked_running_games", Mock(return_value=[]))
    monkeypatch.setattr(daily, "_poll_activity", Mock())
    test_rune_daily.create(daily)
    for name, subject in zip(("A", "B", "C", "D"), (FIRST, SECOND, MISSING, FOREIGN), strict=True):
        daily.repository.add_account(
            Account(name, name, "TEST", puuid=subject, is_owned=subject != FOREIGN)
        )
        if subject != MISSING:
            profile(root, subject)
    daily._load_database()
    return daily


def preview(app):
    result = app.read("settings", READ)
    assert result["optimization"]["status"] == "ready"
    return result


def save(app, snapshot, *, sync=False, values=AFTER, index=0):
    request = {
        "accountId": snapshot["accounts"][index]["id"],
        "valorantOptimization": {
            "revision": snapshot["optimization"]["revision"],
            "sync": sync,
            "values": values,
        },
    }
    return app.read("settings", request)["optimization"]


def test_preview_and_save_only_the_selected_or_all_owned_profiles(app, root, tmp_path):
    before = preview(app)
    assert before["optimization"]["profiles"] == [BEFORE, BEFORE, None]
    for private in (FIRST, SECOND, MISSING, FOREIGN, tmp_path.name):
        assert private not in repr(before)
    untouched = contents(root, FOREIGN)
    assert save(app, before, index=2)["status"] == "failed"
    single = save(app, before, index=1)
    assert single["status"] == "saved" and single["applied"] == 1 and not single["sync"]
    assert single["profiles"] == [BEFORE, AFTER, None]
    assert contents(root, FIRST) == untouched
    assert b"MaterialQuality=0" in contents(root, SECOND)["RiotUserSettings.ini"]
    assert b"bUseVSync=False" in contents(root, SECOND)["GameUserSettings.ini"]
    assert save(app, before, sync=True)["status"] == "stale"
    shared = save(app, preview(app), sync=True)
    assert shared["status"] == "saved" and shared["applied"] == 2 and shared["sync"]
    assert shared["profiles"] == [AFTER, AFTER, None]
    assert contents(root, FIRST) == contents(root, SECOND)
    assert contents(root, FOREIGN) == untouched
    assert not (root / f"{MISSING}-eu").exists()
    assert app.repository.get_setting(SYNC_KEY) == AFTER


def test_refuse_forged_handles_invalid_settings_and_stale_previews(app, root):
    before = preview(app)
    original = contents(root, FIRST)
    for values in ({"material": True}, {"material": 3}, {"path": 0}):
        assert save(app, before, values=values)["status"] == "failed"
    for handle in ("A", FIRST, FOREIGN):
        fake = {**before, "accounts": [{"id": handle}]}
        assert save(app, fake)["status"] == "failed"
    profile(root, SECOND, quality=1)
    assert save(app, before, sync=True)["status"] == "stale"
    profile(root, FIRST, quality=1)
    assert save(app, before)["status"] == "stale"
    assert b"MaterialQuality=1" in contents(root, FIRST)["RiotUserSettings.ini"]
    profile(root, FIRST)
    app.repository.remove_account("B")
    app._load_database()
    assert save(app, before, sync=True)["status"] == "stale"
    assert contents(root, FIRST) == original
    assert not app.repository.get_setting(SYNC_KEY)


def test_locked_running_or_pending_game_cannot_write(app, root):
    before = preview(app)
    original = contents(root, FIRST)
    app._locked_running_games.return_value = ["VALORANT"]
    assert save(app, before)["status"] == "running"
    app._locked_running_games.return_value = []
    app._pending_game_launch = launcher.PendingGameLaunch(Game.VALORANT, FIRST, "live")
    assert save(app, before, sync=True)["status"] == "running"
    app._pending_game_launch = None
    app.read("lock", {})
    with pytest.raises(PermissionError):
        preview(app)
    with pytest.raises(PermissionError):
        save(app, before)
    test_rune_daily.pin(app, "4612")
    assert save(app, before)["status"] == "stale"
    assert contents(root, FIRST) == original
    assert not app.repository.get_setting(SYNC_KEY)


def test_sync_persists_and_reapplies_to_the_launched_account_until_disabled(app, root):
    assert save(app, preview(app), sync=True)["status"] == "saved"
    app.read("lock", {})
    test_rune_daily.pin(app, "4612")
    profile(root, FIRST)
    profile(root, MISSING)
    before = preview(app)
    assert before["optimization"]["sync"] and before["optimization"]["outdated"]
    original = contents(root, FIRST)
    expected = contents(root, SECOND)
    observed = []

    def launch(game, *, expected_puuid, **kwargs):
        observed.append((game, expected_puuid, contents(root, expected_puuid)))

    launcher.launch_game.side_effect = launch
    app._active_account_id = "A"
    app._launch_favorite_game(active_account_id="A", game="League of Legends")
    app.read("launch_favorite_game", {"accountId": before["accounts"][0]["id"], "game": "VALORANT"})
    assert app.work.result(timeout=3) == "launched"
    app.finish()
    assert contents(root, MISSING) == original
    app._launch_favorite_game(after_qr_account_id="C", game="VALORANT")
    assert observed == [
        ("league_of_legends", FIRST, original),
        ("valorant", FIRST, expected),
        ("valorant", MISSING, expected),
    ]
    ready = preview(app)
    assert not ready["optimization"]["outdated"]
    assert not save(app, ready, values={})["sync"]
    assert app.repository.get_setting(SYNC_KEY) == {}
    profile(root, FIRST)
    app._launch_favorite_game(active_account_id="A", game="VALORANT")
    assert observed[-1] == ("valorant", FIRST, original)


def test_sync_can_be_disabled_without_profiles_or_a_stopped_game(app, root, monkeypatch):
    assert save(app, preview(app), sync=True)["sync"]
    monkeypatch.setattr(app.optimization, "root", root.parent / "empty")
    app._locked_running_games.return_value = ["VALORANT"]
    before = preview(app)
    assert before["optimization"]["profiles"] == [None] * 3
    result = save(app, before, values={})
    assert result["status"] == "saved" and not result["sync"]
    assert not app.repository.get_setting(SYNC_KEY)


def test_failed_policy_commit_rolls_back_both_accounts(app, root, monkeypatch):
    original = contents(root, FIRST)
    monkeypatch.setattr(
        app.repository, "update_setting", Mock(side_effect=sqlite3.OperationalError)
    )
    assert save(app, preview(app), sync=True)["status"] == "failed"
    assert contents(root, FIRST) == contents(root, SECOND) == original
    assert not app.repository.get_setting(SYNC_KEY)


@pytest.mark.skipif(sys.platform != "win32", reason="Windows graphics preferences")
def test_windows_fix_is_per_binary_rechecked_and_preserves_flags(app, tmp_path, monkeypatch):
    import winreg
    from contextlib import nullcontext

    from scripts import rune_windows_settings as windows

    game = tmp_path / "VALORANT/live/ShooterGame/Binaries/Win64/VALORANT-Win64-Shipping.exe"
    game.parent.mkdir(parents=True)
    game.touch()
    metadata = tmp_path / "Riot Games/Metadata/valorant.live/valorant.live.product_settings.yaml"
    metadata.parent.mkdir(parents=True)
    metadata.write_text(f'product_install_full_path: "{game.parents[3].as_posix()}"')
    monkeypatch.setenv("PROGRAMDATA", str(tmp_path))
    monkeypatch.setattr(windows, "multiple_gpus", lambda: True)
    monkeypatch.setattr(app.desktop, "installed", True)
    monkeypatch.setattr(app.desktop, "observe", Mock())
    monkeypatch.setattr(app.desktop, "snapshot", lambda: {})
    store = {str(game): ("SwapEffectUpgradeEnable=1;GpuPreference=1;", winreg.REG_SZ)}
    monkeypatch.setattr(windows, "read", lambda _, name: store.get(name, (None, None)))
    monkeypatch.setattr(winreg, "CreateKeyEx", lambda *args: nullcontext("fake"))
    writes = Mock(side_effect=lambda _, k, _z, kind, v: store.update({k: (v, kind)}))
    monkeypatch.setattr(winreg, "SetValueEx", writes)
    initial = preview(app)["optimization"]
    assert initial["windows"] == ["valorant"]

    def send(action):
        return app.read(
            "settings",
            {"valorantOptimization": {"revision": initial["revision"], "windows": action}},
        )["optimization"]

    assert send("valorant")["windows"] == []
    assert store[str(game)][0] == "SwapEffectUpgradeEnable=1;GpuPreference=2;"
    assert send("valorant")["status"] == "failed"
    assert writes.call_count == 1
    store.clear()
    assert send("check")["windows"] == ["valorant"]
    store[str(game)] = ("AutoHDREnable=1;", winreg.REG_SZ)
    assert send("valorant")["windowsFailed"]
    assert writes.call_count == 1
    monkeypatch.setattr(windows, "multiple_gpus", lambda: False)
    assert send("check")["windows"] == []
    assert send("arbitrary.exe")["status"] == "failed"
    assert writes.call_count == 1

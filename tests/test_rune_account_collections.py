"""Exercise the Rune collection protocol on temporary profiles and synthetic accounts."""

import json
from contextlib import nullcontext
from io import BytesIO
from pathlib import Path
from unittest.mock import Mock

import pytest
import test_rune_daily
import test_rune_dev_workspace

from peaks.adapters.persistence import Database
from peaks.domain import Account
from scripts import run_rune_dev_vault as transport
from scripts.run_rune_dev import Workspace
from scripts.rune_daily import private_view

daily = test_rune_daily.daily
workspace = test_rune_dev_workspace.workspace
FIRST, SECOND, UNKNOWN = ("c" * 32, "a" * 32, "0" * 32)
NEW = [{"id": FIRST, "name": "  Smurfs  "}, {"id": SECOND, "name": "Duo"}]
ITEMS = [
    {"id": FIRST, "name": "Smurfs", "icon": "folder"},
    {"id": SECOND, "name": "Duo", "icon": "folder"},
]


@pytest.fixture
def library(daily):
    test_rune_daily.create(daily)
    daily._poll_activity = Mock()
    daily._locked_running_games = Mock(return_value=[])
    for key in ("first", "second", "foreign"):
        daily.repository.add_account(Account(key, key, "EUW", puuid=key, is_owned=key != "foreign"))
    daily._load_database()
    daily._active_account_id = "first"
    return daily


def change(app, **changes):
    return app.read("settings", {"accountCollections": changes})


def test_daily_library_multi_membership_and_independent_removal(library):
    result = change(library, create=NEW)
    assert result["devStatus"] == "saved"
    assert result["accountCollections"] == {"items": ITEMS, "memberships": [[], []]}
    active, other = (a["id"] for a in result["accounts"])
    payload = {"accountId": other, "accountCollections": {"memberships": [SECOND, FIRST]}}
    for _ in range(2):
        state = library.read("settings", payload)
        assert state["accountCollections"]["memberships"] == [[], [FIRST, SECOND]]
        assert state["activeAccountId"] == active
    change(library, update=[{"id": FIRST, "name": "Ranked", "icon": "trophy"}])
    assert library.read("state", {})["accountCollections"]["items"] == [
        {"id": FIRST, "name": "Ranked", "icon": "trophy"},
        ITEMS[1],
    ]
    assert change(library, delete=[FIRST])["accountCollections"] == {
        "items": [ITEMS[1]],
        "memberships": [[], [SECOND]],
    }
    assert library.repository.get_account("second") is not None
    assert library.read("remove_account", {"accountId": other})["devStatus"] == "busy"
    assert library.work.result(timeout=5) == "removed"
    state = library.read("activity", {})
    assert state["accountCollections"] == {"items": [ITEMS[1]], "memberships": [[]]}
    assert state["activeAccountId"] == active
    assert library.read("settings", payload)["devStatus"] == "failed"
    library.repository.add_account(Account("second", "second", "EUW", puuid="second"))
    library._load_database()
    assert library.state()["accountCollections"]["memberships"] == [[], []]


def test_dev_profile_save_survives_reorder_and_reopen(workspace):
    account = test_rune_dev_workspace.target(workspace)
    icon = {"game": "League of Legends", "characterId": "Ahri"}
    edit = {"id": FIRST, "name": "Regions", "icon": "global"}
    result = workspace.read(
        "set_account_icon",
        {
            **account,
            "nickname": "Alt",
            "icon": icon,
            "favoriteGame": "ask",
            "accountCollections": {"create": NEW, "update": [edit], "memberships": [FIRST]},
        },
    )
    assert result["devStatus"] == "saved"
    assert result["accountCollections"] == {"items": [edit, ITEMS[1]], "memberships": [[FIRST]]}
    workspace.read("set_account_icon", {**account, "nickname": "Changed"})
    workspace.repository.add_account(Account("other", "AAA", "TAG", puuid="another"))
    workspace.read("lock", {})
    with Database(workspace.repository.path) as db:
        reopened = Workspace(db, workspace.vault)
        try:
            snapshot = reopened.read("pin", {"pin": "0123"})
            other, renamed = snapshot["accounts"]
            assert other["riotId"] == "AAA#TAG"
            assert renamed["nickname"] == "Changed" and renamed["favoriteGame"] == "ask"
            assert renamed["accountIcon"] == icon and renamed["id"] != account["accountId"]
            assert snapshot["accountCollections"]["memberships"] == [[], [FIRST]]
            clear = {"accountCollections": {"memberships": []}}
            with pytest.raises(PermissionError):
                reopened.read("settings", {**account, **clear})
            state = reopened.read("settings", {"accountId": renamed["id"], **clear})
            assert state["accountCollections"] == {
                "items": [edit, ITEMS[1]],
                "memberships": [[], []],
            }
            assert state["accounts"][1]["nickname"] == "Changed"
        finally:
            reopened.shutdown()


def test_rollback_on_invalid_membership_or_profile_write_failure(library):
    before = change(library, create=NEW)
    profile = {
        "accountId": before["accounts"][1]["id"],
        "nickname": "Changed",
        "favoriteGame": "ask",
    }
    for patch in (
        {"delete": [FIRST], "memberships": [UNKNOWN]},
        {"memberships": [SECOND, SECOND]},
        {"memberships": [None]},
        {"create": [{"id": UNKNOWN, "name": "SMURFS"}]},
        {"create": [{"id": FIRST, "name": "Different"}]},
        {"create": [{"id": UNKNOWN, "name": "New", "icon": "val"}]},
        {"update": [{"id": FIRST, "name": "Duo", "icon": "lol"}]},
        {"update": [{"id": FIRST, "name": "New", "icon": "outside"}]},
        {"delete": [UNKNOWN]},
        {"delete": [SECOND], "update": [ITEMS[1]]},
        {"delete": [FIRST], "memberships": [FIRST]},
        {"other": True},
        None,
    ):
        reply = library.read("set_account_icon", {**profile, "accountCollections": patch})
        assert reply["devStatus"] == "invalid"
        assert reply["accounts"] == before["accounts"]
        assert reply["accountCollections"] == before["accountCollections"]
    library.repository.connection.execute(
        "CREATE TRIGGER fail_profile BEFORE UPDATE OF nickname ON accounts "
        "BEGIN SELECT RAISE(ABORT, 'write failed'); END"
    )
    patch = {"delete": [FIRST], "memberships": [SECOND]}
    reply = library.read("set_account_icon", {**profile, "accountCollections": patch})
    assert reply["devStatus"] == "failed"
    assert reply["accountCollections"] == before["accountCollections"]
    assert reply["accounts"] == before["accounts"]
    assert not library.repository.get_account("second").nickname
    assert not library.repository.connection.in_transaction


def test_locked_private_and_untrusted_identity_boundaries(library):
    state = change(library, create=NEW)
    mutate = {"accountCollections": {"memberships": [FIRST]}}
    assert change(library, memberships=[])["devStatus"] == "invalid"
    for handle in ("first", "foreign", "unknown", None):
        reply = library.read("settings", {"accountId": handle, **mutate})
        assert reply["devStatus"] == "failed"
    assert "accountCollections" not in private_view(state)
    library.read("settings", {"streamerMode": True})
    assert "accountCollections" not in library.state()
    denied = change(library, delete=[FIRST])
    assert denied["devStatus"] == "failed" and FIRST not in repr(denied)
    restored = library.read("settings", {"streamerMode": False})
    assert restored["accountCollections"] == state["accountCollections"]
    assert "accountCollections" not in library.read("lock", {})
    assert "accountCollections" not in library.read("state", {})
    with pytest.raises(PermissionError):
        change(library, delete=[FIRST])
    assert test_rune_daily.pin(library, "4612")["accountCollections"] == state["accountCollections"]


def test_validation_and_largest_draft(daily, monkeypatch, tmp_path):
    test_rune_daily.create(daily)
    for name in ("", " ", "invalid\n", "x" * 65, 123, "left\u202eright", "line\u2028two"):
        assert change(daily, create=[{"id": FIRST, "name": name}])["devStatus"] == "invalid"
    for key in ("x", "A" * 32, "1" * 33, False):
        assert change(daily, create=[{"id": key, "name": "Test"}])["devStatus"] == "invalid"
    items = [{"id": f"{i:032x}", "name": f"{i:03d}" + "🎮" * 61} for i in range(128)]
    icons = [
        "folder",
        "trophy",
        "duo",
        "star",
        "gamepad",
        "swords",
        "crosshair",
        "flame",
        "global",
        "val",
        "tft",
        "lol",
    ]
    updates = [{**item, "icon": icons[i % len(icons)]} for i, item in enumerate(items)]
    changes = {"create": items, "update": updates}
    payload = {"id": 1, "command": "settings", "payload": {"accountCollections": changes}}
    request = json.dumps(payload, ensure_ascii=False).encode() + b"\n"
    assert 8192 < len(request) <= daily.request_limit
    # Use the actual bounded JSONL reader with an in-memory peer instead of launching Rune.
    peer = Mock(stdout=BytesIO(request), stdin=BytesIO())
    peer.wait.return_value = peer.poll.return_value = 0
    monkeypatch.setenv("SYSTEMROOT", str(tmp_path / "Windows"))
    monkeypatch.setattr(transport, "subprocess", Mock(Popen=Mock(return_value=nullcontext(peer))))
    assert transport.run_reader(daily, False, executable=Path(__file__).resolve()) == 0
    _, reply = peer.stdin.getvalue().splitlines()
    result = json.loads(reply)["result"]
    assert result["devStatus"] == "saved"
    assert result["accountCollections"] == {"items": updates, "memberships": []}
    assert change(daily, create=[NEW[0]])["devStatus"] == "invalid"


def test_membership_is_cleared_if_an_account_record_is_reassigned(library):
    state = change(library, create=NEW)
    payload = {
        "accountId": state["accounts"][0]["id"],
        "accountCollections": {"memberships": [FIRST]},
    }
    assert library.read("settings", payload)["devStatus"] == "saved"
    library.repository.add_account(Account("first", "Other", "EUW", puuid="replacement"))
    library._load_database()
    assert library.state()["accountCollections"]["memberships"] == [[], []]

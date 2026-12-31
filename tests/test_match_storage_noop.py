"""Match storage writes only when its fully merged representation changes."""

from __future__ import annotations

from dataclasses import replace
from datetime import UTC, datetime, timedelta

import pytest

from peaks.adapters.persistence.database import Database
from peaks.domain.models import Account, Game, MatchRecord, MatchResult

BASE = datetime(2026, 9, 21, 12, 0, tzinfo=UTC)


def add_owner(db: Database, account_id: str = "fixture") -> None:
    db.add_account(Account(account_id, "Fixture", "LAB", "EUW"))


def match(index: int, *, account_id: str = "fixture") -> MatchRecord:
    return MatchRecord(
        match_id=f"game-{index}",
        account_id=account_id,
        game=Game.VALORANT,
        played_at=BASE + timedelta(hours=index),
        result=MatchResult.WIN,
        queue="competitive",
        map_name="Abyss",
        duration_seconds=1800,
        kills=12,
        deaths=10,
        assists=3,
        rank_delta=0,
        metadata={"teams": [{"players": [{"name": "Fixture", "stats": {"kills": 12}}]}]},
    )


def test_repeated_history_observations_do_not_rehydrate_account_or_write_again() -> None:
    with Database(":memory:") as db:
        add_owner(db)
        records = [match(index) for index in range(40)]
        for row in records:
            db.add_match(row)
        before = db.connection.total_changes
        traces: list[str] = []
        db.connection.set_trace_callback(traces.append)
        # 40 matches x 10 polls, including one merged missing-field case.
        for _ in range(10):
            for row in records:
                partial = replace(row, metadata={"teams": []}, rank_delta=None)
                assert db.add_match(partial) == row
        db.connection.set_trace_callback(None)
        assert db.connection.total_changes == before
        # The old implementation rehydrated account + ranks, then updated
        # every existing row. New path uses one existence query; no DTO load.
        scans = [sql for sql in traces if sql.startswith("SELECT ")]
        assert len(scans) == 800
        assert sum(sql.startswith("SELECT 1 FROM accounts") for sql in scans) == 400
        assert not any(
            sql.startswith("SELECT * FROM accounts") or "FROM ranks" in sql for sql in scans
        )
        assert {row.match_id: row for row in db.list_matches("fixture")} == {
            row.match_id: row for row in records
        }


def test_nullable_fields_and_json_type_changes_are_not_skipped() -> None:
    with Database(":memory:") as db:
        add_owner(db)
        first = replace(match(0), metadata={"number": True})
        db.add_match(first)
        before = db.connection.total_changes
        second = replace(first, metadata={"number": 1})
        # bool==int, so dataclass equality is not a storage-equality test.
        assert first == second
        assert db.add_match(second) == second
        assert db.connection.total_changes == before + 1
        restored = db.get_account_match("fixture", first.match_id)
        assert restored is not None
        assert type(restored.metadata["number"]) is int
        # A true change to a previously NULL value must survive the SQL
        # predicate's NULL-safe comparison.
        nullable = replace(match(1), rank_delta=None)
        db.add_match(nullable)
        before = db.connection.total_changes
        db.add_match(replace(nullable, rank_delta=0))
        assert db.connection.total_changes == before + 1
        updated = db.get_account_match("fixture", nullable.match_id)
        assert updated is not None
        assert updated.rank_delta == 0


def test_equal_legacy_json_format_is_normalized_as_before() -> None:
    with Database(":memory:") as db:
        add_owner(db)
        initial = replace(match(0), metadata={"number": 1, "nested": {"a": 1, "b": 2}})
        db.add_match(initial)
        db.connection.execute(
            "UPDATE matches SET metadata_json=? WHERE match_id=? AND account_id=?",
            ('{"nested": {"b": 2, "a": 1}, "number": 1}', initial.match_id, "fixture"),
        )
        before = db.connection.total_changes
        db.add_match(initial)
        assert db.connection.total_changes == before + 1
        assert (
            db.connection.execute(
                "SELECT metadata_json FROM matches WHERE match_id=? AND account_id=?",
                (initial.match_id, "fixture"),
            ).fetchone()[0]
            == '{"nested":{"a":1,"b":2},"number":1}'
        )
        before = db.connection.total_changes
        db.add_match(initial)
        assert db.connection.total_changes == before


def test_missing_account_error_and_cross_account_match_separation() -> None:
    with Database(":memory:") as db:
        add_owner(db)
        initial = match(0)
        db.add_match(initial)
        with pytest.raises(KeyError, match="Unknown account"):
            db.add_match(replace(initial, account_id="another"))
        add_owner(db, "another")
        changed = replace(initial, account_id="another", result=MatchResult.LOSS)
        db.add_match(changed)
        before = db.connection.total_changes
        db.add_match(initial)
        db.add_match(changed)
        assert db.connection.total_changes == before
        assert db.get_account_match("fixture", initial.match_id) == initial
        assert db.get_account_match("another", changed.match_id) == changed


@pytest.mark.parametrize("game", [Game.VALORANT, Game.LEAGUE_OF_LEGENDS, Game.TFT])
def test_refresh_updates_every_changed_column(game: Game) -> None:
    with Database(":memory:") as db:
        add_owner(db)
        initial = replace(match(0), game=game)
        db.add_match(initial)
        next_row = replace(
            initial,
            played_at=initial.played_at + timedelta(seconds=1),
            result=MatchResult.LOSS,
            queue="normal",
            map_name="fixture map",
            duration_seconds=1801,
            kills=22,
            deaths=0,
            assists=21,
            rank_delta=-5,
            metadata={"teams": [{"players": [{"hidden": True}]}]},
        )
        before = db.connection.total_changes
        db.add_match(next_row)
        assert db.connection.total_changes == before + 1
        assert db.get_account_match("fixture", initial.match_id) == next_row

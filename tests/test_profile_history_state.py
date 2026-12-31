"""Regression tests for local, non-secret profile observation state."""

from __future__ import annotations

import sqlite3
from datetime import datetime, timedelta
from pathlib import Path
from typing import Any

import pytest

from peaks.adapters.persistence.database import Database
from peaks.domain.models import Account, MatchRecord

BASE = datetime(2026, 9, 21, 12).astimezone()


def add_owner(database: Database) -> None:
    database.add_account(Account("owner", "Fixture", "TEST", "EUW"))


def record(index: int, *, account_id: str = "owner") -> MatchRecord:
    return MatchRecord.from_dict(
        {
            "match_id": f"game-{index}",
            "account_id": account_id,
            "game": "valorant",
            "played_at": (BASE + timedelta(hours=index)).isoformat(),
            "result": "win",
            "rank_delta": 0,
        }
    )


def test_connection_days_are_idempotent_and_latest_observation_never_regresses() -> None:
    with Database(":memory:") as db:
        add_owner(db)
        times = [
            BASE,
            BASE + timedelta(hours=4),
            BASE - timedelta(hours=2),  # delayed on same day
            BASE + timedelta(days=1, hours=4),
            BASE + timedelta(hours=6),  # delayed from previous day
            BASE + timedelta(days=1, hours=4),  # duplicate
        ]
        for when in times:
            db.observe_profile("owner", "connection", {}, now=when)
        rows = db.connection.execute(
            "SELECT day, observed_at FROM profile_observations "
            "WHERE account_id='owner' AND kind='connection' ORDER BY day"
        ).fetchall()
        expected = [
            max(
                value.timestamp() * 1000
                for value in times
                if value.astimezone().date().isoformat() == day
            )
            for day in sorted({value.astimezone().date().isoformat() for value in times})
        ]
        assert [row["observed_at"] for row in rows] == expected
        assert db.latest_connections()["owner"] == max(expected)
        assert len(db.profile_activity("owner")["connectionDays"]) == len(expected)


def test_same_day_duplicate_and_stale_observation_have_no_database_write() -> None:
    with Database(":memory:") as db:
        add_owner(db)
        db.observe_profile("owner", "connection", {}, now=BASE + timedelta(hours=1))
        changes = db.connection.total_changes
        observed: list[str] = []
        db.connection.set_trace_callback(observed.append)
        db.observe_profile("owner", "connection", {}, now=BASE + timedelta(hours=1))
        db.observe_profile("owner", "connection", {}, now=BASE)
        db.connection.set_trace_callback(None)
        assert db.connection.total_changes == changes
        assert len(observed) == 2  # SELECT only
        assert all(sql.startswith("SELECT") for sql in observed)
        db.observe_profile("owner", "connection", {}, now=BASE + timedelta(hours=2))
        assert db.connection.total_changes == changes + 1


def test_history_count_comes_from_same_rows_and_keeps_empty_timestamp_contract() -> None:
    with Database(":memory:") as db:
        add_owner(db)
        db.add_match(record(0))
        db.add_match(record(1))
        # Historical legacy row may contain an empty timestamp. It is still
        # included in totalStoredMatches, but not a displayable match.
        db.connection.execute("UPDATE matches SET played_at='' WHERE match_id='game-1'")
        observed: list[str] = []
        db.connection.set_trace_callback(observed.append)
        activity = db.profile_activity("owner")
        db.connection.set_trace_callback(None)
        assert activity["totalStoredMatches"] == 2
        assert [match["id"] for match in activity["matches"]] == ["game-0"]
        queries = [sql for sql in observed if sql.startswith("SELECT")]
        assert len(queries) == 2
        assert all("COUNT(" not in sql for sql in queries)


def test_history_snapshot_is_stable_across_a_second_wal_connection(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    # WAL enables the other writer to commit between two SELECT statements.
    # This deterministically reproduces the former mixed-generation snapshot
    # without sleeps, threads, external data or opening the default profile.
    path = tmp_path / "synthetic-history.sqlite3"
    with Database(path) as reader:
        assert reader.connection.execute("PRAGMA journal_mode=WAL").fetchone()[0] == "wal"
        add_owner(reader)
        reader.add_match(record(0))
        with Database(path) as writer:
            executed = reader._execute
            fired = False

            def intercept(sql: str, parameters: Any = ()) -> sqlite3.Cursor:
                nonlocal fired
                # Called after match fetch and before observation fetch.
                # The writer replaces the fixture account and its history.
                if not fired and sql.startswith("SELECT kind, observed_at"):
                    fired = True
                    # A second transaction commits independently of the read.
                    writer.connection.execute("BEGIN IMMEDIATE")
                    try:
                        writer.connection.execute("DELETE FROM accounts WHERE account_id='owner'")
                        add_owner(writer)
                        writer.add_match(record(1))
                        writer.add_match(record(2))
                        writer.observe_profile(
                            "owner",
                            "rank",
                            {"game": "valorant", "tier": "gold", "rating": 42},
                            now=BASE,
                        )
                        writer.connection.execute("COMMIT")
                    except Exception:
                        writer.connection.execute("ROLLBACK")
                        raise
                return executed(sql, parameters)

            monkeypatch.setattr(reader, "_execute", intercept)
            first = reader.profile_activity("owner")
            assert fired
            assert first["totalStoredMatches"] == 1
            assert [match["id"] for match in first["matches"]] == ["game-0"]
            assert first["ranks"] == []
            second = reader.profile_activity("owner")
            assert second["totalStoredMatches"] == 2
            assert {match["id"] for match in second["matches"]} == {"game-1", "game-2"}
            assert [rank["rating"] for rank in second["ranks"]] == [42]


def test_snapshot_is_nested_without_committing_the_callers_transaction() -> None:
    with Database(":memory:") as db:
        add_owner(db)
        db.connection.execute("BEGIN IMMEDIATE")
        db.add_match(record(0))
        assert db.profile_activity("owner")["totalStoredMatches"] == 1
        assert db.connection.in_transaction
        db.connection.execute("ROLLBACK")
        assert db.profile_activity("owner")["totalStoredMatches"] == 0


def test_read_failure_releases_snapshot(monkeypatch: pytest.MonkeyPatch) -> None:
    with Database(":memory:") as db:
        add_owner(db)
        execute = db._execute

        def fail(sql: str, parameters: Any = ()) -> sqlite3.Cursor:
            if sql.startswith("SELECT kind, observed_at"):
                raise sqlite3.OperationalError("fixture read failure")
            return execute(sql, parameters)

        monkeypatch.setattr(db, "_execute", fail)
        with pytest.raises(sqlite3.OperationalError, match="fixture read failure"):
            db.profile_activity("owner")
        assert not db.connection.in_transaction

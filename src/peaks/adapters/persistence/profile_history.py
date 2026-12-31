"""Local, non-secret observations and lightweight accumulated match history."""

from __future__ import annotations

import json
from datetime import datetime
from typing import Any

from peaks.domain.models import Game, _decode_datetime

HISTORY_LIMIT = 10_000


def observe_profile(
    database: Any, account_id: str, kind: str, value: dict[str, Any], *, now: datetime | None = None
) -> None:
    """Record actual observations; polling cannot create duplicate streak days."""
    observed = (now or datetime.now().astimezone()).astimezone()
    game = ""
    if kind == "connection":
        clean: dict[str, Any] = {}
    elif kind == "identity":
        name = value.get("riotId")
        if (
            not isinstance(name, str)
            or "#" not in name
            or len(name) > 128
            or any(ord(c) < 32 for c in name)
        ):
            return
        clean = {"riotId": name}
    elif kind == "rank":
        game = Game.parse(value["game"]).label
        rating = value.get("rating")
        if type(rating) is not int or not 0 <= rating <= 1_000_000:
            return
        clean = {
            "game": game,
            "tier": str(value.get("tier", ""))[:32],
            "division": str(value.get("division") or "")[:8],
            "rating": rating,
        }
    else:
        raise ValueError("Unsupported profile observation")
    encoded = json.dumps(clean, ensure_ascii=False, sort_keys=True)
    day = observed.date().isoformat()
    timestamp = observed.timestamp() * 1000
    with database._lock:
        if kind == "connection":
            # A connection streak is keyed by local calendar day, not the
            # arrival order of polling results. A delayed observation must
            # not duplicate an earlier day or move its last connection back.
            previous = database._execute(
                "SELECT event_id, observed_at FROM profile_observations "
                "WHERE account_id=? AND kind='connection' AND game='' AND day=? "
                "ORDER BY event_id DESC LIMIT 1",
                (account_id, day),
            ).fetchone()
            if previous is not None:
                if timestamp > previous["observed_at"]:
                    database._execute(
                        "UPDATE profile_observations SET observed_at=? "
                        "WHERE event_id=? AND observed_at<?",
                        (timestamp, previous["event_id"], timestamp),
                    )
                return
        else:
            previous = database._execute(
                "SELECT value_json FROM profile_observations WHERE account_id=? AND kind=? AND game=? ORDER BY event_id DESC LIMIT 1",
                (account_id, kind, game),
            ).fetchone()
            if previous is not None and previous["value_json"] == encoded:
                return
        database._execute(
            "INSERT INTO profile_observations(account_id, kind, game, observed_at, day, value_json) VALUES (?, ?, ?, ?, ?, ?)",
            (account_id, kind, game, timestamp, day, encoded),
        )


def profile_activity(database: Any, account_id: str) -> dict[str, Any]:
    # One short SQLite read snapshot, including concurrent connections.
    # A savepoint nests cleanly if the caller already has a transaction;
    # releasing it never commits the caller's outer transaction. No JSON or
    # date decoding under the lock, and no separate COUNT scan. The count
    # still includes rows with an empty timestamp as in the old contract.
    with database._lock:
        database._execute("SAVEPOINT profile_activity_snapshot")
        try:
            rows = database._execute(
                "SELECT match_id, game, played_at, result, queue, map_name, duration_seconds, rank_delta FROM matches WHERE account_id=? ORDER BY played_at DESC",
                (account_id,),
            ).fetchall()
            events = database._execute(
                "SELECT kind, observed_at, day, value_json FROM profile_observations WHERE account_id=? ORDER BY event_id DESC LIMIT ?",
                (account_id, HISTORY_LIMIT),
            ).fetchall()
        finally:
            database._execute("RELEASE SAVEPOINT profile_activity_snapshot")
    total = len(rows)
    matches = []
    for row in rows:
        started = _decode_datetime(row["played_at"])
        if started is None:
            continue
        matches.append(
            {
                "id": row["match_id"],
                "game": Game.parse(row["game"]).label,
                "playedAtTimestamp": started.timestamp() * 1000,
                "durationSeconds": row["duration_seconds"],
                "result": row["result"],
                "mode": row["queue"],
                "map": row["map_name"],
                "delta": str(row["rank_delta"]) if row["rank_delta"] is not None else None,
            }
        )
    return {
        "matches": matches,
        "totalStoredMatches": total,
        "connectionDays": sorted({row["day"] for row in events if row["kind"] == "connection"}),
        "identities": [
            {**json.loads(row["value_json"]), "observedAt": row["observed_at"]}
            for row in reversed(events)
            if row["kind"] == "identity"
        ],
        "ranks": [
            {**json.loads(row["value_json"]), "observedAt": row["observed_at"]}
            for row in reversed(events)
            if row["kind"] == "rank"
        ],
    }

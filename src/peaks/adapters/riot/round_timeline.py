"""Identity-free round outcomes and personal actions from completed VALORANT reports."""

from collections import Counter
from collections.abc import Mapping
from dataclasses import dataclass
from typing import Any, Literal

from .match_analytics import _count, _get, kill_key, ordered_rounds

RoundEvent = Literal["kill", "headshot", "plant", "defuse"]
_EVENTS = ("kill", "headshot", "plant", "defuse")
_MAX_ROUND_TIME = 86_400_000
_OBJECTIVES: tuple[tuple[str, str, RoundEvent], ...] = (
    ("bombPlanter", "plantRoundTime", "plant"),
    ("bombDefuser", "defuseRoundTime", "defuse"),
)


@dataclass(frozen=True, slots=True)
class PersonalRound:
    won: bool | None
    events: tuple[RoundEvent, ...]


def _subject(row: Mapping[str, Any]) -> object:
    return _get(row, "subject") or _get(row, "puuid")


def _team(row: Mapping[str, Any]) -> str | None:
    value = _get(row, "teamId") or row.get("teamID") or row.get("TeamID")
    return value.casefold() if isinstance(value, str) and value else None


def _headshot(event: Mapping[str, Any], damage: object, victim: str, unique_kill: bool) -> bool:
    finish = _get(event, "finishingDamage")
    explicit = [_get(event, "isHeadshot")]
    if isinstance(finish, Mapping):
        explicit.append(_get(finish, "isHeadshot"))
    flags = {flag for flag in explicit if type(flag) is bool}
    if flags:
        return flags == {True}
    if not unique_kill or not isinstance(finish, Mapping) or str(_get(finish, "damageType")).casefold() != "weapon":
        return False
    if not isinstance(damage, list) or len(damage) > 64 or not all(isinstance(row, Mapping) for row in damage):
        return False
    hits = [row for row in damage if _get(row, "receiver") == victim]
    # Mixed damage cannot say which shot finished the kill. A single recorded
    # head hit on the victim of one weapon kill can.
    return len(hits) == 1 and all(
        type(_get(hits[0], field)) is int and _get(hits[0], field) == count
        for field, count in (("headshots", 1), ("bodyshots", 0), ("legshots", 0))
    )


def _personal_events(row: Mapping[str, Any], subject: str) -> tuple[RoundEvent, ...]:
    events: list[tuple[int, RoundEvent]] = []
    records = _get(row, "playerStats")
    if isinstance(records, list) and len(records) <= 20:
        owned = [entry for entry in records if isinstance(entry, Mapping) and _subject(entry) == subject]
        if len(owned) == 1:
            record = owned[0]
            kills = _get(record, "kills")
            if isinstance(kills, list) and len(kills) <= 64:
                verified: dict[tuple[str, int], Mapping[str, Any]] = {}
                for event in kills:
                    if isinstance(event, Mapping) and (key := kill_key(event, subject)) is not None:
                        verified.setdefault(key, event)
                victims = Counter(victim for victim, _ in verified)
                damage = _get(record, "damage")
                for (victim, time), event in verified.items():
                    kind: RoundEvent = "headshot" if _headshot(event, damage, victim, victims[victim] == 1) else "kill"
                    events.append((time, kind))

    for actor, clock, event_type in _OBJECTIVES:
        if _get(row, actor) == subject:
            time = _get(row, clock)
            events.append((time if _count(time, _MAX_ROUND_TIME) else _MAX_ROUND_TIME + 1, event_type))
    return tuple(kind for _, kind in sorted(events, key=lambda event: event[0]))


def personal_round_timeline(payload: Mapping[str, Any], subject: str) -> tuple[PersonalRound, ...]:
    players = _get(payload, "players")
    if not subject or not isinstance(players, list) or not 1 <= len(players) <= 20:
        return ()
    roster = [player for player in players if isinstance(player, Mapping)]
    owners = [player for player in roster if _subject(player) == subject]
    if len(owners) != 1:
        return ()
    own_team = _team(owners[0])
    teams = {_team(player) for player in roster} - {None}
    raw_teams = _get(payload, "teams")
    if isinstance(raw_teams, list) and len(raw_teams) <= 20:
        teams.update(team for row in raw_teams if isinstance(row, Mapping) and (team := _team(row)) is not None)

    timeline = []
    for row in ordered_rounds(payload):
        raw_winner = _get(row, "winningTeam")
        winner = raw_winner.casefold() if isinstance(raw_winner, str) else None
        won = winner == own_team if own_team is not None and winner in teams else None
        timeline.append(PersonalRound(won, _personal_events(row, subject)))
    return tuple(timeline) if any(row.won is not None or row.events for row in timeline) else ()


def round_timeline_view(value: object) -> list[dict[str, Any]]:
    """Project saved rows through a bounded whitelist at the bridge boundary."""
    if not isinstance(value, list) or not 1 <= len(value) <= 128:
        return []
    result = []
    for row in value:
        if not isinstance(row, Mapping):
            return []
        won, events = row.get("won"), row.get("events")
        if won is not None and type(won) is not bool:
            return []
        if not isinstance(events, list) or len(events) > 66 or any(event not in _EVENTS for event in events):
            return []
        result.append({"won": won, "events": events})
    return result

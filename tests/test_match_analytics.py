from copy import deepcopy

from peaks.adapters.riot.match_analytics import parse_round_analytics
from peaks.adapters.riot.valorant import ValorantMatchSummary, parse_match_details
from peaks.application.runtime import CurrentGameService
from peaks.bridge import Bridge, _match

VANDAL = "9c82e19d-4575-0200-1a81-3eacf00cf872"


def kill(victim, time, weapon=VANDAL, damage_type="Weapon"):
    return {
        "killer": "own", "victim": victim, "timeSinceRoundStartMillis": time,
        "finishingDamage": {"damageType": damage_type, "damageItem": weapon},
    }


def payload():
    return {"roundResults": [
        {"roundNum": 0, "playerStats": [{"subject": "own", "kills": [
            kill("a", 1000), kill("b", 2000), kill("c", 3000, "ability", "Ability"),
        ], "damage": [{"headshots": 3, "bodyshots": 6, "legshots": 1, "damage": 450}]}]},
        {"roundNum": 1, "playerStats": [{"subject": "own", "kills": [], "damage": []}]},
    ]}


def test_shots_damage_multikills_and_only_actual_killing_weapons():
    result = parse_round_analytics(payload())["own"]
    assert (result.headshots, result.bodyshots, result.legshots, result.damage) == (3, 6, 1, 450)
    assert result.round_kills == (3, 0)
    assert result.weapon_usage == (("Vandal", 2),)


def test_duplicate_kill_event_is_counted_once():
    data = payload()
    events = data["roundResults"][0]["playerStats"][0]["kills"]
    events.append(deepcopy(events[0]))
    assert parse_round_analytics(data)["own"].round_kills == (3, 0)


def test_missing_round_statistics_and_duplicate_rounds_are_not_zero_activity():
    data = payload()
    data["roundResults"][1]["playerStats"] = []
    assert parse_round_analytics(data) == {}
    data = payload()
    data["roundResults"][1]["roundNum"] = 0
    assert parse_round_analytics(data) == {}


def test_partial_damage_and_kill_evidence_stays_unavailable():
    data = payload()
    del data["roundResults"][0]["playerStats"][0]["damage"][0]["bodyshots"]
    del data["roundResults"][1]["playerStats"][0]["kills"]
    result = parse_round_analytics(data)["own"]
    assert result.headshots is None
    assert result.round_kills is None
    assert result.weapon_usage is None


def test_unknown_weapon_does_not_leak_raw_identifier():
    data = payload()
    data["roundResults"][0]["playerStats"][0]["kills"][0]["finishingDamage"]["damageItem"] = "private-value"
    result = parse_round_analytics(data)["own"]
    assert ("Other weapon", 1) in result.weapon_usage
    assert "private-value" not in repr(result)


def test_invalid_counts_and_oversized_or_absent_payloads_are_rejected():
    data = payload()
    data["roundResults"][0]["playerStats"][0]["damage"][0]["headshots"] = True
    assert parse_round_analytics(data)["own"].headshots is None
    assert parse_round_analytics({}) == {}
    assert parse_round_analytics({"roundResults": [{}] * 129}) == {}


def test_missing_weapon_classification_does_not_claim_zero_weapon_kills():
    data = payload()
    del data["roundResults"][0]["playerStats"][0]["kills"][0]["finishingDamage"]
    result = parse_round_analytics(data)["own"]
    assert result.round_kills == (3, 0)
    assert result.weapon_usage is None
    assert result.headshots == 3


def test_sparse_or_invalid_round_indices_are_not_a_complete_match_window():
    data = payload()
    data["roundResults"][1]["roundNum"] = 2
    assert parse_round_analytics(data) == {}
    data["roundResults"][1]["roundNum"] = "bad"
    assert parse_round_analytics(data) == {}


def test_round_events_are_ordered_by_round_number():
    data = payload()
    data["roundResults"].reverse()
    assert parse_round_analytics(data)["own"].round_kills == (3, 0)


def test_personal_round_timeline_survives_match_projection_and_sparse_refresh():
    data = payload()
    data["players"] = [{"subject": "own", "teamId": "Blue"}, {"subject": "other", "teamId": "Red"}]
    first, second = data["roundResults"]
    first.update(winningTeam="Blue", bombDefuser="own", defuseRoundTime=4000)
    record = first["playerStats"][0]
    record["kills"].append(deepcopy(record["kills"][0]))
    record["damage"] = [
        {"receiver": "a", "headshots": 1, "bodyshots": 0, "legshots": 0},
        {"receiver": "b", "headshots": 1, "bodyshots": 3, "legshots": 0},
    ]
    first["playerStats"].append({"subject": "other", "kills": [{**kill("own", 3500), "killer": "other"}]})
    second.update(winningTeam="Red", bombPlanter="own", plantRoundTime=2000, bombDefuser="other")
    data["roundResults"].reverse()

    fallback = ValorantMatchSummary(match_id="match", queue_id="competitive")
    parsed = parse_match_details(data, puuid="own", fallback=fallback)
    snapshot = CurrentGameService()._valorant_snapshot_view(None, None, (parsed,))
    match = _match(snapshot["matches"][0])
    timeline = [
        {"won": True, "events": ["headshot", "kill", "kill", "defuse"]},
        {"won": False, "events": ["plant"]},
    ]
    assert match["roundTimeline"] == timeline
    account = {"matches": [match]}
    Bridge._merge_account_snapshot(account, {"matches": [{"id": "match", "game": "VALORANT"}]})
    assert account["matches"][0]["roundTimeline"] == timeline
    assert not parse_match_details(data, puuid="missing", fallback=fallback).round_timeline


def test_unrecognized_round_winner_is_neutral_and_untrusted_fields_are_removed():
    data = payload()
    data["players"] = [{"subject": "own", "teamId": "Blue"}, {"subject": "other", "teamId": "Red"}]
    data["roundResults"][0]["winningTeam"] = "unrecognized"
    parsed = parse_match_details(data, puuid="own", fallback=ValorantMatchSummary(match_id="match"))
    assert parsed.round_timeline[0].won is None
    assert parsed.round_timeline[0].events == ("kill", "kill", "kill")
    safe = _match({"game": "VALORANT", "roundTimeline": [{"won": None, "events": ["kill"], "subject": "private"}]})
    assert safe["roundTimeline"] == [{"won": None, "events": ["kill"]}]
    assert "roundTimeline" not in _match({"game": "VALORANT", "roundTimeline": [{"won": True, "events": ["private"]}]})

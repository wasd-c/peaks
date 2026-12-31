"""Line-delimited JSON bridge between Electron and Peaks' Python services.

The Chromium process receives presentation-safe snapshots only. Authentication
secrets remain in :class:`SecretVault` and commands expose narrow operations
rather than a generic storage API.
"""

from __future__ import annotations

import json
import logging
import os
import re
import sys
import threading
import uuid
from collections.abc import Callable, Mapping
from contextlib import suppress
from dataclasses import replace
from datetime import UTC, datetime
from pathlib import Path
from time import monotonic
from typing import TYPE_CHECKING, Any

from platformdirs import user_data_path

from peaks.adapters.riot.qr import QRLoginPayload
from peaks.adapters.riot.round_timeline import round_timeline_view
from peaks.adapters.riot.tft_composition import composition_view
from peaks.application.demo_data import (
    DEMO_PIN,
    DEMO_TOTP_SEED,
    demo_accounts,
    demo_current_match,
    demo_followed,
    demo_search_history,
    search_demo,
)
from peaks.diagnostic_policy import failure_type
from peaks.domain.models import normalize_player_card_id, normalize_summoner_icon_id
from peaks.domain.regions import normalize_league_region, normalize_valorant_region
from peaks.profile_lease import bridge_startup_exit

if TYPE_CHECKING:
    from peaks.adapters.riot.browser_login import RiotAccountBrowser
    from peaks.adapters.riot.launcher import PendingGameLaunch
    from peaks.application.account_onboarding import AccountOnboardingSource
    from peaks.domain.models import Game

# Electron starts this module with -m, where __name__ is __main__. Keep its
# diagnostics under the configured peaks logger in both launch modes.
LOGGER = logging.getLogger("peaks.bridge")
RESET_APPLICATION_CONFIRMATION = "clear-encrypted-data"
SESSION_REFRESH_INTERVAL_SECONDS = 6 * 60 * 60
SESSION_REFRESH_RETRY_SECONDS = 5 * 60
FOLLOWED_REFRESH_INTERVAL_SECONDS = 5 * 60
RIOT_SIGN_IN_FORBIDDEN = (
    "Riot refused sign-in (HTTP 403). If you use a VPN, try disconnecting it "
    "or excluding both Peaks and Riot Client from the VPN."
)
# Global state is polled for every account. Open profiles read the rest from SQLite.
RECENT_MATCHES_PER_GAME = 20
MATCH_BATCH_SIZE = 40


class ConnectionCancelled(RuntimeError):
    """The user stopped an in-progress account connection."""

# Riot IDs are global and do not identify a League platform shard. Accounts
# authenticated through Riot SSO therefore start at ``GLOBAL`` until an
# authoritative platform is known. Never guess EUW for those accounts.
_RIOT_API_PLATFORM_REGIONS = frozenset(
    {
        "BR",
        "EUNE",
        "EUW",
        "JP",
        "KR",
        "LAN",
        "LAS",
        "ME",
        "NA",
        "OCE",
        "PH",
        "RU",
        "SG",
        "TH",
        "TR",
        "TW",
        "VN",
    }
)


class _SessionIdentityMismatchError(ValueError):
    """A safe, presentation-ready session/account binding failure."""


def _game(value: str) -> str:
    normalized = str(value).strip().casefold().replace("-", "_").replace(" ", "_")
    return {
        "league": "League of Legends",
        "league_of_legends": "League of Legends",
        "lol": "League of Legends",
        "tft": "Teamfight Tactics",
        "teamfight_tactics": "Teamfight Tactics",
        "valorant": "VALORANT",
    }.get(normalized, str(value))


def _rank(value: dict[str, Any]) -> dict[str, Any]:
    parts = str(value.get("tier") or "Unranked").split()
    embedded_division = " ".join(parts[1:]).strip()
    explicit_division = str(value.get("division") or "").strip()
    return {
        "game": _game(value.get("game", "League")),
        "tier": parts[0].lower(),
        "division": embedded_division or explicit_division,
        "rating": _optional_int(value.get("rating")),
        **({"peakTier": str(value["peak_tier"]), "peakDivision": str(value.get("peak_division") or "")}
           if value.get("peak_tier") else {}),
        **({"peakRating": _optional_int(value["peak_rating"])} if value.get("peak_rating") is not None else {}),
        **({"peakSeason": value["peak_season"]} if isinstance(value.get("peak_season"), str)
           and re.fullmatch(r"(?:E[1-9]\d?|V\d{2}):A[1-6]", value["peak_season"]) else {}),
    }


def _account_capabilities(value: Mapping[str, Any]) -> dict[str, bool]:
    """Return presentation-only actions derived from encrypted-session flags."""

    owned = bool(value.get("owned", True))
    reusable_session = bool(value.get("connected"))
    puuid = str(value.get("puuid") or "").strip()
    riot_id = str(value.get("riotId") or "").strip()
    identity_complete = bool(puuid and "#" in riot_id)
    return {
        "canConnectQr": (
            owned
            and identity_complete
            and reusable_session
        ),
        "canSaveRiotSession": owned and identity_complete,
        "localOnly": owned and identity_complete and not reusable_session
        and value.get("sessionStatus") != "reauth_required",
        "canSetupMfa": (
            owned
            and identity_complete
            and reusable_session
            and not bool(value.get("hasTotp"))
        ),
    }


def _equipped_icons_view(league: object, valorant: object) -> dict[str, int | str]:
    icons: dict[str, int | str] = {}
    if (icon_id := normalize_summoner_icon_id(league)) is not None:
        icons["league"] = icon_id
    if (card_id := normalize_player_card_id(valorant)) is not None:
        icons["valorant"] = card_id
    return icons


def _optional_int(value: object) -> int | None:
    if isinstance(value, bool):
        return None
    if isinstance(value, int):
        return value
    if isinstance(value, float) and value.is_integer():
        return int(value)
    for part in str(value or "").replace("·", " ").split():
        try:
            return int(part)
        except ValueError:
            continue
    return None


def _played_label(value: object) -> str | None:
    timestamp: datetime | None = None
    if isinstance(value, datetime):
        timestamp = value
    elif isinstance(value, (int, float)):
        numeric = float(value)
        if numeric > 10_000_000_000:
            numeric /= 1_000
        with suppress(OSError, OverflowError, ValueError):
            timestamp = datetime.fromtimestamp(numeric, UTC)
    elif isinstance(value, str) and value:
        with suppress(ValueError):
            timestamp = datetime.fromisoformat(value.replace("Z", "+00:00"))
    if timestamp is None:
        return None
    if timestamp.tzinfo is None:
        timestamp = timestamp.replace(tzinfo=UTC)
    seconds = max(0, int((datetime.now(UTC) - timestamp.astimezone(UTC)).total_seconds()))
    if seconds < 60:
        return "just now"
    if seconds < 3_600:
        return f"{seconds // 60} min ago"
    if seconds < 86_400:
        return f"{seconds // 3_600}h ago"
    return f"{seconds // 86_400}d ago"


def _played_timestamp(value: object) -> int | None:
    """Retain actual match chronology independently of the relative UI label."""
    from peaks.domain.models import _decode_datetime

    if isinstance(value, bool):
        return None
    if isinstance(value, (int, float)) and value > 10_000_000_000:
        value /= 1_000
    with suppress(TypeError, ValueError, OSError, OverflowError):
        played = _decode_datetime(value)
        if played is not None:
            timestamp = round(played.timestamp() * 1_000)
            return timestamp if timestamp > 0 else None
    return None


def _safe_presentation_text(value: object, *, limit: int = 256) -> str | None:
    if not isinstance(value, str):
        return None
    candidate = value.strip()
    if (
        not candidate
        or len(candidate) > limit
        or any(ord(character) < 0x20 or ord(character) == 0x7F for character in candidate)
    ):
        return None
    return candidate


def _match_stats(value: object) -> dict[str, Any]:
    if not isinstance(value, Mapping):
        return {}
    allowed = {
        "kills",
        "deaths",
        "assists",
        "combatScore",
        "performanceScore",
        "roundsPlayed",
        "roundsAnalyzed",
        "impactRounds",
        "kastRounds",
        "damageReceived",
        "firstKills",
        "firstDeaths",
        "flawlessRounds",
        "aces",
        "headshots",
        "bodyshots",
        "legshots",
        "damage",
        "gold",
        "minions",
        "vision",
        "level",
        "placement",
        "playersEliminated",
        "health",
        "standing",
        "boardUnits",
        "augmentCount",
    }
    stats: dict[str, Any] = {
        str(key): number
        for key, number in value.items()
        if key in allowed
        and isinstance(number, (int, float))
        and not isinstance(number, bool)
        and 0 <= number <= 100_000_000
        and (key != "health" or number <= 1000)
        and (key != "performanceScore" or number <= 500)
        and (key != "standing" or (type(number) is int and 1 <= number <= 32))
        and (key != "boardUnits" or (type(number) is int and number <= 64))
        and (key != "augmentCount" or (type(number) is int and number <= 16))
    }
    observed_at = value.get("observedAt")
    if stats and isinstance(observed_at, (int, float)) and not isinstance(observed_at, bool) and 0 < observed_at <= 10**12:
        stats["observedAt"] = observed_at
    weapons = value.get("weaponUsage")
    if isinstance(weapons, (list, tuple)) and len(weapons) <= 32:
        safe_weapons: list[dict[str, Any]] = []
        for item in weapons:
            if not isinstance(item, Mapping):
                continue
            weapon = _safe_presentation_text(item.get("weapon"), limit=80)
            kills = item.get("kills")
            if weapon and isinstance(kills, int) and not isinstance(kills, bool) and 0 <= kills <= 1_000_000:
                safe_weapons.append({"weapon": weapon, "kills": kills})
        if len(safe_weapons) == len(weapons):
            stats["weaponUsage"] = safe_weapons
    rounds = value.get("roundKills")
    if isinstance(rounds, (list, tuple)) and 1 <= len(rounds) <= 128 and all(
        isinstance(kills, int) and not isinstance(kills, bool) and 0 <= kills <= 64
        for kills in rounds
    ):
        stats["roundKills"] = list(rounds)
    return stats


def _match_teams(value: object) -> list[dict[str, Any]]:
    if not isinstance(value, (list, tuple)):
        return []
    teams: list[dict[str, Any]] = []
    remaining_players = 20
    for team_index, raw_team in enumerate(value[:20], start=1):
        if not isinstance(raw_team, Mapping):
            continue
        raw_players = raw_team.get("players")
        if not isinstance(raw_players, (list, tuple)):
            raw_players = ()
        players: list[dict[str, Any]] = []
        for player_index, raw_player in enumerate(raw_players[:remaining_players], start=1):
            if not isinstance(raw_player, Mapping):
                continue
            hidden = bool(raw_player.get("hidden"))
            riot_id = None if hidden else _safe_presentation_text(raw_player.get("riotId"))
            name = _safe_presentation_text(raw_player.get("name"))
            if hidden:
                name = f"Hidden player {player_index}"
            elif riot_id:
                name = riot_id
            elif name is None:
                name = f"Player {player_index}"
            rank_tier = _optional_int(raw_player.get("rankTier"))
            players.append(
                {
                    "name": name,
                    "riotId": riot_id,
                    "agent": _safe_presentation_text(raw_player.get("agent")),
                    "rank": _safe_presentation_text(raw_player.get("rank")),
                    "rankTier": rank_tier if rank_tier is not None and 0 <= rank_tier <= 27 else 0,
                    "score": _safe_presentation_text(raw_player.get("score"), limit=80),
                    "stats": _match_stats(raw_player.get("stats")),
                    "self": bool(raw_player.get("self")),
                    "hidden": hidden,
                    **({"composition": composition_view(raw_player["composition"])} if not hidden and "composition" in raw_player else {}),
                    **_player_enrichment(raw_player, hidden=hidden),
                }
            )
        remaining_players -= len(players)
        score = raw_team.get("score")
        if not isinstance(score, (str, int, float)) or isinstance(score, bool):
            score = None
        teams.append(
            {
                "name": _safe_presentation_text(raw_team.get("name")) or f"Team {team_index}",
                "score": score,
                "won": raw_team.get("won") if isinstance(raw_team.get("won"), bool) else None,
                "players": players,
                **({"grouping": raw_team["grouping"]} if raw_team.get("grouping") in ("duo", "unassigned") else {}),
            }
        )
    return teams


def _player_enrichment(raw: Mapping[str, Any], *, hidden: bool) -> dict[str, Any]:
    """Explicit presentation allowlist; no raw party IDs or provider payloads."""

    result: dict[str, Any] = {}
    for flag in ("ready", "leader"):
        if isinstance(raw.get(flag), bool):
            result[flag] = raw[flag]
    role = _safe_presentation_text(raw.get("role"), limit=40)
    if role:
        result["role"] = role
    level = raw.get("accountLevel")
    if not hidden and isinstance(raw.get("statsLoading"), bool):
        result["statsLoading"] = raw["statsLoading"]
    if isinstance(level, int) and not isinstance(level, bool) and 0 <= level <= 100_000:
        result["accountLevel"] = level
    party = raw.get("partyId")
    if isinstance(party, str) and re.fullmatch(r"party-(?:[1-9]|1\d|20)", party):
        result["partyId"] = party
    for prefix in ("currentRank", "peakRank"):
        tier = raw.get(f"{prefix}Tier")
        name = _safe_presentation_text(raw.get(prefix), limit=40)
        if isinstance(tier, int) and not isinstance(tier, bool) and 0 <= tier <= 27 and name:
            result[prefix] = name
            result[f"{prefix}Tier"] = tier
    season = raw.get("peakRankSeason")
    if "peakRank" in result and isinstance(season, str) and re.fullmatch(r"(?:E[1-9]\d?|V\d{2}):A[1-6]", season):
        result["peakRankSeason"] = season
    overall = raw.get("overallStats")
    if not hidden and isinstance(overall, Mapping) and overall.get("scope") == "recent" and overall.get("source") == "authenticated-client-history":
        count = overall.get("matchesPlayed")
        wins = overall.get("wins")
        if isinstance(count, int) and not isinstance(count, bool) and 1 <= count <= 5:
            stats = _match_stats(overall)
            stats.update(matchesPlayed=count, scope="recent", source="authenticated-client-history")
            if isinstance(wins, int) and not isinstance(wins, bool) and 0 <= wins <= count:
                stats["wins"] = wins
            recent = overall.get("recentKda")
            if isinstance(recent, (list, tuple)) and len(recent) == count and all(
                isinstance(row, Mapping)
                and all(isinstance(row.get(key), int) and not isinstance(row.get(key), bool) and 0 <= row[key] <= 100_000_000 for key in ("kills", "deaths"))
                for row in recent
            ) and all(sum(row[key] for row in recent) == stats.get(key) for key in ("kills", "deaths")):
                stats["recentKda"] = [{"kills": row["kills"], "deaths": row["deaths"]} for row in recent]
            result["overallStats"] = stats
    return result


def _match(value: Any) -> dict[str, Any]:
    data = value.to_dict() if hasattr(value, "to_dict") else dict(value or {})
    timestamp = _played_timestamp(data.get("played_at") or data.get("playedAtTimestamp"))
    result = str(data.get("result", "unknown")).strip().casefold()
    result_label = {
        "win": "Win",
        "victory": "Win",
        "loss": "Defeat",
        "defeat": "Defeat",
        "draw": "Draw",
        "tie": "Draw",
        "top_4": "Top 4",
        "top_2": "Top 2",
        "1st place": "Top 4",
        "2nd place": "Top 4",
        "3rd place": "Top 4",
        "4th place": "Top 4",
        "placement": "Placement",
    }.get(result, "Recent match")
    duration = _optional_int(data.get("duration_seconds", data.get("durationSeconds")))
    metadata = data.get("metadata")
    if not isinstance(metadata, Mapping):
        metadata = {}
    game = _game(str(data.get("game", "VALORANT")))
    mode = str(data.get("queue") or data.get("mode") or "Match")
    duos = data.get("teamMode") == "duos" or metadata.get("teamMode") == "duos"
    free_for_all = bool(data.get("freeForAll") or metadata.get("freeForAll"))
    teams = data.get("teams") or metadata.get("teams")
    timeline = round_timeline_view(metadata.get("roundTimeline", data.get("roundTimeline"))) if game == "VALORANT" and not free_for_all else []
    if game == "Teamfight Tactics":
        from peaks.adapters.riot.league import is_tft_double_up
        from peaks.adapters.riot.tft_damage import clear_empty_lobby_damage

        duos = duos or is_tft_double_up(mode, mode)
        free_for_all = not duos
        teams = clear_empty_lobby_damage(teams)
    return {
        "id": str(data.get("match_id", data.get("id", ""))),
        "game": game,
        "result": result_label,
        "mode": mode,
        "map": str(data.get("map_name") or data.get("map") or "Map unavailable"),
        "playedAt": _played_label(data.get("played_at")) or data.get("playedAt"),
        **({"playedAtTimestamp": timestamp} if timestamp is not None else {}),
        "duration": f"{duration // 60}m" if duration is not None else (_safe_presentation_text(data.get("duration"), limit=32) or None),
        **({"durationSeconds": duration} if duration is not None and 0 <= duration <= 86400 else {}),
        **({"season": season} if isinstance(season := metadata.get("season", data.get("season")), str)
           and re.fullmatch(r"(?:E[1-9]\d?|V\d{2}):A[1-6]", season) else {}),
        "score": data.get("score") or metadata.get("score"),
        "delta": f"{data['rank_delta']:+d} {'RR' if _game(str(data.get('game', ''))) == 'VALORANT' else 'LP'}" if type(data.get('rank_delta')) is int else data.get('delta'),
        "performance": data.get("performance"),
        "positive": data.get("positive"),
        "teams": _match_teams(teams),
        **({"roundTimeline": timeline} if timeline else {}),
        "freeForAll": free_for_all,
        **({"teamMode": "duos"} if duos else {}),
        **({"enrichmentPending": True} if data.get("enrichmentPending") is True or metadata.get("enrichmentPending") is True else {}),
        **({"localEndOfGame": True} if data.get("localEndOfGame") is True or metadata.get("localEndOfGame") is True else {}),
    }


def _has_final_tft_placement(match: Mapping[str, Any]) -> bool:
    if _game(str(match.get("game", ""))) != "Teamfight Tactics":
        return False
    selves = [player for team in match.get("teams", ()) if isinstance(team, Mapping)
              for player in team.get("players", ()) if isinstance(player, Mapping) and player.get("self") is True]
    if len(selves) != 1 or not isinstance(selves[0].get("stats"), Mapping):
        return False
    placement = selves[0]["stats"].get("placement")
    return type(placement) is int and 1 <= placement <= 8


def _history_match_id(game: str, match_id: str, region: object) -> str:
    """Compare LCU numeric IDs only within the owner's authoritative shard."""
    if _game(game) not in {"League of Legends", "Teamfight Tactics"}:
        return match_id
    from peaks.adapters.riot.tft_local_history import platform_match_id

    prefix = "tft" if _game(game) == "Teamfight Tactics" else "league"
    numeric = match_id.removeprefix(f"{prefix}-")
    return platform_match_id(numeric, region) or match_id


def _vault_has_pin(vault: Any) -> bool:
    """Read both current property and legacy callable ``has_pin`` contracts.

    Errors intentionally propagate: treating an unreadable vault as uninitialized
    would route an existing profile through passcode creation.
    """
    value = getattr(vault, "has_pin", False)
    return bool(value() if callable(value) else value)


def _account(value: dict[str, Any]) -> dict[str, Any]:
    matches = []
    for match in value.get("matches", []):
        matches.append(
            _match(
                {
                    **match,
                    "match_id": match.get("id"),
                    "queue": match.get("mode"),
                    "map_name": match.get("map"),
                    "playedAt": match.get("played"),
                }
            )
        )
    return {
        **value,
        "level": 284 if value.get("connected") else 117,
        "hasTotp": value.get("totpAvailable", False),
        "ranks": [_rank(rank) for rank in value.get("ranks", [])],
        "matches": matches,
    }


class Bridge:
    def __init__(
        self,
        *,
        account_onboarding_factory: Callable[..., Any] | None = None,
        account_refresh_factory: Callable[[], Any] | None = None,
        session_importer_factory: Callable[[], Any] | None = None,
        qr_approval_factory: Callable[[], Any] | None = None,
        qr_decoder: Callable[[Mapping[str, Any]], str | None] | None = None,
        riot_browser_login: Callable[[], Mapping[str, str] | None] | None = None,
        riot_mobile_totp_setup_factory: Callable[[], Any] | None = None,
        current_game_factory: Callable[[], Any] | None = None,
    ) -> None:
        self.demo = os.getenv("PEAKS_DEMO") == "1"
        self._onboard_preview = self.demo and os.getenv("PEAKS_ONBOARD_PREVIEW") == "1"
        self._account_onboarding_factory = account_onboarding_factory
        self._account_refresh_factory = account_refresh_factory
        self._session_importer_factory = session_importer_factory
        self._qr_approval_factory = qr_approval_factory
        self._qr_decoder = qr_decoder
        self._riot_browser_login = riot_browser_login
        self._riot_account_browser: RiotAccountBrowser | None = None
        self._riot_mobile_totp_setup_factory = riot_mobile_totp_setup_factory
        self._riot_mobile_totp_setup_service: Any = None
        self._current_game_factory = current_game_factory
        self._current_game_service: Any = None
        self._next_owned_account_refresh_at = 0.0
        self._next_followed_refresh_at = 0.0
        self._followed_refresh_due_at: dict[str, float] = {}
        self._session_refresh_due_at: dict[str, float] = {}
        self._session_import_in_progress = False
        self._connection_cancel_event: threading.Event | None = None
        self._pending_game_launch: PendingGameLaunch | None = None
        self._game_update_notice: dict[str, str] | None = None
        self._last_verified_riot_account_id: str | None = None
        self._observed_live_match: tuple[str, str, str] | None = None
        self._post_match_refresh: dict[str, Any] | None = None
        self._next_tft_local_history_at = 0.0
        self._last_tft_local_snapshot: tuple[str, dict[str, Any]] | None = None
        self._current_match: dict[str, Any] = {}
        self._game_detected = False
        self._riot_client_status: dict[str, Any] = {
            "detected": False,
            "label": "Not detected",
            "game": "",
        }
        self._riot_search_service: Any = None
        self._logger = LOGGER
        self._diagnostics_path: Path | None = None
        self._pin_mode = "create" if self._onboard_preview else "unlock" if self.demo else "create"
        self._pending_pin = ""
        self._demo_pin = DEMO_PIN
        self._locked = True
        self._renderer_account_handles: dict[str, str] = {}
        if self.demo and os.getenv("PEAKS_DEMO_UNLOCKED") == "1":
            self._locked = False
        self.accounts = [_account(item) for item in demo_accounts()] if self.demo else []
        self.followed = [self._player(item) for item in demo_followed()] if self.demo else []
        self.history = (
            [str(item.get("query", "")) for item in demo_search_history()] if self.demo else []
        )
        self.settings = {
            "autoLockMinutes": 0,
            "favoriteGame": "VALORANT",
            "autoLaunchFavoriteGame": False,
            "gameLaunchMode": "off",
            "lockOnBlur": True,
            "streamerMode": False,
            "reduceMotion": False,
            "riotApiConfigured": False,
            "clipboardClearSeconds": 15,
        }
        self._secrets: dict[str, dict[str, str]] = (
            {"own-aureline": {"totp": DEMO_TOTP_SEED}, "own-peaks": {"totp": DEMO_TOTP_SEED}}
            if self.demo
            else {}
        )
        self._vault: Any = None
        self._repository: Any = None
        if not self.demo:
            self._open_services()

    @staticmethod
    def _player(item: dict[str, Any]) -> dict[str, Any]:
        games = [_game(game) for game in item.get("games", ()) or ()]
        ranks = [_rank(dict(rank)) for rank in item.get("ranks", ()) or () if isinstance(rank, Mapping)]
        matches = [
            _match(match) if any(key in match for key in ("match_id", "metadata", "duration_seconds")) else dict(match)
            for match in item.get("matches", ()) or () if isinstance(match, Mapping)
        ]
        return {**item, "games": games, "ranks": ranks, "matches": matches, **({"game": games[0]} if games else {})}

    @staticmethod
    def _same_player(left: Mapping[str, Any], right: Mapping[str, Any]) -> bool:
        left_riot_id = str(left.get("riotId", "")).strip().casefold()
        right_riot_id = str(right.get("riotId", "")).strip().casefold()
        if left_riot_id and right_riot_id:
            return left_riot_id == right_riot_id
        return bool(left.get("id")) and left.get("id") == right.get("id")

    @staticmethod
    def _follow_player(item: Mapping[str, Any]) -> dict[str, Any]:
        from peaks.domain.models import RankTier

        riot_id = _safe_presentation_text(item.get("riotId"))
        if riot_id is None or "#" not in riot_id:
            raise ValueError("Choose a visible Riot ID to watch")
        game = _game(str(item["game"])) if item.get("game") else None
        if game is not None and game not in {"League of Legends", "VALORANT", "Teamfight Tactics"}:
            raise ValueError("Choose a supported Riot profile")
        games = [game] if game else []
        for value in list(item.get("games", ()) or ())[:3]:
            label = _game(str(value))
            if label in {"League of Legends", "VALORANT", "Teamfight Tactics"} and label not in games:
                games.append(label)
        ranks: list[dict[str, Any]] = []
        for raw in list(item.get("ranks", ()) or ())[:3]:
            if not isinstance(raw, Mapping):
                continue
            rank = _rank(dict(raw))
            if rank["game"] not in games or rank["tier"] not in {tier.value for tier in RankTier}:
                continue
            division = _safe_presentation_text(rank.get("division"), limit=8) or ""
            rating = _optional_int(rank.get("rating"))
            ranks.append({**rank, "division": division, "rating": rating if rating is not None and 0 <= rating <= 1_000_000 else None})
        player_id = _safe_presentation_text(item.get("id"))
        if player_id is None:
            player_id = f"riot:{game.casefold() if game else 'account'}:{riot_id.casefold()}"
        region = _safe_presentation_text(item.get("region"), limit=32) or "GLOBAL"
        current_rank = _safe_presentation_text(item.get("currentRank"))
        peak_rank = _safe_presentation_text(item.get("peakRank"))
        last_game = _safe_presentation_text(item.get("lastGame"), limit=80)
        last_updated = _safe_presentation_text(item.get("lastUpdated"), limit=80)
        raw_icons = item.get("equippedIcons")
        equipped = _equipped_icons_view(
            raw_icons.get("league") if isinstance(raw_icons, Mapping) else None,
            raw_icons.get("valorant") if isinstance(raw_icons, Mapping) else None,
        )
        return {
            "id": player_id,
            "riotId": riot_id,
            "region": region,
            **({"game": game} if game else {}),
            "games": games,
            "ranks": ranks,
            "currentRank": current_rank if game else None,
            "peakRank": peak_rank if game else None,
            "lastGame": last_game,
            "lastUpdated": last_updated,
            **({"equippedIcons": equipped} if equipped else {}),
            "followed": True,
            "initials": "".join(part[:1] for part in riot_id.replace("#", " ").split())[
                :2
            ].upper(),
        }

    @staticmethod
    def _followed_view(value: Any) -> dict[str, Any]:
        data = value.to_dict() if hasattr(value, "to_dict") else dict(value or {})
        game = _game(str(data["game"])) if data.get("game") else None
        games = [_game(str(value)) for value in data.get("games", ()) or ()]
        if game and game not in games:
            games.insert(0, game)
        raw_ranks = data.get("ranks", ()) or ([data["rank"]] if isinstance(data.get("rank"), Mapping) else [])
        ranks = [_rank(dict(rank)) for rank in raw_ranks if isinstance(rank, Mapping)]

        def rank_text(raw: object) -> str | None:
            if not isinstance(raw, Mapping):
                return None
            tier = str(raw.get("tier", "Unranked")).replace("_", " ").title()
            division = str(raw.get("division") or "").strip()
            rating = _optional_int(raw.get("rating"))
            label = " ".join(part for part in (tier, division) if part)
            if rating is not None:
                label += f" · {rating} {'RR' if game == 'VALORANT' else 'LP'}"
            return label

        game_name = str(data.get("game_name", "")).strip()
        tag_line = str(data.get("tag_line", "")).strip()
        riot_id = f"{game_name}#{tag_line}" if tag_line else game_name
        equipped = _equipped_icons_view(
            data.get("league_profile_icon_id"),
            data.get("valorant_player_card_id"),
        )
        return {
            "id": str(data.get("account_id", data.get("id", ""))),
            "riotId": riot_id,
            "region": str(data.get("region", "GLOBAL")).upper(),
            **({"game": game} if game else {}),
            "games": games,
            "ranks": ranks,
            "currentRank": rank_text(data.get("rank")),
            "peakRank": rank_text(data.get("peak_rank")),
            "lastGame": _played_label(data.get("last_game_at")),
            "lastUpdated": _played_label(data.get("updated_at")),
            **({"equippedIcons": equipped} if equipped else {}),
            "followed": True,
            "initials": "".join(part[:1] for part in riot_id.replace("#", " ").split())[
                :2
            ].upper(),
        }

    @staticmethod
    def _followed_domain(player: Mapping[str, Any]) -> Any:
        from peaks.domain.models import FollowedAccount, Game, RankInfo, RankTier

        riot_id = str(player["riotId"])
        game_name, _, tag_line = riot_id.partition("#")
        game = Game.parse(str(player["game"])) if player.get("game") else None

        def parse_rank(value: object) -> RankInfo | None:
            if game is None or not isinstance(value, str) or not value.strip():
                return None
            label, _, points = value.partition("·")
            parts = label.strip().split()
            if not parts or parts[0].casefold() not in {tier.value for tier in RankTier}:
                return None
            return RankInfo(
                game=game,
                tier=parts[0],
                division=" ".join(parts[1:]) or None,
                rating=_optional_int(points),
            )

        ranks = tuple(rank for value in player.get("ranks", ()) or () if (rank := Bridge._domain_rank(value)) is not None)
        primary_rank = next((rank for rank in ranks if rank.game == game), None)
        raw_icons = player.get("equippedIcons")
        equipped = _equipped_icons_view(
            raw_icons.get("league") if isinstance(raw_icons, Mapping) else None,
            raw_icons.get("valorant") if isinstance(raw_icons, Mapping) else None,
        )
        return FollowedAccount(
            account_id=str(player["id"]),
            game_name=game_name,
            tag_line=tag_line,
            region=str(player.get("region", "GLOBAL")),
            game=game,
            # Structured queues are authoritative. A label must never fill
            # another game's missing rank (for example TFT Gold as League).
            rank=primary_rank if ranks else parse_rank(player.get("currentRank")),
            peak_rank=parse_rank(player.get("peakRank")),
            games=tuple(Game.parse(value) for value in player.get("games", ()) or ()),
            ranks=ranks,
            league_profile_icon_id=normalize_summoner_icon_id(equipped.get("league")),
            valorant_player_card_id=normalize_player_card_id(equipped.get("valorant")),
            updated_at=datetime.now(UTC),
        )

    def _open_services(self, *, recover_reset: bool = True) -> None:
        """Open the existing SQLite metadata store and OS-backed vault."""
        repository: Any = None
        try:
            from peaks.adapters.persistence import Database, SecretVault
            from peaks.adapters.persistence.profile_reset import recover_pending_reset
            from peaks.diagnostics import configure_diagnostics

            data = Path(user_data_path("Peaks", "Peaks", ensure_exists=True))
            if recover_reset and recover_pending_reset(data):
                self._logger.info("bridge.profile_reset.recovered")
            try:
                self._diagnostics_path = configure_diagnostics(data)
            except Exception as exc:
                print(
                    f"Peaks diagnostics initialization warning: {type(exc).__name__}",
                    file=sys.stderr,
                )
            self._logger.info("bridge.services.open_start")
            repository = Database(data / "peaks.sqlite3")
            vault = SecretVault(data / "vault.json")
            pin_mode = "unlock" if _vault_has_pin(vault) else "create"

            # Commit the service set only after vault state was read successfully.
            # A partial initialization must never leave a live vault in create mode.
            self._repository = repository
            self._vault = vault
            self._pin_mode = pin_mode
            self._load_database()
            self._logger.info("bridge.services.open_complete pin_mode=%s", pin_mode)
        except Exception as exc:
            if repository is not None and self._repository is not repository:
                with suppress(Exception):
                    repository.close()
            self._logger.warning("bridge.services.open_failed error_type=%s", type(exc).__name__)
            print(f"Peaks service initialization warning: {type(exc).__name__}", file=sys.stderr)

    def _load_database(self) -> None:
        if not self._repository:
            return
        try:
            loaded: list[dict[str, Any]] = []
            for item in self._repository.list_accounts(owned_only=True):
                riot_id = getattr(item, "riot_id", None) or getattr(
                    item, "display_name", "Unknown#000"
                )
                ranks: list[dict[str, Any]] = []
                for rank in getattr(item, "ranks", ()):
                    value = rank.to_dict() if hasattr(rank, "to_dict") else {}
                    if isinstance(value, dict):
                        ranks.append(_rank(value))
                matches: list[dict[str, Any]] = []
                list_matches = getattr(self._repository, "list_matches", None)
                if callable(list_matches):
                    with suppress(Exception):
                        from peaks.domain.models import Game

                        matches = [
                            _match(match) for game in Game
                            for match in list_matches(str(item.id), game=game, limit=RECENT_MATCHES_PER_GAME)
                        ]
                        matches.sort(key=lambda match: match.get("playedAtTimestamp", 0), reverse=True)
                league_region = normalize_league_region(item.region)
                equipped = _equipped_icons_view(
                    getattr(item, "league_profile_icon_id", None),
                    getattr(item, "valorant_player_card_id", None),
                )
                favorite_game = getattr(item, "favorite_game", None)
                loaded.append(
                    {
                        "id": str(item.id),
                        "riotId": riot_id,
                        "region": league_region or str(item.region).upper(),
                        "leagueRegion": league_region,
                        "valorantRegion": normalize_valorant_region(getattr(item, "valorant_region", None)),
                        **({"accountIcon": {
                            "game": item.account_icon.game.label,
                            "characterId": item.account_icon.character_id,
                        }} if getattr(item, "account_icon", None) else {}),
                        **({"equippedIcons": equipped} if equipped else {}),
                        **({"nickname": item.nickname} if getattr(item, "nickname", "") else {}),
                        **({"favoriteGame": getattr(favorite_game, "label", favorite_game)} if favorite_game else {}),
                        "puuid": getattr(item, "puuid", None),
                        "level": getattr(item, "level", None),
                        "connected": False,
                        "hasTotp": False,
                        "owned": True,
                        "ranks": ranks,
                        "matches": matches,
                        "lastUpdated": _played_label(getattr(item, "last_seen_at", None)),
                    }
                )
            self.accounts = loaded
            latest_connections = getattr(self._repository, "latest_connections", None)
            if callable(latest_connections):
                connections = latest_connections()
                for account in self.accounts:
                    account["lastConnectedAt"] = connections.get(account["id"])
            list_followed = getattr(self._repository, "list_followed", None)
            if callable(list_followed):
                self.followed = [
                    self._followed_view(item) for item in list_followed(limit=100)
                ]
            get_settings = getattr(self._repository, "get_settings", None)
            if callable(get_settings):
                stored_settings = get_settings()
                timeout_seconds = int(
                    getattr(stored_settings, "lock_timeout_seconds", 0)
                )
                self.settings.update(
                    {
                        "autoLockMinutes": max(0, round(timeout_seconds / 60)),
                        "favoriteGame": _game(getattr(stored_settings, "favorite_game", "valorant")),
                        "autoLaunchFavoriteGame": getattr(stored_settings, "auto_launch_favorite_game", False) is True,
                        "gameLaunchMode": (
                            mode
                            if (mode := getattr(stored_settings, "game_launch_mode", "")) in {"favorite", "ask", "off"}
                            else "favorite" if getattr(stored_settings, "auto_launch_favorite_game", False) is True
                            else "off"
                        ),
                        "lockOnBlur": bool(
                            getattr(stored_settings, "lock_on_blur", True)
                        ),
                        "streamerMode": bool(getattr(stored_settings, "streamer_mode", False)),
                        "reduceMotion": bool(
                            getattr(stored_settings, "reduce_motion", False)
                        ),
                    }
                )
        except Exception as exc:
            self._logger.warning("bridge.database.load_failed error_type=%s", type(exc).__name__)

    def _update_settings(self, payload: Mapping[str, Any]) -> None:
        """Validate, persist, then expose renderer-owned preferences."""

        updates: dict[str, Any] = {}
        persisted: dict[str, Any] = {}
        if "favoriteGame" in payload:
            from peaks.domain.models import Game

            favorite = payload["favoriteGame"]
            if not isinstance(favorite, str) or favorite not in {game.label for game in Game}:
                raise ValueError("Choose a supported favorite game.")
            updates["favoriteGame"] = favorite
            persisted["favorite_game"] = Game.parse(favorite).value
        if "autoLockMinutes" in payload:
            value = payload["autoLockMinutes"]
            if isinstance(value, bool):
                raise ValueError("Choose a valid automatic lock interval")
            try:
                minutes = int(value)
            except (TypeError, ValueError):
                raise ValueError("Choose a valid automatic lock interval") from None
            if minutes not in {0, 1, 5, 15, 30, 60}:
                raise ValueError("Choose a valid automatic lock interval")
            updates["autoLockMinutes"] = minutes
            persisted["lock_timeout_minutes"] = minutes
        for renderer_key, storage_key in (
            ("lockOnBlur", "lock_on_blur"),
            ("reduceMotion", "reduce_motion"),
            ("streamerMode", "streamer_mode"),
            ("autoLaunchFavoriteGame", "auto_launch_favorite_game"),
        ):
            if renderer_key not in payload:
                continue
            value = payload[renderer_key]
            if not isinstance(value, bool):
                raise ValueError("Choose a valid desktop preference")
            updates[renderer_key] = value
            persisted[storage_key] = value
        if "autoLaunchFavoriteGame" in updates:
            updates["gameLaunchMode"] = persisted["game_launch_mode"] = (
                "favorite" if updates["autoLaunchFavoriteGame"] else "off"
            )
        if "gameLaunchMode" in payload:
            mode = payload["gameLaunchMode"]
            if mode not in {"favorite", "ask", "off"}:
                raise ValueError("Choose a valid desktop preference")
            updates["gameLaunchMode"] = persisted["game_launch_mode"] = mode
            updates["autoLaunchFavoriteGame"] = persisted["auto_launch_favorite_game"] = mode == "favorite"

        if persisted and self._repository:
            update_setting = getattr(self._repository, "update_setting", None)
            if callable(update_setting):
                update_setting(persisted)
        self.settings.update(updates)

    @staticmethod
    def _game_labels() -> set[str]:
        from peaks.domain.models import Game

        return {game.label for game in Game}

    def _launch_favorite_game(
        self, *, after_qr_account_id: str | None = None, active_account_id: str | None = None, game: object = None,
    ) -> str:
        if self.demo:
            return "Game launch is unavailable in preview mode."
        from peaks.adapters.riot.launcher import PendingGameLaunch, launch_game
        from peaks.domain.models import Game

        current_account_id = getattr(self, "_active_account_id", None)
        if active_account_id is not None and current_account_id != active_account_id:
            raise ValueError("The selected Riot account is no longer signed in")
        account_id = after_qr_account_id or current_account_id
        account = next((item for item in self.accounts if item.get("id") == account_id), None)
        favorite = (account or {}).get("favoriteGame") or self.settings["favoriteGame"]
        if favorite == "ask" and not game:
            return ""
        # An explicit choice from the game picker takes precedence.
        game = Game.parse(str(game)).value if game else str(favorite)
        puuid = str((account or {}).get("puuid") or "").strip()
        pending = getattr(self, "_pending_game_launch", None)
        if pending and pending.subject == puuid and pending.game == Game.parse(game):
            return ""
        self._clear_pending_game_launch()
        if after_qr_account_id is None and active_account_id is None:
            pending = launch_game(game)
        else:
            if not puuid or account is None:
                raise ValueError("The selected account identity is incomplete")
            options: dict[str, Any] = {}
            if getattr(self, "_connection_cancel_event", None) is not None:
                options["cancelled"] = self._is_connection_cancelled
            pending = launch_game(
                game, expected_puuid=puuid,
                league_region=normalize_league_region(account.get("leagueRegion") or account.get("region")),
                **options,
            )
        if isinstance(pending, PendingGameLaunch):
            self._pending_game_launch = pending
            self._game_update_notice = {"game": pending.game.label, "phase": "waiting"}
            return ""
        return "Launch request sent to Riot Client."

    def _clear_pending_game_launch(self) -> None:
        self._pending_game_launch = None
        self._game_update_notice = None

    def _poll_pending_game_launch(self) -> None:
        pending = getattr(self, "_pending_game_launch", None)
        if pending is None:
            return
        from peaks.adapters.riot.launcher import RiotSignInRequired, resume_game_launch

        try:
            if resume_game_launch(pending) is not None:
                return
            phase = "launched"
        except RiotSignInRequired:
            self._last_verified_riot_account_id = None
            phase = "reconnect"
        except RuntimeError as exc:
            self._logger.warning("bridge.game.auto_launch_failed error_type=%s", type(exc).__name__)
            phase = "failed"
        self._pending_game_launch = None
        self._game_update_notice = {"game": pending.game.label, "phase": phase}

    def _locked_launch_progress(self) -> dict[str, Any]:
        return {
            "gameLaunchPending": self._pending_game_launch is not None,
            "gameLaunchUpdate": self._game_update_notice,
        }

    def _locked_riot_status(self) -> dict[str, Any]:
        """Expose only the account badge and launch progress while the vault is locked."""
        session_state = "unavailable"
        account = None
        if self.demo:
            account = self.accounts[0] if self.accounts and not getattr(self, "_demo_signed_out", False) else None
            session_state = "active" if account else "signed_out"
        else:
            try:
                service = self._activity_service()
                subject = service.active_riot_subject()
                session_state = service.riot_session_state
                account = self._owned_riot_account(subject)
                if subject or session_state == "signed_out":
                    self._last_verified_riot_account_id = account["id"] if account else None
            except Exception as exc:
                self._logger.info("current_game.identity.unavailable error_type=%s", type(exc).__name__)
            if session_state == "unavailable" and self._last_verified_riot_account_id:
                account = self._owned_account_by_id(self._last_verified_riot_account_id)

        badge = None
        if account:
            badge = {"id": self._renderer_account_id(account["id"])}
            if not self.settings["streamerMode"]:
                badge["riotId"] = account["riotId"]
                badge.update({key: account[key] for key in ("accountIcon", "equippedIcons") if key in account})
            if session_state == "active" and (self._game_update_notice or {}).get("phase") == "reconnect":
                self._game_update_notice = None
        return {"account": badge, "sessionState": session_state, "runningGames": self._locked_running_games(),
                **self._locked_launch_progress()}

    def _locked_running_games(self) -> list[str]:
        from peaks.adapters.riot.qr_session import running_riot_games

        return [] if self.demo else [game.label for game in running_riot_games()]

    def _locked_account_id(self, payload: dict[str, Any]) -> str:
        return next((key for key, value in self._renderer_account_handles.items() if value == payload.get("accountId")), "")

    def _locked_game(self, payload: dict[str, Any]) -> Game:
        from peaks.domain.models import Game

        if not isinstance(payload.get("game"), str) or payload["game"] not in self._game_labels():
            raise ValueError("Choose a supported game")
        return Game.parse(payload["game"])

    def _close_locked_game(self, payload: dict[str, Any]) -> dict[str, Any]:
        from peaks.adapters.riot.qr_session import close_running_games

        game = self._locked_game(payload)
        if not self.demo:
            close_running_games(game)
        if self._pending_game_launch and self._pending_game_launch.game == game:
            self._clear_pending_game_launch()
        return {"runningGames": self._locked_running_games(), **self._locked_launch_progress()}

    def _launch_locked_game(self, payload: dict[str, Any]) -> dict[str, Any]:
        from peaks.adapters.riot.launcher import PendingGameLaunch, RiotSignInRequired, launch_game

        game = self._locked_game(payload)
        internal_id = self._locked_account_id(payload)
        account = self._owned_account_by_id(internal_id) if internal_id else None
        puuid = str((account or {}).get("puuid") or "").strip()
        if self.demo:
            return {**self._locked_launch_progress(), "operationNotice": "Game launch is unavailable in preview mode."}
        if not account or not puuid:
            raise ValueError("The selected account identity is incomplete")
        if self._pending_game_launch is not None:
            return self._locked_launch_progress()

        self._clear_pending_game_launch()
        try:
            pending = launch_game(
                game, expected_puuid=puuid, require_existing_session=True,
                league_region=normalize_league_region(account.get("leagueRegion") or account.get("region")),
            )
        except RiotSignInRequired:
            self._last_verified_riot_account_id = None
            self._game_update_notice = {"game": game.label, "phase": "reconnect"}
            return self._locked_launch_progress()
        if isinstance(pending, PendingGameLaunch):
            self._pending_game_launch = pending
            self._game_update_notice = {"game": game.label, "phase": "waiting"}
            return self._locked_launch_progress()
        return {**self._locked_launch_progress(), "operationNotice": "Launch request sent to Riot Client."}

    def _refresh_account_secret_flags(self) -> None:
        """Hydrate presentation flags only after the encrypted vault is unlocked."""

        if self.demo or not self._vault:
            return
        for account in self.accounts:
            try:
                entry = self._vault.get_entry(str(account.get("id", "")))
            except Exception:
                continue
            has_totp = bool(getattr(entry, "totp_secret", None))
            account["hasTotp"] = has_totp
            session_status = getattr(entry, "metadata", {}).get("riot_session_status", "saved")
            account["sessionStatus"] = session_status
            account["connected"] = (
                self._has_saved_riot_session(entry)
                and session_status != "reauth_required"
            )

    def _load_sensitive_configuration(self) -> None:
        """Configure the official provider only while the vault is unlocked."""

        if self.demo or not self._vault:
            return
        try:
            api_key = self._vault.get("configuration:riot_api_key") or self._vault.get(
                "integration:riot_api_key"
            )
        except Exception as exc:
            self._logger.warning(
                "bridge.provider.key_load_failed error_type=%s", type(exc).__name__
            )
            api_key = None
        if not isinstance(api_key, str) or not api_key.strip():
            self._clear_sensitive_configuration()
            return
        service = self._get_riot_search_service()
        try:
            service.set_api_key(api_key.strip())
        except Exception as exc:
            self._logger.warning(
                "bridge.provider.configure_failed error_type=%s", type(exc).__name__
            )
            self._clear_sensitive_configuration()
            return
        self.settings["riotApiConfigured"] = True
        self._logger.info("bridge.provider.configured")

    def _get_riot_search_service(self) -> Any:
        """Return the keyless local resolver, optionally configured with RGAPI."""

        service = getattr(self, "_riot_search_service", None)
        if service is None:
            from peaks.application.runtime import RiotSearchService

            service = RiotSearchService()
            self._riot_search_service = service
        return service

    def _clear_sensitive_configuration(self) -> None:
        service = getattr(self, "_riot_search_service", None)
        clear = getattr(service, "clear_api_key", None)
        if callable(clear):
            with suppress(Exception):
                clear()
        self.settings["riotApiConfigured"] = False

    def _reset_in_memory_profile(self) -> None:
        """Return presentation state to a fresh, locked local profile."""

        self._clear_sensitive_configuration()
        self._close_riot_account_browser()
        self._close_totp_setup_service()
        for attribute in ("_current_game_service", "_riot_search_service"):
            service = getattr(self, attribute, None)
            setattr(self, attribute, None)
            close = getattr(service, "close", None)
            if callable(close):
                with suppress(Exception):
                    close()

        self._pending_pin = ""
        self._pin_mode = "create"
        self._locked = True
        self._demo_pin = DEMO_PIN
        self._renderer_account_handles = {}
        self.accounts = []
        self.followed = []
        self.history = []
        self._secrets = {}
        self._current_match = {}
        self._game_detected = False
        self._clear_pending_game_launch()
        self._last_verified_riot_account_id = None
        self._riot_client_status = {
            "detected": False,
            "label": "Not detected",
            "game": "",
        }
        self._next_owned_account_refresh_at = 0.0
        self._next_followed_refresh_at = 0.0
        self._followed_refresh_due_at = {}
        self._observed_live_match = None
        self._post_match_refresh = None
        self._next_tft_local_history_at = 0.0
        self._last_tft_local_snapshot = None
        self.settings = {
            "autoLockMinutes": 0,
            "favoriteGame": "VALORANT",
            "autoLaunchFavoriteGame": False,
            "gameLaunchMode": "off",
            "lockOnBlur": True,
            "streamerMode": False,
            "reduceMotion": False,
            "riotApiConfigured": False,
            "clipboardClearSeconds": 15,
        }

    def _reset_application(self, confirmation: object) -> dict[str, Any]:
        """Erase the exact Peaks profile files and reopen an empty profile."""

        if not self._locked or self._pin_mode != "unlock":
            raise PermissionError("Lock Peaks before clearing its local data")
        if confirmation != RESET_APPLICATION_CONFIRMATION:
            raise PermissionError("Confirm the local data reset before continuing")

        if self.demo:
            self._reset_in_memory_profile()
            return self.state()

        repository_path = getattr(self._repository, "path", None)
        vault_path = getattr(self._vault, "path", None)
        profile_path = repository_path or vault_path
        profile_dir = (
            Path(profile_path).parent
            if profile_path is not None
            else Path(user_data_path("Peaks", "Peaks", ensure_exists=True))
        )

        from peaks.adapters.persistence.profile_reset import (
            begin_profile_reset,
            clear_profile_files,
        )

        try:
            marker = begin_profile_reset(profile_dir)
        except Exception as exc:
            raise RuntimeError("Peaks could not prepare the secure reset") from exc

        repository = self._repository
        vault = self._vault
        self._repository = None
        self._vault = None
        try:
            self._reset_in_memory_profile()
            destroy_repository = getattr(repository, "destroy", None)
            if callable(destroy_repository):
                destroy_repository()
            else:
                close_repository = getattr(repository, "close", None)
                if callable(close_repository):
                    close_repository()
            destroy_vault = getattr(vault, "destroy", None)
            if callable(destroy_vault):
                destroy_vault()
            else:
                lock_vault = getattr(vault, "lock", None)
                if callable(lock_vault):
                    lock_vault()
            clear_profile_files(profile_dir, keep_marker=True)

            # Keep the marker until both fresh services are usable. A crash or
            # partial failure is finished idempotently on the next launch.
            self._open_services(recover_reset=False)
            if self._repository is None or self._vault is None or self._pin_mode != "create":
                raise RuntimeError("The empty local profile could not be reopened")
            marker.unlink()
        except Exception as exc:
            self._logger.warning(
                "bridge.profile_reset.failed error_type=%s", type(exc).__name__
            )
            raise RuntimeError(
                "Reset could not finish safely. Restart Peaks to complete it."
            ) from exc

        self._logger.info("bridge.profile_reset.complete")
        return self.state()

    @staticmethod
    def _has_saved_riot_session(entry: Any) -> bool:
        return bool(
            getattr(entry, "refresh_token", None)
            or getattr(entry, "cookies", {}).get("ssid")
        )

    @staticmethod
    def _validated_refresh_token(value: Any) -> str | None:
        from peaks.adapters.riot.session_import import MAX_REFRESH_TOKEN_LENGTH

        if value is None:
            return None
        if (
            not isinstance(value, str) or not value or len(value) > MAX_REFRESH_TOKEN_LENGTH
            or any(ord(char) < 0x20 or ord(char) == 0x7F for char in value)
        ):
            raise ValueError("Riot authorization returned an invalid refresh token")
        return value

    @staticmethod
    def _validated_session_cookies(
        cookies: Mapping[str, str], *, require_ssid: bool = True,
    ) -> dict[str, str]:
        from peaks.adapters.riot.session_import import ALLOWED_COOKIE_NAMES

        sanitized: dict[str, str] = {}
        for name, value in cookies.items():
            if name not in ALLOWED_COOKIE_NAMES or not isinstance(value, str) or not value:
                raise ValueError("Riot session cookies are invalid")
            sanitized[name] = value
        if require_ssid and "ssid" not in sanitized:
            raise ValueError("Riot session cookies are incomplete")
        return sanitized

    @staticmethod
    def _refresh_session_authorization(
        importer: Any,
        cookies: Mapping[str, str],
        refresh_token: str | None = None,
    ) -> tuple[str, dict[str, str], str | None]:
        """Prefer offline renewal and return credentials for identity-bound storage."""

        token_refresh = getattr(importer, "refresh_from_token", None)
        offline_authorize = getattr(importer, "mint_durable_authorization", None)
        refresh = getattr(importer, "refresh_authorization", None)
        authorization = None
        if refresh_token is not None and callable(token_refresh):
            authorization = token_refresh(refresh_token, cookies)
        elif callable(offline_authorize):
            authorization = offline_authorize(cookies)
        elif callable(refresh):
            authorization = refresh(cookies)
        if authorization is not None:
            access_token = getattr(authorization, "access_token", None)
            refreshed = getattr(authorization, "cookies", None)
            if not isinstance(access_token, str) or not access_token:
                raise ValueError("Riot authorization did not return an access token")
            if not isinstance(refreshed, Mapping):
                raise ValueError("Riot authorization did not return session cookies")
            durable_token = Bridge._validated_refresh_token(getattr(authorization, "refresh_token", None))
            return access_token, Bridge._validated_session_cookies(
                refreshed, require_ssid=durable_token is None,
            ), durable_token

        # Compatibility for injected legacy importers. Production importers
        # expose refresh_authorization and therefore retain cookie rotation.
        access_token = importer.mint_access_token(cookies)
        if not isinstance(access_token, str) or not access_token:
            raise ValueError("Riot authorization did not return an access token")
        return access_token, Bridge._validated_session_cookies(cookies), None

    def _existing_account_for_identity(self, puuid: str, riot_id: str) -> dict[str, Any] | None:
        normalized_puuid = puuid.casefold()
        normalized_riot_id = riot_id.casefold()
        return next(
            (
                account
                for account in self.accounts
                if (
                    str(account.get("puuid") or "").casefold() == normalized_puuid
                    or (
                        not str(account.get("puuid") or "").strip()
                        and str(account.get("riotId") or "").casefold() == normalized_riot_id
                    )
                )
            ),
            None,
        )

    def _renderer_account_id(self, internal_id: str) -> str:
        handles = getattr(self, "_renderer_account_handles", None)
        if not isinstance(handles, dict):
            handles = {}
            self._renderer_account_handles = handles
        handle = handles.get(internal_id)
        if not handle:
            handle = f"account-{uuid.uuid4()}"
            handles[internal_id] = handle
        return handle

    def _internal_account_id(self, candidate: str) -> str:
        candidate = candidate.strip()
        handles = getattr(self, "_renderer_account_handles", {})
        if isinstance(handles, dict):
            for internal_id, renderer_id in handles.items():
                if renderer_id == candidate:
                    return str(internal_id)
        # Internal callers and older renderer sessions can still address the
        # local record directly. New state snapshots never reveal this value.
        return candidate

    @staticmethod
    def _identity_regions(identity: Any, account: Mapping[str, Any]) -> dict[str, Any]:
        league = (
            normalize_league_region(getattr(identity, "league_region", None))
            or normalize_league_region(account.get("leagueRegion"))
            or normalize_league_region(account.get("region"))
        )
        valorant = (
            normalize_valorant_region(getattr(identity, "valorant_region", None))
            or normalize_valorant_region(account.get("valorantRegion"))
        )
        return {
            "region": league or str(account.get("region") or "GLOBAL"),
            "leagueRegion": league,
            "valorantRegion": valorant,
        }

    def _persist_identity_regions(self, account: dict[str, Any], identity: Any) -> None:
        regions = self._identity_regions(identity, account)
        if self._repository:
            stored = self._repository.get_account(str(account["id"]))
            if stored is not None:
                updated = replace(
                    stored, region=regions["region"], valorant_region=regions["valorantRegion"],
                )
                if updated != stored:
                    self._repository.add_account(updated)
        account.update(regions)

    def _persist_authenticated_account(self, result: Any) -> None:
        self._check_connection_cancelled()
        identity = getattr(result, "identity", None)
        puuid = str(getattr(identity, "puuid", "") or "").strip()
        game_name = str(getattr(identity, "game_name", "") or "").strip()
        tag_line = str(getattr(identity, "tag_line", "") or "").strip().lstrip("#")
        if not puuid or not game_name or not tag_line:
            raise ValueError("Riot account identity is incomplete")

        riot_id = f"{game_name}#{tag_line}"
        existing = self._existing_account_for_identity(puuid, riot_id)
        account_id = str(existing.get("id")) if existing else puuid
        source = str(getattr(result, "source", ""))
        regions = self._identity_regions(identity, existing or {})
        region = regions["region"]
        cookies_value = getattr(result, "cookies", None)
        refresh_token = self._validated_refresh_token(getattr(result, "refresh_token", None))
        cookies = (
            self._validated_session_cookies(cookies_value)
            if isinstance(cookies_value, Mapping)
            else None
        )

        previous_secret: Any = None
        if self._vault:
            previous_secret = self._vault.get_entry(account_id)
        if cookies is not None:
            if not self._vault:
                raise RuntimeError("Secure vault is unavailable")
            from peaks.domain.models import SecretEntry

            self._vault.put_entry(
                SecretEntry(
                    account_id=account_id,
                    totp_secret=getattr(previous_secret, "totp_secret", None),
                    cookies=cookies,
                    # Only the reusable renewal credential belongs in the
                    # encrypted vault. Access tokens remain in memory.
                    access_token=None,
                    refresh_token=refresh_token,
                    metadata={
                        **getattr(previous_secret, "metadata", {}),
                        "riot_session_status": "ready",
                        "riot_session_verified_at": datetime.now(UTC).isoformat(),
                        "riot_session_offline": bool(refresh_token),
                    },
                )
            )
            getattr(self, "_logger", LOGGER).info(
                "bridge.account.secret_saved source=%s cookie_count=%s",
                source if source in {"local_client", "browser"} else "unknown",
                len(cookies),
            )

        try:
            self._check_connection_cancelled()
            if not self._repository:
                raise RuntimeError("Local account database is unavailable")
            from peaks.domain.models import Account

            stored = self._repository.get_account(account_id)
            self._repository.add_account(
                Account(
                    account_id=account_id,
                    game_name=game_name,
                    tag_line=tag_line,
                    region=region,
                    puuid=puuid,
                    is_owned=True,
                    created_at=getattr(stored, "created_at", None),
                    last_seen_at=datetime.now(UTC),
                    ranks=tuple(getattr(stored, "ranks", ())),
                    level=getattr(stored, "level", None),
                    valorant_region=regions["valorantRegion"],
                )
            )
        except Exception:
            if cookies is not None and self._vault:
                with suppress(Exception):
                    if previous_secret is None:
                        self._vault.delete(account_id)
                    else:
                        self._vault.put_entry(previous_secret)
            raise

        has_saved_session = bool(cookies) or (
            self._has_saved_riot_session(previous_secret)
            and getattr(previous_secret, "metadata", {}).get("riot_session_status") != "reauth_required"
        )
        account = {
            **(existing or {}),
            "id": account_id,
            "riotId": riot_id,
            **regions,
            "puuid": puuid,
            "level": (existing or {}).get("level"),
            "connected": has_saved_session,
            **({"sessionStatus": "ready"} if cookies is not None else {}),
            "hasTotp": bool(getattr(previous_secret, "totp_secret", None))
            or bool((existing or {}).get("hasTotp")),
            "owned": True,
            "initials": (game_name[:2] or "RI").upper(),
            "lastUpdated": "Active VALORANT session"
            if source == "local_client"
            else "Riot browser sign-in",
            "ranks": list((existing or {}).get("ranks", [])),
            "matches": list((existing or {}).get("matches", [])),
        }
        if existing is None:
            self.accounts.insert(0, account)
        else:
            self.accounts[self.accounts.index(existing)] = account
        getattr(self, "_logger", LOGGER).info(
            "bridge.account.persisted source=%s reusable_session=%s",
            source if source in {"local_client", "browser"} else "unknown",
            has_saved_session,
        )

    def _should_add_account_in_browser(self) -> bool:
        if self.demo:
            return True

        from peaks.application.runtime import CurrentGameService

        factory = getattr(self, "_current_game_factory", None) or CurrentGameService
        try:
            service = factory()
            subject = service.active_riot_subject()
        except Exception:
            return False
        if not subject:
            return getattr(service, "riot_session_state", None) == "signed_out"
        return any(
            account.get("puuid") == subject and account.get("owned", True)
            for account in self.accounts
        )

    def _add_authenticated_account(self, source: AccountOnboardingSource | None = None) -> dict[str, Any]:
        self._check_connection_cancelled()
        if self.demo:
            account_id = f"demo-connected-{uuid.uuid4()}"
            account: dict[str, Any] = {
                "id": account_id,
                "riotId": "SignedIn#DEMO",
                "region": "EUW",
                "puuid": account_id,
                "level": None,
                "connected": source != "local_client",
                "hasTotp": False,
                "owned": True,
                "ranks": [],
                "matches": [],
                "lastUpdated": "Demo local Riot account" if source == "local_client" else "Demo browser sign-in",
            }
            self.accounts.insert(0, account)
            return account

        factory = self._account_onboarding_factory
        if factory is None:
            from peaks.application.account_onboarding import AccountOnboardingService

            factory = AccountOnboardingService
        service = factory(browser_login=self._login_for_reusable_session) if self._account_onboarding_factory is None else factory()
        result = service.add_account(source=source) if source is not None else service.add_account()
        self._check_connection_cancelled()
        self._persist_authenticated_account(result)
        identity = getattr(result, "identity", None)
        puuid = str(getattr(identity, "puuid", "") or "")
        added = next(
            (account for account in self.accounts if str(account.get("puuid") or "") == puuid),
            None,
        )
        if added is not None:
            updated = self._refresh_owned_accounts(
                account_id=str(added.get("id", "")),
                fail_if_unavailable=False,
            )
            self._next_owned_account_refresh_at = monotonic() + (300 if updated else 60)
            return added
        raise RuntimeError("The authenticated Riot account could not be loaded")

    def _activity_service(self) -> Any:
        service = getattr(self, "_current_game_service", None)
        if service is None:
            factory = getattr(self, "_current_game_factory", None)
            if factory is None:
                from peaks.application.runtime import CurrentGameService

                factory = CurrentGameService
            service = factory()
            self._current_game_service = service
        return service

    def _owned_riot_account(self, subject: str | None) -> dict[str, Any] | None:
        return next((
            account for account in self.accounts
            if subject and account.get("puuid") == subject and account.get("owned", True)
        ), None)

    def _owned_account_by_id(self, account_id: str) -> dict[str, Any] | None:
        return next((
            account for account in self.accounts if account.get("id") == account_id and account.get("owned", True)
        ), None)

    def _poll_activity(self) -> None:
        """Refresh presentation-safe local game activity for the renderer."""

        if self.demo:
            return
        service = self._activity_service()

        self._logger.info("bridge.activity.start")
        try:
            current = service.detect()
            subject_reader = getattr(service, "active_riot_subject", None)
            active_subject = subject_reader() if callable(subject_reader) else getattr(service, "active_account_puuid", None)
            self._recognize_local_account(active_subject)
            active_account = self._owned_riot_account(active_subject)
            self._active_account_id = str(active_account["id"]) if active_account else None
            session_state = getattr(service, "riot_session_state", "active" if active_subject else "unavailable")
            if active_subject or session_state == "signed_out":
                self._last_verified_riot_account_id = self._active_account_id
            status = service.client_status
            if not isinstance(status, Mapping):
                status = {}
            label = str(status.get("label") or "Not detected")
            if len(label) > 160 or any(
                ord(character) < 0x20 or ord(character) == 0x7F for character in label
            ):
                label = "Riot Client status unavailable"
            game = str(status.get("game") or "")
            if game not in {"League", "TFT", "VALORANT"}:
                game = ""
            available = bool(getattr(service, "detection_available", bool(current)))
            if available:
                self._current_match = dict(current) if isinstance(current, Mapping) else {}
                active_puuid = getattr(service, "active_account_puuid", None)
                active_account = self._owned_riot_account(active_puuid)
                internal_id = str(active_account.get("id", "")) if active_account else ""
                if internal_id and self._current_match:
                    self._current_match["accountId"] = self._renderer_account_id(internal_id)
                self._observe_match_transition(internal_id)
            else:
                self._mark_activity_stale()
            self._game_detected = bool(self._current_match.get("game"))
            self._riot_client_status = {
                "detected": bool(status.get("detected")),
                "label": label,
                "game": game,
                "sessionState": session_state,
            }
            self._logger.info(
                "bridge.activity.complete client_detected=%s match_detected=%s game=%s",
                self._riot_client_status["detected"],
                self._game_detected,
                game.casefold() if game else "none",
            )
        except Exception as exc:
            self._active_account_id = None
            self._mark_activity_stale()
            self._game_detected = bool(self._current_match.get("game"))
            self._riot_client_status = {
                "detected": False,
                "label": "Riot Client status unavailable",
                "game": "",
                "sessionState": "unavailable",
            }
            self._logger.warning("bridge.activity.failed error_type=%s", type(exc).__name__)

    def _recognize_local_account(self, subject: str | None) -> None:
        """Remember the active verified identity, without capturing reusable credentials."""
        if subject != getattr(self, "_dismissed_active_subject", None):
            self._dismissed_active_subject = None
        if not subject or subject == getattr(self, "_dismissed_active_subject", None):
            return
        if any(account.get("puuid") == subject and account.get("owned", True) for account in self.accounts):
            return
        if not getattr(self, "_repository", None) or self._locked:
            return
        if monotonic() < getattr(self, "_next_local_recognition_at", 0.0):
            return
        self._next_local_recognition_at = monotonic() + 60
        try:
            from peaks.application.account_onboarding import AccountOnboardingService

            factory = self._account_onboarding_factory or AccountOnboardingService
            reader = getattr(factory(), "read_local_account", None)
            if not callable(reader):
                return
            result = reader()
            if result.identity.puuid != subject or result.source != "local_client" or result.cookies is not None:
                return
            self._persist_authenticated_account(result)
            self._next_owned_account_refresh_at = 0.0
        except Exception as exc:
            self._logger.info("bridge.account.recognition_unavailable error_type=%s", type(exc).__name__)

    def _mark_activity_stale(self) -> None:
        """Missing telemetry never proves an observed match has ended."""

        self._current_match = dict(getattr(self, "_current_match", {}))
        if self._current_match:
            self._current_match["isStale"] = True
            self._current_match["status"] = "Game activity temporarily unavailable"

    def _observe_match_transition(self, account_id: str) -> None:
        """Arm only an owned live match, then refresh its exact final record."""

        current = self._current_match
        game = _game(str(current.get("game", "")))
        account = next((value for value in self.accounts if value.get("id") == account_id), {})
        match_id = _history_match_id(game, str(current.get("id", "")), account.get("region"))
        previous = getattr(self, "_observed_live_match", None)
        if previous and (game, match_id) != previous[:2]:
            now = monotonic()
            self._post_match_refresh = {
                "game": previous[0],
                "match_id": previous[1],
                "account_id": previous[2],
                "attempts": 0,
                "next_at": now,
                "expires_at": now + 120,
            }
            self._observed_live_match = None
        if game in {"VALORANT", "League of Legends", "Teamfight Tactics"} and match_id and account_id and current.get("phase") == "live":
            self._observed_live_match = (game, match_id, account_id)

    def _refresh_local_tft_history_if_due(self) -> None:
        """Persist confirmed local results on the activity cadence, independently of Riot history."""
        if self.demo or monotonic() < getattr(self, "_next_tft_local_history_at", 0.0):
            return
        self._next_tft_local_history_at = monotonic() + 15
        pending = getattr(self, "_post_match_refresh", None) or {}
        previous_owner = pending.get("account_id") if pending.get("game") == "Teamfight Tactics" else None
        account_id = previous_owner or getattr(self, "_active_account_id", None)
        account = next((value for value in self.accounts if value.get("id") == account_id and value.get("owned", True)), None)
        if account is None or not account.get("puuid"):
            return
        service = getattr(self, "_current_game_service", None)
        reader = getattr(service, "owned_tft_local_snapshot", None)
        if not callable(reader):
            return
        try:
            snapshot = self._snapshot_mapping(reader(account["puuid"], platform=str(account.get("region") or "")))
            if not snapshot or (account_id, snapshot) == getattr(self, "_last_tft_local_snapshot", None):
                return
            self._persist_account_snapshot(str(account_id), snapshot)
            self._merge_account_snapshot(account, snapshot)
            self._last_tft_local_snapshot = (str(account_id), snapshot)
        except Exception as exc:
            self._logger.info("bridge.match.local_tft_unavailable error_type=%s", type(exc).__name__)

    def _refresh_completed_match_if_due(self) -> None:
        """Retry final history at most four times over two minutes, without sleeps."""

        pending = getattr(self, "_post_match_refresh", None)
        if self.demo or not pending:
            return
        now = monotonic()
        if now < pending["next_at"]:
            return
        account = next(
            (
                account for account in self.accounts
                if account.get("id") == pending["account_id"] and account.get("owned", True)
            ),
            None,
        )
        if account is None or now > pending["expires_at"] or pending["attempts"] >= 4:
            self._post_match_refresh = None
            return
        try:
            priority_match_id = _history_match_id(pending["game"], pending["match_id"], account.get("region"))
            updated = self._refresh_owned_accounts(
                account_id=pending["account_id"], fail_if_unavailable=False,
                priority_match_id=priority_match_id, priority_game=pending["game"],
            )
        except Exception as exc:
            updated = 0
            self._logger.info(
                "bridge.match.final_refresh_failed error_type=%s", type(exc).__name__
            )
        pending["attempts"] += 1
        self._next_owned_account_refresh_at = now + (300 if updated else 60)
        recorded = next(
            (
                match for match in account.get("matches", [])
                if _game(str(match.get("game", ""))) == pending["game"]
                and _history_match_id(pending["game"], str(match.get("id", "")), account.get("region")) == priority_match_id
            ),
            None,
        )
        # History can precede match details. Keep polling until final result or
        # a recorded FFA roster is available rather than stopping at an ID stub.
        complete = recorded and (
            _has_final_tft_placement(recorded) if pending["game"] == "Teamfight Tactics" else (
                str(recorded.get("result", "")).casefold() in {"win", "loss", "draw", "victory", "defeat"}
                or (recorded.get("freeForAll") and recorded.get("teams"))
            )
        )
        if complete or pending["attempts"] >= 4:
            self._post_match_refresh = None
        else:
            pending["next_at"] = now + (15, 30, 60)[pending["attempts"] - 1]

    @staticmethod
    def _snapshot_mapping(value: Any) -> dict[str, Any]:
        if isinstance(value, (list, tuple)):
            value = value[0] if len(value) == 1 else {}
        value = value.to_dict() if hasattr(value, "to_dict") else value
        return dict(value) if isinstance(value, Mapping) else {}

    @staticmethod
    def _domain_rank(value: Any) -> Any | None:
        data = value.to_dict() if hasattr(value, "to_dict") else dict(value or {})
        tier_text = str(data.get("tier") or data.get("name") or "").strip()
        if not tier_text or tier_text.casefold().startswith("requires approved"):
            return None
        tier_parts = tier_text.split()
        peak_text = str(data.get("peak_tier") or data.get("peak") or "").strip()
        peak_parts = peak_text.split()
        try:
            from peaks.domain.models import Game, RankInfo

            return RankInfo(
                game=Game.parse(data.get("game", "valorant")),
                tier=tier_parts[0],
                division=" ".join(tier_parts[1:]) or data.get("division"),
                rating=_optional_int(data.get("rating", data.get("rr"))),
                peak_tier=peak_parts[0] if peak_parts else None,
                peak_division=" ".join(peak_parts[1:]) or data.get("peak_division"),
                peak_rating=_optional_int(data.get("peak_rating")),
                updated_at=datetime.now(UTC),
            )
        except (TypeError, ValueError):
            return None

    def _persist_account_snapshot(self, account_id: str, snapshot: Mapping[str, Any]) -> None:
        if not self._repository:
            raise RuntimeError("Local account database is unavailable")
        level = _optional_int(snapshot.get("level"))
        valid_level = level is not None and 0 <= level <= 100_000
        valorant_region = normalize_valorant_region(snapshot.get("valorantRegion"))
        if valid_level or valorant_region:
            get_account = getattr(self._repository, "get_account", None)
            add_account = getattr(self._repository, "add_account", None)
            if callable(get_account) and callable(add_account):
                stored = get_account(account_id)
                if stored is not None:
                    add_account(replace(
                        stored, level=level if valid_level else stored.level,
                        valorant_region=stored.valorant_region or valorant_region,
                    ))
        add_rank = getattr(self._repository, "add_rank", None)
        if callable(add_rank):
            for value in snapshot.get("ranks", ()) or ():
                rank = self._domain_rank(value)
                if rank is not None:
                    add_rank(account_id, rank)
        add_match = getattr(self._repository, "add_match", None)
        if not callable(add_match):
            return
        from peaks.domain.models import MatchRecord

        for value in snapshot.get("matches", ()) or ():
            try:
                data = value.to_dict() if hasattr(value, "to_dict") else dict(value)
                if _played_timestamp(data.get("played_at")) is None:
                    continue
                data["account_id"] = account_id
                # Fetch progress belongs to this running session, never to a
                # saved match that may next be opened offline or after restart.
                metadata = dict(data.get("metadata") or {})
                metadata.pop("enrichmentPending", None)
                if isinstance(metadata.get("teams"), (list, tuple)):
                    metadata["teams"] = [
                        {
                            **team,
                            "players": [
                                {key: value for key, value in player.items() if key != "statsLoading"}
                                for player in team.get("players", ())
                                if isinstance(player, Mapping)
                            ],
                        }
                        for team in metadata["teams"]
                        if isinstance(team, Mapping)
                    ]
                data["metadata"] = metadata
                match = MatchRecord.from_dict(data)
                if match.account_id == account_id:
                    add_match(match)
            except (KeyError, TypeError, ValueError):
                continue

    @staticmethod
    def _merge_account_snapshot(
        account: dict[str, Any], snapshot: Mapping[str, Any], *, priority_match_id: str | None = None
    ) -> None:
        level = _optional_int(snapshot.get("level"))
        if level is not None and 0 <= level <= 100_000:
            account["level"] = level
        valorant_region = normalize_valorant_region(snapshot.get("valorantRegion"))
        # The local PD route fills gaps; it must not replace a known Riot Geo
        # affinity with a coarser shared service shard.
        if valorant_region and not normalize_valorant_region(account.get("valorantRegion")):
            account["valorantRegion"] = valorant_region
        ranks = list(account.get("ranks", []))
        by_game = {str(rank.get("game", "")).casefold(): index for index, rank in enumerate(ranks)}
        for raw in snapshot.get("ranks", ()) or ():
            data = raw.to_dict() if hasattr(raw, "to_dict") else dict(raw)
            view = _rank(data)
            key = str(view.get("game", "")).casefold()
            if key in by_game:
                ranks[by_game[key]] = view
            else:
                by_game[key] = len(ranks)
                ranks.append(view)
        account["ranks"] = ranks

        valorant_level = snapshot.get("valorantLevel")
        if isinstance(valorant_level, int) and not isinstance(valorant_level, bool) and 0 <= valorant_level <= 100_000:
            account["valorantLevel"] = valorant_level
        league_level = snapshot.get("leagueLevel")
        if isinstance(league_level, int) and not isinstance(league_level, bool) and 0 <= league_level <= 100_000:
            account["leagueLevel"] = league_level
        act = snapshot.get("valorantAct")
        if isinstance(act, str) and re.fullmatch(r"(?:E[1-9]\d?|V\d{2}):A[1-6]", act):
            account["valorantAct"] = act

        matches = [{**match, "game": _game(str(match.get("game", "VALORANT")))} for match in account.get("matches", [])]
        incoming: list[dict[str, Any]] = []
        incoming_ids: set[str] = set()
        previous_by_id = {str(match.get("id", "")): match for match in matches}
        for raw in snapshot.get("matches", ()) or ():
            view = _match(raw)
            match_id = str(view.get("id", ""))
            if not match_id or match_id in incoming_ids:
                continue
            previous = previous_by_id.get(match_id)
            if previous and _has_final_tft_placement(previous) and (
                (view.get("localEndOfGame") and not previous.get("localEndOfGame"))
                or not _has_final_tft_placement(view)
            ):
                continue
            if (previous and previous.get("game") == view.get("game") == "VALORANT"
                    and not view.get("freeForAll") and previous.get("roundTimeline") and not view.get("roundTimeline")):
                view["roundTimeline"] = previous["roundTimeline"]
            incoming_ids.add(match_id)
            incoming.append(view)
        # Each provider page is newest-first within one game only. Retain the
        # actual chronology across games before applying the history limit;
        # relative display labels cannot establish this ordering.
        merged_matches = (
            incoming + [match for match in matches if str(match.get("id", "")) not in incoming_ids]
        )
        merged_matches.sort(
            key=lambda match: _played_timestamp(match.get("playedAtTimestamp")) or 0,
            reverse=True,
        )
        priority = next((match for match in merged_matches if match.get("id") == priority_match_id), None)
        # A report reached through an older saved page must survive a refresh
        # of the newest page, otherwise the view falls back to its stale copy.
        retained: list[dict[str, Any]] = []
        for game in ("VALORANT", "League of Legends", "Teamfight Tactics"):
            rows = [match for match in merged_matches if match.get("game") == game][:RECENT_MATCHES_PER_GAME]
            if priority is not None and priority.get("game") == game and priority not in rows:
                rows = [*rows[:RECENT_MATCHES_PER_GAME - 1], priority]
            retained.extend(rows)
        retained.sort(key=lambda match: _played_timestamp(match.get("playedAtTimestamp")) or 0, reverse=True)
        account["matches"] = retained
        account["lastUpdated"] = "just now"

    def _refresh_owned_accounts(
        self,
        *,
        account_id: str = "",
        fail_if_unavailable: bool = True,
        priority_match_id: str | None = None,
        priority_game: str | None = None,
    ) -> int:
        if self.demo:
            for account in self.accounts:
                if not account_id or str(account.get("id", "")) == account_id:
                    account["lastUpdated"] = "just now"
            return 1

        accounts = [
            account
            for account in self.accounts
            if account.get("owned", True)
            and (not account_id or str(account.get("id", "")) == account_id)
        ]
        if not accounts:
            raise ValueError("Choose an owned account to refresh")

        factory = getattr(self, "_account_refresh_factory", None)
        if factory is None:
            from peaks.application.runtime import CurrentGameService

            local_service = getattr(self, "_current_game_service", None)
            if local_service is None:
                local_service = CurrentGameService()
                self._current_game_service = local_service
        else:
            local_service = factory()
        provider = (
            getattr(self, "_riot_search_service", None)
            if self.settings.get("riotApiConfigured")
            else None
        )
        updated = 0
        unavailable = 0
        unknown_remote_regions = 0
        local_failures: set[str] = set()
        tft_rank = None
        read_tft_rank = getattr(local_service, "active_tft_rank", None)
        if callable(read_tft_rank):
            try:
                tft_rank = read_tft_rank()
            except Exception as exc:
                self._logger.info("bridge.account.refresh_tft_unavailable error_type=%s", type(exc).__name__)
        for account in accounts:
            snapshots: list[dict[str, Any]] = []
            region = str(account.get("region") or "").strip().upper()
            original_region = region
            puuid = account.get("puuid")
            if normalize_league_region(region) is None and isinstance(puuid, str) and puuid:
                recover_region = getattr(local_service, "owned_league_platform_region", None)
                if callable(recover_region):
                    try:
                        recovered = normalize_league_region(recover_region(puuid))
                    except Exception as exc:
                        recovered = None
                        self._logger.info(
                            "bridge.account.region_recovery_unavailable error_type=%s",
                            type(exc).__name__,
                        )
                    if recovered:
                        stored = self._repository.get_account(str(account.get("id", "")))
                        if stored is not None:
                            self._repository.add_account(replace(stored, region=recovered))
                            account["region"] = recovered
                            account["leagueRegion"] = recovered
                            region = recovered
                            self._logger.info(
                                "bridge.account.region_recovered region=%s",
                                recovered.casefold(),
                            )
            if provider is not None and region != "PBE":
                if region not in _RIOT_API_PLATFORM_REGIONS:
                    unknown_remote_regions += 1
                    self._logger.info(
                        "bridge.account.refresh_remote_unavailable reason=region_unknown"
                    )
                else:
                    try:
                        remote = provider.account_overview(
                            str(account.get("riotId", "")),
                            region,
                        )
                        snapshot = self._snapshot_mapping(remote)
                        if snapshot:
                            snapshots.append(snapshot)
                    except Exception as exc:
                        self._logger.info(
                            "bridge.account.refresh_remote_unavailable error_type=%s",
                            type(exc).__name__,
                        )

            local_snapshot: dict[str, Any] = {}
            if isinstance(puuid, str) and puuid:
                league_snapshot = getattr(local_service, "owned_league_snapshot", None)
                if callable(league_snapshot):
                    try:
                        native_league = self._snapshot_mapping(league_snapshot(puuid))
                        if native_league:
                            snapshots.append(native_league)
                    except Exception as exc:
                        self._logger.info(
                            "bridge.account.refresh_league_unavailable error_type=%s",
                            type(exc).__name__,
                        )
                try:
                    valorant_priority = priority_match_id if priority_game is None or _game(priority_game) == "VALORANT" else None
                    snapshot_result = (
                        local_service.owned_valorant_snapshot(puuid, priority_match_id=valorant_priority)
                        if valorant_priority else local_service.owned_valorant_snapshot(puuid)
                    )
                    local_snapshot = self._snapshot_mapping(snapshot_result)
                except Exception as exc:
                    local_failures.add("request_error")
                    self._logger.info(
                        "bridge.account.refresh_local_unavailable error_type=%s",
                        type(exc).__name__,
                    )
                if not local_snapshot:
                    failure = getattr(local_service, "valorant_snapshot_failure", None)
                    if isinstance(failure, str) and failure:
                        local_failures.add(failure)
            if local_snapshot:
                snapshots.append(local_snapshot)

            # Standalone TFT reports tier/division only. Prefer a full queue
            # read, and never carry the previous division's LP into a new one.
            if (
                tft_rank is not None and tft_rank.puuid == puuid
                and tft_rank.region == normalize_league_region(region)
                and not any(
                    _game(rank["game"]) == "Teamfight Tactics"
                    for snapshot in snapshots for rank in snapshot.get("ranks") or ()
                    if isinstance(rank, Mapping) and "game" in rank
                )
            ):
                saved: dict[str, Any] = next(
                    (r for r in account.get("ranks", []) if r.get("game") == "Teamfight Tactics"), {}
                )
                if (saved.get("tier"), saved.get("division")) != (tft_rank.tier, tft_rank.division):
                    snapshots.append({"ranks": [{
                        "game": "TFT", "tier": tft_rank.tier, "division": tft_rank.division,
                        "peak_tier": saved.get("peakTier"), "peak_division": saved.get("peakDivision"),
                        "peak_rating": saved.get("peakRating"),
                    }]})
                elif not snapshots:
                    updated += 1
                    continue

            if not snapshots:
                if region != original_region:
                    updated += 1
                else:
                    unavailable += 1
                continue
            for snapshot in snapshots:
                icons = snapshot.get("equippedIcons")
                if isinstance(icons, Mapping):
                    self._save_equipped_icons(account, league=icons.get("league"), valorant=icons.get("valorant"))
                self._persist_account_snapshot(str(account.get("id", "")), snapshot)
                self._merge_account_snapshot(account, snapshot, priority_match_id=priority_match_id)
            updated += 1

        self._logger.info(
            "bridge.account.refresh_complete updated=%s unavailable=%s",
            updated,
            unavailable,
        )
        if not updated and fail_if_unavailable:
            if provider is None:
                if "valorant_session_inactive" in local_failures:
                    raise RuntimeError(
                        "Riot Client is running, but VALORANT is not active or has not "
                        "finished starting. Launch VALORANT, wait for the main menu, and "
                        "try again."
                    )
                if "entitlements_not_ready" in local_failures:
                    raise RuntimeError(
                        "Riot has not made VALORANT's entitlement token available yet. "
                        "The game may still be starting or may have just closed; if it is "
                        "open, wait a few seconds and try again."
                    )
                if "service_routes" in local_failures:
                    raise RuntimeError(
                        "VALORANT and its Riot session were detected, but Peaks could not read "
                        "the current Riot service routes. Restart VALORANT and try again; "
                        "see peaks.log for the diagnostic stage."
                    )
                if "service_version" in local_failures:
                    raise RuntimeError(
                        "VALORANT and its Riot session were detected, but the current client "
                        "version was unavailable. Restart Riot Client and VALORANT, then try again."
                    )
                if "identity_mismatch" in local_failures:
                    raise RuntimeError(
                        "VALORANT is signed in to a different Riot account than the selected "
                        "Peaks account. Switch accounts or add the active account."
                    )
                if "lockfile" in local_failures:
                    raise RuntimeError(
                        "Riot Client is not running or its local lockfile could not be verified. "
                        "Start and sign in to Riot Client, then try again."
                    )
                if "no_data" in local_failures:
                    raise RuntimeError(
                        "The active VALORANT account matched, but Riot returned no rank or "
                        "match-history data. Try again shortly and check peaks.log."
                    )
                if local_failures & {
                    "authentication",
                    "credentials",
                    "entitlements",
                    "entitlements_payload",
                    "local_client",
                    "remote_client",
                    "subject",
                }:
                    raise RuntimeError(
                        "VALORANT was detected, but its authenticated Riot session is unavailable. "
                        "Restart Riot Client and VALORANT, then check peaks.log."
                    )
                if "request_error" in local_failures:
                    raise RuntimeError(
                        "The local VALORANT refresh failed unexpectedly; check peaks.log for "
                        "the recorded error type."
                    )
                raise RuntimeError(
                    "No matching signed-in game account was available. Open League of Legends, "
                    "TFT, or VALORANT with the selected Riot account and try again."
                )
            if unknown_remote_regions == len(accounts):
                raise RuntimeError(
                    "League and TFT refresh needs an authoritative account region. "
                    "VALORANT data can still refresh while the matching game account is active."
                )
            raise RuntimeError("Riot account data is unavailable; check peaks.log for details")
        return updated

    def _refresh_owned_accounts_if_due(self) -> None:
        """Periodically hydrate existing owned accounts after unlock.

        The renderer polls activity every 15 seconds. Keep provider and local
        client requests bounded to at most once per minute after a miss and
        once per five minutes after a successful refresh. This also repairs
        accounts created by older builds as soon as their matching VALORANT
        session is available, without making the unlock request block.
        """

        if self.demo or not self.accounts:
            return
        now = monotonic()
        if now < float(getattr(self, "_next_owned_account_refresh_at", 0.0)):
            return
        try:
            updated = self._refresh_owned_accounts(fail_if_unavailable=False)
        except Exception as exc:
            updated = 0
            self._logger.info(
                "bridge.account.background_refresh_failed error_type=%s",
                type(exc).__name__,
            )
        self._next_owned_account_refresh_at = now + (300 if updated else 60)

    @staticmethod
    def _followed_identity_key(player: Mapping[str, Any]) -> str:
        return str(player.get("id") or player.get("riotId") or "").strip().casefold()

    @staticmethod
    def _followed_rank_label(value: object) -> str | None:
        if not isinstance(value, str):
            return None
        candidate = value.strip()
        if not candidate or candidate.casefold() in {
            "rank unavailable", "tracked after watching", "no recent game",
            "unknown", "unavailable",
        }:
            return None
        return candidate

    @classmethod
    def _merge_followed_refresh(
        cls, existing: Mapping[str, Any], fresh: Mapping[str, Any]
    ) -> dict[str, Any]:
        """Keep known evidence when a refresh only resolves the Riot identity."""

        merged = dict(existing)
        fresh_riot_id = _safe_presentation_text(fresh.get("riotId"))
        existing_riot_id = str(merged.get("riotId", ""))
        if fresh_riot_id and fresh_riot_id.casefold() == existing_riot_id.casefold():
            pass
        elif fresh_riot_id:
            merged["riotId"] = fresh_riot_id
            merged["initials"] = "".join(
                part[:1] for part in fresh_riot_id.replace("#", " ").split()
            )[:2].upper()

        fresh_region = _safe_presentation_text(fresh.get("region"), limit=32)
        if fresh_region and fresh_region.upper() != "GLOBAL":
            merged["region"] = fresh_region.upper()

        fresh_games = [
            _game(str(value)) for value in fresh.get("games", ()) or ()
            if _game(str(value)) in {"League of Legends", "VALORANT", "Teamfight Tactics"}
        ]
        if fresh_games:
            merged["games"] = list(dict.fromkeys([*merged.get("games", []), *fresh_games]))
            if not merged.get("game") and isinstance(fresh.get("game"), str):
                merged["game"] = _game(str(fresh["game"]))

        existing_ranks = [
            dict(rank) for rank in merged.get("ranks", ()) or () if isinstance(rank, Mapping)
        ]
        fresh_ranks = [
            _rank(dict(rank)) for rank in fresh.get("ranks", ()) or () if isinstance(rank, Mapping)
        ]
        if fresh_ranks:
            by_game = {str(rank.get("game", "")).casefold(): index for index, rank in enumerate(existing_ranks)}
            for rank in fresh_ranks:
                key = str(rank.get("game", "")).casefold()
                if not key:
                    continue
                if key in by_game:
                    existing_ranks[by_game[key]] = rank
                else:
                    by_game[key] = len(existing_ranks)
                    existing_ranks.append(rank)
            merged["ranks"] = existing_ranks

        fresh_matches = [
            match for match in fresh.get("matches", ()) or () if isinstance(match, Mapping)
        ]
        evidence = bool(fresh_games or fresh_ranks or fresh_matches)
        for key in ("currentRank", "peakRank"):
            value = cls._followed_rank_label(fresh.get(key))
            if value is not None:
                merged[key] = value
                evidence = True

        last_game = cls._followed_rank_label(fresh.get("lastGame"))
        if last_game is None and fresh_matches:
            newest = max(
                fresh_matches,
                key=lambda match: _played_timestamp(
                    match.get("played_at") or match.get("playedAtTimestamp")
                ) or 0,
            )
            last_game = _safe_presentation_text(
                newest.get("playedAt") or newest.get("played"), limit=80
            )
        if last_game is not None:
            merged["lastGame"] = last_game
            evidence = True

        for key in ("level", "leagueLevel", "valorantLevel", "valorantAct",
                    "leagueRegion", "valorantRegion"):
            value = fresh.get(key)
            if isinstance(value, (int, str)) and not isinstance(value, bool) and value != "":
                merged[key] = value

        icons = {}
        for source in (existing.get("equippedIcons"), fresh.get("equippedIcons")):
            if isinstance(source, Mapping):
                icons.update(_equipped_icons_view(source.get("league"), source.get("valorant")))
        if icons:
            merged["equippedIcons"] = icons

        if evidence:
            merged["lastUpdated"] = cls._followed_rank_label(fresh.get("lastUpdated")) or "just now"
        merged["followed"] = True
        return merged

    def _refresh_followed_if_due(self, *, limit: int = 1, force: bool = False) -> int:
        """Refresh one followed identity per poll from the signed-in client.

        Search returns identity-only snapshots when a game's data source is
        unavailable; merging preserves the saved ranks/history/icon in that
        case instead of replacing them with placeholders.
        """

        if self.demo or getattr(self, "_locked", True):
            return 0
        followed = [
            item for item in self.followed
            if isinstance(item, dict) and item.get("riotId")
        ]
        if not followed:
            return 0
        search_service = self._get_riot_search_service()
        search = getattr(search_service, "search_player", None)
        if not callable(search):
            return 0
        now = monotonic()
        if not force and now < float(getattr(self, "_next_followed_refresh_at", 0.0)):
            return 0
        due = getattr(self, "_followed_refresh_due_at", None)
        if not isinstance(due, dict):
            due = {}
            self._followed_refresh_due_at = due
        keys = {self._followed_identity_key(item) for item in followed}
        for key in list(due):
            if key not in keys:
                due.pop(key, None)
        eligible = [
            item for item in followed
            if force or float(due.get(self._followed_identity_key(item), 0.0)) <= now
        ]
        if not eligible:
            self._next_followed_refresh_at = min(
                (float(due.get(key, now)) for key in keys), default=now
            )
            return 0
        selected = eligible[: max(1, limit)]
        updated = 0
        for existing in selected:
            key = self._followed_identity_key(existing)
            due[key] = now + FOLLOWED_REFRESH_INTERVAL_SECONDS
            try:
                rows = search(str(existing.get("riotId", "")), region="", game="all")
            except Exception as exc:
                self._logger.info(
                    "bridge.followed.refresh_failed error_type=%s", type(exc).__name__
                )
                continue
            if not isinstance(rows, list):
                continue
            fresh_row = next(
                (
                    row for row in rows
                    if isinstance(row, Mapping) and (
                        self._same_player(existing, row)
                        or (row.get("puuid") and row.get("puuid") == existing.get("id"))
                    )
                ),
                None,
            )
            if fresh_row is None:
                continue
            try:
                fresh = self._player(dict(fresh_row))
                merged = self._merge_followed_refresh(existing, fresh)
                merged["id"] = str(existing.get("id", merged.get("id", "")))
                stored_before = None
                list_followed = getattr(self._repository, "list_followed", None)
                if callable(list_followed):
                    stored_before = next(
                        (
                            item for item in list_followed(limit=200)
                            if getattr(item, "account_id", None) == merged["id"]
                        ),
                        None,
                    )
                domain = self._followed_domain(merged)
                if stored_before is not None:
                    domain = replace(domain, followed_at=stored_before.followed_at)
                repository = getattr(self, "_repository", None)
                if repository is not None and callable(getattr(repository, "add_followed", None)):
                    remove_followed = getattr(repository, "remove_followed", None)
                    if callable(remove_followed):
                        remove_followed(str(merged["id"]))
                    repository.add_followed(domain)
                index = next(
                    (i for i, item in enumerate(self.followed) if item is existing),
                    None,
                )
                if index is not None:
                    self.followed[index] = merged
                updated += 1
            except Exception as exc:
                self._logger.info(
                    "bridge.followed.refresh_failed error_type=%s", type(exc).__name__
                )
        self._next_followed_refresh_at = now
        if updated:
            self._logger.info("bridge.followed.refresh_complete updated=%s", updated)
        return updated

    def _new_session_importer(self) -> Any:
        factory = getattr(self, "_session_importer_factory", None)
        if factory is None:
            from peaks.adapters.riot.session_import import RiotSessionImporter

            factory = RiotSessionImporter
        return factory()

    def _session_refresh_schedule(self) -> dict[str, float]:
        if not hasattr(self, "_session_refresh_due_at"):
            self._session_refresh_due_at = {}
        return self._session_refresh_due_at

    def _refresh_bound_session(
        self, importer: Any, account: Mapping[str, Any], secret: Any
    ) -> tuple[str, dict[str, str], Any, str | None]:
        saved_refresh = self._validated_refresh_token(getattr(secret, "refresh_token", None))
        cookies = self._validated_session_cookies(dict(secret.cookies), require_ssid=saved_refresh is None)
        token, refreshed, refresh_token = self._refresh_session_authorization(
            importer, cookies, saved_refresh,
        )
        identity = importer.fetch_identity(token)
        self._validate_session_binding(
            account,
            session_puuid=str(refreshed.get("sub") or getattr(identity, "puuid", "") or ""),
            identity=identity,
        )
        return token, refreshed, identity, refresh_token

    def _mark_session_reauthentication_required(self, account: dict[str, Any]) -> None:
        """Retain recovery material, but stop advertising a rejected session."""
        from peaks.domain.models import SecretEntry

        account_id = str(account["id"])
        entry = self._vault.get_entry(account_id)
        if entry is not None:
            self._vault.put_entry(SecretEntry(
                account_id=account_id,
                cookies=entry.cookies,
                totp_secret=entry.totp_secret,
                refresh_token=entry.refresh_token,
                metadata={**entry.metadata, "riot_session_status": "reauth_required"},
            ))
        account["connected"] = False
        account["sessionStatus"] = "reauth_required"

    def _refresh_saved_sessions_if_due(self) -> None:
        """Renew one saved identity per activity poll, including unused accounts.

        Only the unlocked application can access the vault. Offline credentials
        also renew on demand after a restart, without relying on this schedule.
        Transient failures back off; rejected sessions wait for explicit sign-in.
        Maintenance never opens a browser or switches the Riot Client account.
        """
        if (
            self.demo or self._locked or not self._vault
            or getattr(self, "_session_import_in_progress", False)
        ):
            return
        from peaks.adapters.riot.session_import import SessionReauthenticationRequired

        now = monotonic()
        schedule = self._session_refresh_schedule()
        for slot, account in enumerate(self.accounts, start=1):
            account_id = str(account.get("id", ""))
            if (
                not account.get("owned", True) or not account.get("puuid")
                or now < schedule.get(account_id, 0.0)
            ):
                continue
            secret = self._vault.get_entry(account_id)
            if not self._has_saved_riot_session(secret):
                continue
            if secret.metadata.get("riot_session_status") == "reauth_required":
                continue
            importer = None
            schedule[account_id] = now + SESSION_REFRESH_RETRY_SECONDS
            self._logger.info("bridge.session_maintenance.start account_slot=%s", slot)
            try:
                importer = self._new_session_importer()
                _, cookies, identity, refresh_token = self._refresh_bound_session(importer, account, secret)
                self._save_rotated_session_cookies(account_id, secret, cookies, refresh_token=refresh_token)
                self._persist_identity_regions(account, identity)
                self._logger.info("bridge.session_maintenance.complete account_slot=%s", slot)
            except (SessionReauthenticationRequired, _SessionIdentityMismatchError) as exc:
                self._mark_session_reauthentication_required(account)
                self._logger.info(
                    "bridge.session_maintenance.reauthentication_required "
                    "account_slot=%s error_type=%s", slot, type(exc).__name__,
                )
            except Exception as exc:
                self._logger.warning(
                    "bridge.session_maintenance.deferred account_slot=%s error_type=%s",
                    slot, type(exc).__name__,
                )
            finally:
                close = getattr(importer, "close", None)
                if callable(close):
                    with suppress(Exception):
                        close()
            # Bound latency and Riot requests, even with a large account list.
            return

    def _new_qr_approver(self) -> Any:
        factory = getattr(self, "_qr_approval_factory", None)
        if factory is None:
            from peaks.application.riot_connect import RiotQRApprovalService

            factory = RiotQRApprovalService
        return factory()

    def _decode_riot_client_qr(self, captures: object) -> str:
        if not isinstance(captures, list) or not captures or len(captures) > 3:
            raise ValueError("Riot Client did not provide a usable window capture")
        decoder = getattr(self, "_qr_decoder", None)
        if decoder is None:
            from peaks.application.qr_decode import decode_bgra_capture

            decoder = decode_bgra_capture
        for capture in captures:
            if not isinstance(capture, Mapping):
                continue
            payload = decoder(capture)
            if payload:
                return payload
        raise ValueError(
            "No readable Riot sign-in QR was found. Show the QR code in Riot Client "
            "at full size, then try Connect again."
        )

    def _connect_riot_client(
        self, account_id: str, captures: object, capture_state: object
    ) -> None:
        self._check_connection_cancelled()
        account_id = account_id.strip()
        account = next(
            (item for item in self.accounts if str(item.get("id", "")) == account_id),
            None,
        )
        if account is None:
            raise ValueError("Choose an account to connect")
        if not account.get("owned", True):
            raise ValueError("Only owned accounts can connect Riot Client")
        if self.demo:
            account["connected"] = True
            account["lastUpdated"] = "Demo Riot Client connection"
            self._demo_signed_out = False
            return
        if not self._vault:
            raise RuntimeError("Secure vault is unavailable")

        puuid = str(account.get("puuid") or "").strip()
        if not puuid:
            raise ValueError("The selected account identity is incomplete")
        secret = self._vault.get_entry(account_id)
        saved_cookies = dict(getattr(secret, "cookies", {}) or {})
        if not self._has_saved_riot_session(secret):
            raise ValueError(
                "This identity needs a reusable Riot session before QR Connect. "
                "Choose Save reusable Riot session, then retry while the QR is visible."
            )
        self._validated_session_cookies(
            saved_cookies, require_ssid=not getattr(secret, "refresh_token", None),
        )

        qr = None if capture_state == "automatic" else self._captured_riot_qr(captures, capture_state)

        approver = self._new_qr_approver()
        importer = self._new_session_importer()
        access_token = ""
        try:
            from peaks.application.riot_connect import (
                AccountBindingError,
                OwnedAccountCredentials,
            )

            self._logger.info("bridge.riot_qr.session.mint_start")
            from peaks.adapters.riot.session_import import SessionReauthenticationRequired

            try:
                access_token, refreshed_cookies, identity, refresh_token = self._refresh_bound_session(
                    importer, account, secret,
                )
                self._check_connection_cancelled()
                self._save_rotated_session_cookies(
                    account_id,
                    secret,
                    refreshed_cookies,
                    refresh_token=refresh_token,
                )
                self._persist_identity_regions(account, identity)
            except _SessionIdentityMismatchError:
                self._logger.warning("bridge.riot_qr.session.identity_mismatch")
                raise
            except SessionReauthenticationRequired:
                self._mark_session_reauthentication_required(account)
                raise RuntimeError(
                    "Riot requires sign-in again for this account. Choose Sign in to Riot "
                    "again, finish sign-in in the temporary browser, then retry a fresh QR."
                ) from None
            except Exception as exc:
                self._logger.warning(
                    "bridge.riot_qr.session.mint_failed error_type=%s",
                    type(exc).__name__,
                )
                if getattr(exc, "status_code", None) == 403:
                    raise RuntimeError(RIOT_SIGN_IN_FORBIDDEN) from None
                raise RuntimeError(
                    "Riot session renewal is temporarily unavailable. Try again shortly; "
                    "peaks.log contains the failed stage."
                ) from None
            self._logger.info("bridge.riot_qr.session.identity_bound")
            from peaks.adapters.riot.qr_session import (
                LocalQRClientRestarted,
                LocalQRSessionReplaced,
                start_local_qr,
                wait_for_local_sign_in,
            )

            qr_retries: set[type[RuntimeError]] = set()
            while True:
                self._check_connection_cancelled()
                if qr is None:
                    # Validate reusable credentials before opening or switching Riot.
                    # The challenge comes directly from the verified local client,
                    # never from renderer-controlled pixels or a supplied URL.
                    qr_options: dict[str, Any] = {
                        "language": str(self.settings.get("language", "en")),
                        "restart_existing_client": not qr_retries,
                    }
                    if getattr(self, "_connection_cancel_event", None) is not None:
                        qr_options["cancelled"] = self._is_connection_cancelled
                    qr = start_local_qr(puuid, **qr_options)
                    self._check_connection_cancelled()
                    if qr is None:
                        account["connected"] = True
                        account["lastUpdated"] = "Riot Client connected just now"
                        self._record_local_riot_connection(account_id)
                        return
                try:
                    approver.session_info(
                        qr,
                        access_token=access_token,
                        selected_account_puuid=puuid,
                    )
                except Exception as exc:
                    status = getattr(exc, "status_code", None)
                    self._logger.warning(
                        "bridge.riot_qr.session.details_failed error_type=%s status=%s",
                        type(exc).__name__,
                        status if isinstance(status, int) else "unknown",
                    )
                    if status == 403:
                        raise RuntimeError(RIOT_SIGN_IN_FORBIDDEN) from None
                    suffix = f" (HTTP {status})" if isinstance(status, int) else ""
                    raise RuntimeError(
                        "Riot could not verify the pending QR session"
                        f"{suffix}. Refresh the QR in Riot Client and try again."
                    ) from None
                self._logger.info("bridge.riot_qr.session.details_verified")
                self._check_connection_cancelled()
                credentials = OwnedAccountCredentials(
                    puuid=puuid,
                    access_token=access_token,
                )

                try:
                    result = approver.approve(
                        qr,
                        credentials,
                        # Clicking Connect, selecting, dropping, or pasting the
                        # QR is the explicit approval action in this flow.
                        user_approved=True,
                    )
                except AccountBindingError:
                    self._logger.warning("bridge.riot_qr.approval.session_binding_changed")
                    raise ValueError(
                        "The selected Riot session changed while connecting. Refresh the QR "
                        "and try again."
                    ) from None
                except Exception as exc:
                    status = getattr(exc, "status_code", None)
                    self._logger.warning(
                        "bridge.riot_qr.approval.failed error_type=%s status=%s",
                        type(exc).__name__,
                        status if isinstance(status, int) else "unknown",
                    )
                    if status == 403:
                        raise RuntimeError(RIOT_SIGN_IN_FORBIDDEN) from None
                    suffix = f" (HTTP {status})" if isinstance(status, int) else ""
                    raise RuntimeError(
                        "Riot Client sign-in was not approved"
                        f"{suffix}. Refresh the QR and try again."
                    ) from None
                self._logger.info(
                    "bridge.riot_qr.approval.complete method=%s",
                    str(getattr(result, "method", "unknown")),
                )
                if capture_state == "automatic":
                    try:
                        if getattr(self, "_connection_cancel_event", None) is None:
                            wait_for_local_sign_in(puuid, qr)
                        else:
                            wait_for_local_sign_in(puuid, qr, cancelled=self._is_connection_cancelled)
                        self._check_connection_cancelled()
                    except (LocalQRClientRestarted, LocalQRSessionReplaced) as exc:
                        if type(exc) in qr_retries:
                            raise RuntimeError("Riot Client could not finish signing in. Try Connect again shortly.") from None
                        # Allow one retry for each interruption. Every fresh
                        # challenge is verified for the same selected account.
                        qr_retries.add(type(exc))
                        self._logger.info("bridge.riot_qr.session.retry error_type=%s", type(exc).__name__)
                        qr = None
                        continue
                break
            account["connected"] = True
            account["lastUpdated"] = "Riot Client connected just now"
            if capture_state == "automatic":
                self._record_local_riot_connection(account_id)
        finally:
            access_token = ""
            for service in (approver, importer):
                close = getattr(service, "close", None)
                if callable(close):
                    with suppress(Exception):
                        close()

    def _record_local_riot_connection(self, account_id: str) -> None:
        self._active_account_id = account_id
        self._last_verified_riot_account_id = account_id
        self._riot_client_status = {**getattr(self, "_riot_client_status", {}), "detected": True, "sessionState": "active"}

    def _captured_riot_qr(self, captures: object, capture_state: object) -> QRLoginPayload:
        capture_state_text = str(capture_state or "invalid")
        capture_count = len(captures) if isinstance(captures, list) else 0
        self._logger.info(
            "bridge.riot_qr.capture.received state=%s count=%s",
            capture_state_text
            if capture_state_text
            in {"ready", "window_not_found", "window_capture_failed", "capture_error"}
            else "invalid",
            min(capture_count, 3),
        )
        capture_errors = {
            "window_not_found": (
                "Riot Client window was not found. Open Riot Client, show its QR "
                "sign-in screen, and try Connect again."
            ),
            "window_capture_failed": (
                "Riot Client was found, but its sign-in window could not be captured. "
                "Restore the window and try again."
            ),
            "capture_error": (
                "Windows could not capture Riot Client. Restore its window and try again; "
                "the capture stage is recorded in peaks.log."
            ),
        }
        if capture_state_text in capture_errors:
            raise ValueError(capture_errors[capture_state_text])
        if capture_state_text != "ready":
            raise ValueError("Riot Client did not provide a trusted window capture")

        self._logger.info("bridge.riot_qr.capture.decode_start")
        try:
            qr_text = self._decode_riot_client_qr(captures)
        except Exception as exc:
            self._logger.warning(
                "bridge.riot_qr.capture.failed error_type=%s", type(exc).__name__
            )
            raise
        from peaks.adapters.riot.qr import QRParseError, parse_riot_qr

        try:
            qr = parse_riot_qr(qr_text)
        except (QRParseError, TypeError, ValueError):
            self._logger.info("bridge.riot_qr.capture.invalid_payload")
            raise ValueError("The detected code is not a valid Riot sign-in QR") from None
        self._logger.info("bridge.riot_qr.capture.decode_complete")

        return qr

    def _login_for_reusable_session(self) -> Mapping[str, str] | None:
        self._check_connection_cancelled()
        login = getattr(self, "_riot_browser_login", None)
        if login is None:
            from peaks.adapters.riot.browser_login import login_riot_account

            result = login_riot_account(cancelled=self._is_connection_cancelled)
        else:
            result = login()
        self._check_connection_cancelled()
        return result

    def _is_connection_cancelled(self) -> bool:
        event = getattr(self, "_connection_cancel_event", None)
        return event is not None and event.is_set()

    def _open_riot_account(self, account_id: str) -> dict[str, bool]:
        account = next((item for item in self.accounts if item.get("id") == account_id and item.get("owned", True)), None)
        if account is None:
            raise ValueError("Choose an owned account")
        if self.demo:
            return {"opened": True, "signInRequired": False}
        if not self._vault:
            raise RuntimeError("Secure vault is unavailable")
        entry = self._vault.get_entry(account_id)
        saved = getattr(entry, "cookies", {})
        cookies = None
        if saved.get("ssid") and getattr(entry, "metadata", {}).get("riot_session_status") != "reauth_required":
            if saved.get("sub") and saved["sub"] != account.get("puuid"):
                raise _SessionIdentityMismatchError("This Riot session belongs to a different account")
            cookies = self._renew_riot_browser_cookies(account, entry)
        from peaks.adapters.riot.browser_login import RiotAccountBrowser

        if self._riot_account_browser is None:
            self._riot_account_browser = RiotAccountBrowser()
        sign_in_required = self._riot_account_browser.open(cookies)
        return {"opened": True, "signInRequired": sign_in_required}

    def _renew_riot_browser_cookies(self, account: dict[str, Any], entry: Any) -> dict[str, str] | None:
        from peaks.adapters.riot.session_import import (
            SessionAuthorizationError,
            SessionReauthenticationRequired,
        )

        saved = self._validated_session_cookies(entry.cookies)
        importer = self._new_session_importer()
        try:
            # The desktop refresh grant can keep QR Connect working even when
            # the web cookie has expired. Use Riot's cookie-based renewal here.
            authorization = importer.refresh_authorization(saved)
            identity = importer.fetch_identity(authorization.access_token)
            cookies = self._validated_session_cookies(authorization.cookies)
            self._validate_session_binding(
                account, session_puuid=str(cookies.get("sub") or getattr(identity, "puuid", "")), identity=identity,
            )
            if cookies != saved:
                self._save_rotated_session_cookies(str(account["id"]), entry, cookies, refresh_token=entry.refresh_token)
            return cookies
        except SessionReauthenticationRequired:
            # A rejected browser cookie does not invalidate a desktop refresh token.
            return None
        except SessionAuthorizationError:
            # Browser navigation can still reuse the cookie if renewal was temporarily unavailable.
            return saved
        finally:
            importer.close()

    def _close_riot_account_browser(self) -> None:
        browser = getattr(self, "_riot_account_browser", None)
        if browser is not None:
            browser.close()

    def _check_connection_cancelled(self) -> None:
        if self._is_connection_cancelled():
            raise ConnectionCancelled("Connection cancelled")

    @staticmethod
    def _split_riot_id(riot_id: str) -> tuple[str, str]:
        game_name, separator, tag_line = riot_id.partition("#")
        return game_name.strip(), tag_line.strip().lstrip("#") if separator else ""

    @staticmethod
    def _validate_session_binding(
        account: Mapping[str, Any],
        *,
        session_puuid: str,
        identity: Any,
    ) -> None:
        identity_puuid = str(getattr(identity, "puuid", "") or "").strip()
        if not session_puuid or not identity_puuid or session_puuid != identity_puuid:
            raise _SessionIdentityMismatchError("Riot session identity could not be verified")

        stored_puuid = str(account.get("puuid") or "").strip()
        if stored_puuid and stored_puuid != identity_puuid:
            raise _SessionIdentityMismatchError("This Riot session belongs to a different account")

        stored_name, stored_tag = Bridge._split_riot_id(str(account.get("riotId", "")))
        returned_name = str(getattr(identity, "game_name", "") or "").strip()
        returned_tag = str(getattr(identity, "tag_line", "") or "").strip().lstrip("#")
        if returned_name and stored_name and returned_name.casefold() != stored_name.casefold():
            raise _SessionIdentityMismatchError("This Riot session belongs to a different account")
        if returned_tag and stored_tag and returned_tag.casefold() != stored_tag.casefold():
            raise _SessionIdentityMismatchError("This Riot session belongs to a different account")

    def _save_rotated_session_cookies(
        self,
        account_id: str,
        previous_secret: Any,
        cookies: Mapping[str, str],
        *, refresh_token: str | None = None,
    ) -> None:
        """Persist identity-bound renewal credentials in the encrypted vault."""

        if not self._vault or previous_secret is None:
            raise RuntimeError("Secure vault is unavailable")
        refresh_token = self._validated_refresh_token(refresh_token)
        sanitized = self._validated_session_cookies(cookies, require_ssid=refresh_token is None)
        previous_cookies = self._validated_session_cookies(
            dict(getattr(previous_secret, "cookies", {}) or {}),
            require_ssid=not getattr(previous_secret, "refresh_token", None),
        )
        from peaks.domain.models import SecretEntry

        current = self._vault.get_entry(account_id)
        if (
            current is None or dict(current.cookies) != previous_cookies
            or current.refresh_token != getattr(previous_secret, "refresh_token", None)
        ):
            raise RuntimeError("The saved Riot session changed; retry this action")
        self._vault.put_entry(
            SecretEntry(
                account_id=account_id,
                totp_secret=current.totp_secret,
                cookies=sanitized,
                access_token=None,
                refresh_token=refresh_token,
                metadata={
                    **current.metadata,
                    "riot_session_status": "ready",
                    "riot_session_verified_at": datetime.now(UTC).isoformat(),
                    "riot_session_offline": bool(refresh_token),
                },
            )
        )
        self._session_refresh_schedule()[account_id] = monotonic() + SESSION_REFRESH_INTERVAL_SECONDS
        for account in self.accounts:
            if str(account.get("id", "")) == account_id:
                account["connected"] = True
                account["sessionStatus"] = "ready"
        self._logger.info(
            "bridge.riot_qr.session.cookies_rotated cookie_count=%s",
            len(sanitized),
        )

    def _capture_browser_session(self, importer: Any) -> tuple[dict[str, str], Any]:
        self._logger.info("bridge.session_import.browser.start")
        browser_cookies = self._login_for_reusable_session()
        self._check_connection_cancelled()
        if browser_cookies is None:
            self._logger.info("bridge.session_import.browser.cancelled")
            raise ValueError("Riot browser sign-in was cancelled, closed, or timed out")
        cookies = self._validated_session_cookies(browser_cookies)
        self._logger.info(
            "bridge.session_import.browser.cookies_captured cookie_count=%s", len(cookies)
        )
        access_token = ""
        try:
            access_token, cookies, refresh_token = self._refresh_session_authorization(importer, cookies)
            identity = importer.fetch_identity(access_token)
            self._check_connection_cancelled()
        finally:
            access_token = ""
        session_puuid = str(cookies.get("sub") or getattr(identity, "puuid", "") or "")
        self._logger.info("bridge.session_import.browser.identity_received")
        return cookies, (session_puuid, identity, refresh_token)

    def _save_imported_session(
        self,
        account: dict[str, Any],
        *,
        cookies: Mapping[str, str],
        identity: Any,
        source: str,
        refresh_token: str | None = None,
    ) -> None:
        self._check_connection_cancelled()
        if not self._vault:
            raise RuntimeError("Secure vault is unavailable")
        if not self._repository:
            raise RuntimeError("Local account database is unavailable")

        account_id = str(account.get("id", "")).strip()
        if not account_id:
            raise ValueError("Choose an account to connect")
        refresh_token = self._validated_refresh_token(refresh_token)
        sanitized = self._validated_session_cookies(cookies, require_ssid=refresh_token is None)
        previous_secret = self._vault.get_entry(account_id)

        from peaks.domain.models import Account, SecretEntry

        self._vault.put_entry(
            SecretEntry(
                account_id=account_id,
                totp_secret=getattr(previous_secret, "totp_secret", None),
                cookies=sanitized,
                access_token=None,
                refresh_token=refresh_token,
                metadata={
                    **getattr(previous_secret, "metadata", {}),
                    "riot_session_status": "ready",
                    "riot_session_verified_at": datetime.now(UTC).isoformat(),
                    "riot_session_offline": bool(refresh_token),
                },
            )
        )
        try:
            self._check_connection_cancelled()
            stored = self._repository.get_account(account_id)
            regions = self._identity_regions(identity, account)
            stored_name, stored_tag = self._split_riot_id(str(account.get("riotId", "")))
            game_name = str(getattr(identity, "game_name", "") or stored_name).strip()
            tag_line = str(getattr(identity, "tag_line", "") or stored_tag).strip().lstrip("#")
            puuid = str(getattr(identity, "puuid", "") or "").strip()
            if not game_name or not tag_line or not puuid:
                raise _SessionIdentityMismatchError("Riot session identity could not be verified")
            self._repository.add_account(
                Account(
                    account_id=account_id,
                    game_name=game_name,
                    tag_line=tag_line,
                    region=regions["region"],
                    puuid=puuid,
                    is_owned=True,
                    created_at=getattr(stored, "created_at", None),
                    last_seen_at=datetime.now(UTC),
                    ranks=tuple(getattr(stored, "ranks", ())),
                    level=getattr(stored, "level", None),
                    valorant_region=regions["valorantRegion"],
                    account_icon=getattr(stored, "account_icon", None),
                    nickname=getattr(stored, "nickname", ""),
                    favorite_game=getattr(stored, "favorite_game", None),
                )
            )
        except Exception:
            with suppress(Exception):
                if previous_secret is None:
                    self._vault.delete(account_id)
                else:
                    self._vault.put_entry(previous_secret)
            raise

        account.update(regions)
        account["puuid"] = puuid
        account["connected"] = True
        account["sessionStatus"] = "ready"
        self._session_refresh_schedule()[account_id] = monotonic() + SESSION_REFRESH_INTERVAL_SECONDS
        account["hasTotp"] = bool(getattr(previous_secret, "totp_secret", None))
        account["lastUpdated"] = (
            "Current Riot Client session" if source == "riot_client"
            else "Riot session renewed" if source == "saved_session"
            else "Riot browser sign-in"
        )
        self._logger.info(
            "bridge.session_import.saved source=%s cookie_count=%s",
            source,
            len(sanitized),
        )

    def _import_riot_session(self, account_id: str, *, force_sign_in: bool = False) -> None:
        self._check_connection_cancelled()
        account_id = account_id.strip()
        account = next(
            (item for item in self.accounts if str(item.get("id", "")) == account_id),
            None,
        )
        if account is None:
            raise ValueError("Choose an account to connect")
        if not account.get("owned", True):
            raise ValueError("Only owned accounts can save a Riot session")
        if self.demo:
            account["connected"] = True
            account["lastUpdated"] = "Demo Riot session"
            return

        from peaks.adapters.riot.session_import import (
            RiotSessionImportError,
            SessionReauthenticationRequired,
            SessionSettingsError,
        )

        self._logger.info("bridge.session_import.start")
        importer = self._new_session_importer()
        source = "riot_client"
        refresh_token = None
        try:
            if force_sign_in:
                # The explicit Refresh Riot sign-in action must obtain a new
                # account-site login, even when a saved game token still works.
                # Do not refresh saved credentials or import the local client
                # before this browser flow; neither proves fresh account auth.
                self._logger.info("bridge.session_import.browser.requested")
                cookies, browser_identity = self._capture_browser_session(importer)
                session_puuid, identity, refresh_token = browser_identity
                self._validate_session_binding(
                    account, session_puuid=session_puuid, identity=identity,
                )
                self._check_connection_cancelled()
                self._save_imported_session(
                    account, cookies=cookies, identity=identity, source="browser",
                    refresh_token=refresh_token,
                )
                return
            try:
                saved = self._vault.get_entry(account_id) if self._vault else None
                if saved is not None and self._has_saved_riot_session(saved):
                    if saved.metadata.get("riot_session_status") == "reauth_required":
                        raise SessionReauthenticationRequired("auth")
                    try:
                        _, cookies, identity, refresh_token = self._refresh_bound_session(importer, account, saved)
                    except (ConnectionCancelled, SessionReauthenticationRequired, SessionSettingsError, _SessionIdentityMismatchError):
                        raise
                    except Exception:
                        raise RuntimeError(
                            "Riot session renewal is temporarily unavailable. Try again shortly."
                        ) from None
                    self._save_imported_session(
                        account, cookies=cookies, identity=identity, source="saved_session",
                        refresh_token=refresh_token,
                    )
                    return
                bound_import = getattr(importer, "import_durable_session_for_identity", None)
                if not callable(bound_import):
                    bound_import = getattr(importer, "import_session_for_identity", None)
                imported = (
                    bound_import(str(account["puuid"]))
                    if callable(bound_import) and account.get("puuid")
                    else importer.import_current_session()
                )
                identity = importer.fetch_identity(imported.access_token)
                session_puuid = str(getattr(imported, "puuid", "") or "")
                self._validate_session_binding(
                    account,
                    session_puuid=session_puuid,
                    identity=identity,
                )
                cookies = self._validated_session_cookies(imported.cookies)
                refresh_token = self._validated_refresh_token(getattr(imported, "refresh_token", None))
                self._logger.info(
                    "bridge.session_import.local.complete cookie_count=%s", len(cookies)
                )
            except (RiotSessionImportError, _SessionIdentityMismatchError) as exc:
                self._logger.info(
                    "bridge.session_import.local.unavailable error_type=%s fallback=browser",
                    type(exc).__name__,
                )
                source = "browser"
                try:
                    cookies, browser_identity = self._capture_browser_session(importer)
                    session_puuid, identity, refresh_token = browser_identity
                    self._validate_session_binding(
                        account,
                        session_puuid=session_puuid,
                        identity=identity,
                    )
                except (ConnectionCancelled, _SessionIdentityMismatchError):
                    self._logger.warning("bridge.session_import.browser.identity_mismatch")
                    raise
                except ValueError:
                    raise
                except Exception as browser_error:
                    self._logger.warning(
                        "bridge.session_import.browser.failed error_type=%s",
                        type(browser_error).__name__,
                    )
                    raise RuntimeError(
                        "Riot browser sign-in could not create a reusable session"
                    ) from None
            self._check_connection_cancelled()
            self._save_imported_session(
                account,
                cookies=cookies,
                identity=identity,
                source=source,
                refresh_token=refresh_token,
            )
        except (ConnectionCancelled, _SessionIdentityMismatchError):
            raise
        except ValueError:
            raise
        except Exception as exc:
            self._logger.warning("bridge.session_import.failed error_type=%s", type(exc).__name__)
            raise RuntimeError(
                "Could not save the Riot session securely; check peaks.log for the failed stage"
            ) from None
        finally:
            close = getattr(importer, "close", None)
            if callable(close):
                with suppress(Exception):
                    close()

    def _totp_setup_account(self, account_id: str) -> dict[str, Any]:
        account_id = account_id.strip()
        account = next(
            (item for item in self.accounts if str(item.get("id", "")) == account_id),
            None,
        )
        if account is None:
            raise ValueError("Choose an account for authenticator setup")
        if not account.get("owned", True):
            raise ValueError("Only owned accounts can save an authenticator secret")
        puuid = str(account.get("puuid") or "").strip()
        riot_id = str(account.get("riotId") or "").strip()
        if not puuid or not riot_id or "#" not in riot_id:
            raise ValueError("The selected account identity is incomplete")
        return account

    def _totp_setup_service(self) -> Any:
        if self._riot_mobile_totp_setup_service is None:
            factory = self._riot_mobile_totp_setup_factory
            if factory is None:
                from peaks.application.riot_mobile_totp_setup import (
                    RiotMobileTotpSetupService,
                )

                factory = RiotMobileTotpSetupService
            self._riot_mobile_totp_setup_service = factory()
        return self._riot_mobile_totp_setup_service

    def _close_totp_setup_service(self) -> None:
        service = getattr(self, "_riot_mobile_totp_setup_service", None)
        self._riot_mobile_totp_setup_service = None
        close = getattr(service, "close", None)
        if callable(close):
            with suppress(Exception):
                close()

    def _prepare_riot_mobile_totp(self, account_id: str) -> dict[str, Any]:
        account = self._totp_setup_account(account_id)
        account_id = str(account["id"])
        if self.demo:
            return {
                "confirmationId": f"demo:{account_id}",
                "accountId": account_id,
                "riotId": str(account["riotId"]),
                "expiresInSeconds": 300,
            }
        reusable_cookies = self._totp_setup_cookies(account_id)
        proposal = self._totp_setup_service().prepare(
            account_id=account_id,
            expected_puuid=str(account["puuid"]),
            expected_riot_id=str(account["riotId"]),
            reusable_sso_cookies=reusable_cookies,
        )
        return {
            "confirmationId": str(proposal.confirmation_id),
            "accountId": str(proposal.account_id),
            "riotId": str(proposal.riot_id),
            "expiresInSeconds": int(proposal.expires_in_seconds),
        }

    def _totp_setup_cookies(
        self, account_id: str, *, require_session: bool = True,
    ) -> dict[str, str]:
        if not self._vault:
            raise RuntimeError("Secure vault is unavailable")
        existing = self._vault.get_entry(account_id)
        if getattr(existing, "totp_secret", None):
            raise ValueError(
                "An authenticator secret is already saved for this account; Peaks will not replace it"
            )
        reusable_cookies = dict(getattr(existing, "cookies", {}) or {})
        if require_session and not reusable_cookies:
            raise ValueError(
                "Save a reusable Riot session for this account before setting up Riot MFA"
            )
        cookies = self._validated_session_cookies(reusable_cookies, require_ssid=require_session)
        return cookies if cookies.get("ssid") else {}

    def _enable_riot_mfa(self, account_id: str, *, use_browser: bool) -> dict[str, Any]:
        """The user's Enable MFA click authorizes enrollment for this account."""
        from peaks.application.riot_mobile_totp_setup import (
            RiotMobileTotpBrowserRequiredError,
            RiotMobileTotpEmailRequiredError,
            RiotMobileTotpSetupCancelledError,
            RiotMobileTotpSignInRequiredError,
        )

        account = self._totp_setup_account(account_id)
        account_id = str(account["id"])
        if self.demo:
            if account.get("hasTotp"):
                raise ValueError("An authenticator is already saved for this account")
            return self._confirm_riot_mobile_totp(
                account_id=account_id, confirmation_id=f"demo:{account_id}",
            )
        reusable_cookies = self._totp_setup_cookies(account_id, require_session=False)
        if not reusable_cookies and not use_browser:
            return {"nextStep": "sign_in"}
        service = self._totp_setup_service()
        identity = {
            "account_id": account_id,
            "expected_puuid": str(account["puuid"]),
            "expected_riot_id": str(account["riotId"]),
        }

        def persist_seed(seed: str) -> None:
            self._save_totp_seed(account, seed)

        try:
            enrollment_args = {
                **identity,
                "reusable_sso_cookies": reusable_cookies,
                "persist_seed": persist_seed,
                "cancelled": self._is_connection_cancelled,
            }
            if use_browser:
                result = service.enable_from_browser(**enrollment_args)
            else:
                result = service.enable(**enrollment_args)
        except RiotMobileTotpBrowserRequiredError:
            if use_browser:
                raise
            return {"nextStep": "browser"}
        except RiotMobileTotpSignInRequiredError:
            return {"nextStep": "sign_in"}
        except RiotMobileTotpEmailRequiredError:
            return {"nextStep": "email"}
        except RiotMobileTotpSetupCancelledError:
            return {"nextStep": "cancelled"}
        return {
            "state": self.state(),
            "seedSaved": bool(result.seed_saved),
            "verified": bool(result.verified),
            "warning": result.warning,
        }

    def _save_totp_seed(self, account: dict[str, Any], seed: str) -> None:
        if not self._vault:
            raise RuntimeError("Secure vault is unavailable")
        from peaks.adapters.riot.totp import parse_seed
        from peaks.domain.models import SecretEntry

        account_id = str(account["id"])
        normalized = parse_seed(seed)
        previous = self._vault.get_entry(account_id)
        if getattr(previous, "totp_secret", None):
            raise ValueError("An authenticator secret is already saved for this account")
        self._vault.put_entry(
            SecretEntry(
                account_id=account_id,
                totp_secret=normalized,
                cookies=getattr(previous, "cookies", {}),
                access_token=None,
                refresh_token=getattr(previous, "refresh_token", None),
                metadata=getattr(previous, "metadata", {}),
            )
        )
        account["hasTotp"] = True

    def _confirm_riot_mobile_totp(
        self,
        *,
        account_id: str,
        confirmation_id: str,
    ) -> dict[str, Any]:
        account = self._totp_setup_account(account_id)
        account_id = str(account["id"])
        if self.demo:
            if confirmation_id != f"demo:{account_id}":
                raise ValueError("Authenticator setup confirmation expired; start again")
            self._secrets.setdefault(account_id, {})["totp"] = DEMO_TOTP_SEED
            account["hasTotp"] = True
            return {
                "state": self.state(),
                "seedSaved": True,
                "verified": True,
                "warning": None,
            }
        if not self._vault:
            raise RuntimeError("Secure vault is unavailable")
        result = self._totp_setup_service().confirm(
            confirmation_id=confirmation_id,
            account_id=account_id,
            persist_seed=lambda seed: self._save_totp_seed(account, seed),
        )
        return {
            "state": self.state(),
            "seedSaved": bool(result.seed_saved),
            "verified": bool(result.verified),
            "warning": result.warning,
        }

    def _cancel_riot_mobile_totp(self, confirmation_id: str) -> None:
        service = self._riot_mobile_totp_setup_service
        if service is not None:
            service.cancel(confirmation_id)

    def _restore_account_secrets(self, snapshot: Mapping[str, Any]) -> None:
        if not self._vault:
            raise RuntimeError("Secure vault is unavailable")
        for key, value in snapshot.items():
            self._vault.put(key, value)

    def _remove_account(self, account_id: str) -> None:
        account_id = account_id.strip()
        if not account_id:
            raise ValueError("Choose an account to delete")
        account = next(
            (item for item in self.accounts if str(item.get("id", "")) == account_id),
            None,
        )
        if account is None:
            raise ValueError("That account is no longer available")

        if self.demo:
            self.accounts.remove(account)
            self._secrets.pop(account_id, None)
            return

        if not self._repository:
            raise RuntimeError("Local account database is unavailable")
        if not self._vault:
            raise RuntimeError("Secure vault is unavailable")

        try:
            prefix = f"{account_id}:"
            vault_keys = self._vault.keys()
            secret_keys = {key for key in vault_keys if key == account_id or key.startswith(prefix)}
            secret_snapshot = {key: self._vault.get(key) for key in secret_keys}
        except Exception as exc:
            raise RuntimeError("Encrypted account secrets could not be read") from exc

        try:
            for key in secret_snapshot:
                self._vault.delete(key)
        except Exception as exc:
            try:
                self._restore_account_secrets(secret_snapshot)
            except Exception as restore_exc:
                raise RuntimeError(
                    "Account deletion stopped and encrypted secrets could not be restored"
                ) from restore_exc
            raise RuntimeError("Encrypted account secrets could not be deleted") from exc

        try:
            removed = self._repository.remove_account(account_id)
            if not removed:
                raise RuntimeError("The local account record was not found")
        except Exception as exc:
            try:
                self._restore_account_secrets(secret_snapshot)
            except Exception as restore_exc:
                raise RuntimeError(
                    "Account deletion stopped and encrypted secrets could not be restored"
                ) from restore_exc
            raise RuntimeError("Account could not be deleted from local storage") from exc

        self.accounts.remove(account)
        self._secrets.pop(account_id, None)
        handles = getattr(self, "_renderer_account_handles", None)
        if isinstance(handles, dict):
            handles.pop(account_id, None)
        # A pending MFA browser session is bound to an account that may have
        # just been deleted. Drop all one-time confirmations immediately.
        self._close_totp_setup_service()

    def _sign_out_riot(self, account_id: str, *, close_game: bool = False) -> None:
        """Sign the followed account out of Riot Client.

        During a live game the user must confirm closing it (``close_game``).
        """
        account = next((item for item in self.accounts if str(item.get("id", "")) == account_id), None)
        if account is None:
            raise ValueError("That account is no longer available")
        if not account.get("owned", True):
            raise ValueError("Only owned accounts can sign out of Riot Client")
        in_game = bool(getattr(self, "_game_detected", False))
        if in_game and not close_game:
            from peaks.adapters.riot.qr_session import GameCloseConfirmationRequired

            raise GameCloseConfirmationRequired
        if self.demo:
            self._demo_signed_out = True
        else:
            puuid = str(account.get("puuid") or "").strip()
            from peaks.adapters.riot.qr_session import sign_out_local_riot

            sign_out_local_riot(puuid, close_games=close_game)
            if (pending := getattr(self, "_pending_game_launch", None)) and pending.subject == puuid:
                self._clear_pending_game_launch()
        if close_game:
            self._current_match = {}
            self._game_detected = False
        if self.demo:
            return
        if getattr(self, "_active_account_id", None) == account_id:
            self._active_account_id = None
        self._last_verified_riot_account_id = None
        self._riot_client_status = {**getattr(self, "_riot_client_status", {}), "sessionState": "signed_out"}

    def _refresh_equipped_icons(self, account: dict[str, Any]) -> None:
        puuid = account.get("puuid")
        if self.demo or self._repository is None or not isinstance(puuid, str) or not puuid:
            return
        from peaks.application.runtime import CurrentGameService

        factory = self._account_refresh_factory or CurrentGameService
        league, valorant = factory().owned_equipped_icons(puuid)
        self._save_equipped_icons(account, league=league, valorant=valorant)

    def _save_equipped_icons(self, account: dict[str, Any], *, league: object, valorant: object) -> None:
        puuid = account.get("puuid")
        if self._repository is None or not isinstance(puuid, str) or not puuid:
            return
        equipped = _equipped_icons_view(league, valorant)
        previous = account.get("equippedIcons", {})
        updated = {**previous, **equipped}
        if updated != previous and self._repository.save_equipped_icons(
            str(account["id"]), puuid, league=league, valorant=valorant,
        ):
            account["equippedIcons"] = updated

    def _set_account_icon(self, account_id: str, value: Any, **preferences: Any) -> None:
        account = next(
            (item for item in self.accounts if str(item.get("id", "")) == account_id),
            None,
        )
        if account is None:
            raise ValueError("That account is no longer available")
        if not account.get("owned", True):
            raise ValueError("Only owned accounts can change their icon")

        from peaks.domain.models import (
            AccountIcon,
            Game,
            normalize_account_nickname,
            parse_account_favorite_game,
        )

        nickname = (
            normalize_account_nickname(preferences["nickname"])
            if "nickname" in preferences else None
        )
        favorite_game = preferences.get("favoriteGame")
        if favorite_game is not None and (
            not isinstance(favorite_game, str) or favorite_game not in self._game_labels() | {"ask"}
        ):
            raise ValueError("Choose a supported favorite game.")

        icon = None
        if value is not None:
            if (
                not isinstance(value, Mapping)
                or set(value) != {"game", "characterId"}
                or value.get("game") not in ("VALORANT", "League of Legends")
            ):
                raise ValueError("Choose a valid character icon")
            icon = AccountIcon(Game.parse(value["game"]), value["characterId"])
        if not self.demo:
            if not self._repository:
                raise RuntimeError("Local account database is unavailable")
            # Persist before changing the snapshot so a failed write cannot
            # show a selection that disappears the next time Peaks starts.
            self._repository.set_account_icon(
                account_id, icon, **({"nickname": nickname} if nickname is not None else {}),
                **({"favorite_game": parse_account_favorite_game(favorite_game) if favorite_game else "global"}
                   if "favoriteGame" in preferences else {}),
                **({"collection_changes": preferences["accountCollections"]}
                   if "accountCollections" in preferences else {}),
            )
        if icon is None:
            account.pop("accountIcon", None)
        else:
            account["accountIcon"] = {
                "game": icon.game.label, "characterId": icon.character_id,
            }
        if nickname:
            account["nickname"] = nickname
        elif nickname is not None:
            account.pop("nickname", None)
        if favorite_game is not None:
            account["favoriteGame"] = favorite_game
        elif "favoriteGame" in preferences:
            account.pop("favoriteGame", None)

    def state(self) -> dict[str, Any]:
        visible = not self._locked
        active_account = getattr(self, "_active_account_id", None)
        if visible and not self.demo and active_account and active_account != getattr(self, "_observed_connection_id", None) and any(account.get("id") == active_account for account in self.accounts):
            observe = getattr(self._repository, "observe_profile", None)
            if callable(observe):
                now = datetime.now(UTC)
                observe(active_account, "connection", {}, now=now)
                for account in self.accounts:
                    if account.get("id") == active_account:
                        account["lastConnectedAt"] = now.timestamp() * 1000
                self._observed_connection_id = active_account
        elif not active_account and getattr(self, "_riot_client_status", {}).get("sessionState") == "signed_out":
            self._observed_connection_id = None
        visible_accounts: list[dict[str, Any]] = []
        if visible:
            for account in self.accounts:
                presented = {key: value for key, value in account.items() if key != "puuid"}
                presented.update(_account_capabilities(account))
                if not self.demo:
                    presented["id"] = self._renderer_account_id(
                        str(account.get("id", ""))
                    )
                visible_accounts.append(presented)
        current_match = (
            demo_current_match()
            if self.demo and visible and not getattr(self, "_demo_signed_out", False)
            else dict(getattr(self, "_current_match", {}))
            if visible
            else {}
        )
        if current_match:
            current_match["game"] = _game(current_match.get("game", ""))
            current_match["teams"] = _match_teams(current_match.get("teams"))
        riot_client = (
            {
                "detected": visible,
                "label": "VALORANT · Competitive" if visible else "Not detected",
                "game": "VALORANT" if visible else "",
            }
            if self.demo
            else dict(
                getattr(
                    self,
                    "_riot_client_status",
                    {"detected": False, "label": "Not detected", "game": ""},
                )
            )
            if visible
            else {"detected": False, "label": "Not detected", "game": ""}
        )
        return {
            "locked": self._locked,
            "hasPasscode": self._pin_mode != "create" or bool(self._pending_pin),
            "pinMode": self._pin_mode,
            "pinError": "",
            "accounts": visible_accounts,
            "followed": self.followed if visible else [],
            "searchHistory": self.history if visible else [],
            "currentMatch": current_match,
            "gameDetected": bool(current_match.get("game")),
            "settings": self.settings,
            "riotClient": riot_client,
            "gameLaunchPending": getattr(self, "_pending_game_launch", None) is not None,
            "gameLaunchUpdate": getattr(self, "_game_update_notice", None) if visible else None,
            "activeAccountId": (
                visible_accounts[0]["id"] if self.demo and visible_accounts and not getattr(self, "_demo_signed_out", False)
                else self._renderer_account_id(str(active_id))
                if visible and (active_id := getattr(self, "_active_account_id", None))
                and any(account.get("id") == active_id for account in self.accounts)
                else None
            ),
        }

    def _change_security_code(self, payload: Mapping[str, Any]) -> None:
        old_pin, new_pin, confirmation = (
            payload.get("oldPin"), payload.get("newPin"), payload.get("confirmPin"),
        )
        if any(not isinstance(value, str) or re.fullmatch(r"[0-9]{4}", value) is None
               for value in (old_pin, new_pin, confirmation)):
            raise ValueError("Enter four digits in each passcode field")
        if new_pin != confirmation:
            raise ValueError("The new passcodes do not match")
        if old_pin == new_pin:
            raise ValueError("Choose a different passcode")
        if self.demo:
            if old_pin != self._demo_pin:
                raise ValueError("The current passcode was not recognized")
            self._demo_pin = str(new_pin)
            return
        if not self._vault:
            raise RuntimeError("Secure vault is unavailable")
        from peaks.adapters.persistence.secret_vault import InvalidPinError

        try:
            self._vault.change_pin(str(old_pin), str(new_pin))
        except InvalidPinError:
            retry = int(self._vault.retry_after) + 1
            raise ValueError(
                f"The current passcode was not accepted. Try again in {retry} seconds."
            ) from None
        except Exception:
            raise RuntimeError("The security code could not be changed. Your vault was retained.") from None
        finally:
            # A failed atomic write can leave the vault locked. Keep the renderer
            # and API-key lifetime consistent with the actual vault state.
            if not self._vault.is_unlocked:
                self._locked = True
                self._clear_sensitive_configuration()
                self._close_riot_account_browser()
                self._close_totp_setup_service()

    def handle(self, command: str, payload: dict[str, Any]) -> Any:
        if command == "state":
            return self.state()
        if command == "activity":
            # The lock hides account data and locks secrets, but local match
            # capture continues while Peaks is running in the tray.
            self._poll_activity()
            self._poll_pending_game_launch()
            self._refresh_local_tft_history_if_due()
            self._refresh_completed_match_if_due()
            self._refresh_owned_accounts_if_due()
            self._refresh_followed_if_due()
            if not self._locked:
                self._refresh_saved_sessions_if_due()
            return self.state()
        if command == "pin":
            pin = str(payload.get("pin", ""))
            if len(pin) != 4 or not pin.isdigit():
                raise ValueError("Enter a four-digit passcode")
            if self.demo:
                if self._pin_mode == "create":
                    self._pending_pin, self._pin_mode = pin, "confirm"
                elif self._pin_mode == "confirm":
                    if pin != self._pending_pin:
                        self._pending_pin, self._pin_mode = "", "create"
                        raise ValueError("Passcodes did not match. Try again.")
                    self._demo_pin = pin
                    self._pending_pin = ""
                    self._pin_mode = "unlock"
                    self._locked = False
                else:
                    if pin != self._demo_pin:
                        raise ValueError("That passcode was not recognized")
                    self._locked = False
            elif self._pin_mode == "create":
                self._pending_pin, self._pin_mode = pin, "confirm"
            elif self._pin_mode == "confirm":
                if pin != self._pending_pin:
                    self._pending_pin, self._pin_mode = "", "create"
                    raise ValueError("Passcodes did not match. Try again.")
                if not self._vault:
                    raise RuntimeError("Secure vault is unavailable")
                self._vault.setup_pin(pin)
                self._vault.unlock(pin)
                self._pending_pin = ""
                self._pin_mode = "unlock"
                self._locked = False
            else:
                if not self._vault or not self._vault.unlock(pin):
                    raise ValueError("That passcode was not recognized")
                self._locked = False
            self._refresh_account_secret_flags()
            self._load_sensitive_configuration()
            self._next_owned_account_refresh_at = 0.0
            self._next_followed_refresh_at = 0.0
            return self.state()
        if command == "reset_application":
            return self._reset_application(payload.get("confirmation"))
        if command in {"locked_riot_status", "launch_locked_game", "close_locked_game"}:
            if not self._locked or self._pin_mode != "unlock":
                raise PermissionError("Peaks must be locked to use this action")
            if command == "locked_riot_status":
                return self._locked_riot_status()
            if command == "close_locked_game":
                return self._close_locked_game(payload)
            return self._launch_locked_game(payload)
        if command == "sign_out_riot" and (not self._locked or self._pin_mode == "unlock"):
            from peaks.adapters.riot.qr_session import GameCloseConfirmationRequired

            account_id = self._locked_account_id(payload) if self._locked else self._internal_account_id(str(payload.get("accountId", "")))
            try:
                self._sign_out_riot(account_id, close_game=payload.get("closeGame") is True)
            except GameCloseConfirmationRequired:
                return {**self.state(), "confirmationRequired": "close_game"}
            return {**self.state(), "operationNotice": "Signed out of Riot Client"}
        if self._locked:
            raise PermissionError("Unlock Peaks to continue")
        if command in {"account_activity", "account_match", "refresh_equipped_icons"}:
            account_id = self._internal_account_id(str(payload.get("accountId", "")))
            account = next((item for item in self.accounts if item.get("id") == account_id and item.get("owned", True)), None)
            if account is None:
                raise ValueError("Choose an owned account")
            if command == "refresh_equipped_icons":
                self._refresh_equipped_icons(account)
                return self.state()
            if self.demo:
                if command == "account_match":
                    return next((match for match in account.get("matches", []) if match.get("id") == payload.get("matchId")), None)
                return {"matches": account.get("matches", []), "connectionDays": [], "identities": [], "ranks": []}
            if command == "account_activity":
                observer = getattr(self._repository, "observe_profile", None)
                if callable(observer):
                    observer(account_id, "identity", {"riotId": account.get("riotId", "")})
                    for rank in account.get("ranks", []):
                        observer(account_id, "rank", rank)
                return {**self._repository.profile_activity(account_id), "matchBatchSize": MATCH_BATCH_SIZE}
            if "matchIds" in payload:
                # Only fetch reports absent from the recent state, in bounded IPC responses.
                ids = payload["matchIds"]
                if not isinstance(ids, list) or not 1 <= len(ids) <= MATCH_BATCH_SIZE or not all(
                    isinstance(item, str) and re.fullmatch(r"[A-Za-z0-9_-]{1,160}", item) for item in ids
                ):
                    raise ValueError("Choose recorded matches")
                return [_match(row) for row in self._repository.get_account_matches(account_id, ids)]
            match_id = payload.get("matchId")
            if not isinstance(match_id, str) or not re.fullmatch(r"[A-Za-z0-9_-]{1,160}", match_id):
                raise ValueError("Choose a recorded match")
            match = self._repository.get_account_match(account_id, match_id)
            return _match(match) if match is not None else None
        if command == "lock":
            self._clear_sensitive_configuration()
            self._close_riot_account_browser()
            self._close_totp_setup_service()
            if self._vault:
                self._vault.lock()
            self._locked = True
            self._observed_live_match = None
            self._post_match_refresh = None
            self._last_tft_local_snapshot = None
            self._next_tft_local_history_at = 0.0
            self._next_followed_refresh_at = 0.0
            self._followed_refresh_due_at = {}
            self._current_match = {}
            self._game_detected = False
            self._active_account_id = None
        elif command == "settings":
            self._update_settings(payload)
        elif command == "launch_favorite_game":
            active_launch_id = self._internal_account_id(str(payload["accountId"])) if "accountId" in payload else None
            notice = self._launch_favorite_game(active_account_id=active_launch_id, game=payload.get("game"))
            return {**self.state(), "operationNotice": notice}
        elif command == "change_pin":
            self._change_security_code(payload)
        elif command == "add_account":
            source = payload.get("source")
            if source == "automatic":
                self._check_connection_cancelled()
                if not self._should_add_account_in_browser():
                    return {**self.state(), "addAccountSourceRequired": True}
                source = "browser"
            if source not in (None, "browser", "local_client"):
                raise ValueError("Choose a supported Riot sign-in method")
            account = self._add_authenticated_account(source)
            result = self.state()
            result["openedAccountId"] = str(account["id"]) if self.demo else self._renderer_account_id(str(account["id"]))
            if not account.get("connected"):
                result["operationNotice"] = (
                    "Account recognized from the active Riot Client; a reusable session was "
                    "not available. Use Save reusable Riot session and complete Riot sign-in."
                )
            return result
        elif command == "open_riot_account":
            return self._open_riot_account(self._internal_account_id(str(payload.get("accountId", ""))))
        elif command == "remove_account":
            internal_id = self._internal_account_id(str(payload.get("accountId", "")))
            removed = next((account for account in self.accounts if account.get("id") == internal_id), None)
            self._remove_account(internal_id)
            if removed:
                self._dismissed_active_subject = removed.get("puuid")
                if (pending := getattr(self, "_pending_game_launch", None)) and pending.subject == removed.get("puuid"):
                    self._clear_pending_game_launch()
        elif command == "set_account_icon":
            if "icon" not in payload:
                raise ValueError("Choose a character icon or restore the automatic icon")
            self._set_account_icon(
                self._internal_account_id(str(payload.get("accountId", ""))), payload["icon"],
                **{key: payload[key] for key in ("nickname", "favoriteGame") if key in payload},
            )
        elif command == "copy_totp":
            account_id = self._internal_account_id(str(payload.get("accountId", "")))
            totp_seed: str | None = self._secrets.get(account_id, {}).get("totp")
            if self._vault:
                entry = self._vault.get_entry(account_id)
                totp_seed = getattr(entry, "totp_secret", None)
            if not totp_seed:
                raise ValueError("No authenticator secret is stored for this account")
            from peaks.adapters.riot.totp import generate_totp

            code = generate_totp(totp_seed)
            # Electron intentionally owns clipboard access; this response is a one-time value.
            return {
                "code": code,
                "clearAfter": self.settings["clipboardClearSeconds"],
                "state": self.state(),
            }
        elif command == "api_key":
            key = str(payload.get("key", "")).strip()
            if not key:
                raise ValueError("Enter an API key")
            if self._vault:
                self._vault.put("configuration:riot_api_key", key)
            else:
                self._secrets.setdefault("configuration", {})["riot_api_key"] = key
            if self._vault:
                self._load_sensitive_configuration()
            else:
                self.settings["riotApiConfigured"] = True
        elif command in {"toggle_watchlist", "toggle_follow"}:
            raw_player = payload.get("player")
            if not isinstance(raw_player, Mapping):
                raise ValueError("Choose a player to watch")
            player = self._follow_player(raw_player)
            existing = next(
                (candidate for candidate in self.followed if self._same_player(candidate, player)),
                None,
            )
            if existing:
                remove_followed = getattr(self._repository, "remove_followed", None)
                if callable(remove_followed):
                    remove_followed(str(existing.get("id", "")))
                self.followed.remove(existing)
                due = getattr(self, "_followed_refresh_due_at", None)
                if isinstance(due, dict):
                    due.pop(self._followed_identity_key(existing), None)
            else:
                add_followed = getattr(self._repository, "add_followed", None)
                if callable(add_followed):
                    add_followed(self._followed_domain(player))
                self.followed.append(player)
                due = getattr(self, "_followed_refresh_due_at", None)
                if isinstance(due, dict):
                    due[self._followed_identity_key(player)] = (
                        monotonic() + FOLLOWED_REFRESH_INTERVAL_SECONDS
                    )
            result = self.state()
            result["operationNotice"] = (
                "Removed from Watchlist" if existing else "Added to Watchlist"
            )
            return result
        elif command == "import_session":
            force_sign_in = payload.get("forceSignIn", False)
            if not isinstance(force_sign_in, bool):
                raise ValueError("Riot sign-in refresh option is invalid")
            self._import_riot_session(
                self._internal_account_id(str(payload.get("accountId", ""))),
                force_sign_in=force_sign_in,
            )
            self._next_owned_account_refresh_at = 0.0
            self._next_followed_refresh_at = 0.0
            self._followed_refresh_due_at = {}
            result = self.state()
            result["openedAccountId"] = str(payload.get("accountId", ""))
            return result
        elif command in {"connect_riot_client", "connect_riot_qr_image"}:
            account_id = self._internal_account_id(str(payload.get("accountId", "")))
            account = next((item for item in self.accounts if item.get("id") == account_id), {})
            pending = getattr(self, "_pending_game_launch", None)
            if pending and account.get("puuid") != pending.subject:
                self._clear_pending_game_launch()
            self._connect_riot_client(
                account_id,
                payload.get("qrCaptures"),
                payload.get("qrCaptureState"),
            )
            self._next_owned_account_refresh_at = 0.0
            self._next_followed_refresh_at = 0.0
            self._followed_refresh_due_at = {}
            notice = (
                "Pasted Riot QR connected to the selected identity"
                if command == "connect_riot_qr_image"
                else "Riot Client connected to the selected identity"
            )
            launch_requested = self.settings.get("autoLaunchFavoriteGame") is True
            ask_for_game = account.get("favoriteGame") == "ask" or self.settings.get("gameLaunchMode") == "ask"
            launch_game: object = None
            warning = None
            if ask_for_game:
                # The renderer asked which game to start before this sign-in;
                # no game (the chooser was dismissed) means no launch.
                chosen = payload.get("game")
                launch_requested = isinstance(chosen, str) and chosen in self._game_labels()
                launch_game = chosen if launch_requested else None
            if launch_requested:
                try:
                    launch_notice = self._launch_favorite_game(
                        after_qr_account_id=account_id, game=launch_game,
                    )
                    if launch_notice:
                        notice += " · " + launch_notice
                except Exception as exc:
                    # A launcher failure must not turn an approved sign-in into
                    # a failed connection or cause a second QR approval.
                    if not self._is_connection_cancelled():
                        self._logger.warning("bridge.game.auto_launch_failed error_type=%s", type(exc).__name__)
                        warning = (
                            "Riot account connected, but your favorite game could not be launched. Try the launch button."
                        )
            return {
                **self.state(), "openedAccountId": str(payload.get("accountId", "")), "operationNotice": notice,
                **({"operationWarning": warning} if warning else {}),
            }
        elif command == "enable_riot_mfa":
            return self._enable_riot_mfa(
                self._internal_account_id(str(payload.get("accountId", ""))),
                use_browser=payload.get("useBrowser") is True,
            )
        elif command == "prepare_totp_setup":
            internal_account_id = self._internal_account_id(
                str(payload.get("accountId", ""))
            )
            proposal = self._prepare_riot_mobile_totp(internal_account_id)
            proposal["accountId"] = (
                internal_account_id
                if self.demo
                else self._renderer_account_id(internal_account_id)
            )
            return proposal
        elif command == "confirm_totp_setup":
            return self._confirm_riot_mobile_totp(
                account_id=self._internal_account_id(
                    str(payload.get("accountId", ""))
                ),
                confirmation_id=str(payload.get("confirmationId", "")),
            )
        elif command == "cancel_totp_setup":
            self._cancel_riot_mobile_totp(str(payload.get("confirmationId", "")))
        elif command == "scan_qr":
            raise RuntimeError(
                "QR scanning is not available in this desktop shell yet; "
                "use Import current Riot session"
            )
        elif command == "refresh":
            priority_match_id = payload.get("priorityMatchId")
            if priority_match_id is not None and (
                not isinstance(priority_match_id, str)
                or not re.fullmatch(r"[A-Za-z0-9_-]{1,128}", priority_match_id)
                or not payload.get("accountId")
            ):
                raise ValueError("Choose an owned account and a valid match to refresh")
            self._refresh_owned_accounts(
                account_id=self._internal_account_id(
                    str(payload.get("accountId", ""))
                ),
                priority_match_id=priority_match_id,
                fail_if_unavailable=payload.get("background") is not True,
            )
        return self.state()

    def search(self, payload: dict[str, Any]) -> list[dict[str, Any]]:
        if getattr(self, "_locked", True):
            raise PermissionError("Unlock Peaks to continue")
        query = str(payload.get("query", ""))
        region = str(payload.get("region", ""))
        game = str(payload.get("game", "all"))
        self.history = [query] + [item for item in self.history if item.lower() != query.lower()]
        if self.demo:
            return [
                {**self._player(item), "game": game} for item in search_demo(query, region, game)
            ]
        search = getattr(self._get_riot_search_service(), "search_player", None)
        if not callable(search):
            return []
        repository = getattr(self, "_repository", None)
        remember = getattr(repository, "remember_player_profile", None)
        try:
            rows = search(query, region=region, game=game)
        except Exception:
            cached = getattr(repository, "cached_player_profile", None)
            previous = cached(query) if callable(cached) else None
            if previous is not None:
                return [{**previous, "lastUpdated": "Saved history"}]
            raise
        result = []
        for item in rows:
            if isinstance(item, dict):
                normalized = self._player(item)
                normalized["matches"] = [_match(match) for match in normalized.get("matches", [])]
                result.append(remember(normalized) if callable(remember) else normalized)
        return result


def _bridge_response_line(response: Mapping[str, Any]) -> str:
    """Serialize one IPC response using only code-page-safe ASCII bytes.

    JSON escapes round-trip Unicode exactly, while avoiding crashes when a
    Windows development shell starts with a legacy console encoding such as
    CP-1252. Electron decodes the JSON escape back to the original text.
    """

    return json.dumps(response, ensure_ascii=True)


def _configure_bridge_stdio() -> None:
    """Use UTF-8 for Node/Python pipes even in a frozen Windows runtime."""

    for stream in (sys.stdin, sys.stdout, sys.stderr):
        reconfigure = getattr(stream, "reconfigure", None)
        if callable(reconfigure):
            reconfigure(encoding="utf-8", errors="strict")


_DIAGNOSTIC_BRIDGE_COMMANDS = frozenset(
    {
        "activity",
        "account_activity",
        "account_match",
        "add_account",
        "cancel_connection",
        "close_locked_game",
        "api_key",
        "copy_totp",
        "cancel_totp_setup",
        "change_pin",
        "confirm_totp_setup",
        "connect_riot_client",
        "connect_riot_qr_image",
        "enable_riot_mfa",
        "import_session",
        "launch_favorite_game",
        "launch_locked_game",
        "lock",
        "locked_riot_status",
        "open_riot_account",
        "pin",
        "prepare_totp_setup",
        "refresh",
        "refresh_equipped_icons",
        "remove_account",
        "set_account_icon",
        "sign_out_riot",
        "reset_application",
        "scan_qr",
        "search",
        "settings",
        "state",
        "toggle_follow",
        "toggle_watchlist",
    }
)
_CONNECTION_COMMANDS = frozenset(
    {"add_account", "import_session", "connect_riot_client", "connect_riot_qr_image", "enable_riot_mfa"}
)
_COMMANDS_DURING_SESSION_IMPORT = frozenset({"activity", "copy_totp", "lock", "state"})
# The connection worker reads these when sign-in completes, so changing them
# mid-connection decides whether the favorite game launches afterwards.
_SETTINGS_DURING_CONNECTION = frozenset({"autoLaunchFavoriteGame", "favoriteGame", "gameLaunchMode"})


def _allowed_during_connection(command: str, request: object, active_command: str) -> bool:
    if active_command == "enable_riot_mfa":
        # Enrollment and encrypted seed persistence must finish together.
        return command in {"copy_totp", "state"}
    if command in (_COMMANDS_DURING_SESSION_IMPORT if active_command == "import_session" else {"copy_totp", "lock", "state"}):
        return True
    if command != "settings" or not isinstance(request, Mapping):
        return False
    payload = request.get("payload")
    return isinstance(payload, Mapping) and bool(payload) and set(payload) <= _SETTINGS_DURING_CONNECTION


def _bridge_request_command(request: object) -> str:
    if not isinstance(request, Mapping):
        return ""
    return str(request.get("command", ""))


def _execute_bridge_request(bridge: Bridge, request: object) -> dict[str, Any]:
    command = _bridge_request_command(request)
    diagnostic_command = command if command in _DIAGNOSTIC_BRIDGE_COMMANDS else "unknown"
    request_id = request.get("id") if isinstance(request, Mapping) else None
    try:
        if not isinstance(request, Mapping):
            raise TypeError("Bridge requests must be JSON objects")
        LOGGER.info("bridge.command.start command=%s", diagnostic_command)
        payload = request.get("payload") or {}
        result = bridge.search(payload) if command == "search" else bridge.handle(command, payload)
        LOGGER.info("bridge.command.complete command=%s", diagnostic_command)
        return {"id": request_id, "result": result}
    except Exception as exc:
        LOGGER.warning(
            "bridge.command.failed command=%s error_type=%s",
            diagnostic_command,
            type(exc).__name__,
        )
        return {"id": request_id, "error": str(exc) or type(exc).__name__, "errorType": failure_type(exc)}


class _BridgeRequestDispatcher:
    """Run account connections without blocking cancellation or TOTP copy."""

    def __init__(
        self,
        bridge: Bridge,
        write_response: Callable[[Mapping[str, Any]], None] | None = None,
    ) -> None:
        self._bridge = bridge
        self._write_response = write_response or self._write_stdout
        self._output_lock = threading.Lock()
        self._state_lock = threading.Lock()
        self._session_import_active = False
        self._active_connection_command = ""
        self._connection_cancel_event: threading.Event | None = None
        self._workers: set[threading.Thread] = set()

    @staticmethod
    def _write_stdout(response: Mapping[str, Any]) -> None:
        print(_bridge_response_line(response), flush=True)

    def _write(self, response: Mapping[str, Any]) -> None:
        with self._output_lock:
            self._write_response(response)

    def write_protocol_error(self, error: Exception) -> None:
        self._write({"id": None, "error": str(error) or type(error).__name__})

    def _run_session_import(self, request: object, cancel_event: threading.Event) -> None:
        response = None
        try:
            response = _execute_bridge_request(self._bridge, request)
            if cancel_event.is_set() and _bridge_request_command(request) != "enable_riot_mfa":
                response = {"id": response["id"], "error": "Connection cancelled", "errorType": "CancelledError"}
        finally:
            worker = threading.current_thread()
            with self._state_lock:
                self._session_import_active = False
                self._active_connection_command = ""
                self._bridge._session_import_in_progress = False
                self._connection_cancel_event = None
                self._bridge._connection_cancel_event = None
                try:
                    if response is not None:
                        self._write(response)
                finally:
                    self._workers.discard(worker)

    def dispatch(self, request: object) -> None:
        command = _bridge_request_command(request)
        request_id = request.get("id") if isinstance(request, Mapping) else None
        if command == "cancel_connection":
            with self._state_lock:
                event = self._connection_cancel_event
                if event is not None:
                    event.set()
            self._write({"id": request_id, "result": {"cancelled": event is not None}})
            return

        if command in _CONNECTION_COMMANDS:
            with self._state_lock:
                if self._session_import_active:
                    self._write(
                        {
                            "id": request_id,
                            "error": "An account connection is already in progress",
                            "errorType": "OperationInProgress",
                        }
                    )
                    return
                cancel_event = threading.Event()
                self._session_import_active = True
                self._active_connection_command = command
                self._bridge._session_import_in_progress = True
                self._connection_cancel_event = cancel_event
                self._bridge._connection_cancel_event = cancel_event
                worker = threading.Thread(
                    target=self._run_session_import,
                    args=(request, cancel_event),
                    daemon=True,
                    name="peaks-account-connection",
                )
                self._workers.add(worker)
            worker.start()
            return

        with self._state_lock:
            import_active = self._session_import_active
            active_command = self._active_connection_command
        if import_active and not _allowed_during_connection(command, request, active_command):
            self._write(
                {
                    "id": request_id,
                    "error": "Finish or close the temporary Riot sign-in before this action",
                    "errorType": "OperationInProgress",
                }
            )
            return
        self._write(_execute_bridge_request(self._bridge, request))

    def wait_for_workers(self, timeout: float = 1.0) -> None:
        with self._state_lock:
            workers = tuple(self._workers)
        for worker in workers:
            worker.join(timeout=timeout)


def main() -> int:
    _configure_bridge_stdio()
    # Both desktop shells use this entry point. Refuse before any service
    # creation (including diagnostics, database recovery or profile access).
    refusal = bridge_startup_exit()
    if refusal is not None:
        return refusal
    bridge = Bridge()
    dispatcher = _BridgeRequestDispatcher(bridge)
    try:
        for line in sys.stdin:
            try:
                request = json.loads(line)
            except Exception as exc:
                LOGGER.warning(
                    "bridge.command.failed command=unknown error_type=%s",
                    type(exc).__name__,
                )
                dispatcher.write_protocol_error(exc)
                continue
            dispatcher.dispatch(request)
    finally:
        bridge._close_riot_account_browser()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

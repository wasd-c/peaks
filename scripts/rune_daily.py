"""Independent Windows workspace. Only the first launch reads an older profile."""

from __future__ import annotations

import ctypes
import logging
import os
import sqlite3
import sys
import tempfile
import threading
import uuid
from collections import deque
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from dataclasses import dataclass
from pathlib import Path
from time import monotonic

import psutil
from platformdirs import user_data_path

from peaks.adapters.persistence import Database, SecretVault
from peaks.adapters.persistence.secret_vault import (
    KeyringPepperProvider,
    WindowsDpapiPepperProvider,
)
from peaks.bridge import _game, _has_final_tft_placement, _history_match_id, _match, _match_teams
from peaks.profile_lease import LeaseResult, acquire_windows_profile_lease
from scripts.run_rune_dev import Workspace, configure_browser
from scripts.run_rune_dev_vault import copy_profile, require, run_reader
from scripts.rune_clipboard import CodeClipboard
from scripts.rune_desktop import FLAGS, Desktop, signal_existing
from scripts.rune_optimization import FILE_ERRORS, Optimization

BANNER = b"PEAKS_RUNE_DAILY_V01\n"
DB = "peaks.sqlite3"
VAULT = "vault.json"
NEW = "awaiting-first-pin"
FRESH = "rune-keyring"
LOCK_ACTIONS = {"launch_locked_game", "close_locked_game", "sign_out_riot"}
FRESH_ACTIVITY_SECONDS = 8


@dataclass(frozen=True)
class LockedTarget:
    """Keep the renderer account handle on the supervisor side of the lock screen."""

    account: str | None
    running: tuple[str, ...]
    session: str
    token: str


class StreamerProfileError(Exception):
    pass


def cache_league_icon(folder: Path, number: int):
    """Only public, bounded profile artwork. Never fetch a URL supplied by a profile."""
    import requests

    if type(number) is not int or not 0 <= number <= 99999:
        return
    base = "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/profile-icons"
    temp = folder / f"{number}.{uuid.uuid4().hex}.tmp"
    try:
        with requests.get(
            f"{base}/{number}.jpg", stream=True, allow_redirects=False, timeout=(3, 5)
        ) as response:
            if response.status_code != 200:
                return
            data = bytearray()
            for chunk in response.iter_content(16384):
                data.extend(chunk)
                if len(data) > 524288:
                    return
        if not data.startswith((b"\xff\xd8\xff", b"\x89PNG\r\n\x1a\n")):
            return
        folder.mkdir(exist_ok=True)
        temp.write_bytes(data)
        temp.replace(folder / f"{number}.jpg")
    except (requests.RequestException, OSError):
        pass
    finally:
        temp.unlink(missing_ok=True)


def private_view(result):
    """Replace account and roster identity before serializing any daily IPC response."""
    from copy import deepcopy

    def mask(value):
        if isinstance(value, list):
            for child in value:
                mask(child)
        if not isinstance(value, dict):
            return
        for key in (
            "dailyName",
            "accountCollections",
            "name",
            "riotId",
            "puuid",
            "summonerName",
            "playerName",
            "nickname",
            "gameName",
            "tagLine",
            "identity",
            "accountIcon",
            "equippedIcons",
            "autoPortrait",
            "lastConnectedAt",
            "operationNotice",
        ):
            value.pop(key, None)
        for child in value.values():
            mask(child)

    result = deepcopy(result)
    mask(result)
    if isinstance(result, dict):
        if "identities" in result:
            result["identities"] = []
        if "locked" in result:
            result["searchHistory"] = []
            result["followed"] = []
            result["dailyAliases"] = True
            for index, row in enumerate(result.get("accounts", []), 1):
                row["nickname"] = f"Joueur {index}"
            result["riotClient"] = {
                k: v
                for k, v in result.get("riotClient", {}).items()
                if k in ("detected", "sessionState", "runningGames", "game")
            }
    return result


def history_labels(record):
    """Resolve legacy IDs at presentation time without rewriting saved records."""
    from scripts.rune_discord import DATA

    if not isinstance(record, dict) or "game" not in record:
        return record
    row = dict(record)
    mode = str(row.get("mode") or "")
    game = row["game"]
    if game == "VALORANT":
        raw = str(row.get("map") or "")
        key = raw.strip().lower().replace("\\", "/").rstrip("/")
        info = DATA["mapLookup"].get(key) or DATA["mapLookup"].get(
            key.split("/")[-1].replace("_", " ")
        )
        if info:
            row["map"] = info["name"]
        modes = {
            **DATA["modeLookup"],
            "abilitydraftarena": "Gauntlet: Glitched",
            "fortcollins": "Retake",
            "gungame": "Escalation",
        }
        row["mode"] = modes.get(mode.casefold(), mode)
    elif game == "Teamfight Tactics":
        row["mode"] = {
            **DATA["TFT_QUEUE_MODES"],
            "6080": "Choncc's Treasure",
            "1230": "Choncc's Treasure",
        }.get(mode, mode)
    elif game == "League of Legends":
        row["mode"] = {
            **DATA["LEAGUE_QUEUE_MODES"],
            "1750": "Arena 3x6",
            "3100": "Custom Blind Pick",
            "3140": "Practice Tool",
            "3220": "ARAM",
        }.get(mode, mode)
        if row.get("map"):
            row["map"] = DATA["leagueMapLookup"].get(str(row["map"]).casefold(), row["map"])
    return row


def roster_view(match):
    match = history_labels(match)
    if not isinstance(match, dict) or not isinstance(match.get("teams"), list):
        return match

    def visible(p):
        if not isinstance(p, dict):
            return p
        label = p.get("riotId") or p.get("name") or p.get("summonerName")
        if p.get("hidden") or not isinstance(label, str) or len(label) > 72:
            label = None
        return {**p, "dailyName": label}

    return {
        **match,
        "teams": [
            {**t, "players": [visible(p) for p in t["players"]]}
            if isinstance(t, dict) and isinstance(t.get("players"), list)
            else t
            for t in match["teams"]
        ],
    }


def recent_matches(profile, limit):
    games = {"VALORANT": 0, "League of Legends": 0, "Teamfight Tactics": 0}

    def when(m):
        timestamp = m.get("playedAtTimestamp")
        return timestamp if type(timestamp) in (int, float) else 0

    matches = [m for m in profile.get("matches") or () if isinstance(m, dict)]
    for match in sorted(matches, key=when, reverse=True):
        game = match.get("game")
        if isinstance(game, str) and games.get(game, limit) < limit:
            games[game] += 1
            yield match


class DailyWorkspace(Workspace):
    """Reuse the native reader, account jobs and existing Bridge vault operations."""

    def _open_services(self, *, recover_reset=True):
        self._repository, self._vault = self.repository, self.vault
        self._pin_mode = "unlock" if self.vault.has_pin else "create"
        self._load_database()

    def __init__(self, repository, vault, *, installed=False, login=False):
        self.desktop = Desktop(vault.path.parent, installed=installed, login=login)
        self.optimization = Optimization(repository, vault.path.parent / "Backups" / "VALORANT")
        self.pending_review = None
        self.reviewed = deque(maxlen=128)
        self._recent_live = deque(maxlen=32)
        self._completed_live = deque(maxlen=32)
        self._last_exited_match = None
        self._resume_until = 0.0
        self._review_candidate = None
        self.profile_rows = {}
        self.shortcut_tokens = {}
        self.live_token = None
        self._previous_activity = None
        self._detected_identity = None
        self._last_fresh_at = 0.0
        self._live_order = None
        self._live_generation = 0
        self.last_results = []
        # The snapshot reader only accepts provisioned vaults. A fresh daily
        # profile is allowed only with an empty database and explicit marker.
        self.icon_dir = vault.path.parent / "profile-icons"
        self.icon_workers = ThreadPoolExecutor(max_workers=2)
        self.icon_attempts = {}
        self.clipboard = None
        self.serial = threading.RLock()
        self.lock_preview = None
        self.lock_target = None
        self.lock_task = None
        self.lock_notice = None
        self.lock_confirmation = None
        self.tracking = False
        self.rotating = False
        self.confirmed = False
        self.deadline = 0.0
        super().__init__(repository, vault)
        if not vault.has_pin:
            require(not self.accounts and (vault.path.parent / NEW).is_file())

    def state(self):
        state = super().state()
        state["desktop"] = self.desktop.snapshot()
        if not self._locked:
            for row in state.get("accounts", []):
                number = (row.get("equippedIcons") or {}).get("league")
                if type(number) is not int or not 0 <= number <= 99999:
                    continue
                if (self.icon_dir / f"{number}.jpg").is_file():
                    row["leagueIconReady"] = True
                elif monotonic() >= self.icon_attempts.get(number, 0):
                    self.icon_attempts[number] = monotonic() + 120
                    self.icon_workers.submit(cache_league_icon, self.icon_dir, number)
        if self.rotating and self.confirmed:
            state["devStatus"] = "current_pin"
        return state

    @staticmethod
    def _activity_identity(match):
        if not match:
            return None
        return (match.get("accountId"), _game(match.get("game", "")),
                match.get("id"), match.get("phase"))

    def _poll_activity(self):
        self._previous_activity = self._current_match
        try:
            super()._poll_activity()
        finally:
            # Publish the transition before the worker fetches history. The
            # cached UI frame may belong to a different match or Riot session.
            identity = self._activity_identity(self._current_match)
            if self._locked and self._detected_identity != identity:
                # The preview omits the match ID, so invalidate the entire
                # cache before any slow post-match work begins.
                self.lock_preview = None
            self._detected_identity = identity
            self._previous_activity = None

    def _mark_activity_stale(self):
        # The base bridge deliberately keeps the last board on a failed probe.
        # Keep observation for eventual history ingestion, but put a hard upper
        # bound on how long those names and scores may stay on screen.
        self._resume_until = 0.0
        owner = self._active_account_id
        if (
            not owner
            or owner != self._last_verified_riot_account_id
            or self._current_match.get("accountId") != self._renderer_account_id(owner)
            or monotonic() - self._last_fresh_at >= FRESH_ACTIVITY_SECONDS
        ):
            self._current_match = {}
            return
        super()._mark_activity_stale()

    def _history_record(self, owner, game, match_id):
        """Check the exact account and region, including records beyond the loaded page."""
        account = self._owned_account_by_id(owner)
        if not account or not match_id:
            return None
        match = next((
            row for row in account.get("matches", ())
            if _game(row.get("game", "")) == game
            and _history_match_id(game, str(row.get("id", "")), account.get("region")) == match_id
        ), None)
        if not match or match.get("enrichmentPending"):
            saved = self.repository.get_account_match(owner, match_id)
            if saved:
                match = _match(saved)
        return match if match and _game(match.get("game", "")) == game else None

    def _final_record(self, owner, game, match_id):
        match = self._history_record(owner, game, match_id)
        if not match or match.get("enrichmentPending"):
            return None
        if game == "Teamfight Tactics":
            return match if _has_final_tft_placement(match) else None
        if match.get("result") in ("Win", "Defeat", "Draw") or (
            match.get("freeForAll") and match.get("teams")
        ):
            return match
        return None

    def _observe_match_transition(self, account_id):
        current = self._current_match
        owner = self._active_account_id
        resume_until, self._resume_until = self._resume_until, 0.0
        if current and (
            not account_id or owner != account_id
            or current.get("accountId") not in (None, self._renderer_account_id(account_id))
        ):
            # A local game client and the launcher may briefly refer to
            # different accounts while switching. Never reattribute a roster.
            self._current_match = {}
            self._review_candidate = self.pending_review = None
            return
        game = _game(current.get("game", ""))
        account = self._owned_account_by_id(account_id) or {}
        match_id = _history_match_id(game, str(current.get("id") or ""), account.get("region"))
        token = (account_id, game, match_id)
        if token in self._recent_live and token != self._recent_live[-1]:
            # An out-of-order provider reply cannot replace a newer match or
            # trigger its end transition. Do not copy the older roster.
            self._current_match = self._previous_activity or {}
            self._mark_activity_stale()
            return
        if current.get("completed") and match_id and token not in self._completed_live:
            self._completed_live.append(token)
        ended = current.get("completed") or (
            match_id and current.get("phase", "live") in ("live", "pregame")
            and (token in self._completed_live or token in self.reviewed
                 or self._history_record(*token) is not None)
        )
        if ended:
            # Riot can leave the core-game endpoint pointing at the last
            # completed match. Even an unscored row is historical. A recap
            # separately requires a complete result for this owner and ID.
            current = self._current_match = {}
        if current.get("isStale"):
            self._mark_activity_stale()
            return
        if current.get("phase") in ("pregame", "live") and token == self._last_exited_match:
            # The core-game endpoint can lag behind a confirmed lobby/idle
            # transition. A single late reply must not replace the lobby or
            # disarm the pending result. Allow a genuine reconnect if the
            # same live match is independently confirmed on the next poll.
            now = monotonic()
            if current.get("phase") != "live" or now >= resume_until:
                if current.get("phase") == "live":
                    self._resume_until = now + FRESH_ACTIVITY_SECONDS
                self._current_match = {}
                return
            self._last_exited_match = None
        if not ended and self._should_hold_activity(self._previous_activity, current):
            if current:
                self._current_match = {**self._previous_activity, "isStale": True}
            # A confirmed empty state is visible immediately. Wait one sample
            # before refreshing history in case it was a brief dropped frame.
            return
        if current:
            self._last_fresh_at = monotonic()
        prior_refresh = self._post_match_refresh
        super()._observe_match_transition(account_id)
        pending = self._post_match_refresh
        if pending and pending is not prior_refresh:
            completed = (pending["account_id"], pending["game"], pending["match_id"])
            self._last_exited_match = completed
            if (
                not self._locked and self._review_candidate == completed
                and completed not in self.reviewed
            ):
                self.pending_review = (*completed, pending["expires_at"] + 60)
            self._review_candidate = None
        if current.get("phase") in ("live", "pregame", "readycheck"):
            # Never interrupt a new game with a delayed popup from the last one.
            self.pending_review = None
            if match_id and current.get("phase") in ("live", "pregame") and token not in self._recent_live:
                # Agent select can arrive before a late sample of the last game.
                self._recent_live.append(token)
            if match_id and current.get("phase") == "live" and not self._locked:
                self._review_candidate = token

    def _should_hold_activity(self, previous, current):
        if (
            not previous or self._locked or not self._active_account_id
            or self._active_account_id != self._last_verified_riot_account_id
            or previous.get("accountId") != self._renderer_account_id(self._active_account_id)
            or previous.get("isStale") or previous.get("completed")
            or previous.get("phase") != "live" or not previous.get("teams")
            or monotonic() - self._last_fresh_at >= FRESH_ACTIVITY_SECONDS
        ):
            return False
        if not current:
            return True
        return (
            current.get("phase") == "live" and current.get("id")
            and previous.get("id") == current["id"]
            and current.get("game") == previous.get("game")
            and current.get("accountId") == previous.get("accountId")
            and not any(team.get("players") for team in current.get("teams") or ())
        )

    def _tag_live_roster(self, result):
        # A display ordinal is only meaningful for one ordering of one
        # roster. Send a generation number, never a provider identity.
        match = result.get("currentMatch") or {}
        owner = result.get("activeAccountId")
        if not owner or match.get("accountId") != owner or not match.get("game"):
            self._live_order = None
            return
        order = (
            owner, match["game"], match.get("id"), match.get("phase"),
            result.get("settings", {}).get("streamerMode"),
            tuple(tuple(
                (player.get("self"), player.get("hidden"),
                 None if player.get("hidden") else player.get("riotId") or player.get("name"))
                for player in team.get("players", ())
            ) for team in match.get("teams", ())),
        )
        if self._live_order != order:
            self._live_order = order
            self._live_generation += 1
        result["liveRosterGeneration"] = self._live_generation

    def _review(self, result):
        if not self.pending_review or result.get("devStatus") in {"busy", "detecting"}:
            return
        owner, game, match_id, deadline = self.pending_review
        token = (owner, game, match_id)
        if (
            monotonic() > deadline or token in self.reviewed
            or (self._active_account_id and owner != self._active_account_id)
            or result.get("riotClient", {}).get("sessionState") == "signed_out"
        ):
            self.pending_review = None
            return
        current = result.get("currentMatch") or {}
        if current.get("isStale") or current.get("phase") in ("live", "pregame", "readycheck"):
            return
        if not self._active_account_id:
            return
        match = self._final_record(*token)
        if not match or sum(
            p.get("self") is True and not p.get("hidden")
            for t in match.get("teams", [])
            for p in (t.get("players") or [])
        ) != 1:
            return
        result["dailyReview"] = match
        self.pending_review = None
        self.reviewed.append(token)

    def _cancel_change(self):
        self.rotating = self.confirmed = False
        self._pending_pin = ""
        self._pin_mode = "unlock" if self.vault.has_pin else "create"

    def _pin(self, payload):
        require(self._locked and set(payload) == {"pin"})
        pin = payload["pin"]
        if not isinstance(pin, str) or not pin.isascii() or not pin.isdigit() or len(pin) != 4:
            raise ValueError
        if self.rotating and monotonic() >= self.deadline:
            self._cancel_change()
            raise ValueError
        if self.rotating and self.confirmed:
            new = self._pending_pin
            self._cancel_change()
            try:
                self._change_security_code({"oldPin": pin, "newPin": new, "confirmPin": new})
                require(self.vault.is_unlocked)
                self._locked = False
                self._refresh_account_secret_flags()
                self._load_sensitive_configuration()
                return self.state()
            except Exception:
                self.vault.lock()
                self._locked = True
                raise
        if self.rotating and self._pin_mode == "confirm":
            if self._pending_pin != pin:
                self._pending_pin, self._pin_mode = "", "create"
                raise ValueError
            self._pin_mode, self.confirmed = "unlock", True
            return self.state()
        state = self.handle("pin", payload)
        if not self._locked:
            (self.vault.path.parent / NEW).unlink(missing_ok=True)
        return state

    def read(self, command, payload):
        diagnostics = self.desktop.diagnostics
        if not diagnostics.enabled:
            return self._read(command, payload)
        start = monotonic()
        ok = False
        try:
            result = self._read(command, payload)
            ok = not isinstance(result, dict) or result.get("devStatus") != "failed"
            return result
        finally:
            diagnostics.record(command, ok, monotonic() - start)

    def _read(self, command, payload):
        with self.serial:
            if command in ("lock", "change_pin"):
                self.optimization.clear()
                self.lock_confirmation = None
                self.shortcut_tokens.clear()
                self.live_token = None
                self._resume_until = 0.0
                self._live_order = None
                self._last_fresh_at = 0.0
                self.profile_rows.clear()
                self.desktop.presence.observe({"locked": True}, False)
                self.last_results = []
                self.pending_review = None
                self._review_candidate = None
            private = self.settings.get("streamerMode") is True
            try:
                if private and command in (
                    "connect_riot_qr_image",
                    "enable_riot_mfa",
                    "copy_totp",
                    "remove_account",
                    "open_riot_account",
                    "set_account_icon",
                    "toggle_follow",
                    "search",
                ):
                    raise PermissionError
                result = self._dispatch(command, payload)
            except (ValueError, OSError, PermissionError):
                if command not in (
                    "api_key",
                    "settings",
                    "toggle_follow",
                    "remove_account",
                    "open_riot_account",
                ):
                    raise
                if self._locked:
                    raise
                result = {**self.state(), "devStatus": "failed"}
            if isinstance(result, dict) and "locked" in result:
                # The UI also polls while a slow detector or a history refresh
                # is still on the worker. Its cached frame must expire too.
                visible = result.get("currentMatch") or {}
                if visible and not self.demo:
                    remaining = int(1000 * (self._last_fresh_at + FRESH_ACTIVITY_SECONDS - monotonic()))
                    if (
                        not result.get("activeAccountId")
                        or visible.get("accountId") != result["activeAccountId"]
                        or visible.get("completed")
                        or (self.work and self._activity_identity(visible) != self._detected_identity)
                        or remaining <= 0
                    ):
                        result = {**result, "currentMatch": {}, "gameDetected": False}
                    else:
                        # The native snapshot may remain on another screen for
                        # minutes. Re-reading a cached result never renews it.
                        result = {**result, "liveFreshForMs": remaining}
                if command == "activity" and not result["locked"] and not self.work and not result.get("devStatus"):
                    self._review(result)
                if not self.work or result["locked"]:
                    self.desktop.observe(result)
            if (
                command == "account_activity"
                and isinstance(result, dict)
                and isinstance(result.get("matches"), list)
            ):
                result = {**result, "matches": [history_labels(m) for m in result["matches"]]}
            if private and command == "account_match":
                result = (
                    [history_labels(m) for m in result]
                    if isinstance(result, list)
                    else history_labels(result)
                )
            if isinstance(result, dict):
                for key in ("currentMatch", "dailyReview"):
                    if result.get(key):
                        result = {**result, key: history_labels(result[key])}
                if result.get("locked") is False:
                    result = dict(result)
                    self._tag_live_roster(result)
            if self.settings.get("streamerMode") is True:
                self.shortcut_tokens.clear()
                return private_view(result)
            if self._locked:
                return result
            if command == "account_match":
                return (
                    [roster_view(m) for m in result]
                    if isinstance(result, list)
                    else roster_view(result)
                )
            if command == "search":
                self.profile_rows.clear()
                return [
                    {**p, "matches": [roster_view(m) for m in recent_matches(p, 20)]}
                    for p in result
                ]
            if isinstance(result, dict) and result.get("locked") is False:
                result = dict(result)
                self._shortcuts(result)
                current = result.get("currentMatch") or {}
                if command == "activity" and not self.work and not current.get("isStale"):
                    if (
                        current.get("phase") == "live"
                        and current.get("id")
                        and current.get("accountId")
                        and current["accountId"] == result.get("activeAccountId")
                    ):
                        token = (current["accountId"], current.get("game"), current["id"])
                        if token != self.live_token and current.get("teams"):
                            self.live_token = token
                            result["dailyOpenLive"] = True
                    # A dropped sample or lobby between two frames of the same
                    # game must not steal navigation after the player left Live.
                    elif result.get("riotClient", {}).get("sessionState") == "signed_out":
                        self.live_token = None
                for key in ("currentMatch", "dailyReview"):
                    if result.get(key):
                        result[key] = roster_view(result[key])
                if result.get("followed") and not self.work:
                    result["followed"] = [self._saved_profile(p) for p in result["followed"]]
            return result

    def _shortcuts(self, result):
        candidates = [
            (i, a)
            for i, a in enumerate(a for a in result["accounts"] if a.get("owned", True))
            if a.get("canConnectQr") is True and a.get("riotId") and a.get("id")
        ]
        candidates.sort(key=lambda pair: pair[1].get("lastConnectedAt") or 0, reverse=True)
        self.shortcut_tokens = {
            a["id"]: self.shortcut_tokens.get(a["id"]) or uuid.uuid4().hex
            for _, a in candidates[:3]
        }
        result["dailyShortcuts"] = [
            {
                "index": i,
                "token": self.shortcut_tokens[a["id"]],
                "label": a.get("nickname") or a["riotId"],
            }
            for i, a in candidates[:3]
        ]

    def _saved_profile(self, player):
        label = player.get("riotId")
        if not label:
            return player
        if label not in self.profile_rows:
            if len(self.profile_rows) >= 100:
                self.profile_rows.clear()
            profile = self.repository.cached_player_profile(label) or {}
            # Only include fields used by the compact summary, never another full roster.
            self.profile_rows[label] = [
                {
                    k: m[k]
                    for k in (
                        "game",
                        "result",
                        "mode",
                        "map",
                        "score",
                        "delta",
                        "playedAtTimestamp",
                        "durationSeconds",
                    )
                    if k in m
                }
                for m in map(history_labels, recent_matches(profile, 5))
            ]
        return {**player, "matches": self.profile_rows[label]}

    def _lock_preview(self):
        session = self._riot_client_status.get("sessionState")
        if session not in ("active", "signed_out"):
            session = "unavailable"
        account = self._owned_account_by_id(self._active_account_id) if session == "active" else None
        handle = self._renderer_account_id(account["id"]) if account else None
        try:
            running = tuple(g for g in self._locked_running_games() if g in self._game_labels())
        except Exception:
            # A failed process inventory is not proof that it is safe to
            # launch or close anything. Keep the PIN editor available.
            self.lock_target = self.lock_confirmation = None
            return {"sessionState": "unavailable", "runningGames": [], "lockPreview": True}
        if self.lock_confirmation and (
            self.lock_confirmation[0] != handle or self.lock_confirmation[1] < monotonic()
        ):
            self.lock_confirmation = self.lock_notice = None
        reply = {
            "sessionState": session,
            "runningGames": list(running),
            "lockPreview": True,
            **self._locked_launch_progress(),
        }
        # A confirmation is tied to one current session and set of running games.
        # Never pass the account list, PUUID or reusable account handle as a command target.
        previous = self.lock_target
        if handle or running:
            if not previous or (previous.account, previous.running, previous.session) != (
                handle, running, session
            ):
                self.lock_target = LockedTarget(handle, running, session, uuid.uuid4().hex)
            reply["lockTarget"] = self.lock_target.token
            reply["recognized"] = bool(handle)
            reply["signOutClosesGame"] = bool(running or self._game_detected or self.lock_confirmation)
        else:
            self.lock_target = None
        if not account:
            return reply
        reply["riotId"] = account["riotId"]
        match = self._current_match
        if (
            match.get("phase") != "live" or match.get("isStale") or match.get("completed")
            or match.get("accountId") != self._renderer_account_id(account["id"])
            or not match.get("teams")
        ):
            return reply

        # Keep the scoreboard separate from the action target and saved history.
        def fields(source, keys):
            return {k: source[k] for k in keys if type(source.get(k)) in (str, bool, int, float)}

        def player(row):
            if row.get("hidden"):
                return {"hidden": True}
            data = fields(row, ("self", "agent", "dailyName"))
            data["stats"] = fields(row.get("stats") or {}, (
                "kills", "deaths", "assists", "combatScore", "damage", "roundsPlayed",
                "headshots", "bodyshots", "legshots", "level", "minions", "gold",
                "standing", "health", "boardUnits",
            ))
            return data

        source = roster_view({
            **match, "game": _game(match.get("game", "")), "teams": _match_teams(match["teams"]),
        })
        board = fields(source, (
            "game", "mode", "queue", "map", "elapsed", "freeForAll", "teamMode", "phase", "accountId",
        ))
        board["teams"] = [
            {**fields(team, ("score", "grouping")), "players": [player(p) for p in team["players"]]}
            for team in source["teams"]
        ]
        # The projection compares two handles. A scoped placeholder suffices after
        # the supervisor has verified that this is the current account's board.
        board["accountId"] = "locked-owner"
        reply.update(activeAccountId=board["accountId"], gameDetected=True, currentMatch=board)
        return reply

    def detect(self):
        if self._locked and not self.tracking:
            # A user can request a launch before the first unlock. Keep the
            # existing-session update waiter alive without loading any secrets.
            self._poll_activity()
            self._poll_pending_game_launch()
        else:
            super().detect()
        if self._locked:
            self.lock_preview = (monotonic(), self._lock_preview())
        return ""

    def _start_detection(self):
        self.previous = self.state()
        self.detect_after = monotonic() + 1.8
        self.detecting = True
        self.progress = "detecting"
        self.work = self.pool.submit(self.detect)

    def _execute_locked(self, target, command, payload):
        """Runs on the same single worker as detection, never on the PIN input loop."""
        try:
            if self.lock_target != target or not self._locked or self.vault.is_unlocked:
                return "changed"
            status = self._locked_riot_status()
            current = (status.get("account") or {}).get("id")
            running = tuple(status["runningGames"])
            if (current, running, status["sessionState"]) != (
                target.account, target.running, target.session
            ):
                return "changed"
            if command == "close_locked_game":
                self.handle(command, {"game": payload["game"]})
                return "closed"
            if not current or target.session != "active":
                return "changed"
            if command == "launch_locked_game":
                if self._pending_game_launch:
                    return "waiting"
                result = self.handle(command, {"accountId": current, "game": payload["game"]})
                return (result.get("gameLaunchUpdate") or {}).get("phase", "launched")
            result = self.handle(command, {"accountId": current, "closeGame": payload["closeGame"]})
            return "confirm_close" if result.get("confirmationRequired") else "logout"
        except Exception:
            # Never forward a browser, game or session exception to the lock screen.
            return "failed"

    def _locked_action(self, command, payload):
        if self._pin_mode != "unlock" or self.rotating or self.vault.is_unlocked:
            raise PermissionError
        if self.lock_task:
            return self._read_lock_preview()
        target = self.lock_target
        if (
            not target or target.token != payload.get("lockTarget")
            or not self.lock_preview or monotonic() - self.lock_preview[0] >= 10
        ):
            return {**self._read_lock_preview(), "lockNotice": "changed"}
        if command == "sign_out_riot":
            if (not target.account or set(payload) != {"lockTarget", "closeGame"}
                    or type(payload["closeGame"]) is not bool):
                raise PermissionError
            if target.running and not payload["closeGame"]:
                return {**self._read_lock_preview(), "lockNotice": "confirm_close"}
            if payload["closeGame"] and not target.running and not self._game_detected and not (
                self.lock_confirmation and self.lock_confirmation[0] == target.account
                and self.lock_confirmation[1] > monotonic()
            ):
                return {**self._read_lock_preview(), "lockNotice": "changed"}
        else:
            game = payload.get("game")
            closing = command == "close_locked_game"
            if (set(payload) != {"lockTarget", "game"} or not isinstance(game, str)
                    or game not in self._game_labels() or (game in target.running) != closing
                    or (not closing and (not target.account or self._pending_game_launch))):
                raise PermissionError
        self.lock_notice = self.lock_confirmation = None
        self.lock_task = self.pool.submit(self._execute_locked, target, command, dict(payload))
        return {**self.lock_preview[1], "lockBusy": True}

    def _read_lock_preview(self):
        # Never wait on Riot I/O to redraw the PIN editor.
        empty = {"sessionState": "unavailable", "runningGames": [], "lockPreview": True}
        if self.lock_task:
            if not self.lock_task.done():
                return {**empty, "lockBusy": True}
            status = self.lock_task.result()
            if status == "confirm_close" and self.lock_target and self.lock_target.account:
                # The provider may see a running game before the local process
                # list catches up. Bind this warning to the same account only.
                self.lock_confirmation = (self.lock_target.account, monotonic() + 15)
            self.lock_task = self.lock_target = self.lock_preview = None
            self.lock_notice = (monotonic(), status)
            self.detect_after = 0.0
        if self.detecting and self.work.done():
            self.finish()
        if not self.work and monotonic() >= self.detect_after:
            self._start_detection()
        cached = self.lock_preview
        result = cached[1] if cached and monotonic() - cached[0] < 10 else empty
        if result.get("currentMatch") and (
            not self._detected_identity
            or monotonic() - self._last_fresh_at >= FRESH_ACTIVITY_SECONDS
            or self._current_match.get("isStale")
        ):
            result = {k: v for k, v in result.items() if k not in ("activeAccountId", "gameDetected", "currentMatch")}
        if self.lock_notice and monotonic() - self.lock_notice[0] < 7:
            return {**result, "lockNotice": self.lock_notice[1]}
        return result

    def track(self, stop):
        # Account screens have their own activity poll. Keep capture and pending
        # game updates moving in history, settings and while the vault is locked.
        while not stop.wait(5):
            with self.serial:
                if not self.tracking or self.rotating or self.lock_task or (self.work and not self.detecting):
                    continue
                if self.work:
                    if not self.work.done():
                        continue
                    self.finish()
                    self.desktop.observe(self.state())
                if monotonic() >= self.detect_after:
                    self._start_detection()

    def execute(self, command, payload):
        if command == "sign_out_riot":
            account = self.selected(payload)
            self._poll_activity()
            if self._active_account_id != account["id"]:
                return "mismatch"
            close = payload.get("closeGame") is True
            if not close and (self._game_detected or self._locked_running_games()):
                return "confirm_logout"
            result = self.handle(command, {"accountId": payload["accountId"], "closeGame": close})
            return "confirm_logout" if result.get("confirmationRequired") else "logout"
        if command != "connect_riot_qr_image":
            return super().execute(command, payload)
        from scripts.rune_qr import read_capture

        self._check_connection_cancelled()
        account = self.selected(payload)
        if self._locked_running_games():
            return "game"
        if not account.get("connected") or account.get("sessionStatus") == "reauth_required":
            return "reauth"
        try:
            capture = read_capture(payload["source"], payload.get("path"))
        except Exception:
            return "qr_image"
        self._check_connection_cancelled()
        try:
            self.handle(command, {"accountId": payload["accountId"], "qrCaptureState": "ready",
                                  "qrCaptures": [capture]})
        except ValueError:
            return "qr_invalid"
        finally:
            capture.clear()
        return "connected"

    def _launch_favorite_game(self, *, after_qr_account_id=None, active_account_id=None, game=None):
        target = after_qr_account_id or active_account_id or self._active_account_id
        account = self._owned_account_by_id(target)
        if (account and not self.demo and not self._locked and self.vault.is_unlocked
                and (active_account_id is None or active_account_id == self._active_account_id)):
            choice = game or account.get("favoriteGame") or self.settings.get("favoriteGame")
            if str(choice).lower() == "valorant":
                try:
                    self.optimization.before_launch(self, account.get("puuid"))
                except (*FILE_ERRORS, sqlite3.Error):
                    # A missing or unwritable profile must never strand a sign-in.
                    logging.getLogger(__name__).warning("VALORANT settings sync unavailable")
        return super()._launch_favorite_game(
            after_qr_account_id=after_qr_account_id, active_account_id=active_account_id, game=game,
        )

    def _dispatch(self, command, payload):
        if command == "settings" and set(payload) == {"checkRuneUpdates"}:
            if self._locked or not self.vault.is_unlocked or payload["checkRuneUpdates"] is not True:
                raise PermissionError
            if self.desktop.installed:
                self.desktop.releases.check(manual=True)
            cached = self.previous if self.work else self.state()
            return {**cached, "desktop": self.desktop.snapshot()}
        if self._locked and command in LOCK_ACTIONS:
            return self._locked_action(command, payload)
        if command == "sign_out_riot" and (
            set(payload) - {"accountId", "closeGame"}
            or type(payload.get("closeGame", False)) is not bool
        ):
            raise ValueError
        if command == "connect_riot_qr_image":
            if self._locked or not self.vault.is_unlocked:
                raise PermissionError
            if payload.get("source") == "clipboard":
                if set(payload) != {"accountId", "source"}:
                    raise ValueError
            elif (payload.get("source") != "file" or set(payload) != {"accountId", "source", "path"}
                  or not isinstance(payload["path"], str)):
                raise ValueError
            self.selected(payload)
            if self.work:
                if not self.detecting and not self.work.done():
                    return {**self.previous, "devStatus": self.progress}
                self.finish()
            self.previous = self.state()
            return self.start_action(command, payload)
        if command == "locked_riot_status":
            if payload or not self._locked or self._pin_mode != "unlock" or self.rotating:
                raise PermissionError
            return self._read_lock_preview()
        if command == "pin" and self.lock_task:
            if not self.lock_task.done():
                raise ValueError
            self._read_lock_preview()
        if self.detecting and command in ("pin", "copy_totp"):
            self.finish()
        if command == "pin":
            state = self._pin(payload)
            if not self._locked:
                self.lock_preview = self.lock_target = self.lock_notice = self.lock_confirmation = None
            self.tracking |= not self._locked
            return state
        if not self._locked and command in (
            "api_key",
            "settings",
            "toggle_follow",
            "remove_account",
            "open_riot_account",
        ):
            if self.work:
                if not self.detecting and not self.work.done():
                    return {**self.previous, "devStatus": self.progress}
                self.finish()
            if command == "settings" and "accountCollections" in payload:
                return self.preference(command, payload)
            if command == "settings" and "valorantOptimization" in payload:
                if self.demo or not self.vault.is_unlocked:
                    raise PermissionError
                try:
                    return self.optimization.request(self, payload)
                except (*FILE_ERRORS, sqlite3.Error):
                    return {**self.state(), "optimization": {"status": "failed"}}
            if command == "api_key":
                key = payload.get("key")
                if (
                    set(payload) != {"key"}
                    or not isinstance(key, str)
                    or not key.isascii()
                    or not key.isprintable()
                    or not 1 <= len(key.strip()) <= 256
                ):
                    raise ValueError
                return {**self.handle(command, payload), "devStatus": "settings"}
            if command == "settings" and len(payload) == 1:
                key, value = next(iter(payload.items()))
                if key in FLAGS:
                    self.desktop.update(key, value)
                    return {**self.state(), "devStatus": "settings"}
                if key == "streamerMode" and type(value) is bool:
                    self.last_results = []
                    self.profile_rows.clear()
                    self.pending_review = None
                    return {**self.handle("settings", payload), "devStatus": "settings"}
            if command == "toggle_follow":
                if set(payload) != {"riotId", "follow"} or type(payload["follow"]) is not bool:
                    raise ValueError

                def selected(rows):
                    return next((p for p in rows if p.get("riotId") == payload["riotId"]), None)

                existing = selected(self.followed)
                target = selected(self.last_results) if payload["follow"] else existing
                if not target or bool(existing) == payload["follow"]:
                    raise ValueError
                return {
                    **self.handle(command, {"player": target}),
                    "devStatus": "followed" if not existing else "unfollowed",
                }
            if command in ("remove_account", "open_riot_account") and set(payload) != {"accountId"}:
                raise ValueError
        if command == "copy_totp":
            if self._locked or set(payload) != {"accountId"}:
                raise PermissionError
            self.selected(payload)
            if self.work:
                return {**self.previous, "devStatus": self.progress}
            try:
                reply = self.handle(command, payload)
                if self.clipboard is None:
                    self.clipboard = CodeClipboard()
                self.clipboard.copy(reply["code"])
            except (ValueError, OSError):
                return {**self.state(), "devStatus": "failed"}
            return {**self.state(), "devStatus": "copied"}
        if command == "change_pin":
            if payload or self._locked or not self.vault.is_unlocked:
                raise PermissionError
            if self.work:
                if not self.detecting and not self.work.done():
                    return {**self.previous, "devStatus": self.progress}
                self.finish()
            self.handle("lock", {})
            self.rotating = True
            self.deadline = monotonic() + 120
            self._pin_mode = "create"
            return self.state()
        if self._locked and command != "state":
            raise PermissionError
        if command == "lock":
            self.lock_preview = self.lock_target = self.lock_notice = None
            self.detect_after = 0.0
        return super().read(command, payload)

    def shutdown(self):
        self._cancel_change()
        self.desktop.presence.close()
        self.desktop.diagnostics.close()
        if self.clipboard:
            self.clipboard.clear()
        super().shutdown()
        self.icon_workers.shutdown(cancel_futures=True)


def validate_tree(folder: Path) -> None:
    require(folder.resolve(strict=True) == folder and folder.is_dir())
    for name in (
        DB,
        DB + "-wal",
        DB + "-shm",
        DB + "-journal",
        VAULT,
        ".vault-pepper.dpapi",
        FRESH,
        NEW,
    ):
        path = folder / name
        if os.path.lexists(path):
            require(
                path.resolve(strict=True) == path
                and path.is_file()
                and path.stat().st_nlink == 1
                and not path.is_symlink()
            )


def prepare(folder: Path, source: Path | None) -> None:
    """Publish the complete pair once on the same volume. Never reseed or merge."""
    require(folder.parent.resolve(strict=True) == folder.parent)
    if not os.path.lexists(folder):
        with tempfile.TemporaryDirectory(dir=folder.parent, prefix="rune-import-") as tmp:
            stage = Path(tmp) / "profile"
            stage.mkdir()
            with Database(stage / DB) as db:
                if source is not None:
                    validate_tree(source)
                    require(
                        source != folder and (source / VAULT).is_file() and (source / DB).is_file()
                    )
                    copy_profile(source, stage, db).lock()
                else:
                    (stage / NEW).touch(exist_ok=False)
                    (stage / FRESH).touch(exist_ok=False)
            stage.rename(folder)
    validate_tree(folder)
    require((folder / DB).is_file())
    if not (folder / VAULT).is_file():
        require((folder / NEW).is_file() and (folder / FRESH).is_file())
    else:
        (folder / NEW).unlink(missing_ok=True)
    # Check before Database.initialize can upgrade or stamp an incompatible schema.
    with closing(sqlite3.connect((folder / DB).as_uri() + "?mode=ro", uri=True)) as db:
        require(db.execute("PRAGMA quick_check").fetchone() == ("ok",))
        version = db.execute("SELECT value FROM schema_meta WHERE key='version'").fetchone()
        require(version is not None and 0 < int(version[0]) <= Database.SCHEMA_VERSION)


def vault_for(folder: Path) -> SecretVault:
    if (folder / FRESH).exists():
        provider = KeyringPepperProvider(
            service="Peaks Rune",
            dpapi_provider=WindowsDpapiPepperProvider(folder / ".vault-pepper.dpapi"),
        )
        vault = SecretVault(folder / VAULT, pepper_provider=provider)
    else:
        vault = SecretVault(folder / VAULT)
    if vault.has_pin:
        vault._read_header()
        require(bool(vault._pepper.get_existing_peppers()))
    return vault


def dialog(text: str, flags: int = 0x10) -> int:
    return ctypes.windll.user32.MessageBoxW(None, text, "Peaks Rune", flags)


def other_client() -> bool:
    names = {"peaks.exe", "peaksbridge.exe", "peaks-rune-dev.exe"}
    # The in-place upgrade uses the same Peaks.exe filename as Electron.
    return any(
        p.pid != os.getpid() and (p.info["name"] or "").lower() in names
        for p in psutil.process_iter(["name"])
    )


def run_ui(session, executable, check=False):
    return run_reader(
        session, check, executable=executable, banner=BANNER, pipe_mode="--stdio-daily"
    )


def recover(folder: Path, source: Path | None) -> Path:
    """Archive the whole profile before switching to a validated replacement."""
    require(folder.name == "Rune" and folder.parent.resolve(strict=True) == folder.parent)
    validate_tree(folder)
    backup = folder.with_name(f"Rune-backup-{uuid.uuid4().hex}")
    with tempfile.TemporaryDirectory(dir=folder.parent, prefix="rune-restore-") as tmp:
        replacement = Path(tmp) / "replacement"
        prepare(replacement, source)
        folder.rename(backup)
        try:
            replacement.rename(folder)
        except OSError:
            backup.rename(folder)
            raise
    return backup


def main(executable: Path, *, recovery=False, login=False, quit_requested=False) -> int:
    logging.disable(logging.CRITICAL)
    require(sys.platform == "win32" and os.getenv("PEAKS_DEMO") != "1")
    if (
        not recovery
        and not login
        and signal_existing(Path(os.environ["LOCALAPPDATA"]) / "Peaks" / "Rune", quit_requested)
    ):
        return 0
    if quit_requested:
        return 0
    if acquire_windows_profile_lease() != LeaseResult.ACQUIRED or other_client():
        if login:
            return 73
        dialog(
            "Quitte Peaks et Rune depuis la zone de notification avant de lancer Rune. "
            "Tu peux laisser Riot Client ouvert.",
            0x40,
        )
        return 73
    base = user_data_path("Peaks", "Peaks").parent
    require(base == Path(os.environ["LOCALAPPDATA"]) / "Peaks")
    base.mkdir(exist_ok=True)
    configure_browser()
    folder = base / "Rune"
    source = None
    if recovery and folder.is_dir():
        restore = dialog(
            "Récupération du profil Rune\n\n"
            "Oui    Importer une nouvelle copie de Peaks Electron\n"
            "Non    Créer un profil vide avec un nouveau code\n\n"
            "Le dossier Rune actuel sera archivé sans modification. Les comptes, "
            "les codes MFA et les parties de cette archive ne seront pas transférés. "
            "Ce choix ne modifie pas Riot. Annuler conserve le profil actif.",
            0x223,
        )
        if restore not in (6, 7):
            return 0
        confirm = dialog(
            "Archiver le profil Rune et utiliser le profil de remplacement ? "
            "Vérifie que tu peux récupérer tes comptes Riot avant de continuer.",
            0x134,
        )
        if confirm != 6:
            return 0
        backup = recover(folder, base / "Peaks" if restore == 6 else None)
        dialog(f"Profil Rune archivé dans {backup}", 0x40)
    if not os.path.lexists(folder):
        electron, dev = base / "Peaks", base / "RuneDev"
        choices = [p for p in (electron, dev) if os.path.lexists(p / VAULT)]
        if len(choices) == 2:
            choice = dialog(
                "Quel profil copier dans Rune ?\n\nOui    Peaks Electron\nNon    Rune DEV\n\n"
                "Les deux profils resteront intacts. Les changements futurs ne seront pas synchronisés.",
                0x23,
            )
            if choice not in (6, 7):
                return 0
            source = electron if choice == 6 else dev
        elif choices:
            source = choices[0]
        else:
            require(not any(os.path.lexists(p / DB) for p in (electron, dev)))
    prepare(folder, source)
    vault = vault_for(folder)
    with Database(folder / DB) as db:
        session = DailyWorkspace(db, vault, installed=True, login=login)
        try:
            stop = threading.Event()
            tracker = threading.Thread(target=session.track, args=(stop,), daemon=True)
            tracker.start()
            try:
                result = run_ui(session, executable)
                require(result == 0)
                return result
            finally:
                stop.set()
                tracker.join()
        finally:
            session.shutdown()

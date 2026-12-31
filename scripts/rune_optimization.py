"""Owned VALORANT configuration for the unlocked, local Rune installation."""

from __future__ import annotations

import sqlite3
import uuid
from pathlib import Path
from typing import Any, Protocol, TypeGuard

from peaks.adapters.persistence import Database
from peaks.adapters.riot import valorant_settings as files
from scripts import rune_windows_settings as windows

SYNC_KEY = "rune_valorant_sync"
FILE_ERRORS = (OSError, ValueError, files.ValorantSettingsError)
Values = dict[str, int]
Roster = list[tuple[str, str]]


class Workspace(Protocol):
    desktop: Any

    def state(self) -> dict[str, Any]: ...
    def selected(self, payload: dict[str, Any]) -> dict[str, Any]: ...
    def _locked_running_games(self) -> list[str]: ...


def valid_values(values: object) -> TypeGuard[Values]:
    return isinstance(values, dict) and all(
        type(value) is int and value in files.ALLOWED_VALUES.get(key, ())
        for key, value in values.items()
    )


class Optimization:
    """Bind edits to the exact managed roster and settings shown in the preview."""

    def __init__(self, repository: Database, backup_root: Path, *, root: Path | None = None):
        self.repository = repository
        self.backup_root = backup_root
        self.root = root
        self.clear()

    def clear(self) -> None:
        self.offers: dict[str, tuple] = {}
        self.revision: str | None = None
        self.profiles: dict[str, Values] = {}
        self.roster: Roster = []

    def _sync(self) -> Values:
        values = self.repository.get_setting(SYNC_KEY, {})
        return values if valid_values(values) else {}

    def _scan(self, roster: Roster) -> tuple[dict[str, Values], int]:
        profiles: dict[str, Values] = {}
        unreadable = 0
        for _, subject in roster:
            if not subject or subject in profiles:
                continue
            try:
                profile = files.read_settings(subject, root=self.root)
            except FILE_ERRORS:
                unreadable += 1
                continue
            if profile is not None:
                profiles[subject] = profile
        return profiles, unreadable

    def request(self, workspace: Workspace, payload: dict[str, Any]) -> dict[str, Any]:
        """Use only the vault's opaque handles. Never accept a path or Riot ID."""
        state = workspace.state()
        roster: Roster = [
            (row["id"], workspace.selected({"accountId": row["id"]}).get("puuid") or "")
            for row in state["accounts"]
            if row.get("owned", True)
        ]
        data = payload["valorantOptimization"]
        if data == "read" and len(payload) == 1:
            self.roster = roster
            self.profiles, unreadable = self._scan(roster)
            self.revision = uuid.uuid4().hex
            self.offers = windows.changes() if workspace.desktop.installed else {}
            result = self._snapshot("ready", unreadable)
        elif (
            isinstance(data, dict)
            and set(payload) == {"valorantOptimization"}
            and set(data) == {"revision", "windows"}
            and isinstance(data["windows"], str)
            and workspace.desktop.installed
        ):
            action = data["windows"]
            if not self.revision or data["revision"] != self.revision or self.roster != roster:
                result = {"status": "stale"}
            else:
                ok = True
                try:
                    if action != "check":
                        if action not in self.offers:
                            raise ValueError
                        ok = windows.apply(action, self.offers[action])
                except OSError:
                    ok = False
                self.offers = windows.changes()
                result = {**self._snapshot("ready"), "windowsOnly": True, "windowsFailed": not ok}
        elif (
            isinstance(data, dict)
            and set(payload) == {"valorantOptimization", "accountId"}
            and set(data) == {"revision", "sync", "values"}
            and type(data["sync"]) is bool
            and valid_values(data["values"])
        ):
            subject = workspace.selected(payload).get("puuid") or ""
            if not self.revision or data["revision"] != self.revision or self.roster != roster:
                result = {"status": "stale"}
            elif not data["sync"] and not data["values"] and self._sync():
                # Allow turning off future writes even if all game files are gone.
                self.repository.update_setting(SYNC_KEY, {})
                self.revision = uuid.uuid4().hex
                result = self._snapshot("saved")
            elif subject not in self.profiles or not data["values"]:
                result = {"status": "failed"}
            elif self._in_use(workspace):
                result = {"status": "running"}
            else:
                result = self._save(subject, data["sync"], data["values"])
        else:
            raise ValueError
        return {**state, "optimization": result}

    @staticmethod
    def _in_use(workspace: Workspace) -> bool:
        pending = getattr(workspace, "_pending_game_launch", None)
        return (pending is not None and pending.game.label == "VALORANT") or (
            "VALORANT" in workspace._locked_running_games()
        )

    def _snapshot(self, status: str, unreadable: int = 0) -> dict[str, Any]:
        policy = self._sync()
        return {
            "status": status,
            "revision": self.revision,
            "windows": list(self.offers),
            "sync": bool(policy),
            "profiles": [self.profiles.get(subject) for _, subject in self.roster],
            "unreadable": unreadable,
            "outdated": any(
                any(profile.get(key) != value for key, value in policy.items())
                for profile in self.profiles.values()
            ),
        }

    def _save(self, subject: str, sync: bool, values: Values) -> dict[str, Any]:
        targets = list(self.profiles) if sync else [subject]
        fresh, _ = self._scan(self.roster)
        if (sync and fresh != self.profiles) or fresh.get(subject) != self.profiles[subject]:
            return {"status": "stale"}

        def persist() -> None:
            self.repository.update_setting(SYNC_KEY, values if sync else {})

        try:
            files.apply_settings(
                targets,
                values,
                root=self.root,
                backup_root=self.backup_root,
                expected=self.profiles,
                on_verified=persist,
            )
        except (*FILE_ERRORS, sqlite3.Error):
            return {"status": "failed"}
        self.revision = uuid.uuid4().hex
        self.profiles, unreadable = self._scan(self.roster)
        return {**self._snapshot("saved", unreadable), "applied": len(targets)}

    def before_launch(self, workspace: Workspace, subject: str | None) -> None:
        """Apply the opt-in policy to this owned profile, including new accounts."""
        if not subject or not (policy := self._sync()) or self._in_use(workspace):
            return
        profile = files.read_settings(subject, root=self.root)
        if profile is None or all(profile.get(k) == v for k, v in policy.items()):
            return
        files.apply_settings(
            [subject],
            policy,
            root=self.root,
            backup_root=self.backup_root,
            expected={subject: profile},
        )

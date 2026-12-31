"""Local native Peaks workspace, initialized once from the Electron profile."""

from __future__ import annotations

import logging
import os
import sqlite3
import sys
import tempfile
import threading
from concurrent.futures import Future, ThreadPoolExecutor
from copy import deepcopy
from pathlib import Path
from time import monotonic

from platformdirs import user_data_path

ROOT = Path(__file__).resolve().parents[1]
if not getattr(sys, "frozen", False):
    sys.path[:0] = [str(ROOT), str(ROOT / "src")]

from peaks.adapters.riot.browser_login import use_system_browser  # noqa: E402
from peaks.bridge import Bridge  # noqa: E402
from scripts.run_rune_dev_vault import (  # noqa: E402
    EXE,
    Database,
    SecretVault,
    Snapshot,
    copy_profile,
    installed_channel,
    open_system_headless_context,
    require,
    run_reader,
    webdriver_path,
)

APP = EXE.parent.parent / "release" / "peaks-rune-dev.exe"
BANNER = b"PEAKS_DEV_WORKSPACE_V1\n"


def automatic_portrait(row):
    candidates = [
        match for match in row.get("matches") or []
        if match.get("game") in ("VALORANT", "League of Legends")
    ]
    if not candidates:
        return None
    match = max(candidates, key=lambda m: m.get("playedAtTimestamp") or 0)
    players = [
        player for team in match.get("teams") or [] for player in team.get("players") or []
        if not player.get("hidden")
    ]
    identity = (row.get("riotId") or "").casefold()
    player = next((p for p in players if p.get("self")), None)
    if not player and identity:
        player = next((p for p in players if (p.get("riotId") or p.get("name") or "").casefold() == identity), None)
    character = match.get("agent") or (player or {}).get("agent")
    if character:
        return {"game": match["game"], "characterId": str(character)}
    return None


class Workspace(Snapshot):
    """Serialize bridge mutations. During browser sign-in, publish only the pre-action view."""

    # A single profile draft can include 128 new collections and their edits.
    request_limit = 96 * 1024

    def __init__(self, repository: Database, vault: SecretVault):
        super().__init__(repository, vault)
        self._active_account_id = None
        self.pool = ThreadPoolExecutor(max_workers=1)
        self.work: Future[str] | None = None
        self.previous: dict = {}
        self.progress = ""
        self.detect_after = 0.0
        self.detecting = False

    def state(self):
        # The native archive loads full reports on demand. Do not copy every
        # recent scoreboard and timeline through the UI pipe on every poll.
        result = super().state()
        for row in result["accounts"]:
            if row.get("owned", True) and (portrait := automatic_portrait(row)):
                row["autoPortrait"] = portrait
            row.pop("matches", None)
        if not result["locked"] and self.vault.is_unlocked and not self.settings.get("streamerMode"):
            handles = {handle: key for key, handle in self._renderer_account_handles.items()}
            result["accountCollections"] = self.repository.account_collection_snapshot(
                [handles[row["id"]] for row in result["accounts"]]
            )
        return result

    def _load_sensitive_configuration(self) -> None:
        Bridge._load_sensitive_configuration(self)

    def shutdown(self):
        if self._connection_cancel_event:
            self._connection_cancel_event.set()
        self.pool.shutdown(wait=True)
        self._close_totp_setup_service()
        self._close_riot_account_browser()
        self._clear_sensitive_configuration()
        self.vault.lock()

    def detect(self) -> str:
        self._poll_activity()
        self._poll_pending_game_launch()
        self._refresh_local_tft_history_if_due()
        self._refresh_completed_match_if_due()
        return ""

    def selected(self, payload: dict):
        handle = payload.get("accountId")
        if not isinstance(handle, str) or handle not in self._renderer_account_handles.values():
            raise PermissionError
        account = self._owned_account_by_id(self._internal_account_id(handle))
        if not account:
            raise PermissionError
        return account

    def save_client_account(self, payload: dict) -> str:
        from peaks.application.account_onboarding import (
            AccountIdentityMismatchError,
            AccountOnboardingError,
            AccountOnboardingService,
        )

        expected = self.selected(payload) if "accountId" in payload else None
        factory = self._account_onboarding_factory or AccountOnboardingService
        try:
            result = factory().add_account(source="local_client")
        except AccountIdentityMismatchError:
            return "mismatch"
        except AccountOnboardingError:
            return "client_required"
        self._check_connection_cancelled()
        subject = result.identity.puuid
        if result.source != "local_client" or not subject:
            return "client_required"
        if expected is not None and subject != expected.get("puuid"):
            return "mismatch"
        self._persist_authenticated_account(result)
        account = self._owned_riot_account(subject)
        if not account:
            return "failed"
        self._active_account_id = account["id"]
        # A previous saved session is not proof this attempt renewed it.
        return "renewed" if result.cookies and account.get("connected") else "local_only"

    def enable_mfa(self, account: dict, target: dict) -> str:
        # The user confirmed enrollment in the native account editor.
        if account.get("hasTotp"):
            return "mfa_exists"
        self.progress = "mfa"
        result = self.handle("enable_riot_mfa", target)
        if result.get("nextStep") in ("sign_in", "browser"):
            self._check_connection_cancelled()
            self.progress = "mfa_browser"
            result = self.handle("enable_riot_mfa", {**target, "useBrowser": True})
        if result.get("seedSaved"):
            return "mfa_enabled" if result.get("verified") else "mfa_saved"
        return {"cancelled": "cancelled", "email": "mfa_email", "sign_in": "reauth"}.get(
            result.get("nextStep"), "failed"
        )

    def execute(self, command: str, payload: dict) -> str:
        self._check_connection_cancelled()
        if command in ("settings", "set_account_icon"):
            return self.preference(command, payload)["devStatus"]
        if command == "add_account":
            if payload.get("source") == "local_client":
                return self.save_client_account(payload)
            self.handle("add_account", {"source": "browser"})
            return "added"
        if command == "refresh":
            if payload:
                # Only a current renderer handle may scope a manual refresh.
                # An invalid target must never fall back to all accounts.
                if set(payload) != {"accountId"}:
                    raise PermissionError
                self.selected(payload)
            self.handle("refresh", payload)
            return "updated"
        account = self.selected(payload)
        key = account["id"]
        target = {"accountId": payload["accountId"]}
        if command == "remove_account":
            # Deleting an inactive local profile never switches or stops the running game.
            if self._active_account_id in (None, key) and self._locked_running_games():
                return "remove_game"
            self.handle(command, target)
            if self._active_account_id == key:
                self._active_account_id = None
                self._current_match = {}
                self._game_detected = False
            return "removed"
        if command == "open_riot_account":
            self.handle(command, target)
            return "opened"
        if command == "refresh_equipped_icons":
            self._refresh_equipped_icons(account)
            return "updated"
        if command == "enable_riot_mfa":
            return self.enable_mfa(account, target)
        if command == "import_session":
            self.handle(command, {**target, "forceSignIn": True})
            return "renewed"
        self._poll_activity()
        if command == "sign_out_riot":
            if self._active_account_id != key or self._locked_running_games():
                return "game"
            response = self.handle(command, target)
            return "game" if response.get("confirmationRequired") else "logout"
        game = payload.get("game") if command == "launch_favorite_game" else None
        if game is not None and game not in self._game_labels():
            raise ValueError
        # A toolbar launch must never turn into an account switch or browser
        # recovery if the active account changed while the toolbar was open.
        if command == "launch_favorite_game" and payload.get("activeOnly") is True:
            if self._active_account_id != key:
                return "mismatch"
            if not game or self._pending_game_launch:
                return "failed"
        if self._active_account_id == key:
            if game:
                self.handle("launch_favorite_game", {**target, "game": game})
                return "launched"
            return "connected"
        if self._locked_running_games():
            return "game"
        # Acquire a missing or expired session through the normal, identity-bound browser flow.
        renewed = not account.get("connected") or account.get("sessionStatus") == "reauth_required"
        if renewed:
            self.progress = "browser"
            self.handle("import_session", {**target, "forceSignIn": True})
            if self._locked_running_games():
                return "game"
        self._check_connection_cancelled()
        self.progress = "switch"
        self._clear_pending_game_launch()
        try:
            self._connect_riot_client(key, None, "automatic")
        except RuntimeError:
            # One recovery only for an explicitly expired, identity-bound session.
            if renewed or account.get("sessionStatus") != "reauth_required":
                raise
            self._check_connection_cancelled()
            self.progress = "browser"
            self.handle("import_session", {**target, "forceSignIn": True})
            self._check_connection_cancelled()
            if self._locked_running_games():
                return "game"
            self.progress = "switch"
            self._connect_riot_client(key, None, "automatic")
        if (
            not game
            and self.settings.get("gameLaunchMode") == "favorite"
            and account.get("favoriteGame") != "ask"
        ):
            game = account.get("favoriteGame") or self.settings.get("favoriteGame")
        if game:
            self._check_connection_cancelled()
            try:
                self._launch_favorite_game(after_qr_account_id=key, game=game)
            except Exception:
                return "launch_failed"
            return "launched"
        return "connected"

    def finish(self):
        task = self.work
        if task is None:
            return ""
        try:
            return task.result()
        except Exception as exc:
            if self._is_connection_cancelled():
                return "cancelled"
            if type(exc).__name__ in ("RiotBrowserUnavailableError", "SystemBrowserMissing"):
                return "browser_missing"
            if "mismatch" in type(exc).__name__.lower():
                return "mismatch"
            if "sign-in again" in str(exc):
                return "reauth"
            return "failed"
        finally:
            self.work = None
            self.previous = {}
            self._connection_cancel_event = None
            if not self.detecting:
                self._refresh_account_secret_flags()
            self.detecting = False

    def read(self, command: str, payload: dict):
        if command == "refresh" and payload:
            if self._locked or not self.vault.is_unlocked or set(payload) != {"accountId"}:
                raise PermissionError
            self.selected(payload)
        if command == "enable_riot_mfa":
            if self._locked or set(payload) != {"accountId"}:
                raise PermissionError
            self.selected(payload)
        if command == "add_account":
            if payload.get("source") == "local_client":
                if set(payload) - {"source", "accountId"}:
                    raise PermissionError
            elif payload not in ({}, {"source": "browser"}):
                raise PermissionError
        if command == "locked_riot_status":
            if payload or not self._locked:
                raise PermissionError
            # Keep even the locked transport free of account and launch details.
            status = self.handle(command, {})
            return {key: status[key] for key in ("sessionState", "runningGames")}
        if command in ("account_activity", "account_match"):
            # Never mistake an in-flight sign-in response for a match report.
            # Repository reads are serialized independently from Riot I/O.
            account = self.selected(payload)
            if command == "account_activity":
                from peaks.bridge import MATCH_BATCH_SIZE

                if self._locked:
                    raise PermissionError
                return {
                    **self.repository.profile_activity(account["id"]),
                    "matchBatchSize": MATCH_BATCH_SIZE,
                }
            return super().read(command, payload)
        if command == "search":
            if self.work and not self.work.done():
                raise ValueError("Service busy")
            if self.work:
                self.finish()
            try:
                self.last_results = self.search(payload)
                return self.last_results
            except Exception:
                raise ValueError("Search unavailable") from None
        if self.work:
            if command in ("cancel_connection", "lock") and self._connection_cancel_event:
                self._connection_cancel_event.set()
            if command != "lock" and not self.work.done():
                # An explicit account command follows the current probe, on the same
                # worker, without blocking the UI or racing a second Riot operation.
                if self.detecting and command in (
                    "add_account",
                    "import_session",
                    "enable_riot_mfa",
                    "connect_riot_client",
                    "launch_favorite_game",
                    "sign_out_riot",
                    "refresh",
                    "refresh_equipped_icons",
                    "remove_account",
                    "open_riot_account",
                    "settings",
                    "set_account_icon",
                ):
                    self.detecting = False
                    return self.start_action(command, payload)
                return {**self.previous, "devStatus": self.progress}
            was_detecting = self.detecting
            status = self.finish()
            if command != "lock" and (
                not was_detecting or command in ("activity", "state", "cancel_connection")
            ):
                return {**self.state(), "devStatus": status}
        if command in ("state", "lock", "pin"):
            return super().read(command, payload)
        if self._locked or not self.vault.is_unlocked:
            raise PermissionError
        if command == "activity":
            if monotonic() < self.detect_after:
                return self.state()
            self.previous = deepcopy(self.state())
            self.detect_after = monotonic() + 1.8
            self.detecting = True
            self.progress = "detecting"
            self.work = self.pool.submit(self.detect)
            return {**self.previous, "devStatus": self.progress}
        if command == "cancel_connection":
            return self.state()
        if command in ("settings", "set_account_icon"):
            return self.preference(command, payload)
        if command not in (
            "add_account",
            "import_session",
            "enable_riot_mfa",
            "connect_riot_client",
            "launch_favorite_game",
            "sign_out_riot",
            "refresh",
            "refresh_equipped_icons",
            "remove_account",
            "open_riot_account",
        ):
            raise PermissionError
        if command not in ("add_account", "refresh"):
            self.selected(payload)
        self.previous = deepcopy(self.state())
        return self.start_action(command, payload)

    def preference(self, command, payload):
        if command == "settings" and "accountCollections" not in payload:
            if set(payload) not in ({"gameLaunchMode"}, {"favoriteGame"}, {"autoLockMinutes"}, {"reduceMotion"}):
                raise PermissionError
            return {**self.handle(command, payload), "devStatus": "settings"}
        if self._locked or not self.vault.is_unlocked or self.settings.get("streamerMode"):
            raise PermissionError
        account = self.selected(payload) if "accountId" in payload or command == "set_account_icon" else None
        try:
            if "accountCollections" in payload and not isinstance(payload["accountCollections"], dict):
                raise ValueError
            if command == "settings" and payload.keys() <= {"accountCollections", "accountId"}:
                self.repository.update_account_collections(
                    payload["accountCollections"], account["id"] if account else None
                )
            elif command == "set_account_icon" and account and payload.keys() <= {
                "accountId", "icon", "nickname", "favoriteGame", "accountCollections",
            }:
                # The shared bridge validates and publishes the profile only after commit.
                self._set_account_icon(
                    account["id"], payload.get("icon", account.get("accountIcon")),
                    **{k: payload[k] for k in ("nickname", "favoriteGame", "accountCollections") if k in payload},
                )
            else:
                raise ValueError
        except (ValueError, KeyError):
            return {**self.state(), "devStatus": "invalid"}
        except sqlite3.Error:
            return {**self.state(), "devStatus": "failed"}
        return {**self.state(), "devStatus": "saved"}

    def start_action(self, command, payload):
        self._connection_cancel_event = threading.Event()
        self.progress = "browser" if command in ("add_account", "import_session") else "busy"
        if command == "enable_riot_mfa":
            self.progress = "mfa"
        if command == "add_account" and payload.get("source") == "local_client":
            self.progress = "checking_client"
        self.work = self.pool.submit(self.execute, command, dict(payload))
        return {**self.previous, "devStatus": self.progress}


def initialize(source: Path, folder: Path):
    # Publish both files together. Never seed over an existing dev profile.
    if not folder.exists():
        with tempfile.TemporaryDirectory(dir=folder.parent, prefix="rune-seed-") as tmp:
            stage = Path(tmp) / "profile"
            stage.mkdir()
            with Database(stage / "peaks.sqlite3") as db:
                copy_profile(source, stage, db)
            stage.rename(folder)
    require(folder.resolve() == folder and folder != source.resolve())
    for name in ("vault.json", "peaks.sqlite3"):
        path = folder / name
        require(path.is_file() and path.resolve() == path and not path.samefile(source / name))


def configure_browser() -> Path:
    # Match the packaged Rune entrypoint before starting any sign-in worker.
    use_system_browser()
    return webdriver_path()


def main(check: bool):
    import msvcrt

    logging.disable(logging.CRITICAL)
    require(os.getenv("PEAKS_DEMO") != "1" and sys.platform == "win32")
    source = user_data_path("Peaks", "Peaks")
    require(source == Path(os.environ["LOCALAPPDATA"]) / "Peaks" / "Peaks")
    folder = source.parent / "RuneDev"
    driver = configure_browser()
    if check:
        with open_system_headless_context(installed_channel()) as browser:
            page = browser.browser_context.new_page()
            page.set_content("<html><head><title>Peaks</title></head><body>ok</body></html>")
            require(page.title() == "Peaks")
        print(driver.name, "OK")
    with (source.parent / "RuneDev.lock").open("a+b") as lease:
        lease.seek(0)
        msvcrt.locking(lease.fileno(), msvcrt.LK_NBLCK, 1)
        initialize(source, folder)
        with Database(folder / "peaks.sqlite3") as db:
            vault = SecretVault(folder / "vault.json")
            vault._read_header()
            require(bool(vault._pepper.get_existing_peppers()))
            session = Workspace(db, vault)
            try:
                if check:
                    print(
                        "accounts",
                        len(session.accounts),
                        "matches",
                        db.connection.execute("SELECT COUNT(*) FROM matches").fetchone()[0],
                    )
                return run_reader(session, check, executable=APP, banner=BANNER)
            finally:
                session.shutdown()


if __name__ == "__main__":
    try:
        require(sys.argv[1:] in ([], ["--check"]))
        code = main(bool(sys.argv[1:]))
    except Exception as exc:
        print("Rune dev stopped", type(exc).__name__, file=sys.stderr)
        code = 2
    sys.exit(code)

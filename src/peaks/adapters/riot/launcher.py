"""Launch an allowlisted game through the installed Riot Client."""

from __future__ import annotations

import logging
import os
import platform
import subprocess
from collections.abc import Callable
from contextlib import ExitStack
from dataclasses import dataclass, field
from pathlib import Path
from time import monotonic, sleep

from peaks.domain.models import Game
from peaks.domain.regions import normalize_league_region

from .client import (
    EXTERNAL_SESSIONS_PATH,
    RiotClientError,
    RiotClientHTTP,
    RiotClientUnavailable,
    local_authorization_subject,
)
from .discovery import DiscoveryResult, default_paths, discover_riot_client, read_install_manifest
from .league import PLAYER_SESSION_PATH, league_region_from_player_session

# These are Riot's desktop shortcut product IDs, including TFT's own entry.
_PRODUCTS = {
    Game.VALORANT: "valorant",
    Game.LEAGUE_OF_LEGENDS: "league_of_legends",
    Game.TFT: "teamfighttactics",
}
# Since patch 18.6 TFT is a standalone client with its own installation.
# Riot's own Play action leaves the player session without a product context
# for it (PendingProductContext), so only the games below get one.
_SESSION_PRODUCTS = {"valorant": "valorant", "league_of_legends": "league_of_legends"}
_PATCHING_STATES = {"OutOfDate", "Updating", "DependencyUpdate", "Repairing", "Paused", "Queued"}
_PATCH_ERROR_STATES = {"NotInstalled", "NeedsRepair", "StatusError"}
_READINESS_POLLS = 60
_LOGGER = logging.getLogger(__name__)


class RiotSignInRequired(RuntimeError):
    """The selected local Riot session can no longer authorize this launch."""

    def __init__(self) -> None:
        super().__init__("Riot Client is no longer signed in to the selected account. Connect it again and retry.")


@dataclass(frozen=True, slots=True)
class PendingGameLaunch:
    game: Game
    subject: str = field(repr=False)
    patchline: str
    require_existing_session: bool = False


def find_riot_executable() -> Path | None:
    """Prefer the verified running client, then Riot's installation manifest."""
    discovered = discover_riot_client().executable
    candidates = [discovered] if discovered is not None else []
    for key in ("PROGRAMDATA", "ALLUSERSPROFILE"):
        root = os.environ.get(key)
        if root:
            candidates.extend(read_install_manifest(Path(root) / "Riot Games" / "RiotClientInstalls.json"))
    candidates.extend(default_paths().executables)
    for candidate in candidates:
        try:
            resolved = candidate.resolve(strict=True)
            if (
                resolved.is_absolute()
                and resolved.is_file()
                and resolved.name.casefold() == "riotclientservices.exe"
                and resolved.parent.name.casefold() == "riot client"
            ):
                return resolved
        except OSError:
            continue
    return None


def open_riot_client() -> None:
    """Open Riot's own client exactly as its Start menu shortcut does."""
    if platform.system() != "Windows":
        raise RuntimeError("Riot Client connection is available on Windows only.")
    executable = find_riot_executable()
    if executable is None:
        raise RuntimeError("Riot Client was not found. Install it, then try again.")
    try:
        subprocess.Popen(
            [str(executable)], cwd=executable.parent,
            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )
    except OSError:
        raise RuntimeError("Riot Client could not open. Start it and try again.") from None


def launch_game(
    game: Game | str, *, expected_puuid: str | None = None, league_region: str | None = None,
    cancelled: Callable[[], bool] | None = None, require_existing_session: bool = False,
) -> PendingGameLaunch | None:
    """Request Play, or return an account-bound launch waiting for a Riot patch."""
    game = Game.parse(game)
    if platform.system() != "Windows":
        raise RuntimeError("Game launch is available on Windows only.")
    if require_existing_session and not expected_puuid:
        raise ValueError("The selected account identity is incomplete")
    discovered = discover_riot_client()
    if discovered.lockfile is not None or discovered.client_process_running or expected_puuid is not None:
        return _launch_when_ready(
            game, discovered, expected_puuid, league_region, cancelled=cancelled,
            require_existing_session=require_existing_session,
        )
    executable = find_riot_executable()
    if executable is None:
        raise RuntimeError("Riot Client was not found. Install or open it, then try again.")
    try:
        subprocess.Popen(
            [str(executable), f"--launch-product={_PRODUCTS[game]}", "--launch-patchline=live"],
            cwd=executable.parent,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )
    except OSError:
        raise RuntimeError("Riot Client could not start the game. Open it and try again.") from None
    return None


def resume_game_launch(launch: PendingGameLaunch) -> PendingGameLaunch | None:
    """Advance a queued launch once per activity poll, without waiting on the patch."""
    return _launch_when_ready(
        launch.game, discover_riot_client(), launch.subject, None, pending=launch,
        require_existing_session=launch.require_existing_session,
    )


def _launch_when_ready(
    game: Game, discovered: DiscoveryResult, expected_puuid: str | None, league_region: str | None,
    *, pending: PendingGameLaunch | None = None, cancelled: Callable[[], bool] | None = None,
    require_existing_session: bool = False,
) -> PendingGameLaunch | None:
    product = _PRODUCTS[game]
    session_product = _SESSION_PRODUCTS.get(product)
    deadline = monotonic() + 35.0
    patchline = pending.patchline if pending else "live"
    routed_subject = None
    prepared_context = None
    client = None
    stage = "lockfile"
    with ExitStack() as connection:
        for attempt in range(1 if pending else _READINESS_POLLS):
            if cancelled is not None and cancelled():
                raise RuntimeError("Connection cancelled")
            if attempt:
                if monotonic() >= deadline:
                    break
                sleep(0.5)
                discovered = discover_riot_client()
            lockfile = discovered.lockfile
            if lockfile is None:
                stage = "lockfile"
                if require_existing_session and not discovered.process_running:
                    raise RiotSignInRequired()
                continue
            if client is None or client.lockfile != lockfile:
                connection.close()
                client = connection.enter_context(RiotClientHTTP(lockfile, timeout=3.0))
                routed_subject = prepared_context = None

            try:
                stage = "authorization"
                subject = local_authorization_subject(client)
                if require_existing_session and subject != expected_puuid:
                    raise RiotSignInRequired()
                if pending and subject is not None and subject != pending.subject:
                    raise RuntimeError("Riot Client changed accounts before the game could launch.")
                if not subject or (expected_puuid is not None and subject != expected_puuid):
                    continue
                stage = "entitlements"
                entitlements = client.get_json("/entitlements/v1/token")
                if not (
                    isinstance(entitlements, dict) and entitlements.get("subject") == subject
                    and entitlements.get("accessToken") and entitlements.get("token")
                ):
                    continue
                player_session = None
                route_league = not pending and game != Game.VALORANT and routed_subject != subject
                if require_existing_session or route_league:
                    stage = "player_session"
                    player_session = client.get_json(PLAYER_SESSION_PATH)
                    if not isinstance(player_session, dict) or player_session.get("puuid") != subject:
                        continue
                    if require_existing_session:
                        _check_session_action(player_session)
                        if player_session.get("actionRequired") is not False:
                            continue
                    if route_league:
                        region = league_region_from_player_session(player_session, subject)
                        if region is None and subject == expected_puuid:
                            region = normalize_league_region(league_region)
                        patchline = "pbe" if region == "PBE" else "live"
                        routed_subject = subject

                target = f"/products/{product}/patchlines/{patchline}"
                stage = "patch_state"
                patch = _patch_state(client, target)
                patch_status = _patch_status(patch)
                if patch_status in _PATCHING_STATES:
                    if not pending and patch_status == "OutOfDate":
                        if require_existing_session and local_authorization_subject(client) != subject:
                            raise RiotSignInRequired()
                        _start_patch(client, target)
                    return pending or PendingGameLaunch(game, subject, patchline, require_existing_session)
                if patch_status in _PATCH_ERROR_STATES:
                    raise RuntimeError("Riot Client needs attention before the game can launch. Check the game in Riot Client.")
                if isinstance(patch, dict) and (patch_status != "UpToDate" or patch.get("launchable") is not True):
                    continue
                if pending and patch_status != "UpToDate":
                    continue
                context = {"productId": session_product, "patchlineId": patchline}
                if session_product is not None:
                    stage = "product_context"
                    session = player_session if require_existing_session else None
                    if pending and session is None:
                        session = client.get_json(PLAYER_SESSION_PATH)
                    if isinstance(session, dict) and session.get("puuid") != subject:
                        continue
                    if isinstance(session, dict) and session.get("productContext") == context:
                        prepared_context = (subject, patchline)
                    if prepared_context != (subject, patchline):
                        response = client.request("PUT", "/player-session-lifecycle/v1/product-context", json_body={
                            "productContext": context,
                        })
                        if response.status_code in {409, 425, 429, 503}:
                            continue
                        if not 200 <= response.status_code < 300:
                            raise RuntimeError("Riot Client could not prepare the game session. Open Riot Client and try again.")
                        prepared_context = (subject, patchline)
                        session = None
                    if session is None:
                        session = client.get_json(PLAYER_SESSION_PATH)
                    if require_existing_session and isinstance(session, dict) and session.get("puuid") == subject:
                        _check_session_action(session)
                    if not (
                        isinstance(session, dict) and session.get("loginState") == "Authorized"
                        and session.get("actionRequired") is False and session.get("puuid") == subject
                        and session.get("productContext") == context
                    ):
                        continue
                stage = "player_config"
                config = client.get_json("/client-config/v1/status/player")
                if not isinstance(config, dict) or config.get("readiness") != "Ready":
                    continue
                if game == Game.LEAGUE_OF_LEGENDS:
                    # League reads this configuration only during startup.
                    edge_url = client.get_json("/client-config/v2/config/lol.client_settings.league_edge.url")
                    if not isinstance(edge_url, str) or not edge_url:
                        continue
                if pending and _game_running(client, target):
                    return None
                stage = "eligibility"
                product_path = f"/product-launcher/v1{target}"
                if client.get_json(f"{product_path}/eligibility") is not True:
                    continue
                if require_existing_session and local_authorization_subject(client) != subject:
                    raise RiotSignInRequired()
            except RiotClientError:
                continue

            if cancelled is not None and cancelled():
                raise RuntimeError("Connection cancelled")
            return _play(client, product_path, target, pending or PendingGameLaunch(game, subject, patchline, require_existing_session))
    if pending:
        return pending
    _LOGGER.warning("riot_launcher.readiness_failed stage=%s", stage)
    if require_existing_session:
        raise RuntimeError("Riot Client is temporarily unavailable. Try again shortly.")
    if stage == "lockfile":
        raise RuntimeError("Riot Client is not ready after sign-in. Open it and try the launch button shortly.")
    raise RuntimeError("Riot Client has not finished signing in to the selected account. Try the launch button shortly.")


def _check_session_action(session: dict[str, object]) -> None:
    if session.get("actionRequired") is True or session.get("loginState") == "PendingEulaAcceptance":
        raise RuntimeError("Riot Client needs attention before the game can launch. Check the game in Riot Client.")


def _patch_state(client: RiotClientHTTP, target: str) -> object:
    try:
        return client.get_json(f"/patch-proxy/v2/patch-states{target}")
    except RiotClientError as error:
        if error.status_code in {404, 405}:
            return None  # Older Riot builds can still launch through Play.
        raise


def _patch_status(patch: object) -> str | None:
    if not isinstance(patch, dict):
        return None
    if patch.get("error"):
        raise RuntimeError("Riot Client could not update the game. Check the update in Riot Client.")
    state = patch.get("state")
    return state if isinstance(state, str) else None


def _start_patch(client: RiotClientHTTP, target: str) -> None:
    try:
        response = client.request("PUT", f"/patch-proxy/v2/priority-patch{target}", json_body={})
    except RiotClientUnavailable:
        # The request may already have reached Riot. Leave it queued in Peaks
        # and reconcile with the next patch-state read instead of reprioritizing.
        return
    if not 200 <= response.status_code < 300:
        raise RuntimeError("Riot Client could not start the update. Check the update in Riot Client.")


def _game_running(client: RiotClientHTTP, target: str) -> bool:
    _, _, product, _, patchline = target.split("/")
    try:
        sessions = client.get_json(EXTERNAL_SESSIONS_PATH)
    except RiotClientError as error:
        if error.status_code == 404:
            return False
        raise
    return isinstance(sessions, dict) and any(
        isinstance(session, dict) and session.get("productId") == product
        and session.get("patchlineId", "live") == patchline
        and session.get("phase") in {"Idle", "Gameplay", "Running"}
        for session in sessions.values()
    )


def _play(
    client: RiotClientHTTP, product_path: str, target: str, launch: PendingGameLaunch,
) -> PendingGameLaunch | None:
    try:
        client.timeout = 30.0
        response = client.request("POST", product_path)
    except RiotClientUnavailable:
        # A Play response can time out even after Riot starts the game.
        # Re-read the current client and verify the launch; never replay Play.
        deadline = monotonic() + 20.0
        for attempt in range(24):
            if attempt:
                if monotonic() >= deadline:
                    break
                sleep(0.75)
            lockfile = discover_riot_client().lockfile
            if lockfile is None:
                continue
            with RiotClientHTTP(lockfile, timeout=2.0) as fresh:
                try:
                    if local_authorization_subject(fresh) != launch.subject:
                        break
                    if _game_running(fresh, target):
                        return None
                    if attempt >= 2 and fresh.get_json("/product-launcher/v1/is-launch-request-pending") is not True:
                        break
                except RiotClientError:
                    if attempt >= 2:
                        break
        _LOGGER.warning("riot_launcher.play_unconfirmed")
    except RiotClientError:
        _LOGGER.warning("riot_launcher.play_unconfirmed")
    else:
        if 200 <= response.status_code < 300:
            return None
        _LOGGER.warning("riot_launcher.play_rejected status=%s", response.status_code)
        if response.status_code in {409, 424}:
            client.timeout = 3.0
            try:
                patch_status = _patch_status(_patch_state(client, target))
            except RiotClientError:
                patch_status = None
            if patch_status in _PATCHING_STATES:
                if patch_status == "OutOfDate":
                    if launch.require_existing_session and local_authorization_subject(client) != launch.subject:
                        raise RiotSignInRequired()
                    _start_patch(client, target)
                return launch
    raise RuntimeError("Riot Client could not start the game. Check its sign-in and update status, then try again.")

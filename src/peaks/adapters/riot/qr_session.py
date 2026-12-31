"""Prepare the local Riot Client's own QR challenge for an explicit Connect action.

The challenge stays in the Python service. No renderer-supplied URL, lockfile,
credential injection, UI modification or screen coordinates are involved.
"""

from __future__ import annotations

import platform
from collections.abc import Callable
from contextlib import ExitStack, suppress
from dataclasses import dataclass, field
from time import sleep
from typing import Any

from peaks.domain.models import Game

from .client import (
    EXTERNAL_SESSIONS_PATH,
    RiotClientError,
    RiotClientHTTP,
    RiotClientUnavailable,
)
from .client import local_authorization_subject as _subject
from .discovery import RiotLockfile, discover_riot_client, running_process_names
from .launcher import open_riot_client
from .qr import QRLoginPayload, QRParseError, parse_qr_text

_AUTHENTICATION = "/rso-authenticator/v1/authentication"
_SESSION = "/player-session-lifecycle/v1/session"
_READY = "/rso-auth/configuration/v3/ready-state"
_LANGUAGES = {"en": "en_US", "fr": "fr_FR", "ko": "ko_KR"}


class LocalQRSessionReplaced(RuntimeError):
    """Riot's newly mounted login form replaced our pending QR challenge."""


class LocalQRClientRestarted(RuntimeError):
    """The local client that owned the approved challenge was replaced."""


@dataclass(frozen=True, slots=True)
class LocalQRChallenge(QRLoginPayload):
    lockfile: RiotLockfile = field(repr=False)


def _check_cancelled(cancelled: Callable[[], bool] | None) -> None:
    if cancelled is not None and cancelled():
        raise RuntimeError("Connection cancelled")


def _require_success(status: int, message: str) -> None:
    if not 200 <= status < 300:
        raise RuntimeError(message)


def _wait_for_client(
    cancelled: Callable[[], bool] | None = None, *, open_when_closed: bool = False,
) -> RiotLockfile:
    for attempt in range(70):
        _check_cancelled(cancelled)
        discovered = discover_riot_client()
        if discovered.lockfile is not None:
            return discovered.lockfile
        if open_when_closed and not discovered.client_process_running:
            open_riot_client()
            open_when_closed = False
        if attempt < 69:
            sleep(0.5)
    raise RuntimeError("Riot Client is taking too long to open. Try Connect again shortly.")


def _wait_for_authorization_route(client: RiotClientHTTP, cancelled: Callable[[], bool] | None = None) -> str | None:
    # A verified lockfile can appear before Riot initializes its auth routes.
    for attempt in range(40):
        _check_cancelled(cancelled)
        try:
            return _subject(client)
        except RiotClientError as error:
            if discover_riot_client().lockfile != client.lockfile:
                raise LocalQRClientRestarted from None
            if error.status_code not in {None, 400, 503}:
                raise
            if attempt < 39:
                sleep(0.5)
    raise RuntimeError("Riot Client is not ready for QR sign-in. Try Connect again shortly.")


def _restart_signed_out_client(
    client: RiotClientHTTP, lockfile: RiotLockfile, cancelled: Callable[[], bool] | None = None,
) -> RiotLockfile:
    # Riot can retain broken League configuration observers after sign-out.
    # The same empty League client occurs with Riot's own Play button. Use
    # Riot's normal quit action, never terminate a process or a running game.
    try:
        response = client.request("POST", "/riot-client-lifecycle/v1/quit")
    except RiotClientUnavailable:
        # Riot holds the quit request open while it defers quitting, e.g.
        # during a game launch that has not finished. Wait for it below
        # instead of reporting a client that is merely not ready yet.
        response = None
    if response is not None:
        _require_success(response.status_code, "Riot Client could not restart after sign-out. Close it and try Connect again.")
    for attempt in range(40):
        _check_cancelled(cancelled)
        current = discover_riot_client().lockfile
        if current is None:
            open_riot_client()
            return _wait_for_client(cancelled)
        if current.pid != lockfile.pid:
            return current
        if attempt < 39:
            sleep(0.5)
    raise RuntimeError("Riot Client has not finished closing. A game may still be starting. Close Riot Client and try Connect again.")


_GAME_PROCESSES = {
    Game.VALORANT: frozenset({"valorant-win64-shipping.exe", "valorant.exe"}),
    Game.LEAGUE_OF_LEGENDS: frozenset({"league of legends.exe"}),
    Game.TFT: frozenset({"tftclient-win64-shipping.exe"}),
}
_SIGN_OUT_GAME_PROCESSES = frozenset().union(*_GAME_PROCESSES.values())
_QUIT_GAME_PROCESSES = {
    **_GAME_PROCESSES,
    Game.LEAGUE_OF_LEGENDS: _GAME_PROCESSES[Game.LEAGUE_OF_LEGENDS] | {
        "leagueclient.exe", "leagueclientux.exe", "leagueclientuxrender.exe",
    },
}


GAME_CLOSE_CONFIRMATION = "Signing out will close your current game. Confirm to sign out anyway."


class GameCloseConfirmationRequired(RuntimeError):
    """Not a failure: signing out would close a running game, so ask first."""

    def __init__(self) -> None:
        super().__init__(GAME_CLOSE_CONFIRMATION)


def running_riot_games() -> list[Game]:
    names = running_process_names()
    return [game for game, processes in _QUIT_GAME_PROCESSES.items() if names & processes]


def _running_game_processes(process_names: frozenset[str] = _SIGN_OUT_GAME_PROCESSES) -> list[Any]:
    """Running Riot game processes, from the menus to a live match."""
    if platform.system() != "Windows":
        return []
    import psutil  # type: ignore[import-untyped]

    targets = []
    for process in psutil.process_iter(["name"]):
        name = process.info.get("name") if isinstance(process.info, dict) else None
        if isinstance(name, str) and name.casefold() in process_names:
            targets.append(process)
    return targets


def close_running_games(game: Game | None = None) -> int:
    """Close the requested game, or gameplay processes for a confirmed sign-out.

    Asks each game to exit, then forces any that remain. Returns how many
    game processes were closed.
    """
    targets = _running_game_processes(_QUIT_GAME_PROCESSES[game]) if game is not None else _running_game_processes()
    if not targets:
        return 0
    import psutil

    for process in targets:
        with suppress(psutil.NoSuchProcess, psutil.AccessDenied):
            process.terminate()
    _gone, alive = psutil.wait_procs(targets, timeout=5)
    for process in alive:
        with suppress(psutil.NoSuchProcess, psutil.AccessDenied):
            process.kill()
    _gone, remaining = psutil.wait_procs(alive, timeout=3)
    if remaining:
        raise RuntimeError("Peaks could not close the running game. Close it, then try again.")
    return len(targets)


# About 20 seconds for Riot to end the session, e.g. while a game exits.
_SIGN_OUT_POLLS = 40
# Riot can ignore a sign-out it receives while it still tracks a game; ask again.
_SIGN_OUT_RETRY_POLLS = 6
_UNREACHABLE_POLLS = 4
_GAMES_RELEASE_POLLS = 20
_GAME_PRODUCTS = frozenset({"valorant", "league_of_legends", "teamfighttactics"})


def _tracks_a_game(client: RiotClientHTTP) -> bool:
    """Whether Riot Client still holds a game session (it outlives the process briefly)."""
    try:
        sessions = client.get_json(EXTERNAL_SESSIONS_PATH)
    except RiotClientError:
        return False
    if not isinstance(sessions, dict):
        return False
    return any(
        isinstance(session, dict) and session.get("productId") in _GAME_PRODUCTS
        for session in list(sessions.values())[:32]
    )


def _wait_for_games_released(client: RiotClientHTTP) -> None:
    for attempt in range(_GAMES_RELEASE_POLLS):
        if not _tracks_a_game(client):
            return
        if attempt < _GAMES_RELEASE_POLLS - 1:
            sleep(0.5)


def _request_sign_out(client: RiotClientHTTP) -> None:
    try:
        response = client.request("DELETE", _SESSION)
    except RiotClientUnavailable:
        # Riot holds the request open while it winds the session down,
        # e.g. while a game exits. Wait for the sign-out instead.
        return
    _require_success(response.status_code, "Riot Client could not sign out. Finish the current game, then try again.")


def sign_out_local_riot(expected_puuid: str, *, close_games: bool = False) -> bool:
    """Sign the selected identity out of the running Riot Client.

    Uses Riot's own session sign-out, the same call as switching accounts.
    Returns False when Riot Client is closed or already signed out. Refuses to
    sign out any identity other than the selected one. With ``close_games``,
    running games close first, only once the signed-in identity is confirmed.
    """
    if not expected_puuid:
        raise ValueError("The selected account identity is incomplete")
    lockfile = discover_riot_client().lockfile
    if lockfile is None:
        return False
    try:
        with RiotClientHTTP(lockfile, timeout=3.0) as client:
            subject = _subject(client)
            if subject is None:
                return False
            if subject != expected_puuid:
                raise RuntimeError("Riot Client is signed in to a different account.")
            if close_games:
                if close_running_games():
                    # Riot keeps the game's session a moment after the process
                    # exits and ignores a sign-out meanwhile.
                    _wait_for_games_released(client)
            elif _running_game_processes():
                # Riot ends a running game itself on sign-out, even in its menus.
                raise GameCloseConfirmationRequired
            _request_sign_out(client)
            unreachable = 0
            for attempt in range(1, _SIGN_OUT_POLLS + 1):
                try:
                    if _subject(client) is None:
                        return True
                    unreachable = 0
                    if attempt % _SIGN_OUT_RETRY_POLLS == 0:
                        _request_sign_out(client)
                except RiotClientUnavailable:
                    # Busy while the session ends; give up once it stays silent.
                    unreachable += 1
                    if unreachable >= _UNREACHABLE_POLLS:
                        raise
                if attempt < _SIGN_OUT_POLLS:
                    sleep(0.5)
    except RiotClientUnavailable:
        raise RuntimeError("Riot Client is not responding. Try again shortly.") from None
    except RiotClientError:
        raise RuntimeError("Riot Client could not sign out. Try again shortly.") from None
    raise RuntimeError("Riot Client has not finished signing out. Try again shortly.")


def start_local_qr(
    expected_puuid: str, *, language: str = "en", restart_existing_client: bool = True,
    cancelled: Callable[[], bool] | None = None,
) -> LocalQRChallenge | None:
    """Return a fresh local challenge, or None if the selected account is signed in.

    Validate reusable credentials first. Riot's normal sign-out and quit actions
    own permission checks. Restart only after signing out another account in
    an existing client. A replaced QR is retried without another restart.
    """
    if not expected_puuid:
        raise ValueError("The selected account identity is incomplete")
    _check_cancelled(cancelled)
    discovered = discover_riot_client()
    lockfile = discovered.lockfile
    restart_after_switch = restart_existing_client and lockfile is not None
    if lockfile is None:
        if not discovered.client_process_running:
            open_riot_client()
        lockfile = _wait_for_client(cancelled, open_when_closed=discovered.client_process_running)
    for attempt in range(2):
        try:
            return _prepare_local_qr(lockfile, expected_puuid, language, restart_after_switch, cancelled)
        except LocalQRClientRestarted:
            if attempt:
                break
            lockfile = _wait_for_client(cancelled, open_when_closed=True)
            restart_after_switch = False
    raise RuntimeError("Riot Client is not ready for QR sign-in. Try Connect again shortly.")


def _prepare_local_qr(
    lockfile: RiotLockfile, expected_puuid: str, language: str, restart_after_switch: bool,
    cancelled: Callable[[], bool] | None,
) -> LocalQRChallenge | None:
    try:
        with ExitStack() as resources:
            client = resources.enter_context(RiotClientHTTP(lockfile, timeout=3.0))
            subject = _wait_for_authorization_route(client, cancelled)
            if subject == expected_puuid:
                return None
            if subject is not None:
                try:
                    response = client.request("DELETE", _SESSION)
                except RiotClientUnavailable:
                    # The request can outlast the connection while Riot ends the session.
                    pass
                else:
                    _require_success(response.status_code, "Riot Client could not switch accounts. Finish the current game or sign out in Riot Client, then try again.")
                for attempt in range(10):
                    _check_cancelled(cancelled)
                    subject = _wait_for_authorization_route(client, cancelled)
                    if subject is None:
                        break
                    if subject == expected_puuid:
                        return None
                    if attempt < 9:
                        sleep(0.5)
                else:
                    raise RuntimeError("Riot Client has not finished signing out. Try Connect again shortly.")

                if restart_after_switch:
                    lockfile = _restart_signed_out_client(client, lockfile, cancelled)
                    client = resources.enter_context(RiotClientHTTP(lockfile, timeout=3.0))
                    subject = _wait_for_authorization_route(client, cancelled)
                    if subject == expected_puuid:
                        return None
                    if subject is not None:
                        raise RuntimeError("Riot Client signed in to a different account. Try Connect again.")

            opened_for_sign_in = False
            for attempt in range(20):
                _check_cancelled(cancelled)
                ready = None
                try:
                    ready = client.get_json(_READY)
                    if isinstance(ready, dict) and ready.get("ready") is True:
                        prompt = client.get_json(_AUTHENTICATION)
                        # Riot's initial sign-in form creates its own prompt on
                        # mount. Wait for it before creating QR, otherwise that
                        # late initialization can replace our fresh challenge.
                        if isinstance(prompt, dict) and prompt.get("type") in {"auth", "error"}:
                            break
                except RiotClientError as error:
                    if discover_riot_client().lockfile != lockfile:
                        raise LocalQRClientRestarted from None
                    if error.status_code not in {None, 404, 503}:
                        raise
                    if ready is None and error.status_code == 404 and not opened_for_sign_in:
                        # Riot's background process publishes a lockfile but can
                        # leave the sign-in routes unmounted until opened normally.
                        open_riot_client()
                        opened_for_sign_in = True
                if attempt < 19:
                    sleep(0.5)
            else:
                raise RuntimeError("Riot Client is not ready for QR sign-in. Try Connect again shortly.")

            # Same sequence as Riot's QR tab: clear a pending prompt, then let
            # Riot create and poll its own challenge. A live account was either
            # already the selected account (returned above), or signed out first.
            response = client.request("DELETE", _AUTHENTICATION)
            _check_cancelled(cancelled)
            _require_success(response.status_code, "Riot Client could not prepare QR sign-in. Try again.")
            challenge = client.json("POST", f"{_AUTHENTICATION}/qrcode", json_body={
                "language": _LANGUAGES.get(language, "en_US"), "productId": "riot-client",
            })
            if not isinstance(challenge, dict) or challenge.get("type") != "auth":
                raise RuntimeError("Riot Client could not create a QR sign-in request. Try again.")
            auth = challenge.get("auth")
            if not isinstance(auth, dict) or auth.get("auth_method") != "qrcode":
                raise RuntimeError("Riot Client did not return a QR sign-in request. Try again.")
            suuid, cluster = challenge.get("suuid"), challenge.get("cluster")
            if not isinstance(suuid, str) or not isinstance(cluster, str):
                raise QRParseError("Missing local challenge fields")
            qr = parse_qr_text(f"{suuid}:{cluster}")
            return LocalQRChallenge(qr.suuid, qr.cluster, lockfile)
    except RiotClientError:
        if discover_riot_client().lockfile != lockfile:
            raise LocalQRClientRestarted from None
        raise RuntimeError("Riot Client could not prepare QR sign-in. Try again shortly.") from None
    except QRParseError:
        raise RuntimeError("Riot Client could not prepare QR sign-in. Try again shortly.") from None


def wait_for_local_sign_in(
    expected_puuid: str, qr: QRLoginPayload, *, cancelled: Callable[[], bool] | None = None,
) -> None:
    """Confirm local sign-in, rather than equating remote approval with login.

    A login form can finish mounting after sign-out and replace the QR. Detect
    that case so the caller can prepare and approve one fresh local challenge.
    Never move presentation tokens out of Riot or accept another identity.
    """
    lockfile = discover_riot_client().lockfile
    if lockfile is None or (isinstance(qr, LocalQRChallenge) and qr.lockfile != lockfile):
        raise LocalQRClientRestarted
    with RiotClientHTTP(lockfile, timeout=3.0) as client:
        for attempt in range(40):
            _check_cancelled(cancelled)
            try:
                subject = _subject(client)
                if subject == expected_puuid:
                    return
                if subject is not None:
                    raise RuntimeError("Riot Client signed in to a different account. Try Connect again.")
                prompt = client.get_json(_AUTHENTICATION)
                if isinstance(prompt, dict) and prompt.get("type") == "auth":
                    auth = prompt.get("auth")
                    if (
                        isinstance(auth, dict)
                        and auth.get("auth_method") in {"riot_identity", "qrcode"}
                        and prompt.get("suuid")
                        and prompt["suuid"] != qr.suuid
                    ):
                        raise LocalQRSessionReplaced("Riot Client replaced the pending QR session.")
            except RiotClientError as error:
                # Riot can install an update and restart while an approved QR
                # is pending. Recover on its new endpoint instead of polling
                # the old port until the sign-in times out.
                if discover_riot_client().lockfile != lockfile:
                    raise LocalQRClientRestarted from None
                if error.status_code not in {None, 404, 503}:
                    raise RuntimeError("Riot Client could not finish signing in. Try Connect again shortly.") from None
            if attempt < 39:
                sleep(0.5)
    raise RuntimeError("Riot Client has not finished signing in. Try Connect again shortly.")

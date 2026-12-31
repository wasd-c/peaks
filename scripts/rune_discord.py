"""Windows Discord RPC. Only catalogued artwork and bounded game statistics leave Peaks."""

import asyncio
import json
import math
import os
import re
import struct
import threading
import time
import uuid
from pathlib import Path

APP_ID = "1549634813756178503"
DATA = json.loads(Path(__file__).with_name("rune_discord.json").read_text(encoding="utf8"))


def key(value):
    if isinstance(value, str) and len(value) <= 256 and not re.search(r"[\0-\x1f\x7f-\x9f]", value):
        return value.strip().lower()
    return ""


def number(value, maximum=1000):
    return type(value) in (int, float) and 0 <= value <= maximum and int(value) == value


def teams_of(match):
    teams = match.get("teams")
    if not isinstance(teams, list) or len(teams) > 32:
        return []
    total = 0
    for team in teams:
        players = team.get("players") if isinstance(team, dict) else None
        if not isinstance(players, list) or any(not isinstance(p, dict) for p in players):
            return []
        total += len(players)
        if total > 64:
            return []
    return teams


def mode_of(match, val, tft, arena):
    if not val:
        for field in ("queue", "queueId"):
            value = match.get(field)
            if number(value, 100000) or re.fullmatch(r"0|[1-9][0-9]{0,5}", key(value)):
                return DATA["TFT_QUEUE_MODES" if tft else "LEAGUE_QUEUE_MODES"].get(
                    str(value).strip(), "TFT" if tft else "League of Legends"
                )
        if tft and match.get("teamMode") == "duos":
            return "Double Up"
    lookup = DATA["modeLookup" if val else "tftModeLookup" if tft else "leagueModeLookup"]
    for field in ("queue", "queueId", "modeId", "mode"):
        name = key(match.get(field))
        if val and name.startswith("/game/gamemodes/"):
            name = name.split("/")[-1].split(".")[0].removesuffix("_gamemode")
        if name in lookup:
            return lookup[name]
    if val:
        return "Skirmish" if arena.get("skirmish") else "VALORANT"
    return "TFT" if tft else "League of Legends"


def build_activity(state):
    match = state.get("currentMatch")
    settings = state.get("settings")
    if (
        state.get("locked") is not False
        or state.get("gameDetected") is not True
        or not isinstance(settings, dict)
        or settings.get("streamerMode", False) is not False
        or not isinstance(match, dict)
        or match.get("isStale", False) is not False
    ):
        return None
    game, phase = match.get("game"), match.get("phase")
    val, tft = game == "VALORANT", game == "Teamfight Tactics"
    phases = DATA["VALORANT_PHASES" if val else "LEAGUE_PHASES"]
    if (
        not (val or tft or game == "League of Legends")
        or not isinstance(phase, str)
        or phase not in phases
    ):
        return None
    teams = teams_of(match)
    owners = [
        (p, i) for i, team in enumerate(teams) for p in team["players"] if p.get("self") is True
    ]
    player, own = (
        owners[0] if len(owners) == 1 and owners[0][0].get("hidden", False) is False else ({}, None)
    )
    live = phase == "live"
    choosing = live or phase == "pregame"
    stats = player.get("stats") if live and isinstance(player.get("stats"), dict) else {}
    arena = DATA["mapLookup"].get(key(match.get("map")), {}) if choosing and val else {}
    mode = mode_of(match, val, tft, arena)
    parts = [mode]
    assets = {"small_image": DATA["DISCORD_PEAKS_IMAGE"], "small_text": "Peaks"}
    if not live:
        parts.append("Getting ready" if tft and choosing else phases[phase])
    if val:
        verb = "Playing"
        if number(stats.get("kills")) and number(stats.get("deaths")):
            diff = stats["kills"] - stats["deaths"]
            verb = (
                "Throwing"
                if diff <= -8
                else "Inting"
                if diff < 0
                else "Trying"
                if diff < 7
                else "Carrying"
            )
        details = (
            f"{verb} on {arena['name']}"
            if arena
            else "Playing VALORANT"
            if verb == "Playing"
            else f"{verb} in VALORANT"
        )
        art = DATA["agentLookup"].get(key(player.get("agent"))) if choosing else None
        art = art or arena
        if art:
            assets.update(large_image=art["image"], large_text=art["name"])
        if (
            live
            and own is not None
            and len(teams) == 2
            and not match.get("freeForAll")
            and mode != "Deathmatch"
        ):
            scores = [str(teams[i].get("score")) for i in (own, 1 - own)]
            if all(re.fullmatch(r"0|[1-9][0-9]?|100", v) for v in scores):
                parts.append(":".join(scores))
    else:
        pbe = " (PBE)" if match.get("patchline") == "pbe" else ""
        champ = (
            DATA["championLookup"].get(key(player.get("agent"))) if choosing and not tft else None
        )
        place = DATA["leagueMapLookup"].get(key(match.get("map")))
        label = champ["name"] if champ else "Playing"
        details = (
            "Playing Teamfight Tactics"
            if tft
            else (
                f"{label} on {place}"
                if choosing and place
                else f"{label} in League of Legends"
                if champ
                else "Playing League of Legends"
            )
        )
        details += pbe
        assets.update(
            large_image=DATA["DISCORD_TFT_IMAGE"]
            if tft
            else champ["image"]
            if champ
            else DATA["LEAGUE_DEFAULT_IMAGE"],
            large_text=(f"{label}   {game}" if champ else game) + pbe,
        )
        hp = stats.get("health")
        if tft and type(hp) in (int, float) and 0 <= hp <= 1000:
            parts.append(f"{math.floor(hp * 10 + 0.5) / 10:g} HP")
        fields = ("kills", "deaths", "assists")
        if not tft and all(number(stats.get(k)) for k in fields):
            parts.append("/".join(str(int(stats[k])) for k in fields) + " KDA")
        if live and elapsed(match) is not None:
            parts.append(match["elapsed"])
        if len(parts) == 1:
            parts.append(phases[phase])
    result = {"type": 0, "details": details, "assets": assets}
    size, limit = match.get("partySize"), match.get("partyMax")
    bound = 20 if val else 64
    if number(size, bound) and size:
        queue = key(match.get("queue")) or key(match.get("queueId"))
        party_mode = DATA["modeLookup"].get(queue) if queue else mode
        if (
            val
            and "partyMax" not in match
            and size <= 5
            and not match.get("freeForAll")
            and len(teams) <= 2
            and party_mode in DATA["five"]
        ):
            limit = 5
        if number(limit, bound) and limit >= size:
            if mode == "Skirmish":
                limit = max(
                    size, min(limit, 2 if sum(len(t["players"]) for t in teams) == 2 else 4)
                )
            result["party"] = {"size": [size, limit]}
        else:
            parts.append(f"Party of {size}")
    result["state"] = "   ".join(parts)
    return result


def elapsed(match):
    value = match.get("elapsed")
    if isinstance(value, str) and re.fullmatch(r"(0|[1-9][0-9]{0,2}):[0-5][0-9]", value):
        minutes, seconds = value.split(":")
        return int(minutes) * 60 + int(seconds)
    return None


def frame(op, data):
    body = json.dumps(data, separators=(",", ":")).encode()
    return struct.pack("<II", op, len(body)) + body


async def read_frame(reader):
    op, size = struct.unpack("<II", await reader.readexactly(8))
    if size > 65536:
        raise ValueError
    data = json.loads(await reader.readexactly(size))
    if not isinstance(data, dict):
        raise ValueError
    return op, data


async def connect():
    loop = asyncio.get_running_loop()
    for index in range(10):
        reader = asyncio.StreamReader()
        protocol = asyncio.StreamReaderProtocol(reader)
        try:
            transport, _ = await asyncio.wait_for(
                loop.create_pipe_connection(
                    lambda protocol=protocol: protocol, rf"\\.\pipe\discord-ipc-{index}"
                ),
                1,
            )
            return reader, asyncio.StreamWriter(transport, protocol, reader, loop)
        except OSError:
            pass
    raise OSError


class Presence:
    def __init__(self, app_id=APP_ID):
        self.app_id = app_id
        self.clock = self.activity = None
        self.deadline = 0
        self.status = "disabled"
        self.stopping = threading.Event()
        self.thread = None
        self.lock = threading.Lock()

    def observe(self, state, enabled):
        with self.lock:
            activity = build_activity(state) if enabled else None
            if activity:
                match = state["currentMatch"]
                mid = match.get("id")
                mid = mid if isinstance(mid, str) and 0 < len(mid) <= 256 else None
                phase = match["game"], match["phase"]
                if (
                    not self.clock
                    or self.clock[0] != phase
                    or (mid and self.clock[1] and mid != self.clock[1])
                ):
                    offset = (elapsed(match) or 0) if phase[1] == "live" else 0
                    self.clock = phase, mid, max(0, int(time.time()) - offset)
                elif mid:
                    self.clock = phase, mid, self.clock[2]
                activity["timestamps"] = {"start": self.clock[2]}
            elif (
                not (state.get("currentMatch") or {}).get("isStale")
                or state.get("locked")
                or not enabled
            ):
                self.clock = None
            self.activity = activity
            self.deadline = time.monotonic() + 60
            if not enabled:
                self.status = "disabled"
            elif self.status == "disabled":
                self.status = "idle"
            if activity and not self.thread:
                self.thread = threading.Thread(target=lambda: asyncio.run(self.run()), daemon=True)
                self.thread.start()

    def desired(self):
        with self.lock:
            if self.stopping.is_set() or time.monotonic() >= self.deadline:
                return None
            return self.activity

    async def session(self, reader, writer):
        writer.write(frame(0, {"v": 1, "client_id": self.app_id}))
        pending = None
        sent = None
        timeout = time.monotonic() + 5
        ready = False
        incoming = asyncio.create_task(read_frame(reader))
        try:
            while True:
                desired = self.desired()
                if ready and desired != sent:
                    pending = str(uuid.uuid4())
                    writer.write(
                        frame(
                            1,
                            {
                                "cmd": "SET_ACTIVITY",
                                "args": {"pid": os.getpid(), "activity": desired},
                                "nonce": pending,
                            },
                        )
                    )
                    await asyncio.wait_for(writer.drain(), 1)
                    sent = desired
                    timeout = time.monotonic() + 5
                if desired is None:
                    return
                if (pending or not ready) and time.monotonic() >= timeout:
                    raise TimeoutError
                if not (await asyncio.wait([incoming], timeout=0.25))[0]:
                    continue
                op, msg = incoming.result()
                if op == 3:
                    writer.write(frame(4, msg))
                elif op == 2 or msg.get("evt") == "ERROR":
                    raise OSError
                elif op == 1 and msg.get("evt") == "READY":
                    ready = True
                elif (
                    op == 1
                    and msg.get("cmd") == "SET_ACTIVITY"
                    and pending
                    and msg.get("nonce") == pending
                ):
                    self.status = "connected"
                    pending = None
                incoming = asyncio.create_task(read_frame(reader))
        finally:
            incoming.cancel()
            await asyncio.gather(incoming, return_exceptions=True)
            writer.close()

    async def run(self):
        while not self.stopping.is_set():
            if self.desired() is None:
                if self.status != "disabled":
                    self.status = "idle"
                await asyncio.sleep(0.25)
                continue
            try:
                self.status = "connecting"
                await self.session(*await asyncio.wait_for(connect(), 4))
            except (OSError, EOFError, ValueError, RecursionError):
                self.status = "offline"
                for _ in range(20):
                    if self.desired() is None:
                        break
                    await asyncio.sleep(0.25)

    def close(self):
        self.stopping.set()
        if self.thread:
            self.thread.join(timeout=5)

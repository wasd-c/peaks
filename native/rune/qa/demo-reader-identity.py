"""Dormant identity adapter for a future, independently attested DEMO lab.

No launcher, environment switches, bridge imports, files, persistence or network.
This intentionally does not claim that a real process is a fixture. The caller
must separately attest that provenance before constructing a new DEMO session.
The output is a minimal, identity-free reader fixture, not a full demo view.
"""
from uuid import uuid4


class DemoReaderRefused(ValueError):
    """Fixed diagnostic only; do not attach wire payloads."""


def _need(condition):
    if not condition:
        raise DemoReaderRefused("synthetic reader request refused")


# src/peaks/application/demo_data.py; not a general alias table.
_ROSTER = {
    "own-aureline": ("Aur\u00e9l\u00efne#EUW", ("v-1", "v-2", "v-3")),
    "own-peaks": ("peaks#0001", ("l-1", "l-2")),
    "own-serein": ("serein#quiet", ("t-1",)),
}

# Narrow public report facts from the same fixture after bridge._match
# canonicalizes game/result. Readiness is about a projected detail, not names,
# team art, provider IDs, tokens, opaque match metadata, or real processes.
_REPORTS = {
    "v-1": ("VALORANT", "Win", "Competitive", "Abyss", "13 \u2014 8", "+21 RR"),
    "v-2": ("VALORANT", "Defeat", "Competitive", "Ascent", "10 \u2014 13", "-16 RR"),
    "v-3": ("VALORANT", "Win", "Competitive", "Lotus", "13 \u2014 4", "+24 RR"),
    "l-1": ("League of Legends", "Win", "Ranked Solo", "Summoner's Rift", "32 \u2014 21", "+24 LP"),
    "l-2": ("League of Legends", "Defeat", "Ranked Solo", "Summoner's Rift", "19 \u2014 28", "-18 LP"),
    "t-1": ("Teamfight Tactics", "Top 4", "Ranked", "Current set", "Top 4", "+31 LP"),
}
_REPORT_FIELDS = ("game", "result", "mode", "map", "score", "delta")
_PRIVATE_ACCOUNT_KEYS = {
    "puuid", "token", "accesstoken", "refreshtoken", "sessiontoken", "cookie", "cookies",
    "password", "credential", "credentials", "secret", "totpsecret", "totpseed", "apikey",
}


def _token_id(value):
    return type(value) is int and 0 < value <= (1 << 53) - 1


def _result(envelope, expected_id):
    _need(type(envelope) is dict and set(envelope) == {"id", "result"})
    _need(_token_id(envelope["id"]) and envelope["id"] == expected_id)
    return envelope["result"]


class DemoReaderIdentity:
    """One startup validation, one active history and one outstanding read.

    The receipt and ticket are intentionally opaque process-local references.
    No queued result or account alias survives a reload, navigation revoke,
    privacy transition or an invalid current reply. The worker must not be
    allowed to send app life-cycle or mutating commands through this adapter.
    """

    def __init__(self):
        self.revoke()

    def revoke(self):
        self._receipt = None
        self._aliases = {}
        self._history = None
        self._pending = None
        self._last_id = 0

    def accept_snapshot(self, expected_id, envelope):
        # A fresh startup, even a rejected one, may not use the earlier scope.
        self.revoke()
        _need(_token_id(expected_id))
        reply = _result(envelope, expected_id)
        _need(type(reply) is dict and reply.get("locked") is False
              and reply.get("hasPasscode") is True and reply.get("pinMode") == "unlock")
        options = reply.get("settings")
        _need(type(options) is dict and options.get("streamerMode") is False)
        roster = reply.get("accounts")
        _need(type(roster) is list and len(roster) == len(_ROSTER))
        raw_rows = {}
        for row in roster:
            _need(type(row) is dict and all(type(key) is str for key in row))
            raw = row.get("id")
            _need(type(raw) is str and raw in _ROSTER and raw not in raw_rows)
            tag, _ = _ROSTER[raw]
            _need(row.get("owned") is True and row.get("riotId") == tag)
            _need(not any(key.lower().replace("_", "").replace("-", "") in _PRIVATE_ACCOUNT_KEYS for key in row))
            raw_rows[raw] = "account-" + str(uuid4())
        active = reply.get("activeAccountId")
        _need("activeAccountId" in reply and
              (active is None or (type(active) is str and active in raw_rows)))

        self._receipt = object()
        self._last_id = expected_id
        self._aliases = {new: old for old, new in raw_rows.items()}
        _need(len(self._aliases) == len(_ROSTER))
        # Never pass the names and game data from the input snapshot through.
        return self._receipt, {"id": expected_id, "result": {
            "locked": False, "hasPasscode": True, "pinMode": "unlock",
            "settings": {"streamerMode": False},
            "accounts": [{"id": new, "owned": True} for new in raw_rows.values()],
            "activeAccountId": None if active is None else raw_rows[active],
        }}

    def admit(self, receipt, envelope):
        _need(self._receipt is not None and receipt is self._receipt and self._pending is None)
        _need(type(envelope) is dict and set(envelope) == {"id", "command", "payload"})
        id_, command, payload = envelope["id"], envelope["command"], envelope["payload"]
        _need(_token_id(id_) and id_ > self._last_id and type(command) is str and type(payload) is dict)
        _need(command in ("account_activity", "account_match"))
        keys = {"accountId"} if command == "account_activity" else {"accountId", "matchId"}
        _need(set(payload) == keys)
        alias = payload["accountId"]
        _need(type(alias) is str and alias in self._aliases)
        raw = self._aliases[alias]
        wanted = None
        if command == "account_match":
            wanted = payload["matchId"]
            _need(self._history is not None and self._history[0] == raw
                  and type(wanted) is str and wanted in self._history[1])
        else:
            # Previous match scope ends at *admission*, not the next ACK.
            self._history = None

        ticket = object()
        self._last_id = id_
        self._pending = (ticket, id_, command, raw, wanted)
        return ticket, {"id": id_, "command": command, "payload": {**payload, "accountId": raw}}

    def complete(self, ticket, envelope):
        _need(self._pending is not None and ticket is self._pending[0])
        _, id_, command, raw, wanted = self._pending
        self._pending = None
        try:
            result = _result(envelope, id_)
            if command == "account_activity":
                projected, recorded = self._activity(raw, result)
                self._history = (raw, recorded)
            else:
                projected = self._report(wanted, result)
        except DemoReaderRefused:
            self.revoke()
            raise
        return {"id": id_, "result": projected}

    @staticmethod
    def _activity(raw, result):
        _need(type(result) is dict and set(result) == {"matches", "connectionDays", "identities", "ranks"})
        _need(all(type(result[key]) is list and not result[key] for key in ("connectionDays", "identities", "ranks")))
        recorded = _ROSTER[raw][1]
        rows = result["matches"]
        _need(type(rows) is list and len(rows) <= len(recorded))
        seen = set()
        projected = []
        for row in rows:
            _need(type(row) is dict)
            match_id = row.get("id")
            _need(type(match_id) is str and match_id in recorded and match_id not in seen)
            _need(row.get("game") == _REPORTS[match_id][0])
            seen.add(match_id)
            projected.append({"id": match_id, "game": _REPORTS[match_id][0]})
        return {"matches": projected, "connectionDays": [], "identities": [], "ranks": []}, frozenset(seen)

    @staticmethod
    def _report(wanted, result):
        if result is None:
            return None
        _need(type(result) is dict and result.get("id") == wanted)
        expected = dict(zip(_REPORT_FIELDS, _REPORTS[wanted]))
        _need(all(result.get(key) == value for key, value in expected.items()))
        # Include only validated release-facing fixture facts. A dangerous
        # key or an unknown nested name cannot reach the reader or its log.
        return {"id": wanted, **expected}

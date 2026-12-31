"""Opt-in, bounded schema-2 diagnostics using the same relay as Electron."""

import http.client
import json
import threading
from time import monotonic

from scripts.rune_release import VERSION

COMMANDS = frozenset(
    [
        "state",
        "activity",
        "refresh",
        "search",
        "settings",
        "add_account",
        "remove_account",
        "set_account_icon",
        "import_session",
        "connect_riot_client",
        "cancel_connection",
        "sign_out_riot",
        "launch_favorite_game",
        "open_riot_account",
        "refresh_equipped_icons",
        "pin",
        "lock",
        "change_pin",
        "api_key",
        "copy_totp",
        "enable_riot_mfa",
        "toggle_follow",
        "account",
        "match",
    ]
)


class Diagnostics:
    def __init__(self):
        self.enabled = False
        self.pending = []
        self.last = {}
        self.lock = threading.Lock()
        self.stop = threading.Event()
        self.thread = None
        self.request = None

    def consent(self, enabled):
        with self.lock:
            if enabled == self.enabled:
                return
            self.enabled = enabled
            self.pending.clear()
            self.last.clear()
            if not enabled and self.request:
                self.request.close()
                self.request = None
            if enabled and self.thread is None:
                self.thread = threading.Thread(target=self.run, daemon=True)
                self.thread.start()

    def record(self, command, ok, duration):
        command = {"account_activity": "account", "account_match": "match"}.get(command, command)
        if command not in COMMANDS:
            return
        now = monotonic()
        with self.lock:
            key = command, ok
            if not self.enabled or len(self.pending) >= 32 or now - self.last.get(key, -61) < 60:
                return
            self.last[key] = now
            item = {
                "event": "command.completed",
                "platform": "win32",
                "version": VERSION,
                "command": command,
                "outcome": "success" if ok else "failure",
                "duration_ms": min(300000, max(0, round(duration * 10) * 100)),
            }
            if not ok:
                item["error_type"] = "Unclassified"
            self.pending.append(item)

    def flush(self):
        with self.lock:
            if not self.enabled or not self.pending:
                return
            batch, self.pending = self.pending, []
            conn = http.client.HTTPSConnection("metrics.gemstud.io", timeout=8)
            self.request = conn
        try:
            conn.connect()
            with self.lock:
                if not self.enabled or self.request is not conn:
                    return
            conn.request(
                "POST",
                "/peaks/v1/events",
                json.dumps({"schema": 2, "events": batch}),
                {"Content-Type": "application/json"},
            )
            conn.getresponse().close()
        except (OSError, http.client.HTTPException):
            pass
        finally:
            conn.close()
            with self.lock:
                self.request = None

    def run(self):
        while not self.stop.wait(30):
            self.flush()

    def close(self):
        self.consent(False)
        self.stop.set()

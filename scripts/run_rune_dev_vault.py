"""Run the native dev Reader on a disposable snapshot of this user's Peaks profile.

Build peaks-rune-dev-vault with --no-default-features --features dev-vault.
Run with .venv/Scripts/python.exe -I -B scripts/run_rune_dev_vault.py [--check].
The native form owns PIN input. No command line, log or environment PIN.
"""

from __future__ import annotations

import json
import logging
import os
import sqlite3
import subprocess
import sys
import tempfile
from contextlib import closing
from pathlib import Path

from platformdirs import user_data_path

ROOT = Path(__file__).resolve().parents[1]
EXE = (
    ROOT
    / "native/rune/target/win-preview-a931/x86_64-pc-windows-msvc/debug/peaks-rune-dev-vault.exe"
)
if not getattr(sys, "frozen", False):
    sys.path[:0] = [str(ROOT), str(ROOT / "src")]

from peaks.adapters.persistence import Database, SecretVault  # noqa: E402
from peaks.adapters.playwright_context import (  # noqa: E402
    installed_channel,
    open_system_headless_context,
    webdriver_path,
)
from peaks.bridge import Bridge  # noqa: E402


def require(condition: bool) -> None:
    if not condition:
        raise RuntimeError("Snapshot validation failed")


class Snapshot(Bridge):
    """Reuse the local account and match projections without opening live services."""

    request_limit = 8192

    def __init__(self, repository: Database, vault: SecretVault):
        self.repository = repository
        self.vault = vault
        super().__init__()
        require(not self.demo and self._locked)
        require(self._pin_mode == ("unlock" if vault.has_pin else "create"))
        count = repository.connection.execute(
            "SELECT COUNT(*) FROM accounts WHERE is_owned=1"
        ).fetchone()[0]
        require(len(self.accounts) == count)

    def _open_services(self, *, recover_reset: bool = True) -> None:
        self._repository = self.repository
        self._vault = self.vault
        require(self.vault.has_pin)
        self._pin_mode = "unlock"
        self._load_database()

    def _load_sensitive_configuration(self) -> None:
        # This reader has no online search or Riot operations.
        pass

    def read(self, command: str, payload: dict):
        if command not in ("state", "pin", "lock", "account_activity", "account_match"):
            raise PermissionError
        if command == "pin":
            require(self._locked and self._pin_mode == "unlock" and self.vault.has_pin)
            require(set(payload) == {"pin"} and isinstance(payload["pin"], str))
        return self.handle(command, payload)


def copy_profile(source: Path, folder: Path, repository: Database) -> SecretVault:
    require(source.resolve() != folder.resolve())
    protected = source / ".vault-pepper.dpapi"
    blob = protected.read_bytes() if protected.is_file() else None
    encrypted = (source / "vault.json").read_bytes()
    with closing(sqlite3.connect((source / "peaks.sqlite3").as_uri() + "?mode=ro", uri=True)) as db:
        db.backup(repository.connection)
    require(encrypted == (source / "vault.json").read_bytes())
    conn = repository.connection
    require(conn.execute("PRAGMA integrity_check").fetchone()[0] == "ok")
    version = int(conn.execute("SELECT value FROM schema_meta WHERE key='version'").fetchone()[0])
    require(0 < version <= Database.SCHEMA_VERSION)
    repository.initialize()
    with (folder / "vault.json").open("xb") as out:
        out.write(encrypted)
    require(blob == (protected.read_bytes() if protected.is_file() else None))
    if blob is not None:
        with (folder / protected.name).open("xb") as out:
            out.write(blob)
    vault = SecretVault(folder / "vault.json")
    vault._read_header()
    require(bool(vault._pepper.get_existing_peppers()))
    return vault


def run_reader(
    session: Snapshot,
    check: bool,
    *,
    executable: Path = EXE,
    banner: bytes = b"PEAKS_ELECTRON_COPY_V1\n",
    pipe_mode: str = "--stdio-electron-copy",
) -> int:
    require(executable.resolve(strict=True) == executable)
    mode = pipe_mode + ("-headless" if check else "")
    env = {"SystemRoot": os.environ["SYSTEMROOT"]}
    if not check and getattr(session, "desktop", None):
        env.update(session.desktop.environment())
    if getattr(session, "icon_dir", None):
        env["PEAKS_RUNE_ICONS"] = str(session.icon_dir)
    with subprocess.Popen(
        [str(executable), mode],
        cwd=executable.parent,
        env=env,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        creationflags=subprocess.CREATE_NO_WINDOW,
    ) as child:
        try:
            assert child.stdin and child.stdout
            child.stdin.write(banner)
            child.stdin.flush()
            last = 0
            while raw := child.stdout.readline(session.request_limit + 1):
                require(len(raw) <= session.request_limit and raw.endswith(b"\n"))
                request = json.loads(raw)
                ident, command, payload = request["id"], request["command"], request["payload"]
                require(type(ident) is int and last < ident <= 2**53 - 1)
                require(type(payload) is dict and (not check or command == "state"))
                if len(raw) > Snapshot.request_limit:
                    require(command in ("settings", "set_account_icon") and "accountCollections" in payload)
                del raw
                last = ident
                try:
                    reply = {"id": ident, "result": session.read(command, payload)}
                except (ValueError, PermissionError) as exc:
                    reply = {"id": ident, "error": "Rejected", "errorType": type(exc).__name__}
                finally:
                    payload.clear()
                frame = json.dumps(
                    reply, ensure_ascii=False, allow_nan=False, separators=(",", ":")
                ).encode()
                require(len(frame) <= 32 * 1024 * 1024)
                child.stdin.write(frame + b"\n")
                child.stdin.flush()
                del reply, frame
            require(last > 0)
            return child.wait(timeout=5)
        finally:
            if child.poll() is None:
                child.kill()


def main(check: bool) -> int:
    logging.disable(logging.CRITICAL)
    require(sys.platform == "win32" and os.getenv("PEAKS_DEMO") != "1")
    source = user_data_path("Peaks", "Peaks")
    require(source == Path(os.environ["LOCALAPPDATA"]) / "Peaks" / "Peaks")
    driver = webdriver_path()
    if check:
        channel = installed_channel()
        with open_system_headless_context(channel) as browser:
            page = browser.browser_context.new_page()
            page.set_content("<html><head><title>Peaks Rune</title></head><body>ok</body></html>")
            require(page.title() == "Peaks Rune")
        print(driver.name, channel, "OK")
    with (
        tempfile.TemporaryDirectory(prefix="peaks-rune-", dir=source.parent) as tmp,
        Database(":memory:") as db,
    ):
        vault = copy_profile(source, Path(tmp), db)
        try:
            session = Snapshot(db, vault)
            if check:
                print(
                    "accounts",
                    len(session.accounts),
                    "matches",
                    db.connection.execute("SELECT COUNT(*) FROM matches").fetchone()[0],
                )
            return run_reader(session, check)
        finally:
            vault.lock()


if __name__ == "__main__":
    try:
        require(sys.argv[1:] in ([], ["--check"]))
        code = main(bool(sys.argv[1:]))
    except Exception as exc:
        print("Rune dev stopped", type(exc).__name__, file=sys.stderr)
        code = 2
    sys.exit(code)

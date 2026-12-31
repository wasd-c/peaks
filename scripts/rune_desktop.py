"""The daily launcher owns per-user startup and window preferences."""

import json
import os
import sys
import uuid
from contextlib import suppress
from pathlib import Path

from scripts.rune_diagnostics import Diagnostics
from scripts.rune_discord import Presence
from scripts.rune_release import ReleaseCheck

RUN = r"Software\Microsoft\Windows\CurrentVersion\Run"
NAME = "Peaks Rune"
# Preserve the old Windows login registration and avoid launching two copies.
LOGIN_NAME = "local.peaks.desktop" if Path(sys.executable).name.lower() == "peaks.exe" else NAME
WINDOWS = {"minimizeOnClose", "startMinimized", "startAtLogin"}
FLAGS = WINDOWS | {"shareDiscord", "shareDiagnostics"}


def read_config(path):
    try:
        if path.stat().st_size <= 4096:
            value = json.loads(path.read_text(encoding="utf-8-sig"))
            if isinstance(value, dict):
                return value
    except (OSError, ValueError, RecursionError):
        pass
    return {}


def login_entry():
    import winreg

    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN) as key:
            value, kind = winreg.QueryValueEx(key, LOGIN_NAME)
            return value if kind == winreg.REG_SZ else ""
    except OSError:
        return ""


def set_login(enabled, path):
    import winreg

    desired = f'"{path}" --peaks-startup' if enabled else ""
    if login_entry() == desired:
        return
    with winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, RUN, 0, winreg.KEY_SET_VALUE) as key:
        if enabled:
            winreg.SetValueEx(key, LOGIN_NAME, 0, winreg.REG_SZ, desired)
        else:
            winreg.DeleteValue(key, LOGIN_NAME)
    if login_entry() != desired:
        raise OSError("Cannot confirm login preference")


class Desktop:
    def __init__(self, folder: Path, *, installed=False, login=False):
        self.path = folder / "desktop.json"
        self.installed = installed
        self.login = login
        saved = read_config(self.path)
        previous = {}
        if installed and not self.path.exists():
            roaming = Path(os.environ["APPDATA"])
            for profile in ("Peaks", "peaks-desktop"):
                path = roaming / profile / "window-behavior.json"
                if path.exists():
                    previous = read_config(path)
                    break
        self.flags = {}
        for name in ("startMinimized", "minimizeOnClose", "shareDiscord", "shareDiagnostics"):
            value = saved.get(name, previous.get(name) if name in WINDOWS else None)
            self.flags[name] = value if isinstance(value, bool) else name in WINDOWS
        if previous:
            self._save(self.flags)
        self.presence = Presence()
        self.releases = ReleaseCheck()
        self.diagnostics = Diagnostics()
        self.diagnostics.consent(self.installed and self.flags["shareDiagnostics"])
        self.open_signal = folder / "show-window"
        self.quit_signal = folder / "quit-window"
        self.account_signal = folder / "connect-window"
        if installed:
            for path in (self.open_signal, self.quit_signal, self.account_signal):
                path.unlink(missing_ok=True)
            # Keep an existing Rune opt-in pointed at the selected build.
            if login_entry() and not login:
                with suppress(OSError):
                    set_login(True, sys.executable)

    def snapshot(self):
        return {
            **self.flags,
            **self.releases.snapshot(),
            "startAtLogin": bool(self.installed and login_entry()),
            "discordStatus": self.presence.status,
        }

    def environment(self):
        if not self.installed:
            return {}
        return {
            "PEAKS_RUNE_HOME": str(self.path.parent),
            "PEAKS_RUNE_HIDDEN": str(int(self.login and self.flags["startMinimized"])),
            "PEAKS_RUNE_TRAY": str(int(self.flags["minimizeOnClose"])),
        }

    def update(self, key, value):
        if key not in FLAGS or type(value) is not bool:
            raise ValueError
        if key == "startAtLogin":
            if not self.installed:
                raise PermissionError
            set_login(value, sys.executable)
            return
        updated = {**self.flags, key: value}
        self._save(updated)
        self.flags = updated
        self.diagnostics.consent(self.installed and self.flags["shareDiagnostics"])

    def _save(self, updated):
        temp = self.path.with_suffix(f".{uuid.uuid4().hex}.tmp")
        try:
            temp.write_text(json.dumps(updated), encoding="utf8")
            temp.replace(self.path)
        finally:
            temp.unlink(missing_ok=True)

    def observe(self, state):
        self.presence.observe(state, self.installed and self.flags["shareDiscord"])
        if self.installed and state.get("locked") is False:
            self.releases.check()


def signal_existing(folder, quit_requested):
    """Never acquire, unlock, or change the profile in the second instance."""
    import psutil

    for item in psutil.process_iter(["name", "exe"]):
        if (item.info["name"] or "").lower() != "peaks-rune-daily.exe":
            continue
        binary = Path(item.info["exe"] or "")
        supervisor = Path(sys.executable)
        matching_install = (
            supervisor.name.lower() == "peaks.exe"
            and binary == supervisor.parent / "_internal" / "peaks-rune-daily.exe"
        )
        if not matching_install and not binary.is_relative_to(
            Path(os.environ["LOCALAPPDATA"]) / "Programs" / NAME
        ):
            continue
        if not folder.is_dir() or folder.resolve() != folder:
            continue
        (folder / ("quit-window" if quit_requested else "show-window")).touch()
        return True
    return False

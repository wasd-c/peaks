"""Per-user Windows recommendations. Only allow-listed settings can be changed."""

from __future__ import annotations

import ctypes
import os
import re
import sys
from pathlib import Path

GPU_KEY = r"Software\Microsoft\DirectX\UserGpuPreferences"
GAMES = {
    "valorant": ("valorant.live", "ShooterGame/Binaries/Win64/VALORANT-Win64-Shipping.exe"),
    "league": ("league_of_legends.live", "Game/League of Legends.exe"),
    "tft": ("teamfighttactics.live", "TFT/Binaries/Win64/TFTClient-Win64-Shipping.exe"),
}
FLAGS = {
    "gameMode": (r"Software\Microsoft\GameBar", "AutoGameModeEnabled", 1),
    "capture": (
        r"Software\Microsoft\Windows\CurrentVersion\GameDVR",
        "HistoricalCaptureEnabled",
        0,
    ),
}


def multiple_gpus() -> bool:
    # Present PCI display controllers only. Exclude stale drivers and remote displays.
    cm = ctypes.WinDLL("cfgmgr32")
    display = "{4d36e968-e325-11ce-bfc1-08002be10318}"
    flags = 0x200 | 0x100  # CM_GETIDLIST_FILTER_CLASS | CM_GETIDLIST_FILTER_PRESENT
    size = ctypes.c_ulong()
    if (
        cm.CM_Get_Device_ID_List_SizeW(ctypes.byref(size), display, flags)
        or not 1 < size.value < 65536
    ):
        return False
    data = ctypes.create_unicode_buffer(size.value)
    if cm.CM_Get_Device_ID_ListW(display, data, size, flags):
        return False
    return sum(name.upper().startswith("PCI\\") for name in data[:].split("\0")) >= 2


def binary(game: str) -> Path | None:
    product, suffix = GAMES[game]
    metadata = Path(os.environ["PROGRAMDATA"]) / "Riot Games/Metadata" / product
    settings = metadata / f"{product}.product_settings.yaml"
    if not settings.is_file() or settings.stat().st_size > 1024 * 1024:
        return None
    match = re.search(
        r'^product_install_full_path:\s*"([A-Za-z]:[/\\][^"\r\n]+)"\s*$',
        settings.read_text(encoding="utf-8-sig"),
        re.M,
    )
    if not match:
        return None
    exe = Path(match[1]) / suffix
    return exe if exe.is_file() and exe.resolve() == exe else None


def high_performance(text: str) -> str:
    fields = [
        f for f in text.split(";") if f and f.partition("=")[0].strip().lower() != "gpupreference"
    ]
    return ";".join([*fields, "GpuPreference=2;"])


def read(key, name):
    import winreg

    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as handle:
            return winreg.QueryValueEx(handle, name)
    except FileNotFoundError:
        return None, None


def changes():
    if sys.platform != "win32" or sys.getwindowsversion().build < 17134:
        return {}
    import winreg

    result = {}
    for action, (key, name, target) in FLAGS.items():
        try:
            old, kind = read(key, name)
            # Windows defaults are not evidence of a setting that needs changing.
            if kind == winreg.REG_DWORD and old == 1 - target:
                result[action] = (key, name, kind, old, target)
        except OSError:
            continue
    try:
        if not multiple_gpus():
            return result
    except (OSError, AttributeError):
        return result
    for action in GAMES:
        try:
            if not (exe := binary(action)):
                continue
            old, kind = read(GPU_KEY, str(exe))
            if kind not in (None, winreg.REG_SZ):
                continue
            prefs = re.findall(r"(?:^|;)\s*GpuPreference\s*=\s*([^;]+)", old or "", re.I)
            if [x.strip() for x in prefs] != ["2"]:
                result[action] = (
                    GPU_KEY,
                    str(exe),
                    winreg.REG_SZ,
                    old,
                    high_performance(old or ""),
                )
        except (OSError, ValueError, KeyError):
            continue
    return result


def apply(action, expected):
    import winreg

    fresh = changes().get(action)
    if not fresh or fresh != expected:
        return False
    key, name, kind, old, target = fresh
    with winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, key, 0, winreg.KEY_SET_VALUE) as handle:
        if read(key, name) != (old, None if old is None else kind):
            return False
        winreg.SetValueEx(handle, name, 0, kind, target)
    return read(key, name) == (target, kind)

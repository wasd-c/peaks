"""Read and update only the supported VALORANT video fields of known local accounts."""

from __future__ import annotations

import codecs
import os
import re
import stat
import tempfile
import threading
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass
from datetime import datetime
from pathlib import Path
from uuid import UUID

from peaks.domain.regions import normalize_valorant_region

_INT = "EAresIntSettingName::"
_BOOL = "EAresBoolSettingName::"
_FLOAT = "EAresFloatSettingName::"
_SHOOTER = "/Script/ShooterGame.ShooterGameUserSettings"
_RIOT_KEYS = {
    "material": _INT + "MaterialQuality",
    "texture": _INT + "TextureQuality",
    "detail": _INT + "DetailQuality",
    "ui": _INT + "UIQuality",
    "antiAliasing": _INT + "AntiAliasing",
    "filtering": _INT + "AnisotropicFiltering",
    "reflex": _INT + "NvidiaReflexLowLatencySetting",
    "bloom": _INT + "BloomQuality",
    "distortion": _BOOL + "DisableDistortion",
    "shadows": _BOOL + "ShadowsEnabled",
    "vignette": _BOOL + "VignetteEnabled",
    "clarity": _BOOL + "ImproveClarity",
    "multithreaded": _BOOL + "MultithreadedRenderingEnabled",
}
for _id, _suffix in (
    ("", "Always"),
    ("Menu", "InMenu"),
    ("Background", "InBackground"),
    ("Battery", "OnBattery"),
):
    _RIOT_KEYS[f"limit{_id}Fps"] = _BOOL + "LimitFramerate" + _suffix
    _RIOT_KEYS[f"max{_id}Fps"] = _FLOAT + "MaxFramerate" + _suffix

ALLOWED_VALUES: dict[str, Collection[int]] = {
    **dict.fromkeys(("material", "texture", "detail", "ui", "reflex"), range(3)),
    **{k: (0, 1) for k, v in _RIOT_KEYS.items() if v.startswith(_BOOL)},
    "bloom": (0, 1),
    "vsync": (0, 1),
    "antiAliasing": (0, 2),
    "filtering": (1, 2, 4, 8, 16),
    "maxFps": range(30, 1001),
    **dict.fromkeys(("maxMenuFps", "maxBackgroundFps", "maxBatteryFps"), range(1, 1001)),
}
_LOCK = threading.RLock()
_LIMIT = 4 * 1024 * 1024


class ValorantSettingsError(Exception):
    """Deliberately omit player identifiers, file contents and paths from error messages."""


def _local() -> Path:
    value = os.environ.get("LOCALAPPDATA")
    if not value or not Path(value).is_absolute():
        raise ValorantSettingsError("VALORANT configuration is unavailable.")
    return Path(value)


def _exists(path: Path) -> bool:
    """Avoid following symlinks, Windows junctions or other reparse points."""
    for part in (*reversed(path.parents), path):
        try:
            info = part.lstat()
        except FileNotFoundError:
            return False
        if stat.S_ISLNK(info.st_mode) or (
            getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
        ):
            raise ValorantSettingsError("Linked configuration paths are unsupported.")
    return True


def _profile(root: Path, puuid: str) -> Path | None:
    try:
        if not isinstance(puuid, str) or str(UUID(puuid)) != puuid.lower():
            return None
    except ValueError:
        return None
    if not _exists(root):
        return None
    matches = [
        path
        for path in root.iterdir()
        if path.name.lower().startswith(puuid.lower() + "-")
        and normalize_valorant_region(path.name[37:])
    ]
    # A transferred account may have two regional folders. Never guess which is active.
    return matches[0] if len(matches) == 1 else None


def _read(path: Path) -> bytes:
    if not _exists(path) or not path.is_file() or path.stat().st_nlink != 1:
        raise ValorantSettingsError("Invalid VALORANT settings file.")
    with path.open("rb") as stream:
        data = stream.read(_LIMIT + 1)
    if len(data) > _LIMIT:
        raise ValorantSettingsError("Unexpected VALORANT settings file size.")
    return data


_HEADER = re.compile(r"(?m)^[ \t]*\[([^]\r\n]+)](?:[^\n]*)(?:\n|$)")
_ENTRY = re.compile(r"(?m)^(([^=;#\r\n]++)=[ \t]*+)([^;#\r\n]*+)(.*)$")


@dataclass(repr=False)
class _Ini:
    path: Path
    original: bytes
    updated: bytes

    @classmethod
    def load(cls, path: Path) -> _Ini:
        data = _read(path)
        return cls(path, data, data)

    def section(self, name: str, updates: Mapping[str, str]) -> dict[str, str]:
        """Splice values in place. A full INI serialization would rewrite unrelated Riot data."""
        bom, encoding = b"", "latin-1"  # Pass arbitrary non-ASCII bytes through unchanged.
        for marker, codec in (
            (codecs.BOM_UTF16_LE, "utf-16-le"),
            (codecs.BOM_UTF16_BE, "utf-16-be"),
            (codecs.BOM_UTF8, "utf-8"),
        ):
            if self.updated.startswith(marker):
                bom, encoding = marker, codec
                break
        text = self.updated[len(bom) :].decode(encoding)
        newline = "\r\n" if "\r\n" in text else "\n"
        headers = list(_HEADER.finditer(text))
        found = [i for i, h in enumerate(headers) if h[1].casefold() == name.casefold()]
        if not found and name == "ScalabilityGroups":
            if updates:
                text = text + newline + f"[{name}]" + newline
            start = end = len(text)
        elif len(found) == 1:
            index = found[0]
            start = headers[index].end()
            end = headers[index + 1].start() if index + 1 < len(headers) else len(text)
        else:
            raise ValorantSettingsError("Missing or repeated VALORANT settings section.")

        before: dict[str, str] = {}
        pending = {key.lower(): (key, value) for key, value in updates.items()}

        def patch(match: re.Match[str]) -> str:
            key = match[2].strip().lower()
            if key in before and key in pending:
                raise ValorantSettingsError("Repeated VALORANT setting.")
            value = match[3].rstrip(" \t")
            before[key] = value
            if key not in pending:
                return match[0]
            return match[1] + pending[key][1] + match[3][len(value) :] + match[4]

        body = _ENTRY.sub(patch, text[start:end])
        for key, (original, value) in pending.items():
            if key not in before:
                if not (body or text[:start]).endswith("\n"):
                    body += newline
                body += f"{original}={value}{newline}"
        if updates:
            self.updated = bom + (text[:start] + body + text[end:]).encode(encoding)
        return before


def _encode(key: str, value: int) -> str:
    if _RIOT_KEYS[key].startswith(_BOOL):
        return str(bool(value) != (key == "distortion"))
    if _RIOT_KEYS[key].startswith(_FLOAT):
        return f"{value:.6f}"
    return str(value)


def _prepare(
    root: Path, puuid: str, updates: Mapping[str, int]
) -> tuple[dict[str, int], list[_Ini]] | None:
    folder = _profile(root, puuid)
    if folder is None:
        return None
    riot_path = folder / "Windows" / "RiotUserSettings.ini"
    game_path = folder / "WindowsClient" / "GameUserSettings.ini"
    if not _exists(game_path):
        game_path = folder / "Windows" / "GameUserSettings.ini"
    if not _exists(riot_path) or not _exists(game_path):
        return None
    riot, game = _Ini.load(riot_path), _Ini.load(game_path)
    settings = riot.section(
        "Settings", {_RIOT_KEYS[k]: _encode(k, v) for k, v in updates.items() if k != "vsync"}
    )
    unreal = {}
    if "vsync" in updates:
        unreal["bUseVSync"] = str(bool(updates["vsync"]))
    if "limitFps" in updates:
        # Riot owns the always-on cap. Don't leave a separate Unreal cap in effect.
        unreal["FrameRateLimit"] = "0.000000"
    shooter = game.section(_SHOOTER, unreal)
    texture = {"sg.TextureQuality": str(updates["texture"])} if "texture" in updates else {}
    groups = game.section("ScalabilityGroups", texture)
    settings.setdefault(_RIOT_KEYS["texture"].lower(), groups.get("sg.texturequality", ""))
    result: dict[str, int] = {}
    for key, field in _RIOT_KEYS.items():
        raw = settings.get(field.lower(), "")
        if field.startswith(_BOOL):
            if raw.lower() in ("true", "false"):
                result[key] = int((raw.lower() == "true") != (key == "distortion"))
        elif re.fullmatch(r"[0-9]{1,4}(?:\.0+)?", raw):
            value = int(raw.partition(".")[0])
            if value in ALLOWED_VALUES[key]:
                result[key] = value
    vsync = shooter.get("busevsync", "").lower()
    if vsync in ("true", "false"):
        result["vsync"] = int(vsync == "true")
    return result, [riot, game]


def read_settings(puuid: str, *, root: Path | None = None) -> dict[str, int] | None:
    """Missing keys stay absent. Return None if no single complete profile matches."""
    try:
        with _LOCK:
            profile = _prepare(root or _local() / "VALORANT" / "Saved" / "Config", puuid, {})
            return profile[0] if profile else None
    except (OSError, UnicodeError):
        raise ValorantSettingsError("Could not read VALORANT settings.") from None


def _replace(path: Path, expected: bytes, data: bytes) -> None:
    if not _exists(path):
        raise ValorantSettingsError("VALORANT settings disappeared.")
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as stream:
            temporary = Path(stream.name)
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        if _read(path) != expected:
            raise ValorantSettingsError("VALORANT settings changed. Refresh and retry.")
        os.replace(temporary, path)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def _commit(
    files: list[_Ini], root: Path, backup_root: Path, on_verified: Callable[[], None] | None
) -> Path | None:
    changed = [file for file in files if file.original != file.updated]
    backup = None
    if changed:
        if not _exists(backup_root):
            backup_root.mkdir(parents=True, exist_ok=True)
        backup = Path(
            tempfile.mkdtemp(prefix=datetime.now().strftime("%Y%m%d-%H%M%S-"), dir=backup_root)
        )
        for file in changed:
            copy = backup / file.path.relative_to(root)
            copy.parent.mkdir(parents=True, exist_ok=True)
            with copy.open("xb") as stream:
                stream.write(file.original)
                stream.flush()
                os.fsync(stream.fileno())
            if _read(copy) != file.original:
                raise ValorantSettingsError("Could not verify the VALORANT backup.")
    committed = []
    try:
        for file in changed:
            _replace(file.path, file.original, file.updated)
            committed.append(file)
        if any(_read(file.path) != file.updated for file in files):
            raise ValorantSettingsError("Could not verify saved VALORANT settings.")
        if on_verified:
            on_verified()
    except Exception:
        incomplete = False
        for file in reversed(committed):
            try:
                _replace(file.path, file.updated, file.original)
                if _read(file.path) != file.original:
                    incomplete = True
            except (OSError, ValorantSettingsError):
                incomplete = True
        if incomplete:
            raise ValorantSettingsError(
                "Rollback incomplete. Check your VALORANT backups."
            ) from None
        raise
    return backup


def apply_settings(
    puuids: Sequence[str],
    settings: Mapping[str, int],
    *,
    root: Path | None = None,
    backup_root: Path | None = None,
    expected: Mapping[str, Mapping[str, int]] | None = None,
    on_verified: Callable[[], None] | None = None,
) -> Path | None:
    """Preflight every account before writing. Return the backup directory if bytes changed."""
    if (
        not puuids
        or not settings
        or any(
            type(value) is not int or value not in ALLOWED_VALUES.get(key, ())
            for key, value in settings.items()
        )
    ):
        raise ValorantSettingsError("Invalid VALORANT optimization request.")
    config = root or _local() / "VALORANT" / "Saved" / "Config"
    backups = backup_root or (
        root.parent / "PeaksBackups"
        if root
        else _local() / "Peaks" / "Rune" / "Backups" / "VALORANT"
    )
    try:
        with _LOCK:
            files = []
            seen = set()
            for puuid in puuids:
                profile = _prepare(config, puuid, settings)
                if profile is None or puuid.lower() in seen:
                    raise ValorantSettingsError("Missing or ambiguous VALORANT profile.")
                seen.add(puuid.lower())
                current, prepared = profile
                if expected is not None and current != expected.get(puuid):
                    raise ValorantSettingsError("VALORANT settings changed. Refresh and retry.")
                files.extend(prepared)
            return _commit(files, config, backups, on_verified)
    except (OSError, UnicodeError):
        raise ValorantSettingsError("Could not save VALORANT settings.") from None

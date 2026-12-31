from __future__ import annotations

import codecs
import os
from pathlib import Path
from unittest.mock import Mock

import pytest

from peaks.adapters.riot import valorant_settings as video
from peaks.adapters.riot.valorant_settings import (
    ValorantSettingsError,
    apply_settings,
    read_settings,
)

FIRST = "01234567-abcd-4123-beef-0123456789ab"
SECOND = "01234567-abcd-4123-beef-0123456789ac"
RIOT = (
    "[Settings]\r\n"
    "EAresIntSettingName::MaterialQuality = 0  ; comment\r\n"
    "EAresBoolSettingName::DisableDistortion=True\r\n"
    "EAresIntSettingName::AntiAliasing=4\r\n"
    "EAresFloatSettingName::MaxFramerateAlways=165.000000\r\n"
    "EAresStringSettingName::SavedCrosshairProfileData=Été # data\r\n"
    "[Other]\r\nEAresIntSettingName::MaterialQuality=9\r\n"
)
GAME = (
    "[/Script/ShooterGame.ShooterGameUserSettings]\n"
    "bUseVSync=False\nFrameRateLimit=120.000000\nResolutionSizeX=1920\n"
    "[ScalabilityGroups]\nsg.TextureQuality=2\nsg.ShadowQuality=3"
)
BEFORE = {"material": 0, "texture": 2, "distortion": 0, "maxFps": 165, "vsync": 0}


def _profile(root: Path, puuid: str = FIRST, *, region: str = "eu") -> tuple[Path, Path]:
    folder = root / f"{puuid}-{region}"
    riot = folder / "Windows" / "RiotUserSettings.ini"
    game = folder / "WindowsClient" / "GameUserSettings.ini"
    riot.parent.mkdir(parents=True)
    game.parent.mkdir()
    riot.write_bytes(RIOT.encode())
    game.write_bytes(GAME.encode())
    return riot, game


def test_read_only_identifies_one_account_and_prefers_windowsclient(tmp_path: Path) -> None:
    root = tmp_path / "Config"
    assert read_settings(FIRST, root=root) is None
    riot, game = _profile(root)
    legacy = riot.with_name(game.name)
    legacy.write_bytes(GAME.replace("VSync=False", "VSync=True").encode())
    assert read_settings(FIRST.upper(), root=root) == BEFORE
    assert read_settings(SECOND, root=root) is None
    assert read_settings("../" + FIRST, root=root) is None
    game.unlink()
    assert read_settings(FIRST, root=root) == BEFORE | {"vsync": 1}
    _profile(root, region="ap")
    assert read_settings(FIRST, root=root) is None
    with pytest.raises(ValorantSettingsError):
        apply_settings([FIRST], {"material": 1}, root=root)


@pytest.mark.parametrize(
    ("bom", "encoding"),
    [(b"", "latin-1"), (codecs.BOM_UTF8, "utf-8"), (codecs.BOM_UTF16_LE, "utf-16-le")],
)
def test_partial_patch_preserves_unrelated_bytes_and_backups(
    tmp_path: Path, bom: bytes, encoding: str
) -> None:
    root = tmp_path / "Config"
    riot, game = _profile(root)
    original = bom + RIOT.encode(encoding)
    riot.write_bytes(original)
    backup = apply_settings([FIRST], {"material": 2}, root=root, expected={FIRST: BEFORE})
    assert backup is not None
    assert (backup / riot.relative_to(root)).read_bytes() == original
    assert not (backup / game.relative_to(root)).exists()
    assert riot.read_bytes() == bom + RIOT.replace(" = 0  ;", " = 2  ;").encode(encoding)
    assert game.read_bytes() == GAME.encode()
    assert read_settings(FIRST, root=root) == BEFORE | {"material": 2}
    callback = Mock()
    assert apply_settings([FIRST], {"material": 2}, root=root, on_verified=callback) is None
    callback.assert_called_once_with()


def test_full_sync_writes_all_supported_fields_and_only_target_profiles(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("LOCALAPPDATA", str(tmp_path))
    root = tmp_path / "VALORANT" / "Saved" / "Config"
    profiles = [_profile(root), _profile(root, SECOND, region="na")]
    profiles[1][1].write_bytes(b"[/Script/ShooterGame.ShooterGameUserSettings]")
    unrelated = _profile(root, "unrelated")
    updates = {
        "material": 1,
        "texture": 0,
        "detail": 2,
        "ui": 1,
        "reflex": 2,
        "antiAliasing": 2,
        "filtering": 16,
        "bloom": 1,
        "distortion": 1,
        "shadows": 1,
        "vignette": 0,
        "clarity": 1,
        "multithreaded": 1,
        "vsync": 1,
        "limitFps": 0,
        "maxFps": 240,
        "limitMenuFps": 1,
        "maxMenuFps": 60,
        "limitBackgroundFps": 1,
        "maxBackgroundFps": 15,
        "limitBatteryFps": 1,
        "maxBatteryFps": 30,
    }
    assert updates.keys() == video.ALLOWED_VALUES.keys()
    originals = {path: path.read_bytes() for pair in profiles for path in pair}
    backup = apply_settings([FIRST, SECOND], updates)
    assert backup is not None
    assert backup.parent == tmp_path / "Peaks" / "Rune" / "Backups" / "VALORANT"
    for path, data in originals.items():
        assert (backup / path.relative_to(root)).read_bytes() == data
    for puuid, (riot, game) in zip([FIRST, SECOND], profiles, strict=True):
        assert read_settings(puuid) == updates
        assert b"DisableDistortion=False\r\n" in riot.read_bytes()
        assert b"EAresFloatSettingName::MaxFramerateInBackground=15.000000\r\n" in riot.read_bytes()
        assert b"EAresBoolSettingName::LimitFramerateOnBattery=True\r\n" in riot.read_bytes()
        assert b"EAresIntSettingName::TextureQuality=0\r\n" in riot.read_bytes()
        assert b"sg.TextureQuality=0" in game.read_bytes()
        assert b"FrameRateLimit=0.000000" in game.read_bytes()
    assert [path.read_bytes() for path in unrelated] == [RIOT.encode(), GAME.encode()]


@pytest.mark.parametrize(
    "updates",
    [
        {},
        {"material": -1},
        {"ui": 3},
        {"limitFps": True},
        {"filtering": 3},
        {"maxFps": 0},
        {"maxMenuFps": 1001},
        {"MouseSensitivity": 1},
    ],
)
def test_rejects_unknown_or_invalid_settings(tmp_path: Path, updates: dict[str, int]) -> None:
    root = tmp_path / "Config"
    riot, _ = _profile(root)
    with pytest.raises(ValorantSettingsError):
        apply_settings([FIRST], updates, root=root)
    assert riot.read_bytes() == RIOT.encode()


@pytest.mark.parametrize("reason", ["missing", "stale", "duplicate", "malformed", "hardlink"])
def test_every_target_is_checked_before_first_write(tmp_path: Path, reason: str) -> None:
    root = tmp_path / "Config"
    first, _ = _profile(root)
    riot, game = _profile(root, SECOND)
    if reason == "missing":
        game.unlink()
    elif reason == "stale":
        game.write_bytes(GAME.replace("VSync=False", "VSync=True").encode())
    elif reason == "duplicate":
        riot.write_bytes(RIOT.replace("[Other]", "EAresIntSettingName::MaterialQuality=2").encode())
    elif reason == "malformed":
        riot.write_bytes(b"[SomethingElse]")
    else:
        os.link(riot, tmp_path / "linked")
    with pytest.raises(ValorantSettingsError):
        apply_settings(
            [FIRST, SECOND], {"material": 1}, root=root, expected={FIRST: BEFORE, SECOND: BEFORE}
        )
    assert first.read_bytes() == RIOT.encode()
    assert not (tmp_path / "PeaksBackups").exists()


def test_no_linked_profile_directories(tmp_path: Path) -> None:
    source = tmp_path / "source"
    riot, _ = _profile(source)
    root = tmp_path / "Config"
    root.mkdir()
    link = root / riot.parent.parent.name
    if os.name == "nt":
        import _winapi

        _winapi.CreateJunction(str(riot.parent.parent), str(link))
    else:
        link.symlink_to(riot.parent.parent, target_is_directory=True)
    with pytest.raises(ValorantSettingsError):
        apply_settings([FIRST], {"material": 1}, root=root)
    assert riot.read_bytes() == RIOT.encode()


def test_failure_during_second_profile_rolls_back_first(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "Config"
    first = _profile(root)
    second = _profile(root, SECOND)
    replace = os.replace

    def fail_last_file(source: Path, destination: Path) -> None:
        if destination == second[1]:
            raise PermissionError("locked")
        replace(source, destination)

    callback = Mock()
    monkeypatch.setattr(os, "replace", fail_last_file)
    with pytest.raises(ValorantSettingsError):
        apply_settings(
            [FIRST, SECOND], {"material": 2, "vsync": 1}, root=root, on_verified=callback
        )
    callback.assert_not_called()
    for riot, game in (first, second):
        assert riot.read_bytes() == RIOT.encode()
        assert game.read_bytes() == GAME.encode()
    assert not list(root.rglob("tmp*"))


def test_preference_failure_rolls_back_verified_writes(tmp_path: Path) -> None:
    root = tmp_path / "Config"
    riot, game = _profile(root)

    def fail_on_verified() -> None:
        assert read_settings(FIRST, root=root) == BEFORE | {"material": 1, "vsync": 1}
        raise RuntimeError("preference failed")

    with pytest.raises(RuntimeError, match="preference failed"):
        apply_settings(
            [FIRST], {"material": 1, "vsync": 1}, root=root, on_verified=fail_on_verified
        )
    assert riot.read_bytes() == RIOT.encode()
    assert game.read_bytes() == GAME.encode()

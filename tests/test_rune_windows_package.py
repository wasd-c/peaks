"""Verify the boundary between the Rune output and a redistributable installer."""

from __future__ import annotations

import hashlib
from pathlib import Path, PureWindowsPath

import pytest

from scripts import package_rune_windows as release


@pytest.fixture
def build(tmp_path):
    source = tmp_path.resolve() / "Peaks Rune"
    for filename in release.REQUIRED | {"_internal/data/fr/desktop.txt"}:
        file = source / filename
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(release.VERSION, encoding="ascii")
    return source


def test_installer_only_includes_verified_files_and_removes_only_those(build):
    files = release.inventory(build)
    assert files[release.PROGRAM] == hashlib.sha256(release.VERSION.encode()).hexdigest()
    (build / "_internal/late.log").write_text("never include this file")
    manifest = release.include(build, build.parent / "setup.exe", "build-test", files)
    assert "File /r" not in manifest
    assert "late.log" not in manifest
    assert "RMDir /r" not in manifest
    assert "*" not in manifest
    for name in files:
        assert manifest.count(f'  File "${{SOURCE}}\\{PureWindowsPath(name)}"') == 1
        assert manifest.count(f'  Delete "$INSTDIR\\{PureWindowsPath(name)}"') == 1
    assert (
        manifest.index('RMDir "$INSTDIR\\_internal\\data\\fr"')
        < manifest.index('RMDir "$INSTDIR\\_internal\\data"')
        < manifest.index('RMDir "$INSTDIR\\_internal"')
    )


@pytest.mark.parametrize(
    "unexpected",
    [
        "vault.json",
        "_internal/SeCreT.pfx",
        "app.asar",
        "node_modules/file",
        "_internal/browser/playwright/app.js",
        "Peaks.sqlite3-WAL",
        "Backups/local",
        "_internal/rune.log",
        "other.exe",
        "_internal/bad$.txt",
        "_internal/previous.ini",
        ".vault-pepper.dpapi",
        "desktop.json",
        "other.lnk",
        "_internal/Chromium/chrome.dll",
        "_internal/Patchright/index.js",
    ],
)
def test_rejects_sensitive_files_bundled_browsers_and_unexpected_programs(build, unexpected):
    extra = build / unexpected
    extra.parent.mkdir(parents=True, exist_ok=True)
    extra.write_bytes(b"fixture")
    with pytest.raises(ValueError, match="Unexpected"):
        release.inventory(build)


def test_refuses_hardlinks_to_unrelated_files(build):
    source = build.parent / "outside.txt"
    source.write_text("must not ship", encoding="ascii")
    (build / "_internal/notes.txt").hardlink_to(source)
    with pytest.raises(ValueError, match="Unexpected link"):
        release.inventory(build)


def test_refuses_missing_helpers_and_version_drift(build):
    (build / "_internal/packaging/rune.version").write_text("1.2.3", encoding="ascii")
    with pytest.raises(ValueError, match="version mismatch"):
        release.inventory(build)
    (build / release.DRIVER).unlink()
    with pytest.raises(ValueError, match="Missing release files"):
        release.inventory(build)


def test_nonlocal_release_input_cannot_be_a_source(build):
    with pytest.raises(ValueError, match="absolute"):
        release.inventory(Path(build.name))
    files = release.inventory(build)
    with pytest.raises(ValueError, match="Unsafe path"):
        release.include(build, build.parent / "bad!setup.exe", "bad", files)


def test_stable_release_requires_explicit_signing(build, monkeypatch):
    monkeypatch.setattr(release, "VERSION", "1.2.3")
    (build / "_internal/packaging/rune.version").write_text("1.2.3", encoding="ascii")
    if release.os.name != "nt":
        with pytest.raises(OSError, match="requires Windows"):
            release.package(build)
        return
    root = build.parent / "workspace"
    target = root / "release/test" / build.name
    target.parent.mkdir(parents=True)
    build.rename(target)
    monkeypatch.setattr(release, "ROOT", root)
    with pytest.raises(ValueError, match="requires signing"):
        release.package(target)

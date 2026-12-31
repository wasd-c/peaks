from __future__ import annotations

from pathlib import Path

import pytest

from peaks.adapters.persistence import Database, InMemoryPepperProvider, SecretVault
from peaks.domain import Account
from scripts import run_rune_dev_vault as dev


def test_snapshot_unlock_isolated_and_relock(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.delenv("PEAKS_DEMO", raising=False)
    source, folder = tmp_path / "source", tmp_path / "snapshot"
    source.mkdir()
    folder.mkdir()
    provider = InMemoryPepperProvider()
    original = SecretVault(source / "vault.json", pepper_provider=provider)
    original.setup_pin("0123")
    original.lock()
    with Database(source / "peaks.sqlite3") as db:
        db.add_account(Account("local-id", "Example", "Test"))
    before = {p.name: p.read_bytes() for p in source.iterdir()}

    # No Windows keyring or real profile in this test.
    monkeypatch.setattr(
        dev, "SecretVault", lambda path: SecretVault(path, keyring_backend=FakeKeyring(provider))
    )
    with Database(":memory:") as replica:
        vault = dev.copy_profile(source, folder, replica)
        session = dev.Snapshot(replica, vault)
        assert session.read("state", {})["accounts"] == []
        with pytest.raises(PermissionError):
            session.read("account_activity", {"accountId": "local-id"})
        state = session.read("pin", {"pin": "0123"})
        assert not state["locked"] and vault.is_unlocked
        (row,) = state["accounts"]
        assert row["id"].startswith("account-")
        assert "matches" in session.read("account_activity", {"accountId": row["id"]})
        for command in ["activity", "reset_application", "settings", "connect_account"]:
            with pytest.raises(PermissionError):
                session.read(command, {})
        assert session.read("lock", {})["locked"] and not vault.is_unlocked
        with pytest.raises(ValueError):
            session.read("pin", {"pin": "7777"})
        assert vault.failed_attempts == 1
        assert original.failed_attempts == 0
    assert {p.name: p.read_bytes() for p in source.iterdir()} == before


class FakeKeyring:
    def __init__(self, provider: InMemoryPepperProvider) -> None:
        self.provider = provider

    def get_password(self, service: str, username: str) -> str:
        import base64

        return base64.urlsafe_b64encode(self.provider.read_pepper()).decode("ascii")


def test_missing_vault_never_creates_one(tmp_path: Path) -> None:
    with Database(":memory:") as db, pytest.raises(FileNotFoundError):
        dev.copy_profile(tmp_path, tmp_path / "copy", db)
    assert not list(tmp_path.iterdir())

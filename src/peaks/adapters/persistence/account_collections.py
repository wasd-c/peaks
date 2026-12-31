"""Account library changes, scoped to one local Rune profile."""

from __future__ import annotations

import re
import sqlite3
import unicodedata
from collections.abc import Sequence
from typing import Any

MAX_COLLECTIONS = 128
ICONS = frozenset(
    {
        "folder",
        "trophy",
        "duo",
        "star",
        "gamepad",
        "swords",
        "crosshair",
        "flame",
        "global",
        "val",
        "tft",
        "lol",
    }
)


def snapshot(db: sqlite3.Connection, account_ids: Sequence[str]) -> dict[str, Any]:
    """Keep local account keys off the wire and use the exact order of this roster."""
    items = []
    by_account: dict[str, list[str]] = {}
    previous = None
    for key, name, icon, account in db.execute(
        "SELECT c.collection_id, c.name, c.icon, m.account_id "
        "FROM account_collections c LEFT JOIN account_collection_members m USING (collection_id) "
        "ORDER BY c.position"
    ):
        if key != previous:
            items.append({"id": key, "name": name, "icon": icon})
            previous = key
        if account is not None:
            by_account.setdefault(account, []).append(key)
    return {"items": items, "memberships": [by_account.get(key, []) for key in account_ids]}


def _id(value: object) -> str:
    if not isinstance(value, str) or not re.fullmatch(r"[a-f0-9]{32}", value):
        raise ValueError("Invalid collection identifier")
    return value


def _name(value: object) -> str:
    if not isinstance(value, str) or any(
        unicodedata.category(c).startswith("C") or c in "\u2028\u2029" for c in value
    ):
        raise ValueError("Invalid collection name")
    name = value.strip()
    if not 1 <= len(name) <= 64:
        raise ValueError("Choose a collection name of 1 to 64 characters")
    return name


def _ids(values: list[Any]) -> set[str]:
    keys = {_id(item) for item in values}
    if len(keys) != len(values):
        raise ValueError("Duplicate collection identifier")
    return keys


def apply(
    db: sqlite3.Connection,
    changes: dict[str, Any],
    account_id: str | None,
) -> None:
    """Called under the repository write lock in the same transaction as profile edits."""
    if (
        not isinstance(changes, dict)
        or changes.keys() - {"create", "update", "delete", "memberships"}
        or any(not isinstance(v, list) or len(v) > MAX_COLLECTIONS for v in changes.values())
    ):
        raise ValueError("Invalid collection changes")

    names = dict(db.execute("SELECT collection_id, name FROM account_collections"))
    deleted = _ids(changes.get("delete", []))
    if not deleted <= names.keys():
        raise ValueError("Unknown collection")
    created: dict[str, str] = {}
    updated: dict[str, tuple[str, str]] = {}
    for item in changes.get("create", []):
        if not isinstance(item, dict) or item.keys() != {"id", "name"}:
            raise ValueError("Invalid new collection")
        key = _id(item["id"])
        if key in names:
            raise ValueError("Collection already exists")
        created[key] = names[key] = _name(item["name"])
    for key in deleted:
        del names[key]
    for item in changes.get("update", []):
        if not isinstance(item, dict) or item.keys() != {"id", "name", "icon"}:
            raise ValueError("Invalid collection edit")
        key = _id(item["id"])
        icon = item["icon"]
        if key not in names or key in updated or not isinstance(icon, str) or icon not in ICONS:
            raise ValueError("Invalid collection edit")
        names[key] = _name(item["name"])
        updated[key] = (names[key], icon)

    # Validate the final state so renames can swap names in one save.
    if len(names) > MAX_COLLECTIONS:
        raise ValueError("Too many collections")
    if len({unicodedata.normalize("NFC", n.casefold()) for n in names.values()}) != len(names):
        raise ValueError("A collection already has that name")
    db.executemany(
        "DELETE FROM account_collections WHERE collection_id = ?", ((k,) for k in deleted)
    )
    db.executemany(
        "INSERT INTO account_collections(collection_id, name) VALUES(?, ?)", created.items()
    )
    db.executemany(
        "UPDATE account_collections SET name = ?, icon = ? WHERE collection_id = ?",
        ((name, icon, k) for k, (name, icon) in updated.items()),
    )
    if "memberships" in changes:
        keys = _ids(changes["memberships"])
        if (
            not keys <= names.keys()
            or db.execute(
                "SELECT 1 FROM accounts WHERE account_id = ? AND is_owned = 1", (account_id,)
            ).fetchone()
            is None
        ):
            raise ValueError("Unknown account or collection")
        db.execute("DELETE FROM account_collection_members WHERE account_id = ?", (account_id,))
        db.executemany(
            "INSERT INTO account_collection_members(account_id, collection_id) VALUES(?, ?)",
            ((account_id, key) for key in keys),
        )

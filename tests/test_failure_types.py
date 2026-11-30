"""Diagnostics name failures by reviewed exception types, never by message."""

from __future__ import annotations

import re
from pathlib import Path
from typing import Any

import pytest

from peaks.adapters.persistence.secret_vault import VaultLockedError
from peaks.adapters.riot.client import RiotClientUnavailable
from peaks.bridge import _execute_bridge_request
from peaks.diagnostic_policy import ERROR_TYPES, failure_type

ROOT = Path(__file__).resolve().parents[1]


class _PrivateError(RuntimeError):
    """A type outside the reviewed list."""


def _wrapped(cause: BaseException, *, suppress_context: bool) -> RuntimeError:
    try:
        try:
            raise cause
        except type(cause):
            if suppress_context:
                raise RuntimeError("Riot Client is not responding. Private#EU") from None
            raise RuntimeError("Private#EU") from cause
    except RuntimeError as error:
        return error


@pytest.mark.parametrize("suppress_context", [True, False])
def test_a_wrapped_riot_failure_keeps_its_reviewed_type(suppress_context: bool) -> None:
    assert failure_type(_wrapped(RiotClientUnavailable("x"), suppress_context=suppress_context)) == "RiotClientUnavailable"


def test_generic_and_unreviewed_types_fall_back_without_reading_messages() -> None:
    assert failure_type(RuntimeError("Private#EU")) == "RuntimeError"
    assert failure_type(_PrivateError("Private#EU")) == "Exception"
    assert failure_type(VaultLockedError("locked")) == "VaultLockedError"
    assert failure_type(RuntimeError("Connection cancelled")) == "CancelledError"


def test_bridge_failures_carry_the_type_beside_the_user_message() -> None:
    class FailingBridge:
        def handle(self, _command: str, _payload: Any) -> None:
            raise _wrapped(RiotClientUnavailable("x"), suppress_context=True)

    response = _execute_bridge_request(FailingBridge(), {"id": 7, "command": "sign_out_riot"})  # type: ignore[arg-type]
    assert response == {
        "id": 7, "error": "Riot Client is not responding. Private#EU", "errorType": "RiotClientUnavailable",
    }


def test_electron_reports_exactly_the_reviewed_backend_types() -> None:
    source = (ROOT / "electron" / "telemetryErrorTypes.ts").read_text(encoding="utf-8")
    backend = re.search(r"BACKEND_ERROR_TYPES = \[(.*?)\] as const", source, re.DOTALL)
    assert backend
    assert set(re.findall(r"'([A-Za-z_]+)'", backend.group(1))) == ERROR_TYPES

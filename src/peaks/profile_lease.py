"""Single-profile writer exclusion for cooperating Windows Peaks bridge versions.

Both native and Electron shells launch the same Python bridge. Hold one
non-inheritable kernel object per Windows user from before service creation
until the bridge process exits. No file, profile or vault is opened here.

This is *not* an authorization to access the legacy profile. In particular,
installed bridge versions that predate this protocol do not participate.
"""

from __future__ import annotations

import ctypes
import os
import re
import sys
from collections.abc import Callable
from ctypes import wintypes
from enum import Enum
from typing import TYPE_CHECKING, Final

if TYPE_CHECKING:
    from _ctypes import CFuncPtr

ERROR_ALREADY_EXISTS: Final = 183
ERROR_INSUFFICIENT_BUFFER: Final = 122
TOKEN_QUERY: Final = 8
TOKEN_USER: Final = 1
SDDL_REVISION: Final = 1
# Fixed, version-independent name. Do not select from env, argv, or data path.
_NAMESPACE: Final = "Global\\Peaks-ProfileLease-v1-"
# Bounds for TokenUser allocation and SID before constructing SDDL.
_MAX_TOKEN_BYTES: Final = 4096
_SID = re.compile(r"S-1-[0-9]{1,15}(?:-[0-9]{1,10}){1,15}\Z")

# Reserved process exit status, shared with the Electron host. No private
# exception text, profile paths or identity are emitted.
PROFILE_BUSY_EXIT: Final = 73
PROFILE_UNAVAILABLE_EXIT: Final = 74


class LeaseResult(Enum):
    ACQUIRED = "acquired"
    BUSY = "busy"
    UNAVAILABLE = "unavailable"


class _SidAndAttributes(ctypes.Structure):
    _fields_ = [("sid", ctypes.c_void_p), ("attributes", wintypes.DWORD)]


class _SecurityAttributes(ctypes.Structure):
    _fields_ = [
        ("length", wintypes.DWORD),
        ("security_descriptor", ctypes.c_void_p),
        ("inherit_handle", wintypes.BOOL),
    ]


def _validated_sid(sid: str) -> str:
    if not _SID.fullmatch(sid):
        raise ValueError("Invalid Windows user identity")
    return sid


def _profile_name(sid: str) -> str:
    return _NAMESPACE + _validated_sid(sid)


def _descriptor(sid: str) -> str:
    # Explicit protected DACL: this Windows user and SYSTEM only. A peer can
    # observe contention but never take ownership of an existing object.
    return "D:P(A;;GA;;;SY)(A;;GA;;;" + _validated_sid(sid) + ")"


class _NativeObjects:
    """Small Win32 adapter; no handles or SIDs leave this module."""

    # On other platforms the constructor exits before binding these functions.
    _get_error: Callable[[], int]
    _set_error: Callable[[int], int]
    _current_process: CFuncPtr
    _close: CFuncPtr
    _free: CFuncPtr
    _open_token: CFuncPtr
    _token_info: CFuncPtr
    _stringify_sid: CFuncPtr
    _security_descriptor: CFuncPtr
    _create: CFuncPtr

    def __init__(self) -> None:
        if sys.platform != "win32":
            raise RuntimeError("Windows profile lease unavailable")
        windll = ctypes.WinDLL
        self._get_error = ctypes.get_last_error
        self._set_error = ctypes.set_last_error
        kernel = windll("kernel32", use_last_error=True)
        advapi = windll("advapi32", use_last_error=True)
        self._current_process = kernel.GetCurrentProcess
        self._current_process.argtypes = []
        self._current_process.restype = wintypes.HANDLE
        self._close = kernel.CloseHandle
        self._close.argtypes = [wintypes.HANDLE]
        self._close.restype = wintypes.BOOL
        self._free = kernel.LocalFree
        self._free.argtypes = [ctypes.c_void_p]
        self._free.restype = ctypes.c_void_p
        self._open_token = advapi.OpenProcessToken
        self._open_token.argtypes = [
            wintypes.HANDLE,
            wintypes.DWORD,
            ctypes.POINTER(wintypes.HANDLE),
        ]
        self._open_token.restype = wintypes.BOOL
        self._token_info = advapi.GetTokenInformation
        self._token_info.argtypes = [
            wintypes.HANDLE,
            ctypes.c_int,
            ctypes.c_void_p,
            wintypes.DWORD,
            ctypes.POINTER(wintypes.DWORD),
        ]
        self._token_info.restype = wintypes.BOOL
        self._stringify_sid = advapi.ConvertSidToStringSidW
        self._stringify_sid.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p)]
        self._stringify_sid.restype = wintypes.BOOL
        self._security_descriptor = advapi.ConvertStringSecurityDescriptorToSecurityDescriptorW
        self._security_descriptor.argtypes = [
            wintypes.LPCWSTR,
            wintypes.DWORD,
            ctypes.POINTER(ctypes.c_void_p),
            ctypes.POINTER(wintypes.DWORD),
        ]
        self._security_descriptor.restype = wintypes.BOOL
        self._create = kernel.CreateMutexW
        self._create.argtypes = [
            ctypes.POINTER(_SecurityAttributes),
            wintypes.BOOL,
            wintypes.LPCWSTR,
        ]
        self._create.restype = wintypes.HANDLE

    def current_user(self) -> str:
        # Primary access token, not environment/user name or a credential.
        token = wintypes.HANDLE()
        if not self._open_token(self._current_process(), TOKEN_QUERY, ctypes.byref(token)):
            raise OSError("Profile identity unavailable")
        try:
            required = wintypes.DWORD()
            self._set_error(0)
            if self._token_info(token, TOKEN_USER, None, 0, ctypes.byref(required)):
                raise OSError("Profile identity unavailable")
            if (
                self._get_error() != ERROR_INSUFFICIENT_BUFFER
                or not ctypes.sizeof(_SidAndAttributes) <= required.value <= _MAX_TOKEN_BYTES
            ):
                raise OSError("Profile identity unavailable")
            buf = ctypes.create_string_buffer(required.value)
            if not self._token_info(
                token,
                TOKEN_USER,
                buf,
                len(buf),
                ctypes.byref(required),
            ):
                raise OSError("Profile identity unavailable")
            identity = _SidAndAttributes.from_buffer(buf).sid
            sid = ctypes.c_void_p()
            if not identity or not self._stringify_sid(identity, ctypes.byref(sid)):
                raise OSError("Profile identity unavailable")
            try:
                if sid.value is None:
                    raise OSError("Profile identity unavailable")
                return _validated_sid(ctypes.wstring_at(sid.value))
            finally:
                self._free(sid)
        finally:
            self._close(token)

    def create(self, name: str, sid: str) -> tuple[int | None, int]:
        sd = ctypes.c_void_p()
        if (
            not self._security_descriptor(
                _descriptor(sid),
                SDDL_REVISION,
                ctypes.byref(sd),
                None,
            )
            or not sd.value
        ):
            raise OSError("Profile lease security unavailable")
        try:
            attributes = _SecurityAttributes(ctypes.sizeof(_SecurityAttributes), sd, False)
            # Only creation is a claim. Use object existence, not wait or
            # ownership; losing the creating thread cannot unlock the lease.
            self._set_error(0)
            handle: int | None = self._create(ctypes.byref(attributes), False, name)
            error: int = self._get_error()
            return handle, error
        finally:
            self._free(sd)

    def close(self, handle: int) -> bool:
        return bool(self._close(handle))


# No automatic unlock or destructor. OS closes successful handles at process
# exit, including crash/termination. A connection worker may still be alive
# after the bridge stdin closes, so main() returning never releases it early.
_live_handles: list[int] = []


def _claim(api: _NativeObjects, name: str, sid: str) -> LeaseResult:
    handle, error = api.create(name, sid)
    if not handle:
        return LeaseResult.UNAVAILABLE
    if error != 0:
        closed = api.close(handle)
        if error == ERROR_ALREADY_EXISTS and closed:
            return LeaseResult.BUSY
        return LeaseResult.UNAVAILABLE
    _live_handles.append(handle)
    return LeaseResult.ACQUIRED


def acquire_windows_profile_lease() -> LeaseResult:
    """Limit a normal Windows bridge process to a single cooperating writer."""
    try:
        api = _NativeObjects()
        sid = api.current_user()
        return _claim(api, _profile_name(sid), sid)
    except (OSError, RuntimeError, ValueError):
        return LeaseResult.UNAVAILABLE


def bridge_startup_exit() -> int | None:
    """Skip only non-Windows or explicit in-memory demo services."""
    if sys.platform != "win32" or os.getenv("PEAKS_DEMO") == "1":
        return None
    outcome = acquire_windows_profile_lease()
    if outcome is LeaseResult.ACQUIRED:
        return None
    return PROFILE_BUSY_EXIT if outcome is LeaseResult.BUSY else PROFILE_UNAVAILABLE_EXIT

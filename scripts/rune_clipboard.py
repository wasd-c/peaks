"""Copy only an explicitly requested short-lived code, without returning it to the UI."""

import ctypes
import threading
import time
from contextlib import contextmanager
from ctypes import wintypes


class WindowsClipboard:
    def __init__(self):
        self.api = ctypes.WinDLL("user32", use_last_error=True)
        self.kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        self.kernel.GlobalAlloc.argtypes = [wintypes.UINT, ctypes.c_size_t]
        self.kernel.GlobalAlloc.restype = wintypes.HGLOBAL
        self.kernel.GlobalLock.argtypes = [wintypes.HGLOBAL]
        self.kernel.GlobalLock.restype = ctypes.c_void_p
        self.kernel.GlobalUnlock.argtypes = [wintypes.HGLOBAL]
        self.kernel.GlobalFree.argtypes = [wintypes.HGLOBAL]
        self.kernel.GlobalFree.restype = wintypes.HGLOBAL
        self.api.SetClipboardData.argtypes = [wintypes.UINT, wintypes.HANDLE]
        self.api.SetClipboardData.restype = wintypes.HANDLE
        self.api.CreateWindowExW.restype = wintypes.HWND
        self.api.DestroyWindow.argtypes = [wintypes.HWND]
        self.api.OpenClipboard.argtypes = [wintypes.HWND]
        self.api.GetClipboardSequenceNumber.restype = wintypes.DWORD

    @contextmanager
    def opened(self):
        # A short-lived, invisible message-only owner on the calling thread.
        hwnd = self.api.CreateWindowExW(
            0, "STATIC", "", 0, 0, 0, 0, 0, wintypes.HWND(-3), None, None, None
        )
        if not hwnd:
            raise OSError
        try:
            for _ in range(25):
                if self.api.OpenClipboard(hwnd):
                    break
                time.sleep(0.02)
            else:
                raise OSError
            try:
                yield
            finally:
                self.api.CloseClipboard()
        finally:
            self.api.DestroyWindow(hwnd)

    def put(self, kind, data):
        block = self.kernel.GlobalAlloc(2, len(data))
        if not block:
            raise OSError
        try:
            target = self.kernel.GlobalLock(block)
            if not target:
                raise OSError
            try:
                ctypes.memmove(target, data, len(data))
            finally:
                self.kernel.GlobalUnlock(block)
            if not self.api.SetClipboardData(kind, block):
                raise OSError
            block = None
        finally:
            if block:
                self.kernel.GlobalFree(block)

    def write(self, code):
        excluded = self.api.RegisterClipboardFormatW("ExcludeClipboardContentFromMonitorProcessing")
        with self.opened():
            if not excluded or not self.api.EmptyClipboard():
                raise OSError
            self.put(excluded, bytes(4))
            self.put(13, (code + "\0").encode("utf-16-le"))
            return self.api.GetClipboardSequenceNumber()

    def clear_if_unchanged(self, sequence):
        with self.opened():
            if sequence == self.api.GetClipboardSequenceNumber() and not self.api.EmptyClipboard():
                raise OSError


class CodeClipboard:
    def __init__(self, backend=None):
        self.backend = backend or WindowsClipboard()
        self.timer = None
        self.sequence = None
        self.lock = threading.Lock()

    def copy(self, code):
        if not isinstance(code, str) or not code.isascii() or not code.isdigit() or len(code) != 6:
            raise ValueError
        with self.lock:
            sequence = self.backend.write(code)
            self.sequence = sequence
            if self.timer:
                self.timer.cancel()
            self.timer = threading.Timer(15, self.clear, (sequence,))
            self.timer.daemon = True
            self.timer.start()

    def clear(self, expected=None):
        with self.lock:
            if self.sequence is None or (expected is not None and expected != self.sequence):
                return
            self.timer.cancel()
            for _ in range(3):
                try:
                    self.backend.clear_if_unchanged(self.sequence)
                    self.sequence = None
                    break
                except OSError:
                    continue

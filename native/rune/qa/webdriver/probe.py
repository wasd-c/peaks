"""Python supervisor for one fixed, synthetic WebDriver check on Windows."""

import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from contextlib import suppress
from pathlib import Path

import psutil

ROOT = Path(__file__).resolve().parent
DRIVER = ROOT / "chromedriver.exe"
RUST = ROOT / "peaks-webdriver-check.exe"
DIGEST = "113c88e1b093021b4d03018012167a25209538208fad69f9b5f8f42e9aef8a38"
MARKER = re.compile(rb"ChromeDriver was started successfully on port (\d{1,5})\b")


def verified(path: Path, expected: str) -> bool:
    if path.is_symlink() or not path.is_file():
        return False
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest() == expected


def accepted(code: int, reply: bytes) -> bool:
    # Rust returns no page, session or driver data, even on failure.
    return code == 0 and reply.strip() == b'{"id":1,"result":{"passed":true}}'


def run(box: Path) -> bool:
    import probe_pin

    if not verified(DRIVER, DIGEST) or not verified(RUST, probe_pin.SHA256):
        return False
    env = dict(os.environ, TEMP=str(box), TMP=str(box))
    log = box / "driver.log"
    with log.open("xb") as stream:
        driver = subprocess.Popen(
            [str(DRIVER), "--port=0"],
            cwd=box,
            stdin=subprocess.DEVNULL,
            stdout=stream,
            stderr=subprocess.STDOUT,
            env=env,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
        try:
            until = time.monotonic() + 8
            while driver.poll() is None and time.monotonic() < until:
                with log.open("rb") as trace:
                    marker = MARKER.search(trace.read(32768))
                if marker:
                    break
                time.sleep(0.05)
            else:
                return False
            port = int(marker.group(1))
            if not any(
                c.status == psutil.CONN_LISTEN and c.laddr == ("127.0.0.1", port)
                for c in psutil.Process(driver.pid).net_connections(kind="tcp")
            ):
                return False
            request = {"id": 1, "command": "check_local_page", "port": port}
            child = subprocess.run(
                [str(RUST)],
                input=json.dumps(request).encode() + b"\n",
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
                cwd=box,
                timeout=40,
                env=env,
                creationflags=subprocess.CREATE_NO_WINDOW,
            )
            return accepted(child.returncode, child.stdout)
        finally:
            # Only the checked driver and its own children. No lookup by process name.
            if driver.poll() is None:
                children = psutil.Process(driver.pid).children(recursive=True)
                driver.terminate()
                driver.wait(timeout=5)
                for child in children:
                    with suppress(psutil.NoSuchProcess):
                        child.terminate()
                if psutil.wait_procs(children, timeout=4)[1]:
                    raise RuntimeError("QA child cleanup failed")


def main() -> int:
    if sys.argv[1:] != ["--check-local-page"] or sys.platform != "win32":
        return 2
    try:
        with tempfile.TemporaryDirectory(prefix="peaks-rune-webdriver-qa-") as temp:
            ok = run(Path(temp))
    except (OSError, RuntimeError, subprocess.SubprocessError, psutil.Error):
        ok = False
    print(json.dumps({"check": "local-page", "passed": ok}))
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())

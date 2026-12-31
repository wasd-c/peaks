#!/usr/bin/env python3
"""Read the same independently attested Windows freeze through the typed Reader.

No freezing, browser, installation, UI, real account or existing profile. The
supervisor is a two-command cutout and the Reader itself cannot start a child.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
from queue import Empty, Full, Queue
import re
import stat
import subprocess
import sys
import threading
import time
import uuid

ROOT = Path(__file__).resolve().parents[3]
TARGET = ROOT / "native/rune/target"
LAB = TARGET / "preview-packaged-bridge-lab"
BASELINE = "358c21cab6a3bcb8bf314409ab36201e3993273f4deb2b62d8d567b9e3003f1b"
READER_EXE = "peaks-rune-packaged-reader-smoke.exe"
MARKER = b"packaged reader: locked state and zero running games verified"
RUNE_MARKER = b"packaged reader: locked view verified in Rune headless"
MAX_ATTESTATION = 2 * 1024 * 1024
MAX_LINE = 1024 * 1024
MAX_FILES = 1024
PLAN = ("state", "locked_riot_status")


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def digest(value):
    return isinstance(value, str) and re.fullmatch(r"[a-f0-9]{64}", value) is not None


def no_duplicates(pairs):
    output = {}
    for key, value in pairs:
        require(key not in output, "duplicate JSON key")
        output[key] = value
    return output


def decode(raw):
    return json.loads(raw.decode("utf-8"), object_pairs_hook=no_duplicates)


def sha(path):
    with path.open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def plain(path, is_directory):
    meta = path.stat(follow_symlinks=False)
    require(not (meta.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT), "reparse point rejected")
    if is_directory:
        require(stat.S_ISDIR(meta.st_mode), "expected plain directory")
    else:
        require(stat.S_ISREG(meta.st_mode) and meta.st_nlink == 1, "expected plain unlinked regular file")
    return meta


def ancestors(path, is_directory):
    require(path.is_absolute() and path.drive and not path.drive.startswith("\\"), "local drive required")
    require(".." not in path.parts, "path traversal rejected")
    for parent in reversed(path.parents):
        plain(parent, True)
    return plain(path, is_directory)


def files_below(root):
    pending, found, entries = [root], {}, 0
    while pending:
        parent = pending.pop()
        for child in parent.iterdir():
            entries += 1
            require(entries <= MAX_FILES * 2, "too many staged entries")
            meta = child.stat(follow_symlinks=False)
            directory = stat.S_ISDIR(meta.st_mode)
            plain(child, directory)
            if directory:
                pending.append(child)
            else:
                found[child.relative_to(root).as_posix()] = child
    require(len(found) <= MAX_FILES, "too many staged files")
    return found


def attestation(staged, check_sha):
    require(digest(check_sha), "expected an independently verified manifest digest")
    proof_file = staged / "verification.json"
    amount = ancestors(proof_file, False).st_size
    require(0 < amount <= MAX_ATTESTATION, "unexpected manifest size")
    raw = proof_file.read_bytes()
    require(len(raw) == amount and hashlib.sha256(raw).hexdigest() == check_sha,
            "manifest changed or did not match the reviewed freeze")
    proof = decode(raw)
    require(isinstance(proof, dict) and set(proof) == {
        "check", "stage", "native_sha256", "dependencies", "sources",
        "packaged_files", "profile_files", "browser_resources",
    }, "unrecognized freeze manifest")
    require(proof["stage"] == staged.name and proof["check"] == "locked_snapshot_and_status"
            and proof["native_sha256"] == BASELINE, "wrong freeze proof or baseline sonde")
    require(type(proof["profile_files"]) is int and proof["profile_files"] == 0
            and type(proof["browser_resources"]) is int and proof["browser_resources"] == 0,
            "baseline did not prove an empty profile and browser tree")
    inputs = proof["sources"]
    require(isinstance(inputs, dict) and {
        "packaging/PeaksBridge.spec", "packaging/electron_bridge_entrypoint.py", "pyproject.toml",
        "src/peaks/bridge.py",
    }.issubset(inputs) and all(digest(value) for value in inputs.values()), "invalid freeze source evidence")
    require(isinstance(proof["dependencies"], dict) and proof["dependencies"].get("pyinstaller"),
            "missing PyInstaller pin")
    resources = staged / "resources"
    ancestors(resources, True)
    require({d.name for d in resources.iterdir()} == {"backend", "patchright-browsers"},
            "unexpected resource root")
    browser = resources / "patchright-browsers"
    ancestors(browser, True)
    require(not any(browser.iterdir()), "browser tree is not empty")
    package = proof["packaged_files"]
    require(isinstance(package, dict) and 1 <= len(package) <= MAX_FILES
            and {"backend/PeaksBridge.exe", "backend/_internal/base_library.zip"}.issubset(package),
            "missing onedir packaged files")
    for name, value in package.items():
        relative = PurePosixPath(name)
        require(relative.parts and relative.parts[0] == "backend"
                and relative.as_posix() == name and not set(relative.parts) & {"..", "."}
                and "\\" not in name and ":" not in name and digest(value), "invalid packaged entry")
    backend = resources / "backend"
    ancestors(backend, True)
    files = {"backend/" + name: path for name, path in files_below(backend).items()}
    require(set(files) == set(package), "packaged file list changed")
    for name, path in files.items():
        require(sha(path) == package[name], "packaged file digest changed")
    return resources, package["backend/PeaksBridge.exe"], len(package)


def request(raw, step):
    data = decode(raw)
    require(isinstance(data, dict) and set(data) == {"id", "command", "payload"}
            and type(data["id"]) is int and data["id"] == step + 1
            and data["command"] == PLAN[step] and data["payload"] == {},
            "Reader proposed an operation outside the locked demo plan")


def response(raw, step):
    data = decode(raw)
    require(isinstance(data, dict) and set(data) == {"id", "result"}
            and type(data["id"]) is int and data["id"] == step + 1,
            "unexpected bridge envelope")
    value = data["result"]
    require(isinstance(value, dict), "unexpected result")
    if step == 0:
        require(value.get("locked") is True and value.get("hasPasscode") is True
                and value.get("pinMode") == "unlock" and value.get("gameDetected") is False
                and "activeAccountId" in value and value["activeAccountId"] is None
                and all(value.get(key) == [] for key in ("accounts", "followed", "searchHistory"))
                and value.get("currentMatch") == {}
                and isinstance(value.get("settings"), dict)
                and value["settings"].get("streamerMode") is False,
                "sidecar did not stay locked on synthetic data")
    else:
        require(value.get("sessionState") == "active" and value.get("runningGames") == []
                and value.get("gameLaunchPending") is False, "unexpected synthetic locked status")


def drain(stream):
    result = Queue(maxsize=4)

    def producer():
        try:
            while True:
                data = stream.readline(MAX_LINE + 1)
                if not data:
                    result.put_nowait(None)
                    return
                require(len(data) <= MAX_LINE and data.endswith(b"\n"), "oversized or truncated line")
                result.put_nowait(data)
        except (OSError, ValueError, Full) as exc:
            try:
                result.put_nowait(exc)
            except Full:
                return

    threading.Thread(target=producer, daemon=True).start()
    return result


def line(queue, deadline, eof=False):
    remaining = deadline - time.monotonic()
    require(remaining > 0, "supervisor deadline exceeded")
    try:
        data = queue.get(timeout=remaining)
    except Empty:
        raise ValueError("no pipe message before deadline") from None
    require((data is None if eof else type(data) is bytes), "unexpected pipe message or count")
    return data


def supervise(exe, resources, sand, rune_headless=False):
    system = os.environ["SystemRoot"]
    basic = {"SystemRoot": system, "PATH": str(Path(system) / "System32")}
    isolated = {key: str(sand / name) for key, name in (
        ("APPDATA", "roaming"), ("LOCALAPPDATA", "local"), ("USERPROFILE", "home"),
        ("HOME", "home"), ("TEMP", "tmp"), ("TMP", "tmp"),
    )}
    locked = dict(basic, **isolated, PEAKS_DEMO="1", PYTHONUTF8="1", PYTHONIOENCODING="utf-8",
                  PLAYWRIGHT_BROWSERS_PATH=str(resources / "patchright-browsers"))
    launcher = {"stdin": subprocess.PIPE, "stdout": subprocess.PIPE,
                "creationflags": subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS}
    children = []
    started = time.monotonic()
    deadline = started + 20
    try:
        bridge = subprocess.Popen([str(resources / "backend/PeaksBridge.exe")],
                                  cwd=resources, env=locked, stderr=subprocess.DEVNULL, **launcher)
        children.append(bridge)
        mode = "--stdio-locked-rune-headless" if rune_headless else "--stdio-locked-demo"
        reader = subprocess.Popen([str(exe), mode], cwd=sand,
                                  env=dict(basic, **isolated), stderr=subprocess.PIPE, **launcher)
        children.append(reader)
        outgoing, incoming = drain(reader.stdout), drain(bridge.stdout)
        for step in range(len(PLAN)):
            raw_request = line(outgoing, deadline)
            request(raw_request, step)
            bridge.stdin.write(raw_request)
            bridge.stdin.flush()
            raw_reply = line(incoming, deadline)
            response(raw_reply, step)
            reader.stdin.write(raw_reply)
            reader.stdin.flush()
        require(reader.wait(timeout=max(0.1, deadline - time.monotonic())) == 0, "Reader rejected smoke")
        expected_marker = RUNE_MARKER if rune_headless else MARKER
        require(reader.stderr.read(1024).strip() == expected_marker, "unexpected Reader result")
        line(outgoing, deadline, eof=True)
        bridge.stdin.close()
        require(bridge.wait(timeout=max(0.1, deadline - time.monotonic())) == 0, "bridge did not close cleanly")
        line(incoming, deadline, eof=True)
    finally:
        for child in reversed(children):
            if child.poll() is None:
                child.kill()
                child.wait(timeout=5)
            for stream in (child.stdin, child.stdout, child.stderr):
                if stream is not None:
                    stream.close()
    return round(time.monotonic() - started, 3)


def run(stage, check_sha, executable, reader_sha, verify_only, rune_headless=False):
    require(sys.platform == "win32", "Windows QA only")
    require(re.fullmatch(r"qa-[a-f0-9]{32}", stage) is not None, "fresh freeze stage name required")
    staged = LAB / stage
    ancestors(staged, True)
    exe = Path(os.path.abspath(executable))
    require(exe.is_relative_to(TARGET) and exe.name.lower() == READER_EXE
            and not exe.is_relative_to(LAB), "expected a separately built worktree Reader diagnostic")
    maximum_reader_bytes = (192 if rune_headless else 32) * 1024 * 1024
    require(digest(reader_sha) and ancestors(exe, False).st_size < maximum_reader_bytes
            and sha(exe) == reader_sha, "Reader diagnostic digest mismatch")
    resources, backend_sha, count = attestation(staged, check_sha)
    if verify_only:
        print(f"Locked Reader preflight verified: {count} previously frozen files. No process started.")
        return
    work = LAB / ("reader-" + uuid.uuid4().hex)
    work.mkdir(exist_ok=False)
    sand = work / "sandbox"
    for name in ("local", "roaming", "home", "tmp"):
        (sand / name).mkdir(parents=True, exist_ok=False)
    ancestors(sand, True)
    for name in ("local", "roaming", "home", "tmp"):
        ancestors(sand / name, True)
    require(not files_below(sand), "disposable profile not empty")
    elapsed = supervise(exe, resources, sand, rune_headless)
    require(not files_below(sand), "Reader or sidecar wrote a sandbox data file")
    require(attestation(staged, check_sha) == (resources, backend_sha, count) and sha(exe) == reader_sha,
            "artifact changed during smoke")
    summary = {"kind": "attested-frozen-bridge-through-locked-reader", "stage": stage,
               "original_manifest_sha256": check_sha, "backend_sha256": backend_sha,
               "reader_sha256": reader_sha, "packaged_files": count, "locked_reads": PLAN,
               "profile_files": 0, "browser_resources": 0, "sidecar_exited": True,
               "real_auth": False, "gui": False, "rune_runtime_headless": rune_headless,
               "wall_seconds": elapsed}
    with (work / "reader-verification.json").open("x", encoding="utf-8") as file:
        json.dump(summary, file, indent=2)
        file.write("\n")
    print(f"Locked Reader verified with {count} previously frozen files. Evidence: {work.name}.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stage", required=True, help="already attested offline freeze folder name")
    parser.add_argument("--manifest-sha256", required=True)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--exe-sha256", required=True)
    parser.add_argument("--verify-only", action="store_true")
    parser.add_argument("--rune-headless", action="store_true",
                        help="require the separate QA Rune in-memory view over the same locked pipes")
    args = parser.parse_args()
    try:
        run(args.stage, args.manifest_sha256.lower(), args.exe, args.exe_sha256.lower(),
            args.verify_only, args.rune_headless)
    except (ValueError, OSError, subprocess.TimeoutExpired) as exc:
        # Never include external error data / pipe bytes or a Windows profile full path.
        print("Locked Reader smoke refused: " + (exc.args[0] if type(exc) is ValueError and
              len(exc.args) == 1 and isinstance(exc.args[0], str) and
              not isinstance(exc, json.JSONDecodeError) and
              len(exc.args[0]) <= 128 and exc.args[0].isascii() else type(exc).__name__),
              file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())

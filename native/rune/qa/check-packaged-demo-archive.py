#!/usr/bin/env python3
"""Separate packaged-bridge demo archive QA. No sign-in, PIN, OS input or UI."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
import uuid

HERE = Path(__file__).resolve().parent
READER = "peaks-rune-packaged-demo-archive-smoke.exe"
MARKER = b"packaged demo archive: Rune headless views verified"
IDENTITY_POLICY_SHA = "f06ef2cf85dc520f7ca2be4d29f5bf3721c7c541fede87657a59a59b4115342d"
ACCOUNT = "own-aureline"
REPORTS = ("v-1", "v-2", "v-3", "v-1")  # page loads, then click reopens first match
SOURCE_PINS = ("src/peaks/application/demo_data.py", "src/peaks/bridge.py",
               "packaging/electron_bridge_entrypoint.py", "packaging/PeaksBridge.spec")


def load_leaf(name, filename):
    spec = importlib.util.spec_from_file_location(name, HERE / filename)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


base = load_leaf("peaks_packaged_reader_preflight", "check-packaged-reader.py")
require = base.require


def checked_sources(staged, manifest):
    proof_file = staged / "verification.json"
    raw = proof_file.read_bytes()
    require(base.hashlib.sha256(raw).hexdigest() == manifest, "freeze proof changed before source check")
    proof = base.decode(raw)
    for name in SOURCE_PINS:
        source = base.ROOT / name
        base.ancestors(source, False)
        require(base.sha(source) == proof["sources"].get(name), "reviewed demo source changed")
    policy = HERE / "demo-reader-identity.py"
    base.ancestors(policy, False)
    require(base.sha(policy) == IDENTITY_POLICY_SHA, "unexpected QA identity policy")


def read_plan(outgoing, incoming, reader, bridge, identity, deadline):
    initial = base.line(outgoing, deadline)
    base.request(initial, 0)
    bridge.stdin.write(initial)
    bridge.stdin.flush()
    reply = base.decode(base.line(incoming, deadline))
    receipt, shadow = identity.accept_snapshot(1, reply)
    send(reader.stdin, shadow)
    expected = [("account_activity", None), *(("account_match", mid) for mid in REPORTS)]
    for i, (operation, match) in enumerate(expected, start=2):
        data = base.decode(base.line(outgoing, deadline))
        require(isinstance(data, dict) and type(data.get("id")) is int and data["id"] == i,
                "unexpected archive request order")
        ticket, mapped = identity.admit(receipt, data)
        payload = {"accountId": ACCOUNT}
        if match is not None:
            payload["matchId"] = match
        require(mapped == {"id": i, "command": operation, "payload": payload},
                "archive request outside the fixed demo traversal")
        send(bridge.stdin, mapped)
        original = base.decode(base.line(incoming, deadline))
        projected = identity.complete(ticket, original)
        result = projected["result"]
        if operation == "account_activity":
            require(tuple(row["id"] for row in result["matches"]) == REPORTS[:3],
                    "unexpected demo archive rows or order")
        else:
            require(result is not None and result.get("id") == match, "demo report missing")
        send(reader.stdin, projected)


def send(stream, envelope):
    stream.write(json.dumps(envelope, ensure_ascii=True, separators=(",", ":")).encode("ascii") + b"\n")
    stream.flush()


def supervise(exe, resources, sand, identity):
    # Both processes have an explicit allowlist, not the user's OS profile
    # environment. This separate QA-only path owns the demo startup override;
    # neither production nor the locked supervisor sets it.
    system = os.environ["SystemRoot"]
    basic = {"SystemRoot": system, "PATH": str(Path(system) / "System32")}
    data = {key: str(sand / name) for key, name in (
        ("APPDATA", "roaming"), ("LOCALAPPDATA", "local"), ("USERPROFILE", "home"),
        ("HOME", "home"), ("TEMP", "tmp"), ("TMP", "tmp"),
    )}
    environment = dict(basic, **data, PEAKS_DEMO="1", PEAKS_DEMO_UNLOCKED="1",
                       PYTHONUTF8="1", PYTHONIOENCODING="utf-8",
                       PLAYWRIGHT_BROWSERS_PATH=str(resources / "patchright-browsers"))
    launcher = {"stdin": subprocess.PIPE, "stdout": subprocess.PIPE,
                "creationflags": subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS}
    started = time.monotonic()
    stop_at = started + 25
    children = []
    try:
        bridge = subprocess.Popen([str(resources / "backend/PeaksBridge.exe")],
                                  cwd=resources, env=environment, stderr=subprocess.DEVNULL, **launcher)
        children.append(bridge)
        reader = subprocess.Popen([str(exe), "--stdio-demo-archive-headless"], cwd=sand,
                                  env=dict(basic, **data), stderr=subprocess.PIPE, **launcher)
        children.append(reader)
        outgoing, incoming = base.drain(reader.stdout), base.drain(bridge.stdout)
        read_plan(outgoing, incoming, reader, bridge, identity, stop_at)
        require(reader.wait(timeout=max(0.1, stop_at - time.monotonic())) == 0, "archive Reader refused QA path")
        require(reader.stderr.read(1024).strip() == MARKER, "unexpected archive Reader marker")
        base.line(outgoing, stop_at, eof=True)
        bridge.stdin.close()
        require(bridge.wait(timeout=max(0.1, stop_at - time.monotonic())) == 0, "sidecar did not close cleanly")
        base.line(incoming, stop_at, eof=True)
    finally:
        identity.revoke()
        for child in reversed(children):
            if child.poll() is None:
                child.kill()
                child.wait(timeout=5)
            for stream in (child.stdin, child.stdout, child.stderr):
                if stream is not None:
                    stream.close()
    return round(time.monotonic() - started, 3)


def run(stage, manifest, executable, exe_sha, verify_only):
    require(sys.platform == "win32", "Windows QA only")
    require(re.fullmatch(r"qa-[a-f0-9]{32}", stage) is not None, "fresh freeze stage name required")
    staged = base.LAB / stage
    base.ancestors(staged, True)
    exe = Path(os.path.abspath(executable))
    require(exe.is_relative_to(base.TARGET) and not exe.is_relative_to(base.LAB)
            and exe.name.lower() == READER, "expected separately built archive diagnostic")
    require(base.digest(exe_sha) and base.ancestors(exe, False).st_size < 192 * 1024 * 1024
            and base.sha(exe) == exe_sha, "archive diagnostic digest mismatch")
    resources, worker_sha, count = base.attestation(staged, manifest)
    checked_sources(staged, manifest)
    if verify_only:
        print(f"Demo archive preflight: {count} files verified; no process started.")
        return

    policy = load_leaf("peaks_qa_demo_identity", "demo-reader-identity.py")
    work = base.LAB / ("demo-archive-" + uuid.uuid4().hex)
    work.mkdir(exist_ok=False)
    sand = work / "sandbox"
    for name in ("local", "roaming", "home", "tmp"):
        (sand / name).mkdir(parents=True, exist_ok=False)
        base.ancestors(sand / name, True)
    require(not base.files_below(sand), "disposable profile not empty")
    elapsed = supervise(exe, resources, sand, policy.DemoReaderIdentity())
    require(not base.files_below(sand), "demo wrote a sandbox data file")
    require(base.attestation(staged, manifest) == (resources, worker_sha, count) and
            base.sha(exe) == exe_sha, "artifact changed during demo archive QA")
    proof = dict(kind="isolated-memory-demo-archive-through-rune", stage=stage,
                 original_manifest_sha256=manifest, backend_sha256=worker_sha, archive_reader_sha256=exe_sha,
                 identity_policy_sha256=IDENTITY_POLICY_SHA, packaged_files=count,
                 surface_rows=3, roster_size=3, bridge_reads=["state", "account_activity"] + ["account_match"] * len(REPORTS),
                 profile_files=0, browser_resources=0, real_auth=False, sidecar_exited=True,
                 gui=False, rune_runtime_headless=True, wall_seconds=elapsed)
    with (work / "archive-verification.json").open("x", encoding="utf-8") as file:
        json.dump(proof, file, indent=2)
        file.write("\n")
    print(f"Packaged demo archive verified. Evidence: {work.name}.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stage", required=True)
    parser.add_argument("--manifest-sha256", required=True)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--exe-sha256", required=True)
    parser.add_argument("--verify-only", action="store_true")
    args = parser.parse_args()
    try:
        run(args.stage, args.manifest_sha256.lower(), args.exe, args.exe_sha256.lower(), args.verify_only)
    except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
        # Never pass payloads or unrecognized exception text to logs.
        safe = type(exc) is ValueError and str(exc).isascii() and len(str(exc)) <= 100
        print("Demo archive QA refused: " + (str(exc) if safe else type(exc).__name__), file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())

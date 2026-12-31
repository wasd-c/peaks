"""Small fake-worker check for the packaged smoke CLI, not a PyInstaller test.

No guest account, Python sidecar, install, UI, browser, network or Riot. Explicit
pins to known QA sonde/cached compiler paths. The artifact is always marked fake
and never eligible for the real check-packaged-bridge.py freeze.
"""
import hashlib
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import uuid

ROOT = Path(__file__).resolve().parents[3]
NATIVE = ROOT / "native/rune"
TARGET = NATIVE / "target"
LAB = TARGET / "preview-packaged-bridge-lab"
CACHE = TARGET / "win-preview-a931"
PROBE = CACHE / "locked-wire-E2D65AA8/peaks-rune-packaged-smoke.exe"
PROBE_SHA = "358C21CAB6A3BCB8BF314409AB36201E3993273F4DEB2B62D8D567B9E3003F1B"
SOURCE = NATIVE / "qa/fixtures/packaged-synthetic-peer.rs"
DEPS = CACHE / "build/x86_64-pc-windows-msvc/debug/build"
SERDE_JSON = DEPS / "serde_json/55a56343e5d243ea/out/libserde_json-55a56343e5d243ea.rlib"
MARKER = b"packaged demo: locked snapshot and read-only Riot badge verified"


def verify(ok, reason):
    if not ok:
        raise ValueError(reason)


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest().upper()


def check_path(path, is_dir):
    for ancestor in [*reversed(path.parents), path]:
        meta = ancestor.stat(follow_symlinks=False)
        verify(not meta.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT, "reparse component refused")
    verify(path.is_dir() if is_dir else path.is_file(), "wrong test fixture shape")


def run(argv, cwd, env, timeout):
    return subprocess.run(argv, cwd=cwd, env=env, timeout=timeout, capture_output=True,
                          creationflags=subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS)


def main():
    verify(sys.platform == "win32", "Windows packaged QA only")
    for path in (PROBE, SOURCE, SERDE_JSON):
        check_path(path, False)
    verify(sha(PROBE) == PROBE_SHA, "wrong packaged QA sonde")
    rustc = Path(os.environ["USERPROFILE"]) / ".rustup/toolchains/stable-x86_64-pc-windows-msvc/bin/rustc.exe"
    check_path(rustc, False)
    abi = run([str(rustc), "--version"], NATIVE, None, 10)
    verify(abi.returncode == 0 and abi.stdout.startswith(b"rustc 1.100.1 "), "wrong cached compiler")
    check_path(TARGET, True)
    LAB.mkdir(exist_ok=True)
    check_path(LAB, True)
    profile = LAB / ("fake-pipe-" + uuid.uuid4().hex)
    profile.mkdir()
    resources, home, build = (profile / folder for folder in ("resources", "sandbox", "build"))
    backend = resources / "backend"
    browser = resources / "patchright-browsers"
    tmp = build / "tmp"
    for folder in (backend / "_internal", browser, home / "roaming", home / "local", home / "home", home / "tmp", tmp):
        folder.mkdir(parents=True)
    worker = backend / "PeaksBridge.exe"
    compile_env = dict(os.environ, TEMP=str(tmp), TMP=str(tmp))
    args = [str(rustc), "--edition=2024", "--target=x86_64-pc-windows-msvc", "-Ccodegen-units=1", "-Cdebuginfo=0",
            "--extern", f"serde_json={SERDE_JSON}", str(SOURCE), "-o", str(worker)]
    for name in ("serde_json", "serde_core", "itoa", "memchr", "zmij"):
        for path in sorted({artifact.parent for artifact in (DEPS / name).glob("*/out/*.rlib")}):
            check_path(path, True)
            args.extend(["-L", f"dependency={path}"])
    source_before = sha(SOURCE)
    built = run(args, build, compile_env, 25)
    verify(built.returncode == 0, "could not compile the small synthetic peer")
    verify(sha(SOURCE) == source_before, "fake source changed during compilation")
    check_path(worker, False)
    verify(worker.stat().st_size < 4 * 1024 * 1024, "unexpected size for synthetic peer")
    fake_sha = sha(worker)
    verify(sha(PROBE) == PROBE_SHA, "QA sonde changed during preflight")

    system = os.environ["SystemRoot"]
    env = {"SystemRoot":system, "PATH":str(Path(system)/"System32"),
           "PEAKS_DEMO":"synthetic-poison-not-inherited", "PEAKS_PACKAGING_BROWSER_SMOKE":"synthetic-canary",
           "PEAKS_FAKE_INHERITANCE_CANARY":"must-not-reach-child"}
    argv = [str(PROBE), "--disposable-profile", profile.name, "--locked-status"]
    # Negative input: a nonempty disposable profile is refused before product
    # startup. Poison variables are deliberate inert strings and never cross.
    deny = home / "home" / "synthetic-refusal-marker"
    deny.write_bytes(b"synthetic fixture only")
    blocked = run(argv, home, env, 15)
    verify(blocked.returncode == 2 and blocked.stdout == b"" and
           b"request is invalid" in blocked.stderr, "dirty test profile was not refused")
    deny.unlink()

    verify(sha(worker) == fake_sha and sha(PROBE) == PROBE_SHA, "fixture changed before fake dispatch")
    accepted = run(argv, home, env, 16)
    verify(accepted.returncode == 0 and accepted.stdout.strip() == MARKER, "synthetic packaged pipes did not pass")
    verify(not any(path.is_file() for path in home.rglob("*")), "fake QA wrote a profile file")
    verify(not list(browser.iterdir()) and not list((backend / "_internal").iterdir()), "unexpected runtime resource")
    verify(sha(worker) == fake_sha, "fixture changed during fake dispatch")
    evidence = {"kind":"fake-packaged-wire-not-python-freeze","probe_sha256":PROBE_SHA,"fake_sha256":fake_sha,
                "fake_source_sha256":source_before,"dirty_profile_refused":True,"locked_snapshot":True,
                "locked_riot_status":True,"ordered_requests":["state","locked_riot_status"],
                "sandbox_files":0,"browser_files":0,"python_sidecar":False}
    (profile / "fake-verification.json").write_text(json.dumps(evidence, indent=2) + "\n", encoding="utf-8")
    print(f"Fake packaged CLI verified: {profile.name}; real Python freeze not tested.")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.TimeoutExpired) as exc:
        print(f"Fake packaged CLI failed: {exc}", file=sys.stderr)
        sys.exit(2)

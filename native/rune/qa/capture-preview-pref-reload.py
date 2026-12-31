"""Headless two-launch proof of the explicitly isolated Rune preferences store."""
from pathlib import Path
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import uuid

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--exe", required=True, type=Path)
parser.add_argument("--sha256", required=True)
parser.add_argument("--out", required=True, type=Path)
args = parser.parse_args()
target = (Path(__file__).resolve().parents[1] / "target").resolve()
exe, out = args.exe.resolve(), args.out.resolve()
if (sys.platform != "win32" or not exe.is_relative_to(target)
    or not out.is_relative_to(target) or target == out):
    parser.error("Use a fresh ignored native target directory and checked Windows build")
if hashlib.sha256(exe.read_bytes()).hexdigest().lower() != args.sha256.lower():
    parser.error("Unexpected synthetic Rune SHA-256")
lab = target / "preview-preferences-lab"
lab.mkdir(exist_ok=True)
if lab.resolve() != lab:
    parser.error("The profile lab cannot be redirected")
profile_name = f"qa-{uuid.uuid4().hex[:12]}"
profile = lab / profile_name
profile.mkdir(exist_ok=False)
out.mkdir(parents=False, exist_ok=False)
session = out / "os-synthetic-env"
env = {k: os.environ[k] for k in ("SystemRoot", "WINDIR") if k in os.environ}
env["PATH"] = str(Path(env["SystemRoot"]) / "System32")
env.update(RUNE_CPU_FIRST="only", PEAKS_DEMO="1", HOME=str(session), USERPROFILE=str(session))
for var in ("APPDATA", "LOCALAPPDATA", "TEMP", "TMP"):
    folder = session / var.lower()
    folder.mkdir(parents=True, exist_ok=False)
    env[var] = str(folder)

def observe(case, keys, moment, persisted):
    stamps = [0.20 + i * .29 for i in range(len(keys))]
    events = [{"t": t, "key": key, "wait_s": 3} for t, key in zip(stamps, keys)]
    script = out / f"{case}.events.json"
    tree = out / f"{case}.json"
    picture = out / f"{case}.png"
    script.write_text(json.dumps(events), encoding="utf-8")
    cmd = [str(exe), "--script", str(script), "--realtime", "--size", "1080x680", "--scale", "1",
           "--at", str(moment), "--snap", str(picture), "--tree", str(tree)]
    if persisted:
        cmd.append(f"--peaks-preview-prefs={profile_name}")
    result = subprocess.run(cmd, env=env, cwd=out, capture_output=True, timeout=30,
                            creationflags=subprocess.CREATE_NO_WINDOW)
    if result.returncode:
        raise RuntimeError(f"{case}: {result.returncode} {result.stderr[-1100:]!r}")
    with picture.open("rb") as png:
        assert png.read(8) == b"\x89PNG\r\n\x1a\n"
    return json.dumps(json.loads(tree.read_text(encoding="utf-8-sig")), ensure_ascii=False)

before = observe("create", (
    "settings", "settings-appearance", "settings-reduce-motion", "settings-language-en",
    "settings-games", "settings-game-mode", "settings-game-ask",
    "settings-privacy", "preview-autolock-select", "preview-autolock-30",
    "settings-window", "settings-window-login", "settings-window-start-minimized",
    "settings-window-close-tray",
), 5.5, True)

assert "Demo preferences saved" in before
dirs = list(profile.iterdir())
assert (len(dirs) == 1 and dirs[0].is_dir() and not list(dirs[0].iterdir())
        and re.fullmatch(r"peaks-preview-v1-[0-9a-f]{16}-en-ask-30-100", dirs[0].name)), dirs
first = observe("reopen", ("settings", "settings-games"), 1.6, True)
assert "Ask every time" in first and "Demo preferences saved" in first
second = observe("default", ("settings", "settings-games"), 1.6, False)
assert "Aucun jeu" in second and "preview-preferences-lab-status" not in second
assert list(profile.iterdir()) == dirs
print("Preferences: verified six opt-in values, reload, no implicit profile, one empty revision directory.")

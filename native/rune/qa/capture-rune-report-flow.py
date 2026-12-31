"""Windows native Rune demo report regression smoke; no interactive window."""
from pathlib import Path
import argparse
import hashlib
import json
import os
import struct
import subprocess
import sys

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--exe", type=Path, required=True)
parser.add_argument("--sha256", required=True)
parser.add_argument("--out", type=Path, required=True)
parser.add_argument("--verify-modal-recap", action="store_true", help="Require the native recap modal and full-report transition.")
parser.add_argument("--scoreboard-only", action="store_true", help="Capture the full report without running PNG encoding.")
args = parser.parse_args()
target = (Path(__file__).resolve().parents[1] / "target").resolve()
exe = args.exe.resolve()
out = args.out.resolve()
if (sys.platform != "win32" or not exe.is_relative_to(target)
    or not out.is_relative_to(target) or target == out):
    parser.error("Use a fresh ignored native target directory and checked Windows build")
if hashlib.sha256(exe.read_bytes()).hexdigest().lower() != args.sha256.lower():
    parser.error("Unexpected synthetic Rune SHA-256")
out.mkdir(parents=True, exist_ok=False)
profile = out / "profile"
env = {k: os.environ[k] for k in ("SystemRoot", "WINDIR") if k in os.environ}
env["PATH"] = str(Path(env["SystemRoot"]) / "System32")
env.update(RUNE_CPU_FIRST="only", PEAKS_DEMO="1", HOME=str(profile), USERPROFILE=str(profile))
for var in ("APPDATA", "LOCALAPPDATA", "TEMP", "TMP"):
    folder = profile / var.lower()
    folder.mkdir(parents=True, exist_ok=False)
    env[var] = str(folder)

scene = [
    {"t": .12, "key": "current"}, {"t": .42, "key": "live-scenes"},
    {"t": .72, "key": "live-val"}, {"t": 1.15, "key": "demo-recap-step", "wait_s": 3},
    {"t": 1.57, "key": "demo-recap-step", "wait_s": 3},
]
recorded = scene + [{"t": 2.05, "key": "demo-recap-step", "wait_s": 3}]
poster = recorded + [{"t": 2.6, "key": "preview-poster-open", "wait_s": 3}]
caps = [
    ("awaiting", scene, 1.95, ("En attente de l’historique",), ("demo-match-recap",)),
    ("recap", recorded, 3.80 if args.verify_modal_recap else 2.55,
     ("demo-match-recap", "demo-recap-round-21", "ACS 318"), ("preview-poster-art",)),
    ("poster", poster, 9.2, ("preview-poster-art", "peaks-valorant-abyss-win.png", "Simulation :"), ("Action fictive confirmée",)),
]
if args.verify_modal_recap:
    report = recorded + [{"t": 2.95, "key": "demo-recap-full-report", "wait_s": 3}]
    caps.append(("full-report", report, 3.55, ("completed-match-scoreboard",), ("demo-match-recap", "preview-poster-art")))
if args.scoreboard_only:
    caps=[x for x in caps if x[0]=="full-report"]
    if not caps:
        parser.error("--scoreboard-only requires --verify-modal-recap")
for key, steps, moment, included, excluded in caps:
    script = out / f"{key}.events.json"
    tree = out / f"{key}.json"
    png = out / f"{key}.png"
    script.write_text(json.dumps(steps), encoding="utf-8")
    res = subprocess.run(
        [str(exe), "--script", str(script), "--realtime", "--size", "1280x720",
         "--scale", "1", "--prefer", "reduce-motion", "--at", str(moment), "--snap", str(png), "--tree", str(tree)],
        cwd=out, env=env, capture_output=True, timeout=30, creationflags=subprocess.CREATE_NO_WINDOW,
    )
    if res.returncode:
        raise RuntimeError(f"{key} headless render exited {res.returncode}: {res.stderr[-900:]!r}")
    with png.open("rb") as file:
        header = file.read(24)
    assert header[:8] == b"\x89PNG\r\n\x1a\n" and struct.unpack(">2I", header[16:24]) == (1280, 720)
    scene_state = json.loads(tree.read_text(encoding="utf-8-sig"))
    assert scene_state["reduced_motion"] and scene_state["scale"] == 1
    content = json.dumps(scene_state, ensure_ascii=False)
    if args.verify_modal_recap and key == "recap":
        def walk(node):
            yield node
            for child in node.get("children", []):
                yield from walk(child)
        by_key = {node["key"]: node for node in walk(scene_state["accessibility"]) if "key" in node}
        assert by_key["demo-match-recap"]["role"] == "dialog"
        for must in ("ADR 237", "+21 RR", "preview-poster-open", "demo-recap-full-report"):
            assert must in content, (key, must)
        for hidden in ("val-report-scoreboard", "settings"):
            assert hidden not in by_key, (key, hidden)
    for check in included:
        assert check in content, (key, check)
    for check in excluded:
        assert check not in content, (key, check)
    print(f"{key}: 1280x720, frame and accessibility tree verified")

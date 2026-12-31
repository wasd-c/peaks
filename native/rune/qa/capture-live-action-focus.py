"""Synthetic Live action parity; only the isolated Windows debug entrypoint."""
from pathlib import Path
import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

TARGET = (Path(__file__).resolve().parents[1] / "target").resolve()
BASE = [
    {"t": .16, "key": "current", "wait_s": 1.5},
    {"t": .38, "key": "live-scenes", "wait_s": 1.5},
    {"t": .64, "key": "live-val", "wait_s": 1.5},
]
ROSTER = "live-native-roster"
PROFILE_BACK = "player-profile-back"
DETAIL = "live-roster-detail"
FIXTURE_NAMES = ("zephyr#WIND", "solstice#EU", "dusk#EU", "Aurélïne#EUW", "lumen#soft",
                 "nova#ACE", "atlas#EU", "echo#808", "vanta#VENOM", "calm#000")


def tap(t, target):
    return {"t": t, "key": target, "wait_s": 1.5}


def key(t, name):
    return {"t": t, "type": "key", "name": name}


def focus(t, target):
    return {"t": t, "focus_key": target, "wait_s": 1.5}


def plan(mode):
    if mode == "private":
        return BASE + [
            tap(1.10, "live-preview-streamer"),
            {"t": 1.36, "type": "pointer-leave"},
            focus(1.57, "live-disclosure-0"), key(1.72, "Enter"),
        ], [1.50, 2.10], 0
    row = 2 if mode == "keyboard" else 5
    source = f"live-player-profile-{row}"
    disclosure = f"live-disclosure-{row}"
    if mode == "keyboard":
        return BASE + [{"t": .95, "type": "pointer-leave"},
            focus(1.10, source), key(1.26, "Enter"), key(1.87, "Enter"),
            focus(2.24, disclosure), key(2.38, "Enter"), key(2.94, "Enter"),
        ], [1.61, 2.10, 2.68, 3.18], row
    return BASE + [tap(1.17, source), tap(1.87, PROFILE_BACK),
        tap(2.38, disclosure), tap(2.94, disclosure),
    ], [1.61, 2.10, 2.68, 3.18], row


def require(test, message):
    if not test:
        raise ValueError(message)


def walk(node):
    yield node
    for v in node.get("children", ()):
        yield from walk(v)


def one(nodes, tag):
    matches = [n for n in nodes if n.get("key") == tag]
    require(len(matches) == 1, f"expected exactly one {tag}")
    return matches[0]


def verify(frame, mode, step, row):
    require(frame["viewport"] == [1080, 680] and frame["scale"] == 1 and
            frame["reduced_motion"], "incorrect scripted viewport")
    at = tuple(walk(frame["accessibility"]))
    elements = frame["elements"]
    keys = {n.get("key") for n in at}
    wanted_name = FIXTURE_NAMES[row]
    initial_profile = mode != "private" and step == 0
    expanded = (mode == "private" and step == 1) or (mode != "private" and step == 2)

    if mode == "private":
        banned = {name.casefold() for name in FIXTURE_NAMES}
        banned |= {name.split("#", 1)[0].casefold() for name in FIXTURE_NAMES}
        banned |= {"party-1", "party-2"}
        exposed = [
            str(n.get(field, "")).casefold() for n in [*at, *elements]
            for field in ("name", "label", "text", "value", "help", "description")
        ]
        require(not any(item in banned or any(raw in item for raw in banned if "#" in raw)
                        for item in exposed), "private view leaked a raw identity")
        require(not any((k or "").startswith("live-player-profile-") for k in keys),
                "private view still offers a profile action")
        wanted_name = "Joueur 7"
    elif initial_profile:
        require(any(node.get("name") == wanted_name for node in at), "opened the wrong player identity")

    if initial_profile:
        require(ROSTER not in keys and DETAIL not in keys and PROFILE_BACK in keys,
                "profile action opened disclosure or kept the old roster exposed")
        target = PROFILE_BACK
    else:
        require(ROSTER in keys and PROFILE_BACK not in keys, "disclosure opened a profile")
        require((DETAIL in keys) == expanded, "statistics toggle didn't reach the expected state")
        outer = one(at, f"live-row-{row}")
        require(outer.get("role") == "group" and outer.get("name") == wanted_name,
                "nested buttons or wrong anonymous identity")
        chevron = f"live-disclosure-{row}"
        action = one(tuple(walk(outer)), chevron)
        expected = ("Masquer" if expanded else "Afficher") + f" les statistiques de {wanted_name}"
        require(action.get("role") == "button" and action.get("name") == expected
                and {"click", "focus"} <= set(action.get("actions", ())),
                "missing independent, contextually named statistics control")
        if mode != "private":
            identity = one(tuple(walk(outer)), f"live-player-profile-{row}")
            require(identity.get("role") == "button" and identity.get("name") == wanted_name
                    and {"click", "focus"} <= set(identity.get("actions", ())),
                    "name is not independently activatable")
        if expanded:
            content = {n.get("name") for n in walk(one(at, DETAIL))}
            require(any((n or "").startswith(wanted_name + " ·") for n in content),
                    "expanded detailed stats are attached to a different player")
            require("live-adr-detail" in keys and "live-hs-detail" in keys,
                    "compact statistics disappeared after the action split")
        target = chevron if mode == "private" or step != 1 else f"live-player-profile-{row}"

    if mode == "private" and step == 0:
        return {"privacy": "aliases-only", "profile_actions": 0}
    actual = [n for n in elements if n.get("focused") and not n.get("inert")]
    require(len(actual) == 1 and actual[0].get("key") == target and
            actual[0].get("focusVisible") == (mode != "pointer"), f"unexpected focus/modality on {target}")
    require("focused" in one(at, target).get("states", ()), "accessibility and actual focus disagree")
    return {"focus": target, "ring": mode != "pointer", "expanded": expanded}


def run(staged, output, mode):
    events, moments, row = plan(mode)
    with tempfile.TemporaryDirectory(prefix=f"isolated-{mode}-", dir=output) as temp:
        work = Path(temp)
        env = {k: os.environ[k] for k in ("SystemRoot", "WINDIR") if k in os.environ}
        env["PATH"] = str(Path(env["SystemRoot"]) / "System32")
        for k in ("APPDATA", "LOCALAPPDATA", "USERPROFILE", "HOME", "TMP", "TEMP"):
            d = work / k.lower()
            d.mkdir()
            env[k] = str(d)
        env.update(RUNE_CPU_FIRST="only", PEAKS_DEMO="1")
        script = work / "script.json"
        script.write_text(json.dumps(events), encoding="utf-8")
        win = subprocess.run(
            [str(staged), "--script", str(script), "--realtime", "--size", "1080x680", "--scale", "1",
             "--prefer", "reduce-motion", "--at", str(moments[-1]), "--snap", str(work / "frame.png"),
             "--tree", str(work / "tree.json"), "--tree-at", ",".join(map(str, moments))],
            env=env, cwd=work, timeout=16, capture_output=True, text=True, errors="replace",
            creationflags=subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS)
        require(win.returncode == 0, f"{mode}: headless render exited {win.returncode}: {win.stderr[-350:]}")
        evidence = []
        for i in range(len(moments)):
            p = work / f"tree.{i}.json"
            frame = json.loads(p.read_text(encoding="utf-8-sig"))
            try:
                evidence.append(verify(frame, mode, i, row))
            except ValueError as exc:
                active = [(e.get("key"), e.get("focusVisible")) for e in frame["elements"]
                          if e.get("focused") and not e.get("inert")]
                raise ValueError(f"{mode}/{i}: {exc}; focused = {active}") from None
        return evidence


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    exe, out = args.exe.resolve(), args.out.resolve()
    try:
        require(sys.platform == "win32" and exe.is_relative_to(TARGET) and exe.suffix.lower() == ".exe"
                and out.is_relative_to(TARGET) and out != TARGET, "expected isolated Windows test paths")
        expected = args.sha256.lower()
        require(bool(re.fullmatch(r"[a-f0-9]{64}", expected)) and digest(exe) == expected, "wrong debug SHA")
        out.mkdir(parents=True, exist_ok=False)
        cases, failures = {}, {}
        with tempfile.TemporaryDirectory(prefix="stage-", dir=out) as d:
            staged = Path(d) / "peaks-rune.exe"
            shutil.copyfile(exe, staged)
            require(digest(staged) == expected, "binary changed during staging")
            for mode in ("keyboard", "pointer", "private"):
                try:
                    cases[mode] = run(staged, out, mode)
                    print(f"{mode}: {len(cases[mode])} verified", flush=True)
                except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
                    failures[mode] = str(exc)
                    print(str(exc), flush=True)
        result = {"sha256": expected, "synthetic_cases": cases, "failures": failures,
                  "desktop_input": False, "clipboard": False, "live_network": False}
        (out / "verification.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
        require(not failures, "see failed checkpoints in verification.json")
    except (ValueError, OSError) as exc:
        parser.exit(1, f"{exc}\n")


if __name__ == "__main__":
    main()

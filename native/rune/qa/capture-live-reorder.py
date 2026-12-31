"""Headless fixture-only Valorant reorder via actual Rune in-app drag and keys."""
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
START = [{"t": t, "key": k, "wait_s": 1.5} for t, k in
         [(.16, "current"), (.38, "live-scenes"), (.64, "live-val")]]
A = ["zephyr#WIND", "solstice#EU", "dusk#EU", "Aurélïne#EUW", "lumen#soft"]
B = ["nova#ACE", "atlas#EU", "echo#808", "vanta#VENOM", "calm#000"]
P = ["Joueur 7", "Joueur 8", "Joueur 9", "Joueur 1", "Joueur 5"]
Q = ["Joueur 10", "Joueur 11", "Joueur 12", "Joueur 13", "Joueur 14"]
RESET = "live-reorder-reset"
SCOPE = "live-native-roster"


def key(t, value):
    out = {"t": t, "type": "key", "name": value}
    if value == " ":
        out["code"] = "Space"
    return out


def tap(t, target): return {"t": t, "key": target, "wait_s": 1.5}
def focus(t, target): return {"t": t, "focus_key": target, "wait_s": 1.5}
def gesture(t, kind, target): return {"t": t, "type": kind, "key": target, "wait_s": 1.5}


def plan(mode):
    # moment, teams, selected handle, reset, focus, ring, announcement, optional hovered row
    if mode == "drag":
        src = "live-reorder-0"
        dst = "live-row-3"
        opponent = "live-row-7"
        escape_dst = "live-row-1"
        reordered = [*A[1:4], A[0], A[4]]
        return START + [
            gesture(1.11, "down", src), gesture(1.26, "move", dst),
            gesture(1.67, "up", dst),
            gesture(2.04, "down", src), gesture(2.22, "move", opponent),
            gesture(2.57, "up", opponent),
            gesture(2.89, "down", src), gesture(3.07, "move", escape_dst),
            key(3.40, "Escape"), gesture(3.58, "up", escape_dst),
            tap(3.85, RESET),
        ], [
            (1.48, A, B, None, False, None, None, None, dst),
            (1.85, reordered, B, None, True, src, False, "position 4 sur 5"),
            (2.43, reordered, B, None, True, None, None, None),
            (2.73, reordered, B, None, True, None, None, None),
            (3.29, reordered, B, None, True, None, None, None, escape_dst),
            (3.72, reordered, B, None, True, None, None, "Déplacement annulé"),
            (4.02, A, B, None, False, SCOPE, False, "Ordre proposé rétabli"),
        ]
    if mode == "private-drag":
        src = "live-reorder-5"
        dst = "live-row-9"
        return START + [tap(1.05, "live-preview-streamer"),
            gesture(1.52, "down", src), gesture(1.73, "move", dst),
            gesture(2.12, "up", dst)], [
            (1.95, P, Q, None, False, None, None, None, dst),
            (2.32, P, [*Q[1:], Q[0]], None, True, src, False, "position 5 sur 5"),
        ]
    if mode == "keyboard":
        handle = "live-reorder-0"
        return START + [
            {"t": .9, "type": "pointer-leave"}, focus(1.0, handle),
            key(1.18, "Enter"), key(1.44, "Down"), key(1.58, "Home"), key(1.70, "End"), key(1.96, "Escape"),
            key(2.22, " "), key(2.48, "Down"), key(2.74, "Enter"),
            focus(2.98, RESET), key(3.12, "Enter"),
        ], [
            (1.25, A, B, 0, False, handle, True, "sélectionné à la position 1"),
            (1.51, [A[1],A[0],*A[2:]], B, 0, True, handle, True, "position 2 sur 5"),
            (1.65, A, B, 0, False, handle, True, "position 1 sur 5"),
            (1.77, [*A[1:],A[0]], B, 0, True, handle, True, "position 5 sur 5"),
            (2.03, A, B, None, False, handle, True, "Déplacement annulé"),
            (2.29, A, B, 0, False, handle, True, "sélectionné à la position 1"),
            (2.81, [A[1],A[0],*A[2:]], B, None, True, handle, True, "placé à la position 2"),
            (3.19, A, B, None, False, SCOPE, True, "Ordre proposé rétabli"),
        ]
    if mode == "pointer":
        # Rune's synthetic tap releases after 80 ms. Samples must observe
        # the completed click, not a held button's pre-activation state.
        handle = "live-reorder-5"
        profile = "live-player-profile-5"
        return START + [tap(1.18, handle), key(1.44, "Down"), tap(1.70, handle),
                        tap(2.06, profile), tap(2.53, "player-profile-back"), tap(3.00, RESET)], [
            (1.33, A, B, 5, False, handle, False, "sélectionné à la position 1"),
            (1.51, A, [B[1],B[0],*B[2:]], 5, True, handle, True, "position 2 sur 5"),
            (1.84, A, [B[1],B[0],*B[2:]], None, True, handle, False, "placé à la position 2"),
            (2.27, None, None, None, False, "player-profile-back", False, None),
            (2.72, A, [B[1],B[0],*B[2:]], None, True, profile, False, None),
            (3.15, A, B, None, False, SCOPE, False, "Ordre proposé rétabli"),
        ]
    handle = "live-reorder-0"
    return START + [
        tap(1.08, "live-preview-streamer"), tap(1.54, handle), key(1.82, "End"),
        tap(2.17, "live-scenes"), tap(2.44, "live-lol"),
        tap(2.87, "live-scenes"), tap(3.15, "live-val"),
    ], [
        (1.70, P, Q, 0, False, handle, False, "sélectionné à la position 1"),
        (1.90, [*P[1:],P[0]], Q, 0, True, handle, True, "position 5 sur 5"),
        (2.78, None, None, None, False, None, None, None),
        (3.56, P, Q, None, False, None, None, None),
    ]


def require(ok, message):
    if not ok:
        raise ValueError(message)


def walk(node):
    yield node
    for v in node.get("children", ()):
        yield from walk(v)


def one(nodes, tag):
    matches = [n for n in nodes if n.get("key") == tag]
    require(len(matches) == 1, f"missing or duplicate {tag}")
    return matches[0]


def verify(frame, mode, checkpoint):
    _, allies, opponents, selected, reset, target, ring, announced, *hover = checkpoint
    hover_row = next(iter(hover), None)
    require(frame["viewport"] == [1080, 680] and frame["scale"] == 1, "wrong playback viewport")
    at = tuple(walk(frame["accessibility"]))
    elements = frame["elements"]
    marks = [n for n in elements if n.get("key") == "live-reorder-drop-indicator"]
    require(len(marks) == bool(hover_row), f"wrong visible drop indicator for {hover_row}")
    require(not any(n.get("key") == "live-reorder-drop-indicator" for n in at),
            "decorative drag indicator exposed a redundant AT node")
    if hover_row:
        y = one(elements, hover_row)["rect"][1]
        rect = marks[0]["rect"]
        require(rect[2] > 200 and rect[3] == 1 and abs(rect[1] + 1 - y) < .5,
                f"drop indicator not attached to {hover_row}")
    handles = [n for n in at if re.fullmatch(r"live-reorder-\d+", n.get("key") or "")]
    require((any(n.get("key")==RESET for n in at))==reset, "wrong reset availability")
    if allies is None:
        require(not handles, "exposed underlying order controls outside the Valorant roster")
        if target == "player-profile-back":
            node = one(at, target)
            require(any(n.get("name") == B[0] for n in at), "moving the row opened a different player's profile")
            require("focused" in node.get("states", ()), "focus did not enter the moved player's profile")
            active = [e for e in elements if e.get("focused") and not e.get("inert")]
            require(len(active) == 1 and active[0].get("key") == target
                    and active[0].get("focusVisible") == ring, "pointer focus changed on profile entry")
            require(not any(n.get("key")==SCOPE for n in at), "previous roster is exposed in the profile")
            return {"profile": "moved fixture identity", "focus": target, "ring": ring}
        return {"unsupported_scene_no_action": True}
    require(len(handles)==10, f"wrong handle count: {len(handles)}")
    for team, roster in enumerate((allies, opponents)):
        nodes=list(walk(one(at,f"live-team-{team}")))
        rows=[n for n in nodes if re.fullmatch(r"live-row-\d+", n.get("key") or "")]
        require([n.get("name") for n in rows] == roster, f"team {team} order or identity mismatch")
        for i, row in enumerate(rows,1):
            h=[n for n in walk(row) if re.fullmatch(r"live-reorder-\d+", n.get("key") or "")]
            require(len(h)==1 and h[0].get("role")=="button" and
                    h[0].get("name")==f"Réordonner {row['name']}, position {i} sur 5"
                    and {"click","focus"} <= set(h[0].get("actions", ())), "inaccessible reorder handle")
    picked=[n.get("key") for n in handles if "checked" in n.get("states", ())]
    require(picked == ([] if selected is None else [f"live-reorder-{selected}"]),
            f"wrong selected handle: {picked}")
    require(not any(n.get("key") == "player-profile-back" for n in at), "reorder opened player profile")
    if mode.startswith("private"):
        raw={n.casefold() for n in A+B}
        raw |= {n.split("#")[0].casefold() for n in A+B}
        private_tags={"party-1","party-2"}
        exposed=[str(n.get(k,"")).casefold() for n in [*at,*elements]
                 for k in ("name","label","text","description","value","help")]
        require(not any(p in raw or any(x in p for x in raw | private_tags if "#" in x or x.startswith("party-"))
                        for p in exposed), "private reordered roster exposed a raw identity")
        require(not any((n.get("key") or "").startswith("live-player-profile-") for n in at),
                "private reordered roster exposed profile action")
    if target:
        focus_nodes=[n for n in elements if n.get("focused") and not n.get("inert")]
        require(len(focus_nodes)==1 and focus_nodes[0].get("key")==target
                and focus_nodes[0].get("focusVisible")==ring,
                f"focus lost during reorder; got {[(n.get('key'),n.get('focusVisible')) for n in focus_nodes]}")
        require("focused" in one(at,target).get("states",()), "AT lost reorder focus")
    if announced:
        polite=[str(n.get("name", "")).replace("\u200b","") for n in at
                if n.get("role")=="status" and "live-polite" in n.get("states",())]
        require(any(announced in value for value in polite), f"missing polite reorder announcement: {announced}")
    return {"selected": selected, "reset": reset, "focus": target, "ring": ring,
            "announced": announced, "hovered_row": hover_row}


def sha(path):
    with path.open("rb") as f: return hashlib.file_digest(f,"sha256").hexdigest()


def run(staged, output, mode):
    events, checkpoints = plan(mode)
    moments=[str(p[0]) for p in checkpoints]
    with tempfile.TemporaryDirectory(prefix=f"isolated-{mode}-",dir=output) as temp:
        work=Path(temp)
        env={k:os.environ[k] for k in ("SystemRoot","WINDIR") if k in os.environ}
        env["PATH"]=str(Path(env["SystemRoot"])/"System32")
        for k in ("APPDATA","LOCALAPPDATA","USERPROFILE","HOME","TMP","TEMP"):
            r=work/k.lower()
            r.mkdir()
            env[k]=str(r)
        env.update(RUNE_CPU_FIRST="only",PEAKS_DEMO="1")
        script=work/"script.json"
        script.write_text(json.dumps(events),encoding="utf-8")
        sample_hover = mode in ("drag", "private-drag")
        snap_time = moments[0] if sample_hover else moments[-1]
        cli=subprocess.run([str(staged),"--script",str(script),"--realtime","--size","1080x680",
            "--scale","1","--prefer","reduce-motion","--at",snap_time,"--snap",str(work/"frame.png"),
            "--tree",str(work/"tree.json"),"--tree-at",",".join(moments)],
            env=env,cwd=work,timeout=16,capture_output=True,text=True,errors="replace",
            creationflags=subprocess.CREATE_NO_WINDOW|subprocess.BELOW_NORMAL_PRIORITY_CLASS)
        require(cli.returncode==0, f"{mode}: headless render exited {cli.returncode}: {cli.stderr[-500:]}")
        cases=[]
        for i,expected in enumerate(checkpoints):
            p=work/f"tree.{i}.json"
            frame=json.loads(p.read_text(encoding="utf-8-sig"))
            try:
                cases.append(verify(frame,mode,expected))
            except ValueError as exc:
                diagnostic=output/f"failed-{mode}-{i}.json"
                shutil.copyfile(p,diagnostic)
                raise ValueError(f"{mode}/{i}: {exc}") from None
        if sample_hover:
            artifact = output / f"{mode}-hover.png"
            shutil.copyfile(work / "frame.png", artifact)
            cases[0]["hover_png_sha256"] = sha(artifact)
        return cases


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe",required=True,type=Path)
    parser.add_argument("--sha256",required=True)
    parser.add_argument("--out",required=True,type=Path)
    parser.add_argument("--drag-only", action="store_true")
    args=parser.parse_args()
    exe,out=args.exe.resolve(),args.out.resolve()
    try:
        require(sys.platform=="win32" and exe.is_relative_to(TARGET) and exe.suffix.lower()==".exe"
                and out.is_relative_to(TARGET) and out!=TARGET,"expected Windows isolated test paths")
        expected=args.sha256.lower()
        require(bool(re.fullmatch(r"[a-f0-9]{64}",expected)) and sha(exe)==expected,"wrong preview SHA")
        out.mkdir(parents=True,exist_ok=False)
        cases,failures={},{}
        with tempfile.TemporaryDirectory(prefix="stage-",dir=out) as d:
            staged=Path(d)/"peaks-rune.exe"
            shutil.copyfile(exe,staged)
            require(sha(staged)==expected,"staged executable differs")
            modes = ("drag", "private-drag") if args.drag_only else ("keyboard", "pointer", "private", "drag", "private-drag")
            for mode in modes:
                try:
                    cases[mode]=run(staged,out,mode)
                    print(f"{mode}: {len(cases[mode])} verified",flush=True)
                except (ValueError,KeyError,OSError,subprocess.TimeoutExpired) as exc:
                    failures[mode]=str(exc)
                    print(str(exc),flush=True)
        proof={"sha256":expected,"cases":cases,"failures":failures,"synthetic":True,
               "desktop_input": False, "clipboard": False, "os_drag_handoff_tested": False,
               "rune_internal_drag_verified": "drag" in cases and "private-drag" in cases}
        (out/"verification.json").write_text(json.dumps(proof,indent=2),encoding="utf-8")
        require(not failures,"see reorder checkpoint differences in verification.json")
    except (ValueError,OSError) as exc:
        parser.exit(1,f"{exc}\n")


if __name__=="__main__":
    main()

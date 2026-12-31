#!/usr/bin/env python3
"""Verify the synthetic Abyss recap with/without a timeline and compare Electron #20."""

import argparse
import importlib.util
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

from PIL import Image, ImageStat

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("account_qa", HERE / "capture-account-pairs.py")
qa = importlib.util.module_from_spec(spec)
spec.loader.exec_module(qa)

REF = "20-recap.png"
WIDTH, HEIGHT = (1280,720)
LIVE = [
    {"t":0.12,"key":"current","wait_s":3},
    {"t":0.42,"key":"live-scenes","wait_s":3},
    {"t":0.72,"key":"live-val","wait_s":3},
]
AWAITING = LIVE + [
    {"t":1.15,"key":"demo-recap-step","wait_s":3},
    {"t":1.57,"key":"demo-recap-step","wait_s":3},
]
RECORDED = AWAITING + [{"t":2.05,"key":"demo-recap-step","wait_s":3},
                      {"t":2.90,"type":"pointer-leave"}]
OPEN = RECORDED + [{"t":3.10,"key":"demo-recap-full-report","wait_s":3}]
CLOSE = RECORDED + [{"t":3.10,"key":"demo-recap-dismiss","wait_s":3}]
CASES = (
    ("20-recap", True, RECORDED, 4.00),
    ("recap-with-timeline", False, RECORDED, 4.00),
    ("recap-awaiting", True, AWAITING, 1.95),
    ("recap-open-report", True, OPEN, 3.90),
    ("recap-dismiss", True, CLOSE, 3.90),
)


def capture(exe, home, staged, case, summary, actions, moment):
    script = staged / (case+"-script.json")
    png = staged / (case+".png")
    tree = staged / (case+".json")
    qa.write_json(script,actions)
    env = {k: os.environ[k] for k in ("SystemRoot","WINDIR") if k in os.environ}
    env["PATH"] = str(Path(env["SystemRoot"])/"System32")
    for key in ("APPDATA","LOCALAPPDATA","USERPROFILE","HOME","TEMP","TMP"):
        path = home / key.lower()
        path.mkdir()
        env[key] = str(path)
    env.update(RUNE_CPU_FIRST="only",PEAKS_DEMO="1")
    args = [str(exe),"--script",str(script),"--realtime","--size","1280x720","--scale","1",
            "--prefer","reduce-motion","--at",str(moment),"--snap",str(png),"--tree",str(tree)]
    if summary:
        args.insert(1, "--peaks-preview-recap-summary")
    result = subprocess.run(args,cwd=home,env=env,creationflags=subprocess.CREATE_NO_WINDOW,
                            timeout=30,text=True,encoding="utf-8",errors="replace",capture_output=True)
    qa.require(result.returncode == 0 and png.is_file() and tree.is_file(),
               f"{case}: no valid headless result (exit {result.returncode}): {result.stderr[-600:]}")
    with Image.open(png,formats=["PNG"]) as frame:
        qa.require(frame.size == (WIDTH,HEIGHT), "mismatched PNG geometry")
    return qa.read_json(tree), png


def nodes_for(elements, key):
    return [entry for entry in elements if entry.get("key")==key]


def wanted(elements, key):
    hits = nodes_for(elements,key)
    qa.require(len(hits)==1,f"expected exactly one {key}, found {len(hits)}")
    return hits[0]


def validate(view, png, case):
    qa.require(tuple(view["viewport"]) == (WIDTH,HEIGHT) and view["scale"]==1 and
               view["reduced_motion"] and view["dark_system"] and not view["animating"],
               "wrong dimensions or visual prefs, or capture has not settled")
    tree = list(qa.walk(view["accessibility"]))
    elements = view["elements"]
    if case == "recap-awaiting":
        qa.require(not nodes_for(tree,"demo-match-recap"),"reported before mock history received")
        status = "En attente de l’historique de la partie"
        qa.require(status in {n.get("name") for n in tree} or
                   status in {str(n.get("text","")).replace("'","’") for n in elements},
                   "did not show the awaiting-history state")
        qa.require(wanted(tree,"demo-recap-step").get("name")=="Recevoir le résultat fictif",
                   "did not expose the recording transition")
        return {}
    if case in {"recap-open-report","recap-dismiss"}:
        qa.require(not nodes_for(tree,"demo-match-recap"),"recap did not close")
        qa.require(any(n.get("key") in {"completed-match-scoreboard","val-report-scoreboard"} for n in tree+elements),
                   "closing the recap did not reveal the underlying report")
        qa.require(not nodes_for(tree,"preview-poster-art"),"closing the recap opened the poster instead")
        return {}
    modal = wanted(tree,"demo-match-recap")
    qa.require(modal["role"]=="dialog", "recap must expose a dialog")
    for key in ("settings","val-report-scoreboard","completed-match-scoreboard"):
        qa.require(not nodes_for(tree,key),"underlying report remained available to the modal's focus tree")
    descendants = list(qa.walk(modal))
    for value in ("Abyss · Compétition", "34:12", "K/D/A 24 / 13 / 6",
                  "ACS 318","ADR 237","HS% 31%","+21 RR","Ascendant 2"):
        qa.require(value in {n.get("name") for n in descendants}, f"missing exact fixture value {value}")
    qa.require(wanted(descendants,"demo-recap-score").get("name")=="13 : 8", "incorrect final score")
    wanted(descendants,"preview-poster-open")
    wanted(descendants,"demo-recap-full-report")
    wanted(descendants,"demo-recap-dismiss")
    rounds = [n for n in elements if n.get("key","").startswith("demo-recap-round-")]
    if case == "recap-with-timeline":
        qa.require(len(rounds)==21,"default timeline lost its 21 source rounds")
        lost = [int(item["key"].removeprefix("demo-recap-round-")) for item in rounds
                if "Défaite" in item.get("label","")]
        qa.require(lost==[2,5,6,9,12,15,17,19], "default timeline's outcome sequence differs")
        qa.require(not nodes_for(descendants,"demo-recap-timeline-unavailable"),
                   "default timeline unexpectedly flagged unavailable")
        return {"timeline_count":len(rounds),"round_losses":lost}
    status = wanted(descendants,"demo-recap-timeline-unavailable")
    qa.require(status.get("name")=="Chronologie des manches indisponible","wrong unavailable-status copy")
    qa.require(not rounds and not nodes_for(descendants,"demo-recap-timeline-pending"),
               "summary fabricated rounds or showed pending when no timeline was available")
    bounds = modal["bounds"]
    x,y,w,h = bounds
    edges = (x,y,x+w,y+h)
    qa.require(all(abs(a-b)<=3 for a,b in zip(edges,(136,123,1144,597))),
               f"modal edges differ from reference: {edges}")
    with Image.open(png,formats=["PNG"]) as frame:
        art = frame.convert("RGB").crop((610,160,1030,390))
        qa.require(max(ImageStat.Stat(art).stddev)>21,"map/agent artwork not painted")
    return {"timeline_count":0,"modal_bounds":bounds}


def verify(exe, expected, out):
    manifest = qa.read_json(qa.REFERENCES/"manifest.json")
    qa.require((manifest["data"],manifest["network"],manifest["motion"])==("synthetic","off","reduced"),
               "unexpected reference provenance")
    ref = next(x for x in manifest["frames"] if x["file"]==REF)
    qa.require((ref["locale"],ref["streamer"],ref["width"],ref["height"])==("fr",False,WIDTH,HEIGHT)
               and qa.sha(qa.REFERENCES/REF)==ref["sha256"],"unexpected reference state/SHA")
    staged = out/"captures"
    staged.mkdir()
    outcomes = []
    with tempfile.TemporaryDirectory(prefix="isolated-",dir=out) as d:
        path = Path(d)
        binary = path/"peaks-rune.exe"
        shutil.copyfile(exe,binary)
        qa.require(qa.sha(binary)==expected,"executable modified during staging")
        for case, summary, actions, moment in CASES:
            home = path/case
            home.mkdir()
            view,image = capture(binary,home,staged,case,summary,actions,moment)
            outcomes.append({"case":case,"rune_sha256":qa.sha(image),**validate(view,image,case)})
            print(f"{case}: verified",flush=True)
    pair = out/"20-pair.json"
    qa.write_json(pair,[{"id":"20-recap","electron":REF,"rune":REF,"width":WIDTH,"height":HEIGHT,
        "locale":"fr","scale":1,"state":"Synthetic Abyss result 13–8; 34:12; +21 RR; unavailable timeline"}])
    outcome = subprocess.run([sys.executable,"-B",str(HERE/"compare_pairs.py"),"--manifest",str(pair),
        "--electron",str(qa.REFERENCES),"--rune",str(staged),"--out",str(out/"comparison")],check=False)
    qa.require(outcome.returncode in (0,1),f"invalid pixel comparison (exit {outcome.returncode})")
    result = qa.read_json(out/"comparison/report.json")["results"]
    qa.require(len(result)==1 and result[0]["status"] in {"different","exact"},"comparison missing or invalid")
    qa.write_json(out/"verification.json",{"reference":ref,"exe_sha256":expected,"cases":outcomes,"comparison":result[0]})
    print(f"Recap pixel delta > 8: {result[0]['above_threshold_pct']}%")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe",required=True,type=Path)
    parser.add_argument("--sha256",required=True)
    parser.add_argument("--out",required=True,type=Path)
    args = parser.parse_args()
    exe,out = args.exe.resolve(),args.out.resolve()
    try:
        qa.require(sys.platform=="win32","the recipe expects native Windows")
        qa.require(exe.is_relative_to(qa.TARGET) and exe.suffix.lower()==".exe",
                   "only a worktree Peaks Rune executable may run")
        qa.require(out!=qa.TARGET and out.is_relative_to(qa.TARGET),"choose a new output below native/rune/target")
        expected = args.sha256.lower()
        qa.require(re.fullmatch(r"[a-f0-9]{64}",expected) and qa.sha(exe)==expected,"unexpected executable SHA-256")
        out.mkdir(parents=True,exist_ok=False)
        verify(exe,expected,out)
    except (ValueError, KeyError, OSError, StopIteration, subprocess.TimeoutExpired) as exc:
        print(f"Recap verification failed: {exc}",file=sys.stderr)
        return 2
    return 0


if __name__=="__main__":
    sys.exit(main())

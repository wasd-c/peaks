#!/usr/bin/env python3
"""Verify the paired VALORANT fixture in normal and streamer modes on headless Rune."""

import argparse
import importlib.util
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("account_qa", HERE / "capture-account-pairs.py")
qa = importlib.util.module_from_spec(spec)
spec.loader.exec_module(qa)

ROWS = [
    ("zephyr#WIND",7,"14 / 11 / 3",259,165,19,None),
    ("solstice#EU",8,"12 / 11 / 5",275,176,19,None),
    ("dusk#EU",9,"11 / 9 / 11",224,145,22,1),
    (qa.FIRST,1,"18 / 8 / 5",315,190,35,1),
    ("lumen#soft",5,"6 / 9 / 12",146,96,12,None),
    ("nova#ACE",10,"16 / 12 / 3",290,185,35,2),
    ("atlas#EU",11,"10 / 11 / 10",211,141,18,None),
    ("echo#808",12,"8 / 12 / 6",180,116,19,None),
    ("vanta#VENOM",13,"11 / 12 / 8",222,151,7,None),
    ("calm#000",14,"3 / 14 / 2",64,40,5,2),
]
BASE = [
    {"t":0.16,"key":"current","wait_s":1.5},
    {"t":0.38,"key":"live-scenes","wait_s":1.5},
    {"t":0.64,"key":"live-val","wait_s":1.5},
]
STREAM = [{"t":1.10,"key":"live-preview-streamer","wait_s":1.5}]
OPEN = [{"t":1.63,"key":"live-disclosure-3","wait_s":1.5}, {"t":1.82,"type":"pointer-leave"}]
LEAVE = [{"t":1.45,"type":"pointer-leave"}]
CASES = (
    ("17-live", (1080,680), False, False, False, False, BASE+LEAVE),
    ("18-streamer", (1280,720), True, True, False, False, BASE+STREAM+LEAVE),
    ("17-live-disclosure", (1080,680), False, False, False, True, BASE+OPEN),
    ("18-private-disclosure", (1280,720), True, True, False, True, BASE+STREAM+OPEN),
    ("18-streamer-wide", (1500,720), True, True, True, False, BASE+STREAM+LEAVE),
)


def validate(tree, dims, private, adr_shown, hs_shown, expanded, legacy_rows=None):
    qa.require(tuple(tree["viewport"]) == dims and tree["scale"] == 1, "wrong viewport/DPI")
    qa.require(tree["dark_system"] and tree["reduced_motion"] and not tree["animating"],
               "capture not settled in the reference dark/reduced-motion state")
    root = tree["accessibility"]
    all_nodes = list(qa.walk(root))
    all_names = {n.get("name") for n in all_nodes}
    for terms in ("Abyss","Compétition","18:42","Parties récentes"):
        qa.require(terms in all_names, f"missing match marker {terms}")
    qa.require(("ADR" in all_names) == adr_shown, "ADR is not at the reference container breakpoint")
    qa.require(("HS%" in all_names) == hs_shown, "HS% is not at the reference container breakpoint")
    rows = [n for n in all_nodes if re.fullmatch(r"live-row-\d+", n.get("key") or "")]
    qa.require(len(rows) == len(ROWS), "incorrect scoreboard row count")
    observed = []
    for i, (n, expected) in enumerate(zip(rows, ROWS)):
        real, alias, kda, acs, adr, hs, party = expected
        label = f"Joueur {alias}" if private else real
        qa.require(n.get("key") == f"live-row-{i}" and n.get("name") == label,
                   f"wrong source or display order for roster row {i}")
        row = list(qa.walk(n))
        cells = {el.get("name") for el in row if el.get("role") == "label"}
        qa.require({kda,str(acs)} <= cells, f"missing K/D/A or ACS at row {i}")
        if adr_shown:
            qa.require(str(adr) in cells, f"missing inline ADR at row {i}")
        else:
            qa.require(str(adr) == str(acs) or str(adr) not in cells,
                       f"compact row still shows ADR at row {i}")
        qa.require((f"{hs}%" in cells) == hs_shown, f"wrong inline HS visibility at row {i}")
        badges = [el.get("name") for el in row if el.get("key") == "live-party"]
        qa.require(badges == ([f"Groupe {party}"] if party is not None else []),
                   f"wrong anonymous party marker at row {i}: {badges}")
        x,y,w,h = n["bounds"]
        qa.require(x >= 0 and y >= 0 and x+w <= dims[0] and y+h <= dims[1],
                   f"roster row {i} out of viewport")
        observed.append({"bounds":n["bounds"],"party":party,"alias":alias})
    elements = tree["elements"]
    for entry, name, wanted in (("live-adr-detail","ADR 190",expanded and not adr_shown),
                                ("live-hs-detail","HS% 35%",expanded and not hs_shown)):
        actual = [n.get("text") for n in elements if n.get("key") == entry]
        qa.require(actual == ([name] if wanted else []), f"hidden stat not restored in disclosure: {entry}")
    direct = [n for n in all_nodes if n.get("key","").startswith("live-player-profile-")]
    disclosure = [n for n in all_nodes if n.get("key","").startswith("live-disclosure-")]
    legacy = [n for n in all_nodes if n.get("key") == "live-open-player"]
    if legacy_rows is not None:
        qa.require(bool(disclosure) != legacy_rows, "wrong generation of Live actions")
    if disclosure:
        qa.require(len(disclosure) == 10 and all(n.get("role") == "button" for n in disclosure),
                   "each row must expose one separately actionable statistics toggle")
        qa.require(not legacy and len(direct) == (0 if private else 10),
                   "wrong visibility of the direct player profile action")
        qa.require([n.get("name") for n in direct] == ([] if private else [row[0] for row in ROWS]),
                   "direct profile action names must follow the fixture roster")
        qa.require(all(n.get("role") == "group" for n in rows),
                   "row must not nest clickable targets inside another button")
    else:
        qa.require(not direct and len(legacy) == (1 if expanded and not private else 0),
                   "older native disclosure not preserving the expected privacy action")
    if private:
        forbidden = [real for real,*rest in ROWS]+[qa.SECOND,qa.THIRD,"quietly#EUW","nori#000"]
        banned_values = {value.casefold() for value in forbidden} | {"party-1","party-2"}
        banned_names = {value.split("#",1)[0].casefold() for value in forbidden if value != qa.SECOND}
        exposed = [
            str(n.get(field,"")).casefold()
            for n in (all_nodes + elements) for field in ("name","label","text","value","help","description")
        ]
        qa.require(not any(any(rel in field for rel in banned_values) or field in banned_names for field in exposed),
                   "streamer leaked a raw identity or party ID")
    return {"size":dims,"streamer":private,"adr_shown":adr_shown,"hs_shown":hs_shown,
            "expanded":expanded,"rows":observed}


def verify(exe, expected, out, legacy_rows=False):
    manifest = qa.read_json(qa.REFERENCES / "manifest.json")
    qa.require((manifest["data"],manifest["network"],manifest["motion"]) == ("synthetic","off","reduced"),
               "unexpected reference provenance")
    for filename,dims,private,*rest in CASES[:2]:
        ref = next(fr for fr in manifest["frames"] if fr["file"] == f"{filename}.png")
        qa.require((ref["width"],ref["height"],ref["locale"],ref["streamer"]) == (*dims,"fr",private)
                   and qa.sha(qa.REFERENCES / ref["file"]) == ref["sha256"],
                   "unexpected reference state/SHA")
    staged = out / "captures"
    staged.mkdir()
    outcomes = []
    with tempfile.TemporaryDirectory(prefix="isolated-",dir=out) as d:
        path = Path(d)
        binary = path / "peaks-rune.exe"
        shutil.copyfile(exe,binary)
        qa.require(qa.sha(binary) == expected, "executable modified during staging")
        for filename,dims,private,adr,hs,expanded,actions in CASES:
            home = path / filename
            home.mkdir()
            if legacy_rows:
                actions = [{**a, "key": "live-row-3"} if a.get("key") == "live-disclosure-3" else a
                           for a in actions]
            view,image = qa.capture(binary,home,staged,filename+".png",actions,dims,at=2.35)
            result = validate(view,dims,private,adr,hs,expanded,legacy_rows)
            outcomes.append({"case":filename,"image_sha256":qa.sha(image),**result})
            print(f"{filename}: verified",flush=True)
    pair = out / "live-pairs.json"
    qa.write_json(pair,[{"id":name,"electron":name+".png","rune":name+".png","width":d[0],"height":d[1],
        "locale":"fr","scale":1,"state":f"VALORANT Abyss at 18:42, 10 fixture players, streamer={private}"}
        for name,d,private,*_ in CASES[:2]])
    outcome = subprocess.run([sys.executable,"-B",str(HERE/"compare_pairs.py"),"--manifest",str(pair),
        "--electron",str(qa.REFERENCES),"--rune",str(staged),"--out",str(out/"comparison")],check=False)
    qa.require(outcome.returncode in (0,1),f"invalid pixel comparison (exit {outcome.returncode})")
    result = qa.read_json(out/"comparison/report.json")["results"]
    qa.require(len(result) == 2 and all(r["status"] in {"different","exact"} for r in result),
               "comparisons missing or invalid")
    qa.write_json(out/"verification.json",{"exe_sha256":expected,"cases":outcomes,"comparison":result})
    for item in result:
        print(f"{item['id']} pixel delta > 8: {item['above_threshold_pct']}%")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe",type=Path)
    parser.add_argument("sha256")
    parser.add_argument("--out",type=Path)
    parser.add_argument("--legacy-rows", action="store_true", help="Capture an older single-action Live build")
    args = parser.parse_args()
    exe = args.exe.resolve()
    try:
        qa.require(sys.platform=="win32","the recipe expects native Windows")
        qa.require(exe.is_relative_to(qa.TARGET) and exe.suffix.lower()==".exe",
                   "only a worktree Peaks Rune executable may run")
        expected = args.sha256.lower()
        qa.require(re.fullmatch(r"[a-f0-9]{64}",expected) and qa.sha(exe)==expected,"unexpected executable SHA-256")
        if args.out:
            out = args.out.resolve()
            qa.require(out!=qa.TARGET and out.is_relative_to(qa.TARGET),"choose a new output below native/rune/target")
            out.mkdir(parents=True,exist_ok=False)
        else:
            out = Path(tempfile.mkdtemp(prefix="rune-streamer18-",dir=qa.TARGET))
        print(f"Capture output: {out.name}",flush=True)
        verify(exe,expected,out,args.legacy_rows)
    except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
        print(f"Live parity failed: {exc}",file=sys.stderr)
        return 2
    return 0


if __name__=="__main__":
    sys.exit(main())

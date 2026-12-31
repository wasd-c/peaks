#!/usr/bin/env python3
"""Verify the synthetic TFT profile and compare 13-tft.png at 1280×720 on Windows."""

import argparse
import importlib.util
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

REF_NAME = "13-tft.png"
DIMS = (1280, 720)
BASE = [
    {"t":0.18,"key":"account-a","wait_s":1.5},
    {"t":0.56,"key":"open-tft-profile","wait_s":1.5},
    {"t":0.80,"type":"pointer-leave"},
]
DETAIL = {"t":1.04,"key":"tft-recent-1","wait_s":1.5}
CASES = {
    "13-tft": [],
    "13-details-scrolled": [{"t":0.95,"type":"scroll","key":"tft-profile-scroll","dy":-610,"dur":0.30}],
    "13-recent-first-detail": [DETAIL],
    "13-recent-return": [DETAIL, {"t":1.60,"key":"tft-back","wait_s":1.5}],
}


def required_node(data, key):
    hits = [n for n in data if n.get("key") == key]
    qa.require(len(hits) == 1, f"expected one {key}, found {len(hits)}")
    return hits[0]


def validate(view, image, case):
    dimensions = tuple(view["viewport"])
    qa.require(dimensions == DIMS and view["scale"] == 1, "wrong viewport/DPI")
    qa.require(view["dark_system"] and view["reduced_motion"] and not view["animating"],
               "capture is not a settled reduced-motion frame on the dark surface")
    a11y = list(qa.walk(view["accessibility"]))
    elements = view["elements"]
    text = {n.get("text") for n in elements if isinstance(n.get("text"), str)}
    name = {n.get("name") for n in a11y}
    qa.require(required_node(a11y, "sidebar-current-account").get("name") == qa.FIRST,
               "profile belongs to another account")
    if case == "13-recent-first-detail":
        required_node(a11y, "tft-back")
        qa.require(not any(n.get("key") == "tft-recent-hero" for n in elements),
                   "recent placement did not open fixture detail")
        qa.require("Sentinelle" in text, "first match board missing its leading unit")
        qa.require(any("33:30" in v for v in text), "wrong recent match opened")
        return {}
    if case == "13-details-scrolled":
        for value in ("3,33","66,67 %","33,33 %","33:30","32:00","30:30"):
            qa.require(any(value in v for v in text), f"missing lower-profile data: {value}")
        qa.require(required_node(elements, "tft-profile-scroll")["rect"][1] >
                   required_node(elements, "tft-recent-hero")["rect"][1], "the script did not scroll the profile")
        return {}
    if case == "13-recent-return":
        required_node(a11y, "tft-recent-1")
        qa.require(not any(n.get("key") == "tft-back" for n in elements),
                   "unable to return to the same recent-results entry")
        return {}

    selected = required_node(a11y, "profile-game-tft")
    qa.require("checked" in selected.get("states", []), "wrong active profile game")
    for copy in ("Dernières parties · Tous les modes", "Émeraude II", "31 LP", "Évolution du classement",
                 "+66 LP · Gagnés", "−21 LP · Perdus"):
        qa.require(copy in name or copy in text, f"missing fixture projection: {copy}")
    for i, placement in enumerate((1,3,6), start=1):
        recent = required_node(a11y, f"tft-recent-{i}")
        qa.require(recent.get("name", "").startswith(f"#{placement} ·"), f"wrong recent placing: {placement}")
    qa.require(required_node(a11y, "tft-current-streak").get("name") == "Série actuelle · 2",
               "wrong fixture streak")
    chart = required_node(a11y, "tft-rank-lp-series")
    qa.require(chart.get("role") == "image" and chart.get("name") == "Évolution du classement · -21 LP, +33 LP, +33 LP",
               "wrong chart chronology or points")
    hero = required_node(elements, "tft-recent-hero")["rect"]
    progress = required_node(elements, "tft-rank-progression")["rect"]
    qa.require(all(abs(a-b) <= 2 for a,b in zip(hero, (273,169,960,361))),
               f"hero position/dimensions differ from reference: {hero}")
    qa.require(abs(progress[1]-546) <= 2, f"chart position differs from reference: {progress}")
    with Image.open(image, formats=["PNG"]) as handle:
        frame = handle.convert("RGB")
        art = frame.crop((900, 178, 1200, 343))
        qa.require(max(ImageStat.Stat(art).stddev) > 16, "original arena artwork not painted")
        qa.require((196,160,243) in frame.crop((615,638,1036,710)).get_flattened_data(),
                   "rank trajectory not painted in the visible chart")
    return {"hero_rect":hero,"chart_rect":progress}


def verify(exe, expected, out):
    manifest = qa.read_json(qa.REFERENCES / "manifest.json")
    qa.require((manifest["data"],manifest["network"],manifest["motion"]) == ("synthetic","off","reduced"),
               "unexpected reference provenance")
    ref = next(x for x in manifest["frames"] if x["file"] == REF_NAME)
    qa.require((ref["locale"],ref["streamer"],ref["width"],ref["height"]) == ("fr",False,*DIMS)
               and qa.sha(qa.REFERENCES / REF_NAME) == ref["sha256"], "unexpected reference state/SHA")
    staged = out / "captures"
    staged.mkdir()
    recorded = []
    measurements = {}
    with tempfile.TemporaryDirectory(prefix="isolated-",dir=out) as d:
        path = Path(d)
        binary = path / "peaks-rune.exe"
        shutil.copyfile(exe,binary)
        qa.require(qa.sha(binary) == expected, "executable modified during staging")
        for case, extra in CASES.items():
            home = path / case
            home.mkdir()
            view,image = qa.capture(binary,home,staged,case+".png",BASE+extra,DIMS,at=2.20)
            measurements.update(validate(view,image,case))
            recorded.append({"case":case,"rune_sha256":qa.sha(image)})
            print(f"{case}: verified",flush=True)
    pair = out / "13-pair.json"
    qa.write_json(pair,[{"id":"13-tft","electron":REF_NAME,"rune":REF_NAME,"width":1280,"height":720,
        "locale":"fr","scale":1,"state":f"Owned {qa.FIRST} fixture, TFT profile top; Emerald II 31 LP; #1/#3/#6; chronological rewards -21/+33/+33 LP"}])
    outcome = subprocess.run([sys.executable,"-B",str(HERE/"compare_pairs.py"),"--manifest",str(pair),
        "--electron",str(qa.REFERENCES),"--rune",str(staged),"--out",str(out/"comparison")],check=False)
    qa.require(outcome.returncode in (0,1),f"invalid pixel comparison (exit {outcome.returncode})")
    result = qa.read_json(out/"comparison/report.json")["results"]
    qa.require(len(result) == 1 and result[0]["status"] in {"different","exact"},
               "comparison missing or invalid")
    qa.write_json(out/"verification.json",{"reference":ref,"exe_sha256":expected,"cases":recorded,
        "measurements":measurements,"comparison":result[0]})
    print(f"TFT pixel delta > 8: {result[0]['above_threshold_pct']}%")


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
    except (ValueError,KeyError,OSError,subprocess.TimeoutExpired) as exc:
        print(f"TFT verification failed: {exc}",file=sys.stderr)
        return 2
    return 0


if __name__=="__main__":
    sys.exit(main())

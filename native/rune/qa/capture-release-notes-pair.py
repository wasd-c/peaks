#!/usr/bin/env python3
"""Pair the isolated Peaks 0.7.4 notes (#23), including their off-fold text and mock ACK."""

import argparse
import importlib.util
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

from PIL import Image

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("account_qa", HERE / "capture-account-pairs.py")
qa = importlib.util.module_from_spec(spec)
spec.loader.exec_module(qa)

REF = "23-notes.png"
DIMS = (1080, 680)
FLAG = "--peaks-preview-release-notes-reference"
SCROLL = {"t":0.55,"type":"scroll","key":"preview-release-notes-scroll","dy":-600,"dur":0.30}
CASES = (
    ("23-notes", True, [], 1.15),
    ("23-notes-scrolled", True, [SCROLL], 1.60),
    ("23-notes-ack", True, [SCROLL, {"t":1.20,"key":"preview-release-notes-close","wait_s":2},
                            {"t":1.47,"key":"settings","wait_s":2}, {"t":1.80,"key":"accounts","wait_s":2}], 2.45),
    ("23-notes-dismiss", True, [{"t":0.65,"key":"preview-release-notes-dismiss","wait_s":2}], 1.25),
    ("default-fixture", False, [{"t":0.35,"key":"settings","wait_s":2},
                                {"t":0.70,"key":"preview-release-notes","wait_s":2}], 1.55),
)
SUMMARY = "Configurez l’authentification multifacteur Riot depuis Peaks et lancez votre jeu dès que le client Riot a terminé sa mise à jour."
ADDED = (
    "Lancez la configuration de l’authentification multifacteur depuis votre compte, puis suivez les vérifications demandées dans la fenêtre Riot.",
    "Utilisez l’icône de profil League ou la carte de joueur VALORANT que vous avez équipée pour votre compte Peaks.",
    "Choisissez si Peaks s’ouvre à l’ouverture de votre session et s’il démarre en arrière-plan.",
)
BELOW = (
    "Reprenez la connexion par QR code si le client Riot redémarre.",
    "Peaks attend la fin de la mise à jour du jeu sélectionné dans le client Riot, puis le lance automatiquement.",
    "Ajoutez un compte dans le navigateur quand le client Riot est déconnecté et connectez vos comptes locaux depuis le sélecteur.",
)


def capture(exe, home, staged, case, enabled, actions, moment):
    script = staged / (case+"-script.json")
    png = staged / (case+".png")
    tree = staged / (case+".json")
    qa.write_json(script, actions)
    env = {k: os.environ[k] for k in ("SystemRoot","WINDIR") if k in os.environ}
    env["PATH"] = str(Path(env["SystemRoot"])/"System32")
    for key in ("APPDATA","LOCALAPPDATA","USERPROFILE","HOME","TEMP","TMP"):
        path = home / key.lower()
        path.mkdir()
        env[key] = str(path)
    env.update(RUNE_CPU_FIRST="only",PEAKS_DEMO="1")
    args = [str(exe),"--script",str(script),"--realtime","--size","1080x680","--scale","1","--prefer","reduce-motion",
            "--at",str(moment),"--snap",str(png),"--tree",str(tree)]
    if enabled:
        args.append(FLAG)
    run = subprocess.run(args,cwd=home,env=env,creationflags=subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS,
                         capture_output=True,text=True,encoding="utf-8",errors="replace",timeout=25)
    qa.require(run.returncode==0 and png.is_file() and tree.is_file(),
               f"{case}: no valid hidden output (exit {run.returncode}): {run.stderr[-550:]}")
    with Image.open(png,formats=["PNG"]) as frame:
        qa.require(frame.size==DIMS,"wrong PNG dimensions")
    return qa.read_json(tree),png


def wanted(nodes, key):
    hits = [n for n in nodes if n.get("key")==key]
    qa.require(len(hits)==1, f"expected one {key}, found {len(hits)}")
    return hits[0]


def validate(view, case):
    qa.require(tuple(view["viewport"])==DIMS and view["scale"]==1 and view["dark_system"]
               and view["reduced_motion"] and not view["animating"], "unstable frame or wrong viewport/preferences")
    a11y = list(qa.walk(view["accessibility"]))
    elements = view["elements"]
    if case in {"23-notes-ack","23-notes-dismiss"}:
        qa.require(not any(n.get("key")=="preview-release-notes-dialog" for n in a11y),
                   "fixture dismiss failed or ACK re-opened on the next visit")
        qa.require(wanted(a11y,"account-a").get("name")==qa.FIRST,"mock ACK changed the underlying account")
        return {}
    modal = wanted(a11y, "preview-release-notes-dialog")
    qa.require(modal.get("role")=="dialog" and modal.get("name")=="Nouveautés","notes dialog has wrong role/locale")
    qa.require(not any(n.get("key") in {"account-a","settings","preview-update-check","preview-update-install"}
                       for n in a11y), "dialog exposed background actions / installation")
    descendants = list(qa.walk(modal))
    names = {n.get("name") for n in descendants}
    if case == "default-fixture":
        qa.require("Version 0.7.4" not in names and "Démo" in names,
                   "historical notes escaped their explicit opt-in")
        return {}
    qa.require(wanted(elements,"reference-notes-version").get("text")=="Version 0.7.4","wrong historical version")
    qa.require(wanted(descendants,"preview-release-notes-close").get("name")=="C’est noté","wrong ACK")
    qa.require(wanted(descendants,"preview-release-notes-dismiss").get("name")=="Fermer","wrong close")
    modal_bounds = modal["bounds"]
    qa.require(all(abs(a-b)<=3 for a,b in zip(modal_bounds,(204,15,672,650))),f"modal geometry differs: {modal_bounds}")
    sx,sy,sw,sh = wanted(elements,"preview-release-notes-scroll")["rect"]
    foot = wanted(elements,"reference-notes-footer")["rect"]
    qa.require(550<=foot[1]<=562,"footer is not pinned to the bottom of the modal")
    exact = {n.get("text"):n for n in elements if isinstance(n.get("text"),str)}
    copies = (SUMMARY,*ADDED) if case=="23-notes" else BELOW
    for copy in copies:
        qa.require(copy in exact,"missing or changed release note")
        _,y,_,h = exact[copy]["rect"]
        qa.require(y>=sy-1 and y+h<=sy+sh+1,"expected note is clipped/outside viewport")
    if case=="23-notes-scrolled":
        wanted(elements,"reference-note-fixed")
        wanted(elements,"reference-note-changed")
        qa.require({"Corrections","Changements"} <= set(exact),
                   "the populated off-fold groups were not rendered")
    else:
        summary_box = wanted(elements,"reference-notes-summary")["rect"]
        qa.require(abs(summary_box[0]-253)<=3 and abs(summary_box[1]-131)<=4,
                   f"summary does not match the reference top state: {summary_box}")
    qa.require(not any(n.get("key") in {"reference-note-removed","reference-note-known"}
                       for n in elements),"empty categories should not exist")
    return {"dialog_bounds":modal_bounds,"scroll_bounds":[sx,sy,sw,sh],"footer_bounds":foot}


def verify(exe, expected, out):
    manifest = qa.read_json(qa.REFERENCES/"manifest.json")
    qa.require((manifest["data"],manifest["network"],manifest["motion"])==("synthetic","off","reduced"),
               "unexpected reference provenance")
    ref = next(x for x in manifest["frames"] if x["file"]==REF)
    qa.require((ref["locale"],ref["streamer"],ref["width"],ref["height"])==("fr",False,*DIMS)
               and qa.sha(qa.REFERENCES/REF)==ref["sha256"],"unexpected reference state/SHA")
    staged = out/"captures"
    staged.mkdir()
    outcomes = []
    with tempfile.TemporaryDirectory(prefix="isolated-",dir=out) as d:
        path = Path(d)
        binary = path/"peaks-rune.exe"
        shutil.copyfile(exe,binary)
        qa.require(qa.sha(binary)==expected,"executable modified during staging")
        for case, enabled, actions, moment in CASES:
            home = path/case
            home.mkdir()
            view,image = capture(binary,home,staged,case,enabled,actions,moment)
            outcomes.append({"case":case,"rune_sha256":qa.sha(image),**validate(view,case)})
            print(f"{case}: verified",flush=True)
    pair = out/"23-pair.json"
    qa.write_json(pair,[{"id":"23-notes","electron":REF,"rune":REF,"width":DIMS[0],"height":DIMS[1],
        "locale":"fr","scale":1,"state":"Historical 0.7.4 notes over the synthetic Accounts grid, top of scroll"}])
    outcome = subprocess.run([sys.executable,"-B",str(HERE/"compare_pairs.py"),"--manifest",str(pair),
        "--electron",str(qa.REFERENCES),"--rune",str(staged),"--out",str(out/"comparison")],check=False)
    qa.require(outcome.returncode in (0,1),f"invalid pixel comparison (exit {outcome.returncode})")
    result = qa.read_json(out/"comparison/report.json")["results"]
    qa.require(len(result)==1 and result[0]["status"] in {"different","exact"},"comparison missing or invalid")
    qa.write_json(out/"verification.json",{"reference":ref,"exe_sha256":expected,"cases":outcomes,"comparison":result[0]})
    print(f"Release notes pixel delta > 8: {result[0]['above_threshold_pct']}%")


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
        print(f"Notes verification failed: {exc}",file=sys.stderr)
        return 2
    return 0


if __name__=="__main__":
    sys.exit(main())

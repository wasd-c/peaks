"""Headless keyboard and FR/EN/KO accessibility gate for fictional release notes."""
import argparse
import importlib.util
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("notes_pair", HERE / "capture-release-notes-pair.py")
notes_pair = importlib.util.module_from_spec(spec)
assert spec.loader is not None
spec.loader.exec_module(notes_pair)
qa = notes_pair.qa

DIMS = (1080, 680)
DIALOG = "preview-release-notes-dialog"
BODY = "preview-release-notes-scroll"
OPENER = "preview-release-notes"
DONE = "preview-release-notes-close"
DISMISS = "preview-release-notes-dismiss"
LABELS = {
    "fr": ("Nouveaut\u00e9s", "Notes de version", "C\u2019est not\u00e9", "Fermer", 0),
    "en": ("What\u2019s new", "Release notes", "Got it", "Close", 2),
    "ko": ("\uc0c8\ub85c\uc6b4 \uc18c\uc2dd", "\ub9b4\ub9ac\uc2a4 \ub178\ud2b8", "\ud655\uc778", "\ub2eb\uae30", 1),
}


def tap(t,k):
    return {"t":t,"key":k,"wait_s":1.5}


def key(t,name,**mods):
    return {"t":t,"type":"key","name":name,**mods}


def focus(t,k):
    return {"t":t,"focus_key":k}


def leave(t):
    return {"t":t,"type":"pointer-leave"}


def open_actions(locale):
    n = LABELS[locale][4]
    lang = [tap(.16 + i*.16,"locale") for i in range(n)]
    return lang + [tap(.55,"settings"),leave(.66),focus(.79,OPENER),key(.94,"Enter")]


def cases(legacy):
    fr = open_actions("fr")
    if legacy:
        return [
            ("fr-invisible-focus","fr",False,fr,1.35),
            ("fr-arrow-before","fr",False,fr+[key(1.12,"Down"),key(1.28,"Down")],1.61),
            ("fr-escape-before","fr",False,fr+[key(1.18,"Escape")],1.60),
        ]
    result = []
    for locale in LABELS:
        enter = open_actions(locale)
        result += [
            (locale+"-read",locale,False,enter+[key(1.13,"Down"),key(1.28,"Down")],1.72),
            (locale+"-return",locale,False,enter+[key(1.16,"Down"),key(1.36,"Escape")],1.78),
        ]
    result += [
        ("tab-from-content","fr",False,fr+[key(1.14,"Tab")],1.50),
        ("tab-wrap","fr",False,fr+[key(1.14,"Tab"),key(1.29,"Tab")],1.65),
        ("pointer-no-ring","fr",False,[tap(.38,"settings"),tap(.72,OPENER),leave(.93)],1.35),
        ("reference-read","fr",True,[focus(.55,BODY),key(.78,"Down"),key(.93,"Down")],1.34),
    ]
    return result


def element(view,k):
    hits = [n for n in view["elements"] if n.get("key")==k]
    qa.require(len(hits)==1,f"expected one rendered key {k}")
    return hits[0]


def focused(view,k,ring):
    e=element(view,k)
    qa.require(e.get("focused") and e.get("focusVisible")==ring,
               f"{k}: expected focus with ring={ring}, found focused={e.get('focused')} ring={e.get('focusVisible')}")
    qa.require("focused" in qa.keyed(view["accessibility"],k).get("states",[]),
               f"{k}: accessibility did not expose focus")


def verify(view, case, locale, reference, legacy):
    root=view["accessibility"]
    title,read_label,done,close,_=LABELS[locale]
    emitted={n.get("key") for n in qa.walk(root)}
    qa.require(tuple(view["viewport"])==DIMS and view["scale"]==1 and view["reduced_motion"]
               and not view["animating"],"frame is not settled")
    qa.require(not any((k or "").startswith("preview-update-install") for k in emitted),
               "an installer action is exposed")
    if case.endswith("-return") or case=="fr-escape-before":
        qa.require(DIALOG not in emitted and qa.keyed(root,OPENER).get("name")==title,
                   "Escape failed to reopen Settings at the same localized trigger")
        focused(view,OPENER,not legacy)
        return {}
    dialog=qa.keyed(root,DIALOG)
    qa.require(dialog.get("role")=="dialog" and dialog.get("name")==title
               and "modal" in dialog.get("states",[]), "incorrectly named or nonmodal notes")
    qa.require(not emitted&{"settings","account-a",OPENER,"settings-updates","preview-update-check"},
               "modal did not hide background controls")
    body=qa.keyed(dialog,BODY)
    qa.require(body.get("role")=="scroll-view" and element(view,BODY).get("focusable")== (not legacy),
               "reading area keyboard reachability mismatch")
    if not legacy:
        qa.require(body.get("name")==read_label,"wrong or missing localized reading area label")
    qa.require(qa.keyed(dialog,DISMISS).get("name")==close, "mismatched top dismiss translation")
    if not reference:
        qa.require(qa.keyed(dialog,DONE).get("name")==done, "mismatched completion translation")
    offset = body["scroll"][1]
    if case.endswith("-read"):
        focused(view,BODY,True)
        qa.require(40<=offset<=body["scroll"][2],"Down did not scroll the active reading region")
    elif case=="tab-from-content":
        focused(view,DONE,True)
    elif case=="tab-wrap":
        focused(view,DISMISS,True)
    elif case in {"fr-invisible-focus","pointer-no-ring"}:
        focused(view,DONE,False)
        qa.require(offset==0,"opening notes unexpectedly scrolled")
    elif case=="fr-arrow-before":
        focused(view,DONE,True) # the arrow restores the cue, but cannot scroll this focused button
        qa.require(offset==0,"legacy reproduction unexpectedly scrolls by arrow")
    return {"scrollY":offset,"readingLabel":body.get("name"),"reference":reference}


def run(exe, expected, out, legacy):
    captures = out/"captures"
    captures.mkdir()
    results, issues = [], {}
    with tempfile.TemporaryDirectory(prefix="isolated-",dir=out) as d:
        d=Path(d)
        staged=d/"peaks-rune.exe"
        shutil.copyfile(exe,staged)
        qa.require(qa.sha(staged)==expected,"executable changed during staging")
        for label, locale, reference, actions, moment in cases(legacy):
            home=d/label
            home.mkdir()
            try:
                view, image=notes_pair.capture(staged,home,captures,label,reference,actions,moment)
                results.append({"case":label,"locale":locale,"rune_sha256":qa.sha(image),
                                **verify(view,label,locale,reference,legacy)})
                print(f"{label}: verified",flush=True)
            except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
                issues[label]=str(exc)
                print(f"{label}: {exc}",flush=True)
    qa.write_json(out/"verification.json",{"exe_sha256":expected,"cases":results,"failures":issues,
                  "legacy_keyboard_defects_reproduced":legacy,"os_input_used":False,"updater_called":False})
    qa.require(not issues,f"{len(issues)} scenarios failed; see {out.name}/verification.json")


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe",required=True,type=Path)
    parser.add_argument("--sha256",required=True)
    parser.add_argument("--out",required=True,type=Path)
    parser.add_argument("--legacy",action="store_true",help="Reproduce previous missing ring and arrow scrolling")
    args=parser.parse_args()
    exe,out=args.exe.resolve(),args.out.resolve()
    try:
        qa.require(sys.platform=="win32" and exe.is_relative_to(qa.TARGET) and exe.suffix.lower()==".exe",
                   "use an authorized immutable native Windows preview")
        qa.require(out!=qa.TARGET and out.is_relative_to(qa.TARGET),"choose a new target folder")
        expected=args.sha256.lower()
        qa.require(re.fullmatch(r"[a-f0-9]{64}",expected) and qa.sha(exe)==expected,
                   "unexpected executable SHA-256")
        out.mkdir(parents=True,exist_ok=False)
        run(exe,expected,out,args.legacy)
    except (ValueError,KeyError,OSError) as exc:
        parser.exit(2,f"Unverified release notes keyboard navigation: {exc}\n")


if __name__=="__main__":
    main()

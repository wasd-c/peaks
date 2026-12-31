"""Headless keyboard gate for account modal chains and synthetic session import."""
import argparse
import importlib.util
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("accounts_qa", HERE / "capture-account-pairs.py")
qa = importlib.util.module_from_spec(spec)
assert spec.loader is not None
spec.loader.exec_module(qa)

DIMS = (1080, 680)
ADD = "account-enrollment"
PICKER = "account-portrait-picker"
EDITOR = "account-editor"
CHOOSER = "account-game-chooser"
DETAILS = "enrolled-account-details"
RECAP = "demo-match-recap"
POSTER = "preview-poster-dialog"
SAVE = "preview-session-save"
STOP = "preview-session-cancel"
WAIT = "preview-session-pending"
QR = "preview-qr-verify"


def tap(t, k):
    return {"t": t, "key": k, "wait_s": 1.5}


def key(t, name, **mods):
    return {"t": t, "type": "key", "name": name, **mods}


def focus(t, k):
    return {"t": t, "focus_key": k}


def capture_cases(legacy, include_report):
    adding = [tap(.24,"accounts-add")]
    local = adding + [tap(.63,"account-add-local"), focus(1.48,SAVE), key(1.64,"Enter")]
    cases = [
        ("import-wait",local,1.84),
        ("import-ack",local,2.77),
        ("import-cancel",local+[key(1.91,"Enter")],2.65),
        ("import-user-tabbed-away",local+[key(1.91,"Tab")],2.75),
        ("import-user-navigated",local+[focus(1.85,"settings"), key(1.97,"Enter")],2.79),
    ]
    if legacy:
        return cases[:2]
    browser = adding + [tap(.61,"account-add-browser"),key(.78,"Escape")]
    edit = [tap(.34,"card-a/account-card-actions/account-edit"),tap(.72,"account-edit-portrait")]
    prefs = [tap(.14,"settings"),tap(.35,"settings-games"),tap(.54,"settings-game-mode"),
             tap(.74,"settings-game-ask"),tap(.95,"accounts")]
    choose = prefs + [focus(1.12,"account-c"),key(1.27,"Tab"),key(1.42,"Enter")]
    cases += [
        ("add-sources-escape",adding+[key(.69,"Escape")],1.29),
        ("add-busy-escape",browser,.99),
        ("add-busy-keyboard-cancel",browser+[key(1.02,"Enter")],1.92),
        ("picker-tab-wrap",edit+[key(.98,"Tab"),key(1.10,"Tab"),key(1.22,"Tab",shift=True)],1.49),
        ("picker-escape-parent",edit+[key(1.01,"Escape")],1.40),
        ("picker-escape-editor",edit+[key(1.01,"Escape"),key(1.28,"Escape")],1.60),
        ("chooser-escape-skips",choose+[key(1.76,"Escape")],2.45),
    ]
    if include_report:
        recap = [tap(.16,"current"),tap(.46,"live-scenes"),tap(.72,"live-val"),
                 tap(1.15,"demo-recap-step"),tap(1.57,"demo-recap-step"),tap(2.05,"demo-recap-step"),
                 focus(2.57,"preview-poster-open"),key(2.72,"Enter")]
        report = [tap(.36,"account-a"),tap(1.20,"account-history-v-1"),
                   focus(1.61,"preview-poster-open"),key(1.75,"Enter")]
        cases += [
            ("poster-tab-trap",report+[key(2.00,"Tab"),key(2.13,"Tab",shift=True)],2.40),
            ("poster-escape-to-report",report+[key(2.12,"Escape")],2.49),
            ("poster-escape-to-recap",recap+[key(3.00,"Escape")],3.40),
        ]
    return cases


def keys(view):
    return {n.get("key") for n in qa.walk(view["accessibility"]) if n.get("key")}


def element(view,k):
    result=[n for n in view["elements"] if n.get("key")==k]
    qa.require(len(result)==1,f"missing or ambiguous {k}")
    return result[0]


def focused(view,k=None,within=None):
    f=[n for n in view["elements"] if n.get("focused") and not n.get("inert")]
    qa.require(len(f)==1 and (k is None or f[0].get("key")==k)
               and (within is None or ("/"+within+"/") in f[0].get("path","")),
               f"expected focus {k or 'control'} under {within or 'workspace'}, "
               f"got {[e.get('path') for e in f]}")
    return f[0]["path"]


def modal(view,k):
    node=qa.keyed(view["accessibility"],k)
    qa.require(node.get("role")=="dialog" and "modal" in node.get("states",[]),
               f"{k} is not a trapped dialog")
    qa.require(not keys(view)&{"accounts","settings","preview-lock","sidebar-current-account","accounts-filter"},
               f"{k} exposes the workspace behind the modal")


def old_active(view, expected=None):
    n=qa.keyed(view["accessibility"],"sidebar-current-account")
    qa.require(n.get("name")== (qa.FIRST if expected is None else expected),
               "switched the wrong synthetic account")


def verify(case, view, legacy):
    seen=keys(view)
    root=view["accessibility"]
    qa.require(view["scale"]==1 and view["reduced_motion"] and not view["animating"],"unsettled frame")
    if case.startswith("import-"):
        old_active(view)
        if case=="import-user-navigated":
            qa.require(DETAILS not in seen and QR not in seen,"late import reopened its closed pane")
            return focused(view,"settings")
        qa.keyed(root,DETAILS)
        qa.require("SignedIn#DEMO" in [n.get("name") for n in qa.walk(root)],"wrong enrolled account")
        if case=="import-wait":
            qa.require({WAIT,STOP}<=seen and not seen&{QR,SAVE},"import skipped its cancellable wait state")
            return focused(view,"accounts-back" if legacy else STOP,DETAILS)
        if case=="import-cancel":
            qa.require(SAVE in seen and not seen&{QR,WAIT,STOP},"keyboard cancel created a reusable session")
            return focused(view,SAVE,DETAILS)
        qa.require(QR in seen and not seen&{WAIT,STOP,SAVE},"import lacked a completed session ACK")
        return focused(view,"accounts-back" if legacy or case=="import-user-tabbed-away" else QR,DETAILS)
    if case in {"add-sources-escape","add-busy-keyboard-cancel"}:
        old_active(view)
        qa.require(not seen&{ADD,DETAILS,"account-new"},"unexpected enrollment after dismissal")
        return focused(view,"accounts-add")
    if case=="add-busy-escape":
        modal(view,ADD)
        qa.require("account-add-status" in seen and "account-new" not in seen,
                   "Escape bypassed a required pending dialog")
        return focused(view,"account-add-cancel",ADD)
    if case=="picker-tab-wrap":
        modal(view,PICKER)
        qa.require(EDITOR not in seen,"picker leaves parent edit dialog keyboard-operable")
        return focused(view,within=PICKER)
    if case=="picker-escape-parent":
        modal(view,EDITOR)
        qa.require(PICKER not in seen and qa.keyed(root,"account-nickname").get("value")== "",
                   "Escape changed edit field or did not close the picker")
        return focused(view,"account-edit-portrait",EDITOR)
    if case=="picker-escape-editor":
        old_active(view)
        qa.require(not seen&{PICKER,EDITOR},"second Escape failed to close editor")
        return focused(view,"account-edit","card-a")
    if case=="chooser-escape-skips":
        old_active(view,qa.THIRD)
        qa.require(not seen&{CHOOSER,"play-valorant","play-lol","play-tft"},
                   "Escape did not use the saved fixture account without starting a game")
        return focused(view,"account-action","card-c")
    if case=="poster-tab-trap":
        modal(view,POSTER)
        qa.require("preview-poster-open" not in seen,"poster did not isolate the report")
        return focused(view,within=POSTER)
    if case=="poster-escape-to-report":
        qa.require(not seen&{POSTER,RECAP},"Escape did not return to open report")
        element(view,"valorant-match-report-scroll")
        return focused(view,"preview-poster-open")
    if case=="poster-escape-to-recap":
        modal(view,RECAP)
        qa.require(POSTER not in seen,"Escape did not close just the poster")
        return focused(view,"preview-poster-open",RECAP)
    raise ValueError(f"unhandled scenario {case}")


def run(exe, expected, out, legacy, include_report):
    staged = out / "captures"
    staged.mkdir()
    results, failures = [], {}
    with tempfile.TemporaryDirectory(prefix="isolated-",dir=out) as d:
        path=Path(d)
        binary=path/"peaks-rune.exe"
        shutil.copyfile(exe,binary)
        qa.require(qa.sha(binary)==expected,"executable changed during staging")
        for label, sequence, at in capture_cases(legacy,include_report):
            home=path/label
            home.mkdir()
            try:
                view, image=qa.capture(binary,home,staged,label+".png",sequence,DIMS,at)
                result=verify(label,view,legacy)
                results.append({"case":label,"focused_path":result,"sha256":qa.sha(image)})
                print(f"{label}: verified",flush=True)
            except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
                failures[label]=str(exc)
                print(f"{label}: {exc}",flush=True)
    qa.write_json(out/"verification.json",{"exe_sha256":expected,"cases":results,"failures":failures,
                  "legacy_focus_loss_reproduced":legacy,"os_input_used":False,"clipboard_used":False})
    qa.require(not failures,f"{len(failures)} headless scenarios failed; see {out.name}/verification.json")


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe",required=True,type=Path)
    parser.add_argument("--sha256",required=True)
    parser.add_argument("--out",required=True,type=Path)
    parser.add_argument("--legacy",action="store_true",help="Reproduce the two lost import focus cases")
    parser.add_argument("--include-report",action="store_true",help="Also test the synthetic poster (extra encode work)")
    args=parser.parse_args()
    exe,out=args.exe.resolve(),args.out.resolve()
    try:
        qa.require(sys.platform=="win32" and exe.is_relative_to(qa.TARGET) and exe.suffix.lower()==".exe",
                   "use an authorized immutable native Windows preview")
        qa.require(out!=qa.TARGET and out.is_relative_to(qa.TARGET),"choose a fresh target folder")
        expected=args.sha256.lower()
        qa.require(re.fullmatch(r"[a-f0-9]{64}",expected) and qa.sha(exe)==expected,
                   "unexpected executable SHA-256")
        qa.require(not(args.legacy and args.include_report),"legacy checks import only")
        out.mkdir(parents=True,exist_ok=False)
        run(exe,expected,out,args.legacy,args.include_report)
    except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
        parser.exit(2,f"Unverified modal transitions: {exc}\n")


if __name__=="__main__":
    main()

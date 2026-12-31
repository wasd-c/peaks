"""Verify keyboard focus from owned account details through Riot/game profiles."""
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
spec.loader.exec_module(qa)

PROFILES = {
    "riot": ("open-riot-profile", "profile-game-account", "riot-profile"),
    "valorant": ("open-valorant-profile", "profile-game-valorant", "valorant-profile"),
    "league": ("open-league-profile", "profile-game-league", "lol-profile-scroll"),
    "tft": ("open-tft-profile", "profile-game-tft", "tft-profile-scroll"),
}
DIMS = (1080, 680)
MANAGE = "profile-manage-account"


def tap(t, key):
    return {"t": t, "key": key, "wait_s": 1.6}


def key(t, name):
    return {"t": t, "type": "key", "name": name}


def enter(t, k):
    return [{"t": t, "focus_key": k}, key(t+.15, "Enter")]


def leave(t):
    return {"t": t, "type": "pointer-leave"}


def lookup(view, k):
    hits = [n for n in view["elements"] if n.get("key") == k]
    qa.require(len(hits) == 1, f"missing or ambiguous rendered control {k}")
    return hits[0]


def verify_focus(view, k, numbered, expect_ring, legacy):
    current = [n for n in view["elements"] if n.get("focused") and not n.get("inert")]
    hit = lookup(view, k)
    if legacy:
        qa.require(not hit.get("focused") and [n.get("key") for n in current] == ["preview-lock"],
                   f"fixture no longer reproduces the fallback to preview-lock rather than {k}")
    else:
        qa.require(len(current) == 1 and current[0].get("key") == k,
                   f"focus did not move to {k}: {[n.get('key') for n in current]}")
        qa.require(hit.get("focusVisible") == expect_ring,
                   f"wrong visible focus ring for {numbered}: {hit.get('focusVisible')!r}")
        node = qa.keyed(view["accessibility"], k)
        qa.require("focused" in node.get("states", []), "visual focus and accessibility disagree")
    return [n.get("key") for n in current]


def run(exe, expected, out, legacy):
    first = [tap(.38, "account-a"), leave(.55)]
    cases = []
    for label, (original, switch, payload) in PROFILES.items():
        opening = first + enter(.86, original)
        cases += [
            (f"open-{label}", opening, 1.70, label, switch, True),
            (f"return-{label}", opening + enter(1.45, MANAGE), 2.26, "accounts", original, True),
        ]
    # Focus arrived at the LoL tab. Tab once reaches TFT within the switch;
    # after activation, the next Tab reaches Manage with no focus reset.
    key_switch = first + enter(.88, PROFILES["league"][0]) + [key(1.37,"Tab"), key(1.55,"Enter")]
    cases += [
        ("tab-switch", key_switch, 2.10, "tft", PROFILES["tft"][1], True),
        ("tab-switch-return", key_switch + [key(1.98,"Tab"), key(2.17,"Enter")], 2.77,
         "accounts", PROFILES["tft"][0], True),
        ("pointer-open", first + [tap(.84,PROFILES["league"][0]),leave(1.04)],
         1.63,"league",PROFILES["league"][1],False),
        ("pointer-return", first + [tap(.84,PROFILES["league"][0]),tap(1.42,MANAGE),leave(1.62)],
         2.16,"accounts",PROFILES["league"][0],False),
    ]
    if legacy:
        cases = [x for x in cases if x[0] in {"open-league","return-league","open-valorant"}]
    captured = out / "captures"
    captured.mkdir()
    results = []
    with tempfile.TemporaryDirectory(prefix="isolated-", dir=out) as folder:
        folder = Path(folder)
        staged = folder / "peaks-rune.exe"
        shutil.copyfile(exe, staged)
        qa.require(qa.sha(staged) == expected, "executable changed during staging")
        for label, events, at, surface, target, ring in cases:
            home = folder / label
            home.mkdir()
            view, image = qa.capture(staged,home,captured,label+".png",events,DIMS,at)
            qa.require(view["scale"] == 1 and view["reduced_motion"] and not view["animating"],
                       "frame is not settled")
            nodes = view["accessibility"]
            qa.require(qa.keyed(nodes,"sidebar-current-account").get("name") == qa.FIRST,
                       "navigation switched to another account")
            keys = {n.get("key") for n in qa.walk(nodes)}
            if surface == "accounts":
                lookup(view, "account-detail-heading")
                lookup(view, "account-detail-ranks")
                qa.require("profile-game-switch" not in keys, "did not return to the owned account")
            else:
                _, selected, root = PROFILES[surface]
                lookup(view, root)
                qa.require("checked" in qa.keyed(nodes,selected).get("states", []),
                           "wrong game tab selected")
            observed = verify_focus(view, target, label, ring, legacy)
            results.append({"case":label, "target":target, "actualFocus":observed,
                            "focusVisible":lookup(view,target).get("focusVisible"),
                            "rune_sha256":qa.sha(image)})
            print(f"{label}: verified",flush=True)
    qa.write_json(out/"verification.json",{"exe_sha256":expected,"cases":results,
                 "legacy_missing_focus_reproduced":legacy,"os_input_used":False})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe",required=True,type=Path)
    parser.add_argument("--sha256",required=True)
    parser.add_argument("--out",required=True,type=Path)
    parser.add_argument("--legacy",action="store_true",help="Reproduce focus loss on the previous build")
    args = parser.parse_args()
    exe,out = args.exe.resolve(),args.out.resolve()
    try:
        qa.require(sys.platform=="win32" and exe.is_relative_to(qa.TARGET) and exe.suffix.lower()==".exe",
                   "use an authorized immutable native Windows preview")
        qa.require(out!=qa.TARGET and out.is_relative_to(qa.TARGET),"choose a fresh target folder")
        expected=args.sha256.lower()
        qa.require(re.fullmatch(r"[a-f0-9]{64}",expected) and qa.sha(exe)==expected,
                   "unexpected executable SHA-256")
        out.mkdir(parents=True,exist_ok=False)
        run(exe,expected,out,args.legacy)
    except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
        parser.exit(2,f"Unverified profile focus: {exc}\n")


if __name__=="__main__":
    main()

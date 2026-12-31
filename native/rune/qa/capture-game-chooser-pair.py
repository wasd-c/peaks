"""Verify game chooser 08 and the safe fixture callbacks via Windows headless only."""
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
capture, keyed, walk, read_json, write_json, require, sha = (
    qa.capture, qa.keyed, qa.walk, qa.read_json, qa.write_json, qa.require, qa.sha
)
DIMS = (1080, 680)
FIRST, THIRD = qa.FIRST, qa.THIRD

def tap(t, key):
    return {"t": t, "key": key}

def move(t, key):
    return {"t": t, "type": "move", "key": key}

def release(t):
    return {"t": t, "type": "pointer-leave"}

def keystroke(t, name):
    return {"t": t, "type": "key", "name": name}

def card_action(letter):
    return f"card-{letter}/account-card-actions/account-primary-actions/account-action"

def saved_mode():
    return [tap(0.13, "settings"), tap(0.33, "settings-games"), tap(0.53, "settings-game-mode"),
            tap(0.73, "settings-game-ask"), tap(0.95, "accounts")]

def from_inactive():
    return saved_mode() + [move(1.16, "account-c"), tap(1.36, card_action("c")), release(1.52)]

def layered(view, can_skip):
    require(not view["animating"], "chooser unsettled; cannot compare")
    scene = view["accessibility"]
    dialog = keyed(scene, "account-game-chooser")
    require("modal" in dialog.get("states", []) and dialog.get("role") == "dialog", "not a trapped dialog")
    require(list(map(int, dialog["bounds"])) == [0, 0, *DIMS], "dialog does not cover the viewport")
    require(dialog.get("name") == "Choisis le jeu à lancer", "wrong French chooser title")
    items = list(walk(scene))
    require([n["key"] for n in items if n.get("key", "").startswith("play-")]
            == ["play-valorant", "play-lol", "play-tft"], "game order differs")
    controls = {n["key"]: n for n in items if "key" in n}
    require(controls["accounts-back"].get("name") == "Annuler", "Cancel unavailable")
    require(("account-skip" in controls) == can_skip, "Skip shown in launch-only or missing when switching")
    require(("account-choice-close" in controls) != can_skip, "corner dismissal does not match mode")
    require(not any(n.get("key") in {"account-a", "account-c", "accounts-filter", "settings", "preview-lock"}
                    for n in items), "background in accessibility tree while modal")
    elems = view["elements"]
    overlay = [n for n in elems if n.get("key") == "account-game-chooser"]
    require(len(overlay) == 1 and overlay[0].get("backdropBlur") == 16.0
            and overlay[0].get("fill") == "#08090b8c", "missing translucent tint/blur")
    require(all(any(n.get("key") == f"card-{letter}" for n in elems) for letter in "abc"),
            "chooser not over the real three-card grid")
    require(not any("under account-game-chooser" in str(w) for w in view.get("warnings", [])),
            "unstable keyed children in chooser")
    return elems

def validate_rest(view, active=FIRST):
    scene = view["accessibility"]
    require(keyed(scene, "sidebar-current-account").get("name") == active, "unexpected account switch")
    keyed(scene, "accounts-filter")
    require(not any(n.get("key") == "account-game-chooser" for n in walk(scene)), "dialog not closed")
    return view["elements"]

def run(exe, expected, out):
    manifest = read_json(qa.REFERENCES / "manifest.json")
    require((manifest["data"], manifest["network"], manifest["motion"]) == ("synthetic", "off", "reduced"),
            "unexpected reference provenance")
    ref = next(x for x in manifest["frames"] if x["file"] == "08-choose.png")
    require((ref["locale"], ref["streamer"], ref["width"], ref["height"]) == ("fr", False, *DIMS),
            "unexpected reference state")
    require(sha(qa.REFERENCES / ref["file"]) == ref["sha256"], "unexpected reference SHA")
    staged = out / "captures"
    staged.mkdir()
    tests = {
        "08-choose": (from_inactive(), 1.80),
        "rest-04": ([], 1.80),
        "hover-inactive": (saved_mode() + [move(1.24, "account-c")], 1.80),
        "background-blocked": (from_inactive() + [{"t": 1.62, "x": 96, "y": 550}, release(1.76)], 1.96),
        "cancel": (from_inactive() + [tap(1.69, "accounts-back"), release(1.80)], 2.03),
        "skip": (from_inactive() + [tap(1.69, "account-skip"), release(1.80)], 2.43),
        "keyboard-inactive": (saved_mode() + [{"t": 1.17, "focus_key": "account-c"}, keystroke(1.30, "Tab"), keystroke(1.43, "Enter")], 1.80),
        "skip-by-escape": (from_inactive() + [keystroke(1.69, "Escape")], 2.43),
        "launch-only": (saved_mode() + [tap(1.36, card_action("a")), release(1.52)], 1.80),
        "launch-only-escape": (saved_mode() + [tap(1.36, card_action("a")), keystroke(1.68, "Escape")], 2.03),
        "missing-session": (saved_mode() + [move(1.16, "account-b"), tap(1.36, card_action("b")), release(1.52)], 1.80),
    }
    results = []
    with tempfile.TemporaryDirectory(prefix="isolated-", dir=out) as d:
        path = Path(d)
        binary = path / "peaks-rune.exe"
        shutil.copyfile(exe, binary)
        require(sha(binary) == expected, "executable changed during staging")
        for name, (events, at) in tests.items():
            home = path / name
            home.mkdir()
            view, image = capture(binary, home, staged, f"{name}.png", events, DIMS, at=at)
            if name in {"08-choose", "background-blocked", "keyboard-inactive", "launch-only"}:
                layered(view, name != "launch-only")
            elif name == "rest-04":
                qa.validate_snapshot(view, DIMS, [qa.FIRST, qa.SECOND, qa.THIRD], False)
            elif name == "hover-inactive":
                elements = validate_rest(view)
                require(any(n.get("path", "").endswith("card-c/account-card-actions")
                            and n.get("opacity") == 1.0 for n in elements), "hover did not reveal C")
            elif name == "cancel":
                elements = validate_rest(view)
                require(any(n.get("path", "").endswith(card_action("c"))
                            and n.get("focused") for n in elements), "did not return focus to C's trigger")
            elif name in {"skip", "skip-by-escape"}:
                validate_rest(view, THIRD)
            elif name == "launch-only-escape":
                validate_rest(view)
            elif name == "missing-session":
                scene = view["accessibility"]
                require(keyed(scene, "sidebar-current-account").get("name") == FIRST, "missing session switched account")
                require(any("session enregistrée" in n.get("name", "") for n in walk(scene)),
                        "no useful missing-session explanation")
                require(not any(n.get("key", "").startswith("play-") for n in walk(scene)),
                        "no game chooser allowed without saved session")
            results.append({"case": name, "png_sha256": sha(image)})
            print(f"{name}: verified", flush=True)
    file = out / "08-pair.json"
    write_json(file, [{"id": "08-choose", "electron": "08-choose.png", "rune": "08-choose.png",
                       "width": 1080, "height": 680, "locale": "fr", "scale": 1,
                       "state": "FR synthetic unfiltered grid A/B/C, A active, saved C + Ask, chooser with Skip"}])
    compared = subprocess.run(
        [sys.executable, "-B", str(HERE / "compare_pairs.py"), "--manifest", str(file),
         "--electron", str(qa.REFERENCES), "--rune", str(staged), "--out", str(out / "comparison")],
        check=False,
    )
    require(compared.returncode in (0, 1), f"pixel comparator exited {compared.returncode}")
    result = read_json(out / "comparison/report.json")["results"]
    require(len(result) == 1 and result[0]["status"] in {"different", "exact"}, "comparison missing or invalid")
    write_json(out / "verification.json", {"reference": ref, "exe_sha256": expected,
                                          "cases": results, "comparison": result[0]})

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    exe, out = args.exe.resolve(), args.out.resolve()
    try:
        require(sys.platform == "win32", "the recipe expects native Windows")
        require(exe.is_relative_to(qa.TARGET) and exe.suffix.lower() == ".exe", "not a worktree executable")
        require(out != qa.TARGET and out.is_relative_to(qa.TARGET), "choose a fresh worktree target directory")
        expected = args.sha256.lower()
        require(re.fullmatch(r"[a-f0-9]{64}", expected) and sha(exe) == expected, "unexpected executable SHA-256")
        out.mkdir(parents=True, exist_ok=False)
        run(exe, expected, out)
    except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
        parser.exit(2, f"Unverified chooser: {exc}\n")

if __name__ == "__main__":
    main()

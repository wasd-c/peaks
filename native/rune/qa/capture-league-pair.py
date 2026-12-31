"""Reproduce the 12 League preview and verify its off-fold fixture on native Windows."""
import argparse
import importlib.util
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageStat

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("account_qa", HERE / "capture-account-pairs.py")
qa = importlib.util.module_from_spec(spec)
spec.loader.exec_module(qa)
capture, walk, read_json, write_json, require, sha = (
    qa.capture, qa.walk, qa.read_json, qa.write_json, qa.require, qa.sha
)
DIMS = (1280, 720)

def tap(t, key):
    return {"t": t, "key": key}

def enter():
    return [tap(0.20, "account-a"), tap(0.62, "open-league-profile"), {"t": 0.81, "type": "pointer-leave"}]

def wheel(t, dy):
    return {"t": t, "type": "wheel", "x": 955, "y": 575, "dy": dy}

def elements(view, key):
    return [item for item in view["elements"] if item.get("key") == key]

def accessible(view):
    return list(walk(view["accessibility"]))

def keyed(nodes, key):
    hits = [n for n in nodes if n.get("key") == key]
    require(len(hits) == 1, f"expected one {key}, found {len(hits)}")
    return hits[0]

def names(nodes):
    return [n["name"] for n in nodes if n.get("name")]

def validate_chart(nodes):
    source = keyed(nodes, "lol-rank-chart-plot")
    require(source.get("role") == "image", "rank projection missing accessibility description")
    chronological = [
        f"{day} déc. 2026, 02:40 · Faille de l'invocateur · {delta} LP"
        for day, delta in [(15, "-18"), (16, "+22"), (17, "+22")]
    ]
    require(source.get("name") == "Évolution du classement · " + "; ".join(chronological),
            "chronological LP series/dates not drawn from fixture")
    require(keyed(nodes, "lol-lp-gained").get("name") == "+44 LP · Gagnés", "wrong LP gained tally")
    require(keyed(nodes, "lol-lp-lost").get("name") == "−18 LP · Perdus", "wrong LP lost tally")

def validate_paired(view, image):
    nodes = accessible(view)
    require(not view.get("animating") and view.get("reduced_motion") and view.get("scale") == 1,
            "unsettled/differently scaled capture")
    require(tuple(view["viewport"]) == DIMS, "wrong viewport")
    require(keyed(nodes, "sidebar-current-account").get("name") == qa.FIRST, "different active account")
    require("checked" in keyed(nodes, "profile-game-league").get("states", []), "wrong active profile game")
    require(keyed(nodes, "lol-region").get("name") == "Région EUW", "wrong LoL account region")
    require(keyed(nodes, "lol-level").get("name") == "Niveau 284", "wrong LoL account level")
    require(keyed(nodes, "lol-loaded-matches").get("name") == "Parties chargées 3", "wrong loaded match count")
    for title in ("Diamant IV", "62 LP", "Ahri", "× 2", "Évolution du classement"):
        require(title in names(nodes), f"missing rank/hero value {title}")
    validate_chart(nodes)
    hero = keyed(view["elements"], "lol-hero")
    chart = keyed(view["elements"], "lol-rank-history")
    require(abs(hero["rect"][0] - 273) <= 2 and abs(hero["rect"][1] - 169) <= 2 and
            abs(hero["rect"][2] - 960) <= 4 and abs(hero["rect"][3] - 220) <= 0.1,
            f"unexpected hero geometry {hero['rect']}")
    require(abs(chart["rect"][1] - 405) <= 2, f"unexpected chart's top {chart['rect']}")
    scroll_box = keyed(view["elements"], "lol-profile-scroll")["rect"]
    for entry in ("lol-rank-chart-first-date", "lol-rank-chart-last-date"):
        date = keyed(view["elements"], entry)["rect"]
        require(696.0 <= date[1] <= 700.0 and date[1] + date[3] <= scroll_box[1] + scroll_box[3] + 1.0,
                f"rank timeline endpoint clipped by scroll frame: {entry}")
    with Image.open(image, formats=["PNG"]) as handle:
        frame = handle.convert("RGB")
        art = frame.crop((910, 180, 1220, 350))
        require(max(ImageStat.Stat(art).stddev) > 16, "original Ahri splash did not load")
        colors = set(frame.crop((460, 493, 1050, 665)).get_flattened_data())
        require({(212,187,124),(187,247,208),(254,202,202)} <= colors,
                "LP curve and signed gain/loss bars not painted")

def verify(exe, expected, out):
    manifest = read_json(qa.REFERENCES / "manifest.json")
    require((manifest["data"], manifest["network"], manifest["motion"]) == ("synthetic", "off", "reduced"),
            "unexpected reference provenance")
    ref = next(x for x in manifest["frames"] if x["file"] == "12-league.png")
    require((ref["locale"], ref["streamer"], ref["width"], ref["height"]) == ("fr", False, *DIMS)
            and sha(qa.REFERENCES / ref["file"]) == ref["sha256"], "unexpected reference state/SHA")
    staged = out / "captures"
    staged.mkdir()
    scroll = enter() + [wheel(1.05, -490.0)]
    cases = {
        "12-league": (enter(), 1.77),
        "league-stats": (scroll, 1.85),
        "league-only-jinx": (scroll + [tap(1.61, "lol-champion-jinx")], 2.0),
        "league-return": (enter() + [tap(1.15, "profile-manage-account")], 1.77),
    }
    recorded = []
    with tempfile.TemporaryDirectory(prefix="isolated-", dir=out) as d:
        path = Path(d)
        binary = path / "peaks-rune.exe"
        shutil.copyfile(exe, binary)
        require(sha(binary) == expected, "executable modified during staging")
        for name, (events, at) in cases.items():
            home = path / name
            home.mkdir()
            view, image = capture(binary, home, staged, f"{name}.png", events, DIMS, at=at)
            if name == "12-league":
                validate_paired(view, image)
            elif name == "league-return":
                nodes = accessible(view)
                require(keyed(nodes, "sidebar-current-account").get("name") == qa.FIRST, "account return changed fixture")
                require(not elements(view, "lol-profile-scroll")
                        and any(n.get("key") == "open-league-profile" for n in nodes),
                        "shared header did not return to the original account details")
            else:
                nodes = accessible(view)
                coverage = keyed(nodes, "lol-coverage").get("name", "")
                labels = names(nodes)
                require(keyed(nodes, "sidebar-current-account").get("name") == qa.FIRST,
                        "profile data attached to another account")
                if name == "league-stats":
                    require(coverage.endswith("3 / 3") or coverage.endswith("3 / 3 parties"), "missing stats coverage")
                    for label in ("66,7 %", "3,8", "7", "Participation aux éliminations"):
                        require(label in labels, f"missing/made-up metric {label}")
                    require(keyed(nodes,"lol-kpi-participation").get("name") == "Participation aux éliminations : indisponible",
                            "unavailable kill participation must not be announced as a numeric statistic")
                    require(all(any(item.get("key") == k for item in nodes)
                                for k in ("lol-match-2", "lol-match-4", "lol-match-5")),
                            "incomplete match history")
                else:
                    require(coverage.endswith("1 / 1") or coverage.endswith("1 / 1 parties"), "Jinx filter not applied")
                    require("0 %" in labels and "1 / 1" in coverage, "wrong Jinx outcome rate")
                    require(any(n.get("key") == "lol-match-5" for n in nodes) and
                            not any(n.get("key") in {"lol-match-2","lol-match-4"} for n in nodes),
                            "Ahri leaked into Jinx match list")
                    # Rune may omit scrolled-off nodes from the platform tree; their logical
                    # paint semantics still stay tied to all three account rewards.
                    require(all(v in str(keyed(view["elements"], "lol-rank-chart-plot").get("label"))
                                for v in ("15 déc.", "16 déc.", "17 déc.", "-18 LP", "+22 LP")),
                            "filtered stats rewrote the all-account rank timeline")
            recorded.append({"case":name,"rune_sha256":sha(image)})
            print(f"{name}: verified", flush=True)
    spec = out / "12-pair.json"
    write_json(spec, [{
        "id":"12-league", "electron":"12-league.png", "rune":"12-league.png",
        "width":1280, "height":720, "locale":"fr", "scale":1,
        "state":"Owned Auréline fixture, League at top, EUW/284/3, Diamond IV 62 LP, Ahri x2, chronological LP -18/+22/+22",
    }])
    compare = subprocess.run(
        [sys.executable, "-B", str(HERE / "compare_pairs.py"), "--manifest",str(spec),
         "--electron",str(qa.REFERENCES),"--rune",str(staged),"--out",str(out/"comparison")],
        check=False,
    )
    require(compare.returncode in (0,1), f"pixel comparison exited {compare.returncode}")
    result = read_json(out/"comparison/report.json")["results"]
    require(len(result)==1 and result[0]["status"] in {"different","exact"}, "comparison missing or invalid")
    write_json(out/"verification.json",{"reference":ref,"exe_sha256":expected,"cases":recorded,"comparison":result[0]})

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
        require(re.fullmatch(r"[a-f0-9]{64}",expected) and sha(exe)==expected, "unexpected executable SHA-256")
        out.mkdir(parents=True, exist_ok=False)
        verify(exe,expected,out)
    except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
        parser.exit(2, f"Unverified League profile: {exc}\n")

if __name__ == "__main__":
    main()

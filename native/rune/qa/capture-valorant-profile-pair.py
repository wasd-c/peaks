#!/usr/bin/env python3
"""Pair the two owned Valorant reference profiles against a pinned Rune debug build."""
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
spec = importlib.util.spec_from_file_location("accounts_qa", HERE / "capture-account-pairs.py")
qa = importlib.util.module_from_spec(spec)
spec.loader.exec_module(qa)
require = qa.require
CASES = (
    ("11-valorant.png", "fr", (1280, 720)),
    ("24-valorant-en.png", "en", (1440, 900)),
)
ROWS = ("val-match-abyss", "val-match-ascent", "val-match-lotus")


def tap(t, key):
    return {"t": t, "key": key}


def scene(locale):
    if locale == "fr":
        return [tap(.28, "account-a"), tap(.66, "open-valorant-profile")], 5.0
    return [
        tap(.20, "settings"),
        tap(.47, "settings-appearance"),
        tap(.77, "settings-language-en"),
        tap(1.05, "accounts"),
        tap(1.32, "account-a"),
        tap(1.63, "open-valorant-profile"),
    ], 5.5


def keyed(nodes, key):
    found = [n for n in nodes if n.get("key") == key]
    require(len(found) == 1, f"expected one {key}, found {len(found)}")
    return found[0]


def validate(view, dims, locale, image):
    require(tuple(view["viewport"]) == dims and view.get("scale") == 1
            and view.get("reduced_motion") and not view.get("animating"), "wrong display conditions")
    tree = list(qa.walk(view["accessibility"]))
    elements = view["elements"]
    require(keyed(tree, "sidebar-current-account").get("name") == qa.FIRST, "wrong account")
    require("checked" in keyed(tree, "profile-game-valorant").get("states", []), "wrong game")
    names = {node["name"] for node in tree if node.get("name")}
    labels = {str(node.get("label") or node.get("text") or "") for node in elements}
    all_names = names | labels
    rank = keyed(elements, "valorant-current-rating")
    trend = keyed(elements, "valorant-rank-progression")
    x, y, w, h = rank["rect"]
    gx, gy, gw, gh = trend["rect"]
    target_w = 454 if locale == "fr" else 531
    require(abs(x-273) <= 1 and abs(y-169) <= 1 and abs(w-target_w) <= 9
            and abs(gx-x-w-16) <= 1 and abs(gy-y) <= 1
            and abs(gx+gw-(dims[0]-47)) <= 1 and h == gh,
            f"hero and graph do not occupy matched columns: {rank['rect']} / {trend['rect']}")
    with Image.open(image, formats=["PNG"]) as handle:
        frame = handle.convert("RGB")
        art = frame.crop((int(x+.58*w), int(y+7), int(x+w-4), int(y+h-35)))
        emblem = frame.crop((int(x+30), int(y+45), int(x+95), int(y+h-35)))
        green_pixels = sum(g > 80 and g > r*1.3 and g > b*1.10 for r,g,b in emblem.get_flattened_data())
        require(max(ImageStat.Stat(art).stddev) > 16 and green_pixels >= 110,
                "original Ascent/Omen art or Ascendant rank insignia not painted")
    for value in ("Ascendant 2", "74 RR", "+29 RR", "Omen × 3",
                  "Évolution du classement" if locale == "fr" else "Rank progression"):
        require(any(value in label for label in all_names), f"missing exact fixture/locale value {value!r}")
    actual_rows = [node.get("key") for node in elements if node.get("key") in ROWS]
    require(tuple(actual_rows) == ROWS, f"wrong match list or order {actual_rows}")
    for i, (arena, rr) in enumerate((("Abyss", "+21 RR"), ("Ascent", "-16 RR"), ("Lotus", "+24 RR"))):
        item = keyed(elements, ROWS[i])
        label = str(item.get("label", ""))
        require(arena in label and "13" in label and "8" in label and "24 / 13 / 6" in label,
                f"roster score or KDA mismatch in {label!r}")
        point = keyed(elements, f"valorant-rank-point-{2-i}")
        require(arena in str(point.get("label", "")) and rr in str(point.get("label", "")),
                f"RR point does not match the row {arena}: {point.get('label')!r}")
    for value in ("66,7%" if locale == "fr" else "66.7%", "318",
                  "31,1%" if locale == "fr" else "31.1%", "3 V" if locale == "fr" else "3 W"):
        require(any(value in label.replace(" %", "%") for label in all_names),
                f"missing aggregate/match value {value!r}")
    return {"scene": locale, "viewport": list(dims), "role_and_game": "owned-valorant",
            "rows": actual_rows, "rank_rect": rank["rect"], "graph_rect": trend["rect"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    try:
        require(sys.platform == "win32", "this recipe expects Windows")
        exe, out = args.exe.resolve(), args.out.resolve()
        checksum = args.sha256.lower()
        require(exe.is_relative_to(qa.TARGET) and exe.suffix.lower() == ".exe", "not a worktree executable")
        require(out != qa.TARGET and out.is_relative_to(qa.TARGET), "choose a fresh worktree target")
        require(re.fullmatch(r"[a-f0-9]{64}", checksum) and qa.sha(exe) == checksum,
                "unexpected executable SHA-256")
        manifest = qa.read_json(qa.REFERENCES / "manifest.json")
        require((manifest["data"], manifest["network"], manifest["motion"]) ==
                ("synthetic", "off", "reduced"), "unexpected reference provenance")
        out.mkdir(parents=True, exist_ok=False)
        captures = out / "captures"
        captures.mkdir()
        evidence, pairs = [], []
        with tempfile.TemporaryDirectory(prefix="isolated-", dir=out) as folder:
            temp = Path(folder)
            binary = temp / "peaks-rune.exe"
            shutil.copyfile(exe, binary)
            require(qa.sha(binary) == checksum, "executable modified during staging")
            for name, locale, dims in CASES:
                ref = next(x for x in manifest["frames"] if x["file"] == name)
                require((ref["locale"], ref["streamer"], ref["width"], ref["height"]) ==
                        (locale, False, *dims) and qa.sha(qa.REFERENCES / name) == ref["sha256"],
                        f"unexpected state of reference {name}")
                home = temp / locale
                home.mkdir()
                events, at = scene(locale)
                events.append({"t": at-.10, "type": "pointer-leave"})
                view, image = qa.capture(binary, home, captures, name, events, dims, at)
                entry = validate(view, dims, locale, image)
                evidence.append({"reference": ref, **entry, "candidate_sha256": qa.sha(image)})
                pairs.append({"id": Path(name).stem, "electron": name, "rune": name,
                              "width": dims[0], "height": dims[1], "locale": locale,
                              "scale": 1, "state": "Owned Aureline, Valorant; exact rank and three fixture matches"})
                qa.write_json(out / "validation.json", {"exe_sha256": checksum, "cases": evidence})
                print(f"{name}: verified", flush=True)
        pair_path = out / "pairs.json"
        qa.write_json(pair_path, pairs)
        run = subprocess.run([sys.executable, "-B", str(HERE / "compare_pairs.py"),
                              "--manifest", str(pair_path), "--electron", str(qa.REFERENCES),
                              "--rune", str(captures), "--out", str(out/"comparison")], check=False)
        require(run.returncode in (0, 1), f"pixel comparison failed with status {run.returncode}")
    except (ValueError, KeyError, OSError, StopIteration, subprocess.TimeoutExpired) as exc:
        parser.exit(2, f"Unverified Valorant profile: {exc}\n")


if __name__ == "__main__":
    main()

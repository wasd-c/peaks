"""Capture the two account parity inputs with Peaks Rune's headless Windows CLI only."""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageStat

ROOT = Path(__file__).resolve().parents[3]
TARGET = (ROOT / "native/rune/target").resolve()
REFERENCES = ROOT / "docs/rune-reference"

FIRST = "Aurélïne#EUW"
SECOND = "peaks#0001"
THIRD = "serein#quiet"
KEYS = {FIRST: "account-a", SECOND: "account-b", THIRD: "account-c"}
RANKS = {
    FIRST: [("League of Legends", "Diamant", "IV"), ("VALORANT", "Ascendant", "II"),
            ("Teamfight Tactics", "Émeraude", "II")],
    SECOND: [("League of Legends", "Émeraude", "I"), ("VALORANT", "Diamant", "III")],
    THIRD: [("League of Legends", "Platine", "II"), ("VALORANT", "Or", "II")],
}
SCENES = {
    "04-grid.png": ([], [FIRST, SECOND, THIRD], False),
    "05-carousel.png": ([{"t": 0.30, "key": "accounts-carousel"}], [THIRD, FIRST, SECOND], True),
}


def require(condition, note):
    if not condition:
        raise ValueError(note)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def write_json(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def walk(node):
    yield node
    for child in node.get("children", []):
        yield from walk(child)


def keyed(node, key):
    hits = [entry for entry in walk(node) if entry.get("key") == key]
    require(len(hits) == 1, f"expected one {key}, found {len(hits)}")
    return hits[0]


def validate_snapshot(view, dims, names, carousel):
    require(tuple(view["viewport"]) == dims and view["scale"] == 1, "wrong viewport/DPI")
    require(view["reduced_motion"] and view["dark_system"] and not view["animating"],
            "frame must be settled, dark and reduced-motion")
    scene = view["accessibility"]
    controls = {
        "accounts-filter": "Rechercher un compte",
        "accounts-grid": "Vue en grille",
        "accounts-carousel": "Vue en carrousel",
    }
    for key, name in controls.items():
        require(keyed(scene, key).get("name") == name, f"wrong control locale/role: {key}")
    require(keyed(scene, "accounts-filter").get("value", "") == "", "filter must be empty")
    keyed(scene, "accounts-add")
    require(keyed(scene, "sidebar-current-account").get("name") == FIRST, "wrong active sidebar account")
    rails = [node for node in walk(scene) if node.get("role") == "list"
             and node.get("name") == "Tes comptes Riot"]
    require(len(rails) == 1, "expected exactly one accounts collection")
    cards = [n for n in rails[0].get("children", []) if n.get("role") == "list-item"]
    require([card.get("name") for card in cards] == names, "unexpected account order/content")
    centres = []
    exposed_ranks = {}
    for card in cards:
        name = card["name"]
        portrait = keyed(card, KEYS[name])
        require(portrait.get("role") == "button" and portrait.get("name") == name,
                f"wrong profile link: {KEYS[name]}")
        x, y, w, h = portrait["bounds"]
        require(min(w, h) > 0 and x >= 248 and y >= 140 and x + w <= dims[0] and y + h <= dims[1],
                f"portrait outside content viewport: {KEYS[name]}")
        centres.append(round(x + w / 2, 2))
        ranks = [(group.get("name"),
                  next((n.get("name") for n in walk(group) if n.get("role") == "image"), None),
                  next((n.get("name") for n in walk(group) if n.get("role") == "label"), None))
                 for group in walk(card) if group.get("role") == "group" and group.get("name") in {"League of Legends", "VALORANT", "Teamfight Tactics"}]
        require(ranks == RANKS[name], f"wrong favourite/rank order for {KEYS[name]}: {ranks!r}")
        exposed_ranks[KEYS[name]] = ranks
        if name != THIRD:
            # A stalled boot worker can leave grey fallback portraits while the text asserts pass.
            require(not portrait.get("children"), f"unexpected fallback under {KEYS[name]}")
    require(centres == sorted(set(centres)), "visual order differs from semantic order")
    first = cards[names.index(FIRST)]
    for key, label in (("account-action", "Démarrer"), ("account-sign-out", "Se déconnecter"),
                       ("account-edit", "Modifier le compte")):
        require(keyed(first, key).get("name") == label, f"active account missing {label}")
        if carousel or key == "account-sign-out":
            keyed(scene, key)
    if not carousel:
        for index, name in enumerate((FIRST, SECOND, THIRD)):
            card = cards[names.index(name)]
            require(keyed(card, "account-action").get("name") == ("Démarrer", "Connecter", "Utiliser")[index],
                    f"wrong primary action for {KEYS[name]}")
            require(keyed(card, "account-edit").get("name") == "Modifier le compte",
                    f"missing edit action for {KEYS[name]}")
        layers = [item for item in view["elements"] if item.get("key") == "account-card-actions"]
        require(len(layers) == 3, "expected three distinct grid action layers")
        for letter in ("a", "b", "c"):
            layer = [item for item in layers if item.get("path", "").endswith(f"card-{letter}/account-card-actions")]
            require(len(layer) == 1 and layer[0].get("opacity") == (1.0 if letter == "a" else 0.0),
                    f"unexpected resting visibility of {letter} actions")
    if carousel:
        keyed(scene, "accounts-prev")
        keyed(scene, "accounts-next")
        require(any(node.get("name") == "1 / 3" for node in walk(scene)), "not on first carousel slide")
        require(centres[0] < centres[1] < centres[2], "active slide not in the middle")
    else:
        require(not any(node.get("key") in {"accounts-prev", "accounts-next"} for node in walk(scene)),
                "carousel controls rendered in grid")
    return {"order": [KEYS[n] for n in names], "active": KEYS[FIRST], "portrait_center_x": centres,
            "ranks": exposed_ranks, "warnings": view.get("warnings", []),
            "reduced_motion": view["reduced_motion"]}


def capture(exe, work, case_dir, filename, events, dims, at=1.80):
    script = case_dir / (Path(filename).stem + "-script.json")
    snapshot = case_dir / filename
    tree = snapshot.with_suffix(".json")
    write_json(script, events)
    env = {k: v for k, v in os.environ.items() if not k.startswith(("PEAKS_", "RIOT_", "RUNE_"))}
    for key in ("APPDATA", "LOCALAPPDATA", "USERPROFILE", "HOME", "TEMP", "TMP"):
        path = work / key.lower()
        path.mkdir()
        env[key] = str(path)
    env.update(RUNE_CPU_FIRST="only", PEAKS_DEMO="1")
    run = subprocess.run(
        [str(exe), "--script", str(script), "--realtime", "--size", f"{dims[0]}x{dims[1]}",
         "--scale", "1", "--prefer", "reduce-motion", "--at", str(at), "--snap", str(snapshot),
         "--tree", str(tree)],
        cwd=work, env=env,
        creationflags=subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS,
        timeout=30, text=True, encoding="utf-8", errors="replace", capture_output=True,
    )
    require(run.returncode == 0, f"{filename}: native headless exited {run.returncode}: {run.stderr[-1200:]}")
    require(snapshot.is_file() and tree.is_file(), f"{filename}: missing headless output: {run.stderr[-1200:]}")
    with Image.open(snapshot, formats=["PNG"]) as frame:
        require(frame.size == dims, f"{filename}: wrong PNG dimensions")
        require(max(ImageStat.Stat(frame.convert("RGB")).stddev) > 5, f"{filename}: blank frame")
    return read_json(tree), snapshot


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    exe, out = args.exe.resolve(), args.out.resolve()
    try:
        require(sys.platform == "win32", "the recipe expects native Windows")
        require(exe.is_relative_to(TARGET) and exe.suffix.lower() == ".exe",
                "only a worktree Peaks Rune executable may run")
        require(out != TARGET and out.is_relative_to(TARGET), "choose a fresh output below native/rune/target")
        require(re.fullmatch(r"[a-fA-F0-9]{64}", args.sha256) and sha(exe) == args.sha256.lower(),
                "unexpected executable SHA-256")
        source = read_json(REFERENCES / "manifest.json")
        require((source["data"], source["network"], source["motion"]) == ("synthetic", "off", "reduced"),
                "unexpected Electron source")
        reference = {frame["file"]: frame for frame in source["frames"]}
        out.mkdir(parents=True, exist_ok=False)
        staged_cases = out / "captures"
        staged_cases.mkdir()
        checked = []
        cases = []
        with tempfile.TemporaryDirectory(prefix="isolated-", dir=out) as temp:
            temporary = Path(temp)
            staged = temporary / "peaks-rune.exe"
            shutil.copyfile(exe, staged)
            require(sha(staged) == args.sha256.lower(), "binary changed while staging")
            for filename, (events, order, carousel) in SCENES.items():
                ref = reference[filename]
                require(ref["locale"] == "fr" and not ref["streamer"], "unexpected reference locale/privacy")
                require(sha(REFERENCES / filename) == ref["sha256"], f"changed reference: {filename}")
                dims = ref["width"], ref["height"]
                work = temporary / Path(filename).stem
                work.mkdir()
                state, snapshot = capture(staged, work, staged_cases, filename, events, dims)
                checked.append({"file": filename, "electron_sha256": ref["sha256"],
                                "rune_sha256": sha(snapshot),
                                **validate_snapshot(state, dims, order, carousel)})
                cases.append({"id": Path(filename).stem, "electron": filename, "rune": filename,
                              "width": dims[0], "height": dims[1], "locale": "fr", "scale": 1,
                              "state": "Comptes demo non filtres; actif A; carrousel 1 sur 3" if carousel
                              else "Comptes demo non filtres; actif A; ordre grille A/B/C"})
        write_json(out / "capture-evidence.json", {"exe_sha256": args.sha256.lower(), "cases": checked})
        manifest = out / "pair-manifest.json"
        write_json(manifest, cases)
        compared = subprocess.run(
            [sys.executable, "-B", str(Path(__file__).with_name("compare_pairs.py")),
             "--manifest", str(manifest), "--electron", str(REFERENCES), "--rune", str(staged_cases),
             "--out", str(out / "comparison")], check=False,
        )
        require(compared.returncode in (0, 1), f"pixel comparator exited {compared.returncode}")
        pairs = read_json(out / "comparison/report.json")["results"]
        require(len(pairs) == 2 and all(pair["status"] in {"different", "exact"} for pair in pairs),
                "comparison is missing or invalid")
        print("2/2 paired account states: ordered identities, rank slots, viewport and active controls verified.")
    except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
        parser.exit(2, f"Unpaired accounts: {exc}\n")


if __name__ == "__main__":
    main()
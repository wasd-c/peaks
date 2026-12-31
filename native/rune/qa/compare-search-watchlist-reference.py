"""Compare full-size synthetic FR search and watchlist captures to Electron.

Read only the declared historical reference and worktree target captures.
No UI, live process, profile data, network, resizing or registration.
"""
import argparse
import hashlib
import json
import struct
from pathlib import Path
from PIL import Image, ImageChops

CRATE = Path(__file__).resolve().parents[1]
TARGET = (CRATE / "target").resolve()
REFERENCE = CRATE.parents[1] / "docs" / "rune-reference"
SCENES = ("14-search", "15-watchlist")
SIZE = (1080, 680)
REGIONS = {
    "full": (0, 0, *SIZE),
    "workspace": (248, 76, 1068, 668),
    "body": (272, 165, 1044, 452),
}
WITNESS = {
    "14-search": ("riot-id", "search-recent-1", "search-recent-2"),
    "15-watchlist": ("watch-filter", "watch-results", "watch-player-1", "watch-player-2", "watch-player-3"),
}


def read_tree(path):
    tree = json.loads(path.read_text(encoding="utf-8"))
    def walk(node):
        yield node
        for child in node.get("children", ()):
            yield from walk(child)
    return {n["key"]: n for n in walk(tree) if n.get("key")}


def read_raw(path):
    raw = path.read_bytes()
    if len(raw) != 8 + SIZE[0] * SIZE[1] * 4 or struct.unpack_from("<II", raw) != SIZE:
        raise ValueError(f"{path.name}: expected full 1080x680 RGBA")
    return Image.frombytes("RGBA", SIZE, raw[8:]).convert("RGB")


def metrics(reference, candidate):
    out = {}
    for label, box in REGIONS.items():
        delta = ImageChops.difference(reference.crop(box), candidate.crop(box))
        r, g, b = delta.split()
        hist = ImageChops.lighter(ImageChops.lighter(r, g), b).histogram()
        n = sum(hist)
        out[label] = {
            "pixels": n,
            "changed_pct": round(100 * (n - hist[0]) / n, 5),
            "delta_gt_8_pct": round(100 * sum(hist[9:]) / n, 5),
            "mean_max_channel_delta": round(sum(i * count for i, count in enumerate(hist)) / n, 5),
        }
    return out


def resolve_target(dir):
    path = dir.resolve(strict=True)
    if not path.is_dir() or path == TARGET or not path.is_relative_to(TARGET):
        raise ValueError("use an existing capture directory below native/rune/target")
    return path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path, help="directory with test-generated 14/15 RGBA and trees")
    parser.add_argument("--baseline", type=Path, help="optional older full-size captures as PNG")
    arg = parser.parse_args()
    candidate = resolve_target(arg.candidate)
    baseline = resolve_target(arg.baseline) if arg.baseline else None
    manifest = json.loads((REFERENCE / "manifest.json").read_text(encoding="utf-8"))
    frames = {row["file"]: row for row in manifest["frames"]}
    results = []
    for case in SCENES:
        reference_png = REFERENCE / f"{case}.png"
        receipt = frames[reference_png.name]
        if receipt["locale"] != "fr" or (receipt["width"], receipt["height"]) != SIZE:
            raise ValueError(f"{case}: wrong reference state")
        if hashlib.sha256(reference_png.read_bytes()).hexdigest() != receipt["sha256"]:
            raise ValueError(f"{case}: changed reference")
        with Image.open(reference_png) as image:
            if image.size != SIZE:
                raise ValueError(f"{case}: reference size")
            ref = image.convert("RGB")
        tree = read_tree(candidate / f"{case}.tree.json")
        missing = [key for key in WITNESS[case] if key not in tree]
        if missing:
            raise ValueError(f"{case}: missing state evidence {missing}")
        details = {key: tree[key]["bounds"] for key in WITNESS[case]}
        if case == "14-search":
            if "focused" not in tree["riot-id"].get("states", ()):
                raise ValueError("search: reference has a focused empty input")
            if tree["search-recent-1"].get("name") != "quietly#EUW":
                raise ValueError("search: incorrect fixture")
        else:
            if not all(name in tree[key].get("name", "") for name, key in zip(
                ("quietly#EUW", "lumen#soft", "nori#000"),
                ("watch-player-1", "watch-player-2", "watch-player-3"), strict=True)):
                raise ValueError("watchlist: not the reference fixture")
        raw = candidate / f"{case}.rgba"
        row = {
            "scene": case,
            "candidate_sha256": hashlib.sha256(raw.read_bytes()).hexdigest(),
            "anchors": details,
            "candidate": metrics(ref, read_raw(raw)),
        }
        if baseline:
            with Image.open(baseline / f"{case}.png") as image:
                if image.size != SIZE:
                    raise ValueError(f"{case}: baseline size")
                row["baseline"] = metrics(ref, image.convert("RGB"))
        results.append(row)
    print(json.dumps({"locale": "fr", "size": SIZE, "scale": 1,
                      "threshold_diagnostic_only": 8, "resized": False,
                      "results": results}, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

"""Compare the two real Rune pane captures made by isolated test binaries."""

import argparse
import hashlib
import json
import struct
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
TARGET = (ROOT / "target").resolve()
THRESHOLD_PERCENT = 0.5


def file_in_run(run: Path, name: str) -> Path:
    path = (run / name).resolve(strict=True)
    if path.parent != run or not path.is_file():
        raise ValueError(f"{name}: not an in-lab capture")
    return path


def image(run: Path, name: str) -> tuple[tuple[int, int], bytes, str]:
    path = file_in_run(run, name)
    with path.open("rb") as stream:
        raw = stream.read(8 + 4 * 2048 * 2048 + 1)
    if len(raw) < 8:
        raise ValueError(f"{name}: truncated capture")
    w, h = struct.unpack_from("<II", raw)
    if not (1 <= w <= 2048 and 1 <= h <= 2048) or len(raw) != 8 + w * h * 4:
        raise ValueError(f"{name}: invalid capture dimensions")
    return (w, h), raw[8:], hashlib.sha256(raw).hexdigest()


def walk(node):
    yield node
    for child in node.get("children", []):
        yield from walk(child)


def node(tree, key):
    matches = [n for n in walk(tree) if n.get("key") == key]
    if len(matches) != 1:
        raise ValueError(f"{key}: expected one accessible node, found {len(matches)}")
    return matches[0]


def local_rect(node, origin):
    x, y, w, h = node["bounds"]
    return [round(x - origin[0], 3), round(y - origin[1], 3), w, h]


def layout(run: Path, scene: str) -> dict:
    preview = json.loads(file_in_run(run, f"preview-{scene}.tree.json").read_text(encoding="utf-8"))
    product = json.loads(file_in_run(run, f"product-{scene}.tree.json").read_text(encoding="utf-8"))
    pr = node(preview, "preview-watchlist-page")["bounds"]
    nr = node(product, "product-watchlist")["bounds"]
    keys = [
        ("preview-watchlist-heading", "product-watchlist-heading"),
        ("watch-filter", "product-watch-filter"),
    ]
    if scene == "filtered":
        keys += [("watch-clear", "product-watch-clear"), ("watch-player-3", "product-followed-2")]
    else:
        keys += [(f"watch-player-{n + 1}", f"product-followed-{n}") for n in range(3)]
    pairs = []
    for a, b in keys:
        left, right = node(preview, a), node(product, b)
        lr, rr = local_rect(left, pr), local_rect(right, nr)
        labels_match = left["name"] == right["name"]
        role_matches = left["role"] == right["role"]
        delta = max(abs(x - y) for x, y in zip(lr, rr, strict=True))
        pairs.append({"key": b, "preview_rect": lr, "product_rect": rr,
                      "label_matches": labels_match, "role_matches": role_matches,
                      "max_delta_pt": round(delta, 3)})
    return {"actual_pane_origins": [pr[:2], nr[:2]], "pairs": pairs,
            "matched": all(p["role_matches"] and p["label_matches"] and p["max_delta_pt"] <= 0.1 for p in pairs)}


def compare(run: Path, scene: str) -> dict:
    preview, preview_rgba, before_sha = image(run, f"preview-{scene}.rgba")
    product, product_rgba, after_sha = image(run, f"product-{scene}.rgba")
    width, height = preview
    if preview != product or height < 340:
        raise ValueError(f"{scene}: unequal panes or incomplete page: {preview} vs {product}")
    changed = above8 = 0
    for i in range(0, width * height * 4, 4):
        a = preview_rgba[i:i + 4]
        b = product_rgba[i:i + 4]
        if a != b:
            changed += 1
            above8 += any(abs(x - y) > 8 for x, y in zip(a, b, strict=True))
    anchors = layout(run, scene)
    percent = 100 * above8 / (width * height)
    return {
        "scene": scene,
        "preview": {"size": preview, "sha256": before_sha},
        "product": {"size": product, "sha256": after_sha},
        "compared": [width, height],
        "unequal": changed,
        "max_channel_delta_gt_8": above8,
        "pixel_identical": changed == 0,
        "delta_gt_8_percent": round(percent, 4),
        "layout": anchors,
        "matched": percent <= THRESHOLD_PERCENT and anchors["matched"],
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path)
    args = parser.parse_args()
    run = args.run.resolve(strict=True)
    if not run.is_dir() or not run.is_relative_to(TARGET) or run == TARGET:
        parser.error("run must be an existing test output under native/rune/target")
    try:
        results = [compare(run, scene) for scene in ["all", "filtered"]]
    except (ValueError, OSError, KeyError) as exc:
        parser.error(str(exc))
    print(json.dumps(results, ensure_ascii=False, indent=2))
    return int(not all(item["matched"] for item in results))


if __name__ == "__main__":
    raise SystemExit(main())

"""Compare native account bodies, or the common carousel layout."""

import argparse
import hashlib
import json
import struct
from pathlib import Path

TARGET = (Path(__file__).resolve().parents[1] / "target").resolve()


def load(run, name):
    path = (run / name).resolve(strict=True)
    if path.parent != run or not path.is_file() or path.stat().st_size > 8_000_000:
        raise ValueError(f"invalid capture: {name}")
    return path.read_bytes()


def node(tree, key):
    def walk(element):
        if element.get("key") == key:
            yield element
        for child in element.get("children", []):
            yield from walk(child)
    matches = list(walk(tree))
    if len(matches) != 1:
        raise ValueError(f"{key}: expected one node, found {len(matches)}")
    return matches[0]


def relative(tree, root, child):
    rx, ry, _, _ = node(tree, root)["bounds"]
    x, y, w, h = node(tree, child)["bounds"]
    return [round(x-rx, 3), round(y-ry, 3), w, h]


def run_pair(run, index, slot):
    preview = load(run, f"preview-{slot}.rgba")
    product = load(run, f"product-{slot}.rgba")
    ps, ns = struct.unpack_from("<II", preview), struct.unpack_from("<II", product)
    if ps != ns or len(preview) != 8 + ps[0] * ps[1] * 4 or len(product) != len(preview):
        raise ValueError(f"{slot}: invalid or unequal captures {ps} and {ns}")
    before = json.loads(load(run, f"preview-{slot}.tree.json"))
    after = json.loads(load(run, f"product-{slot}.tree.json"))
    geometry = []
    for a, b in [(f"preview-account-face-{index}", f"product-account-face-{index}"),
                 (f"account-{slot}", f"product-account-{index}")]:
        left = relative(before, "preview-account-grid", a)
        right = relative(after, "product-account-grid-0", b)
        geometry.append({"key": b, "preview": left, "product": right,
                         "max_delta_pt": round(max(abs(i-j) for i,j in zip(left,right,strict=True)),3)})
    changed = above8 = 0
    max_delta = 0
    for i in range(8, len(preview), 4):
        a, b = preview[i:i+4], product[i:i+4]
        if a != b:
            changed += 1
            delta = max(abs(x-y) for x,y in zip(a,b,strict=True))
            above8 += delta > 8
            max_delta = max(delta, max_delta)
    pct = 100 * above8 / (ps[0] * ps[1])
    return {"card":slot, "size":ps, "geometry":geometry,
            "unequal_pixels":changed, "pixels_delta_gt_8":above8, "percent_gt_8":round(pct,4),
            "max_channel_delta":max_delta, "pixel_identical":changed==0,
            "source_sha256":[hashlib.sha256(data).hexdigest() for data in [preview,product]],
            "matched":changed==0 and all(item["max_delta_pt"]==0.0 for item in geometry)}


def carousel_pair(run, step, order):
    before = json.loads(load(run, f"preview-carousel-{step}.tree.json"))
    after = json.loads(load(run, f"product-carousel-{step}.tree.json"))
    geometry = []
    for index in order:
        left = relative(before, "preview-account-carousel", f"card-{'abc'[index]}")
        right = relative(after, "product-accounts-carousel", f"product-carousel-card-{index}")
        expected = 366 if index == order[1] else 322
        if left[3] != expected or right[3] != expected:
            raise ValueError(f"{step}: wrong active card height for {index}: {left} vs {right}")
        geometry.append({"index":index, "preview":left, "product":right,
                         "max_delta_pt":round(max(abs(i-j) for i,j in zip(left,right,strict=True)),3)})
    if not all(geometry[i]["product"][0] < geometry[i+1]["product"][0] for i in range(2)):
        raise ValueError(f"{step}: wrong carousel ordering")
    # Rune rounds each absolute position to a tenth in its exported tree.
    # Subtracting different host origins can add one unit of that rounding.
    return {"carousel":step, "geometry":geometry, "tolerance_pt":0.1,
            "matched":all(item["max_delta_pt"]<=0.1 for item in geometry)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path)
    parser.add_argument("--carousel", action="store_true", help="compare geometry, not card interiors")
    args = parser.parse_args()
    root = args.run.resolve(strict=True)
    if not root.is_dir() or root == TARGET or not root.is_relative_to(TARGET):
        parser.error("expected a test output directory in native/rune/target")
    try:
        if args.carousel:
            proof = [carousel_pair(root,"first",(2,0,1)), carousel_pair(root,"next",(0,1,2))]
        else:
            proof = [run_pair(root,i,slot) for i,slot in enumerate(("a","b","c"))]
    except (KeyError, ValueError, OSError, struct.error) as exc:
        parser.error(str(exc))
    print(json.dumps(proof,indent=2))
    return int(not all(row["matched"] for row in proof))


if __name__ == "__main__":
    raise SystemExit(main())

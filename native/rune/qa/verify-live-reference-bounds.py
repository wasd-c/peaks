"""Compare already captured, synthetic #17/#18 roster frames to reference bounds.
Never starts an application, a compiler, the desktop or a clipboard.
"""
from pathlib import Path
import argparse
import importlib.util
import json
import re

from PIL import Image, ImageChops

HERE = Path(__file__).resolve().parent
LOAD = importlib.util.spec_from_file_location("live_qa", HERE / "capture-streamer-reference.py")
live = importlib.util.module_from_spec(LOAD)
assert LOAD.loader is not None
LOAD.loader.exec_module(live)
qa = live.qa

# Absolute pixel ROIs measured in the unchanged synthetic Electron PNGs, not an
# assumed font box. They isolate metric text from rank art and the disclosure.
REFERENCE = {
    "17-live": ((1080, 680), False, {"14 / 11 / 3": (469, 327, 542, 350),
                                   "259": (566, 327, 601, 350)}),
    "18-streamer": ((1280, 720), True, {"14 / 11 / 3": (516, 327, 593, 350),
                                      "259": (620, 327, 654, 350),
                                      "165": (662, 327, 694, 350)}),
}


def ink_left(im, box, at_least=10):
    left, top, right, bottom = box
    points = [x for x in range(left, right) for y in range(top, bottom)
              if min(im.getpixel((x, y))) >= 140]
    qa.require(len(points) >= at_least, "missing expected foreground pixels")
    return min(points)


def check(name, directory, aligned):
    dims, private, crops = REFERENCE[name]
    tree = qa.read_json(directory / f"{name}.json")
    # Keep the existing 10 fixture rows, 2 alias groups and column cutoffs.
    live.validate(tree, dims, private, private, False, False)
    root = tree["accessibility"]
    bounds = [qa.keyed(root, f"live-row-{i}")["bounds"] for i in range(10)]
    right_names = {"14 / 11 / 3": "16 / 12 / 3", "259": "290", "165": "185"}
    shift = 495 if private else 391
    other = {right_names[label]: (left + shift, top, right + shift, bottom)
             for label, (left, top, right, bottom) in crops.items()}
    measured = {**crops, **other}
    values = {n.get("name"): n["bounds"]
              for index, labels in ((0, crops), (5, other))
              for n in qa.walk(qa.keyed(root, f"live-row-{index}"))
              if n.get("role") == "label" and n.get("name") in labels}
    qa.require(set(values) == set(measured), "missing measured fixture values")
    png = directory / f"{name}.png"
    ref = qa.REFERENCES / f"{name}.png"
    manifest = qa.read_json(qa.REFERENCES / "manifest.json")
    scene = next(f for f in manifest["frames"] if f["file"] == ref.name)
    qa.require(qa.sha(ref) == scene["sha256"] and
               (scene["locale"], scene["streamer"], scene["width"], scene["height"]) ==
               ("fr", private, *dims), "wrong reference SHA/state")

    glyphs = [e for e in tree["elements"] if e.get("key") == "live-row-disclosure-glyph"]
    ordering = [e for e in tree["elements"] if re.fullmatch(r"live-reorder-[0-9]+", e.get("key") or "")]
    with Image.open(ref) as reference, Image.open(png) as candidate:
        ref_rgb, app_rgb = reference.convert("RGB"), candidate.convert("RGB")
        qa.require(ref_rgb.size == app_rgb.size == dims, "unsupported rescale")
        lefts = {label: ink_left(ref_rgb, box) for label, box in measured.items()}
        plane = (272, 228, dims[0] - 36, 596)
        diff = ImageChops.difference(ref_rgb.crop(plane), app_rgb.crop(plane))
        r, g, b = diff.split()
        channel_max = ImageChops.lighter(ImageChops.lighter(r, g), b)
        above8 = 100.0 * sum(channel_max.histogram()[9:]) / (diff.width * diff.height)
        if aligned:
            # Transparent decoration or an empty gutter is not visual proof.
            for e in glyphs:
                x, y, w, h = e["rect"]
                box = (round(max(x, x + w - 18)), round(y + h / 2 - 7),
                       round(x + w - 3), round(y + h / 2 + 7))
                ink_left(app_rgb, box, at_least=4)
    gaps = {label: round(values[label][0] - lefts[label], 1) for label in measured}

    if aligned:
        reference_rows = [310, 367, 424, 481, 538] * 2
        qa.require(all(abs(rect[1] - y) <= 2 and abs(rect[3] - 56) <= 1
                       for rect, y in zip(bounds, reference_rows, strict=True)),
                   "roster row bands still displaced")
        qa.require(all(abs(v) <= 12 for v in gaps.values()), "metric rail still displaced")
        width = 17 if ordering else 34
        qa.require(len(glyphs) == 10 and all(abs(g["rect"][2] - width) <= .1 and not g["focusable"]
                                           for g in glyphs),
                   "disclosure gutter missing or duplicated")
        if ordering:
            qa.require(len(ordering) == 10 and all(abs(el["rect"][2] - 17) <= .1 and el["focusable"]
                                                  for el in ordering),
                       "order controls changed the fixed-width right lane")
        qa.require(not any(n.get("key") == "live-row-disclosure-glyph" for n in qa.walk(root)),
                   "decorative glyph created an extra keyboard target")

    return {"case": name, "synthetic_state_valid": True, "metric_dx_to_reference_ink": gaps,
            "row_y": [r[1] for r in bounds], "row_height": [r[3] for r in bounds],
            "roster_crop_delta_above_8_pct": round(above8, 5)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("captures", type=Path, help="directory with known synthetic JSON+PNG pairs")
    parser.add_argument("--aligned", action="store_true", help="enforce the proposed visual bounds")
    args = parser.parse_args()
    try:
        cases = [check(name, args.captures, args.aligned) for name in REFERENCE]
    except (ValueError, KeyError, OSError) as exc:
        parser.exit(1, f"invalid live bounds evidence: {exc}\n")
    print(json.dumps(cases, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()

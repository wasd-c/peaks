#!/usr/bin/env python3
"""Compare already captured, named UI states without resizing or copying inputs."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import sys

from PIL import Image, ImageChops


def inside(root, rel):
    if not isinstance(rel, str) or not re.fullmatch(r"[A-Za-z0-9._/-]+", rel):
        raise ValueError("use relative PNG paths with safe file names")
    relative = Path(rel)
    if relative.is_absolute() or ".." in relative.parts or relative.suffix.lower() != ".png":
        raise ValueError("image path must be a relative PNG")
    path = root.joinpath(relative).resolve()
    if not path.is_relative_to(root):
        raise ValueError("image is outside its root")
    return path


def row_delta(reference, candidate, artifact_path, threshold):
    delta = ImageChops.difference(reference, candidate)
    channels = delta.split()
    maximum = channels[0]
    for ch in channels[1:]:
        maximum = ImageChops.lighter(maximum, ch)
    histogram = maximum.histogram()
    total = sum(histogram)
    changed = total - histogram[0]
    over = sum(histogram[threshold + 1:])
    bbox = maximum.getbbox()
    # Pure heat map; don't copy sensitive reference pixels into the report.
    if changed:
        hot = maximum.point(lambda n: min(255, n * 4))
        dark = Image.new("L", hot.size, 0)
        Image.merge("RGB", (hot, dark, dark)).save(artifact_path, optimize=True)
    return {
        "exact": changed == 0,
        "changed_pixels": changed,
        "pixels_above_diagnostic_threshold": over,
        "changed_pct": round(changed * 100.0 / total, 5),
        "above_threshold_pct": round(over * 100.0 / total, 5),
        "mean_max_channel_delta": round(sum(i * n for i, n in enumerate(histogram)) / total, 5),
        "bbox": list(bbox) if bbox else None,
        "heat_map": artifact_path.name if changed else None,
    }


def compare(manifest, electron_root, rune_root, output, threshold):
    electron_root, rune_root = (Path(dir).resolve(strict=True) for dir in (electron_root, rune_root))
    if not electron_root.is_dir() or not rune_root.is_dir():
        raise ValueError("both image roots must be directories")
    if electron_root == rune_root:
        raise ValueError("reference and candidate images must have distinct roots")
    output = Path(output).resolve()
    if output.is_relative_to(electron_root) or output.is_relative_to(rune_root):
        raise ValueError("output must not be within either input root")
    pairs = json.loads(Path(manifest).read_text(encoding="utf-8-sig"))
    if not isinstance(pairs, list) or not pairs or len(pairs) > 250:
        raise ValueError("expected 1 to 250 declared state pairs")
    output.mkdir(mode=0o700, parents=True, exist_ok=False)
    seen = set()
    rows = []
    for case in pairs:
        uid = case["id"]
        if not isinstance(uid, str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,80}", uid) or uid in seen:
            raise ValueError("each case needs a distinct safe id")
        seen.add(uid)
        for key in ("state", "locale"):
            if not isinstance(case.get(key), str) or not case[key].strip():
                raise ValueError(f"{uid}: {key} must be declared")
        scale = case["scale"]
        if not isinstance(scale, (int, float)) or not 0.5 <= scale <= 5:
            raise ValueError(f"{uid}: invalid scale")
        width, height = case["width"], case["height"]
        if type(width) is not int or type(height) is not int or not (1 <= width <= 8192 and 1 <= height <= 8192 and width*height <= 24000000):
            raise ValueError(f"{uid}: invalid expected dimensions")
        paths = {
            "electron": inside(electron_root, case["electron"]),
            "rune": inside(rune_root, case["rune"]),
        }
        pair = {k: case[k] for k in ("id", "state", "locale", "scale", "width", "height")}
        pair["inputs"] = {"electron": case["electron"], "rune": case["rune"]}
        missing = [k for k, path in paths.items() if not path.is_file()]
        if missing:
            rows.append({**pair, "status": "missing", "missing": missing})
            continue
        if paths["electron"].samefile(paths["rune"]):
            rows.append({**pair, "status": "invalid-shared-input"})
            continue
        try:
            with Image.open(paths["electron"], formats=["PNG"]) as ref, Image.open(paths["rune"], formats=["PNG"]) as candidate:
                if ref.size != (width,height) or candidate.size != (width,height):
                    rows.append({
                        **pair, "status": "size-mismatch",
                        "actual_sizes": {"electron": list(ref.size), "rune": list(candidate.size)},
                    })
                    continue
                files = {k: hashlib.sha256(path.read_bytes()).hexdigest() for k, path in paths.items()}
                metric = row_delta(ref.convert("RGBA"), candidate.convert("RGBA"), output / f"{uid}-delta.png", threshold)
                rows.append({**pair, "status": "exact" if metric["exact"] else "different", "sha256": files, **metric})
        except (OSError, ValueError, Image.DecompressionBombError):
            rows.append({**pair, "status": "invalid-image"})
    passed = all(row["status"] == "exact" for row in rows)
    # This proves agreement for paired still pixels only, never interactive parity.
    (output / "report.json").write_text(json.dumps({
        "pixel_exact_for_declared_cases": passed,
        "threshold_is_diagnostic_only": threshold,
        "no_resize": True,
        "state_locale_scale_are_declared_by_the_capture_harness": True,
        "case_count": len(rows),
        "results": rows,
    }, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return passed, rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", required=True, type=Path)
    parser.add_argument("--electron", required=True, type=Path)
    parser.add_argument("--rune", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--diagnostic-threshold", default=8, choices=range(0, 33), type=int)
    args = parser.parse_args()
    try:
        ok, pairs = compare(args.manifest, args.electron, args.rune, args.out, args.diagnostic_threshold)
    except (ValueError, KeyError, TypeError, OSError) as exc:
        print(f"Invalid visual audit: {exc}", file=sys.stderr)
        return 2
    exact = sum(pair["status"] == "exact" for pair in pairs)
    print(f"{exact}/{len(pairs)} exact pairs; report.json + delta-only images")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())

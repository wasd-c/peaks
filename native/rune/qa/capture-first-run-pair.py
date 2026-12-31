"""Verify the explicit synthetic first run on a frozen Windows debug binary."""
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

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
TARGET = ROOT / "native/rune/target"
REFERENCES = ROOT / "docs/rune-reference"
DIMS = (1280, 720)
UNEXPECTED_INPUT = "INVALID-SYNTHETIC-INPUT"


def require(condition, note):
    if not condition:
        raise ValueError(note)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def write(path, value):
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def walk(node):
    yield node
    for child in node.get("children", []):
        yield from walk(child)


def tap(t, key):
    return {"t": t, "key": key}


def capture(exe, home, out, name, events, at):
    script = out / f"{name}-script.json"
    png = out / f"{name}.png"
    tree = out / f"{name}.json"
    write(script, events)
    env = {k: v for k, v in os.environ.items() if not k.startswith(("PEAKS_", "RIOT_", "RUNE_"))}
    profiles = []
    for key in ("APPDATA", "LOCALAPPDATA", "USERPROFILE", "HOME", "TEMP", "TMP"):
        path = home / key.lower()
        path.mkdir()
        profiles.append(path)
        env[key] = str(path)
    env.update(RUNE_CPU_FIRST="only", PEAKS_DEMO="1")
    run = subprocess.run(
        [str(exe), "--peaks-preview-first-run", "--script", str(script), "--realtime",
         "--size", "1280x720", "--scale", "1", "--prefer", "reduce-motion", "--at", str(at),
         "--snap", str(png), "--tree", str(tree)],
        cwd=home, env=env, creationflags=subprocess.CREATE_NO_WINDOW,
        timeout=30, encoding="utf-8", errors="replace", capture_output=True,
    )
    require(run.returncode == 0 and png.is_file() and tree.is_file(),
            f"{name}: headless returned {run.returncode}: {run.stderr[-1200:]}")
    require(all(not any(path.iterdir()) for path in profiles), f"{name}: demo wrote in its isolated profiles")
    view = read(tree)
    require(tuple(view["viewport"]) == DIMS and view["scale"] == 1 and view["reduced_motion"]
            and not view["animating"], f"{name}: unstable or wrong viewport")
    require(UNEXPECTED_INPUT not in tree.read_text(encoding="utf-8-sig"), "unexpected content leaked")
    with Image.open(png, formats=["PNG"]) as frame:
        require(frame.size == DIMS, f"{name}: invalid PNG")
        art = frame.convert("RGB").crop((655, 80, 1240, 565))
        if name == "01-onboarding":
            require(max(ImageStat.Stat(art).stddev) > 20, "artwork never loaded")
    return view, png


def evaluate(view, step, dots=None, mismatch=False, language="fr"):
    nodes = list(walk(view["accessibility"]))
    found = {n["key"]: n for n in nodes if "key" in n}
    labels = [node.get("name", "") for node in nodes]
    require("preview-first-run" in found, "the explicit first-run root is not active")
    require(f"onboarding-{step}" in found, f"wrong onboarding stage, expected {step}")
    require(not any(n.get("role") in {"text-field", "textbox", "secure-text-field"} for n in nodes),
            "first run must not accept editable or secret input")
    require(not any(k in found for k in ("account-a", "accounts", "accounts-filter", "preview-pin", "preview-lock")),
            "real workspace/coffer path on onboarding root")
    if step == "welcome":
        titles = {"fr": "Bienvenue sur Peaks", "en": "Welcome to Peaks", "ko": "Peaks에 오신 것을 환영해요"}
        starts = {"fr": "Commencer", "en": "Get started", "ko": "시작하기"}
        require(titles[language] in labels and found["onboarding-start"].get("name") == starts[language],
                "wrong onboarding copy/locale")
        require({"onboarding-world", "onboarding-ascent"} <= {n.get("key") for n in view["elements"]},
                "artwork panel not mounted")
        art = [n for n in view["elements"] if n.get("key") == "onboarding-ascent"]
        require(len(art) == 1 and tuple(art[0].get("rect", ())) == (640.0, 16.0, 624.0, 688.0),
                "art panel must start at the midline, with the reference right edge and padding")
        require("onboarding-submit" not in found, "unexpected form at welcome")
    if step in {"create", "confirm"}:
        require("onboarding-submit" in found and "onboarding-mask" in found, "missing masked demo controls")
        require(found["onboarding-mask"].get("name") == f"{dots} sur 4 points masqués", "dots not cleared or masked")
        dots_in_paint = [n for n in view["elements"] if n.get("key", "").startswith("mask-dot-")]
        expected_fill = "#f0f1f3ff" if dots else "#17181bff"
        require([n.get("key") for n in dots_in_paint] == [f"mask-dot-{i}" for i in range(1, 5)]
                and all(n.get("fill") == expected_fill for n in dots_in_paint), "incorrect mask painting")
        require(("onboarding-mismatch" in found) == mismatch, "wrong validation feedback")
        require(("disabled" in found["onboarding-submit"].get("states", [])) == (dots == 0),
                "unsafe form submit availability")
    if step == "done":
        require("onboarding-replay" in found and "onboarding-example-a" not in found, "demo completion leaks input")
        require("Aucun compte ni coffre créé. Rien n’a été enregistré." in labels, "missing synthetic completion label")


def verify(exe, expected, out):
    manifest = read(REFERENCES / "manifest.json")
    require((manifest["data"], manifest["network"], manifest["motion"]) == ("synthetic", "off", "reduced"),
            "unexpected reference provenance")
    ref = next(x for x in manifest["frames"] if x["file"] == "01-onboarding.png")
    require((ref["locale"], ref["streamer"], ref["width"], ref["height"]) == ("fr", False, *DIMS)
            and sha(REFERENCES / ref["file"]) == ref["sha256"], "unexpected reference/hash")
    go = [tap(.25, "onboarding-start")]
    create = go + [tap(.50, "onboarding-example-a"), tap(.76, "onboarding-submit")]
    miss = create + [tap(1.02, "onboarding-example-b"), tap(1.27, "onboarding-submit")]
    done = miss + [tap(1.52, "onboarding-example-a"), tap(1.77, "onboarding-submit")]
    tests = {
        "01-onboarding": ([], 1.80, "welcome", None, False, "fr"),
        "create-only-fixtures": (go + [{"t": .55, "type": "type", "text": UNEXPECTED_INPUT},
                                       {"t": 1.23, "paste": "0123"}], 1.60, "create", 0, False, "fr"),
        "masked-choice": (go + [tap(.50, "onboarding-example-b")], 1.12, "create", 4, False, "fr"),
        "cleared-for-confirm": (create, 1.18, "confirm", 0, False, "fr"),
        "reject-mismatch": (miss, 1.55, "confirm", 0, True, "fr"),
        "complete-after-retry": (done, 2.10, "done", None, False, "fr"),
        "replay-clears": (done + [tap(2.03, "onboarding-replay")], 2.42, "welcome", None, False, "fr"),
        "en": ([tap(.25, "onboarding-language"), tap(.60, "onboarding-language-en")], 1.35, "welcome", None, False, "en"),
        "ko": ([tap(.25, "onboarding-language"), tap(.60, "onboarding-language-ko")], 1.35, "welcome", None, False, "ko"),
    }
    captures = out / "captures"
    captures.mkdir()
    results = []
    with tempfile.TemporaryDirectory(prefix="isolated-", dir=out) as d:
        path = Path(d)
        staged = path / "peaks-rune.exe"
        shutil.copyfile(exe, staged)
        require(sha(staged) == expected, "executable modified during staging")
        for name, (events, at, step, dots, mismatch, language) in tests.items():
            home = path / name
            home.mkdir()
            view, image = capture(staged, home, captures, name, events, at)
            evaluate(view, step, dots, mismatch, language)
            results.append({"case": name, "png_sha256": sha(image)})
            print(f"{name}: verified", flush=True)
    spec = out / "01-pair.json"
    write(spec, [{
        "id": "01-onboarding", "electron": "01-onboarding.png", "rune": "01-onboarding.png",
        "width": 1280, "height": 720, "locale": "fr", "scale": 1,
        "state": "FR synthetic first run, welcome, no vault/password/account initialized",
    }])
    compare = subprocess.run(
        [sys.executable, "-B", str(HERE / "compare_pairs.py"), "--manifest", str(spec), "--electron",
         str(REFERENCES), "--rune", str(captures), "--out", str(out / "comparison")],
        check=False,
    )
    require(compare.returncode in (0, 1), f"pixel comparator exited {compare.returncode}")
    result = read(out / "comparison/report.json")["results"]
    require(len(result) == 1 and result[0]["status"] in {"different", "exact"}, "invalid comparison")
    write(out / "verification.json", {"reference": ref, "exe_sha256": expected,
                                      "cases": results, "comparison": result[0]})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    exe, out = args.exe.resolve(), args.out.resolve()
    target = TARGET.resolve()
    try:
        require(sys.platform == "win32", "the recipe expects native Windows")
        require(exe.is_relative_to(target) and exe.suffix.lower() == ".exe", "not a worktree executable")
        require(out != target and out.is_relative_to(target), "use a fresh worktree target directory")
        expected = args.sha256.lower()
        require(re.fullmatch(r"[a-f0-9]{64}", expected) and sha(exe) == expected, "unexpected executable SHA-256")
        out.mkdir(parents=True, exist_ok=False)
        verify(exe, expected, out)
    except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
        parser.exit(2, f"Unverified first run: {exc}\n")


if __name__ == "__main__":
    main()

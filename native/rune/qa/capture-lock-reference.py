#!/usr/bin/env python3
"""Verify the synthetic lock screen through Rune's headless entry point."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from PIL import Image

ROOT = Path(__file__).resolve().parents[3]
TARGET = (ROOT / "native/rune/target/win-preview-a931").resolve()
REF = ROOT / "docs" / "rune-reference"
VIEWPORT = (1080, 680)
BASE = [{"t": 0.18, "key": "preview-lock", "wait_s": 1.5}]
FOCUS = {"t": 0.45, "focus_key": "preview-pin", "ring": False}


def keyed(tree):
    def visit(node):
        if not isinstance(node, dict):
            return
        if key := node.get("key"):
            yield str(key), node
        for child in node.get("children", ()):
            yield from visit(child)
    return dict(visit(tree["accessibility"]))


def capture(exe, base, env, scenario, extra):
    script = base / f"{scenario}-script.json"
    png = base / f"{scenario}.png"
    tree = base / f"{scenario}.json"
    script.write_text(json.dumps(BASE + extra), encoding="utf-8")
    cmd = [str(exe), "--script", str(script), "--realtime", "--size", "1080x680", "--scale", "1", "--prefer", "reduce-motion",
           "--at", "1.36", "--snap", str(png), "--tree", str(tree)]
    result = subprocess.run(cmd, cwd=base, env=env, capture_output=True, timeout=25,
                            creationflags=subprocess.CREATE_NO_WINDOW)
    if result.returncode or not png.is_file() or not tree.is_file():
        raise RuntimeError(f"No valid headless result for {scenario}: exit {result.returncode} ({base.name})")
    with Image.open(png) as img:
        assert img.size == VIEWPORT, (scenario, img.size, VIEWPORT)
    raw = json.loads(tree.read_text(encoding="utf-8-sig"))
    return png, raw, keyed(raw)


def descendants(node):
    yield node
    for child in node.get("children", ()):
        yield from descendants(child)


def main():
    if len(sys.argv) not in (3, 4):
        raise SystemExit("Usage: capture-lock-reference.py <immutable Rune exe> <SHA256> [idle]")
    exe = Path(sys.argv[1]).resolve(strict=True)
    assert TARGET in exe.parents, "Expected immutable Rune executable under scoped preview target"
    digest = hashlib.sha256(exe.read_bytes()).hexdigest()
    assert digest.casefold() == sys.argv[2].casefold(), "Unexpected Rune binary SHA"
    manifest = json.loads((REF / "manifest.json").read_text(encoding="utf-8-sig"))
    frame = next(frame for frame in manifest["frames"] if frame["file"] == "02-lock.png")
    assert manifest["data"] == "synthetic" and manifest["network"] == "off"
    assert (frame["width"], frame["height"], frame["locale"], frame["streamer"]) == (*VIEWPORT, "fr", False)
    assert hashlib.sha256((REF / frame["file"]).read_bytes()).hexdigest() == frame["sha256"]
    out = Path(tempfile.mkdtemp(prefix="rune-locked02-", dir=TARGET))
    for child in ("tmp", "local", "roaming"):
        (out / child).mkdir()
    env = {k: v for k, v in os.environ.items() if not k.startswith(("PEAKS_", "RUNE_", "RIOT_"))}
    env.update(APPDATA=str(out / "roaming"), LOCALAPPDATA=str(out / "local"), TEMP=str(out / "tmp"),
               TMP=str(out / "tmp"), USERPROFILE=str(out), HOME=str(out), RUNE_CPU_FIRST="only", PEAKS_DEMO="1")
    issues = []
    measurements = {}

    def check(ok, reason):
        if not ok:
            issues.append(reason)

    png, raw, nodes = capture(exe, out, env, "02-lock", [FOCUS])
    panel = nodes.get("preview-locked", {})
    names = {node.get("name") for node in descendants(panel)}
    for copy in ("Peaks est verrouillé", "Code de démo · 0427", "Code oublié ?",
                 "Démo uniquement. Ne saisis pas ton vrai code."):
        check(copy in names, f"Initial copy missing: {copy}")
    mask = nodes.get("mock-pin-mask", {})
    if not mask or not mask.get("bounds"):
        check(False, "Missing grouped four-dot mask")
    else:
        x, y, width, height = mask["bounds"]
        check(abs(x + width / 2 - 540) <= 8 and 366 <= y <= 386 and (width, height) == (252, 48),
              f"Static dot geometry differs: {mask['bounds']}")
        with Image.open(png) as image:
            rgb = image.convert("RGB")
            idle_pixels = [rgb.getpixel((round(x + 24 + i * 68), round(y + 24))) for i in range(4)]
        check(all(35 <= sum(pixel) / 3 <= 100 for pixel in idle_pixels), "Initial dots are not four visible dim masks")
        measurements["mask_bounds"] = mask["bounds"]
    check("preview-pin" in nodes and nodes["preview-pin"].get("role") == "password-input", "Missing native secure textbox")
    check("locked-service-status" in nodes, "Missing isolated service status")
    check("accounts" not in nodes, "Authenticated controls on locked screen")
    check("locale" in nodes, "Missing language selector")
    if len(sys.argv) == 3:
        child, partial, parts = capture(exe, out, env, "partial", [FOCUS, {"t":0.65,"type":"type","text":"917"}])
        # Assertions check accessibility string values and edit metadata, not substrings in timings or bounds.
        secure_editor = [e for e in partial.get("elements", []) if e.get("key") == "preview-pin"]
        check(len(secure_editor) == 1 and secure_editor[0].get("secure") is True
              and "text" not in secure_editor[0] and "value" not in secure_editor[0],
              "Headless trace did not attest the specific PIN editor as secure and redacted")
        check(not any("917" in str(n.get(field, "")) for n in parts.values()
                      for field in ("name", "value", "text", "label")), "Typed digits leaked in accessibility")
        progress = parts.get("mock-pin-mask", {})
        check("3 chiffre" in str(progress.get("name", "")), "Mask did not report only three entered digits")
        if progress.get("bounds"):
            px, py, _, _ = progress["bounds"]
            with Image.open(child) as image:
                rgb = image.convert("RGB")
                colors = [rgb.getpixel((round(px + 24 + i * 68), round(py + 24))) for i in range(4)]
            check(all(sum(pixel) / 3 >= 180 for pixel in colors[:3]) and sum(colors[3]) / 3 < 100,
                  "Three filled plus one empty dot not visible")
            measurements["partial_center_colors"] = colors
        _, _, wrong = capture(exe, out, env, "wrong", [FOCUS, {"t":0.65,"type":"type","text":"9172"}])
        check("preview-locked" in wrong and "0 chiffre" in str(wrong.get("mock-pin-mask", {}).get("name", "")),
              "Wrong code unlocked preview or failed to clear the editor")
        check("Code fictif incorrect." in {n.get("name") for n in descendants(wrong.get("mock-pin-feedback", {}))},
              "Wrong code produced no accessible feedback")
        _, _, help_nodes = capture(exe, out, env, "help", [{"t":0.62,"key":"preview-pin-help","wait_s":1.5}])
        help_status = help_nodes.get("preview-pin-help-status", {})
        check("Cet aperçu ne permet pas de réinitialiser un coffre." in {n.get("name") for n in descendants(help_status)},
              "Safe non-destructive recovery notice missing")
        check("preview-locked" in help_nodes and not any("reset" in k for k in help_nodes),
              "Recovery unlocked or exposed a reset action")
        _, _, lang = capture(exe, out, env, "locale-choice", [
            {"t":0.52,"key":"locale","wait_s":1.5},
            {"t":0.70,"key":"lock-en","wait_s":1.5},
        ])
        check("Peaks is locked" in {n.get("name") for n in descendants(lang.get("preview-locked", {}))},
              "Language selector did not switch in locked state")
        _, _, ok = capture(exe, out, env, "unlocked", [FOCUS, {"t":0.65,"type":"type","text":"0427"}])
        check("preview-locked" not in ok and "preview-pin" not in ok and "preview-lock" in ok,
              "Public demo code did not unlock the synthetic shell")
        _, _, retried = capture(exe, out, env, "retry", [FOCUS,
            {"t":0.65,"type":"type","text":"9172"}, {"t":0.97,"type":"type","text":"0427"},
        ])
        check("preview-locked" not in retried and "preview-pin" not in retried and "preview-lock" in retried,
              "Public demo code did not unlock after a rejected attempt in the same window")
    report = {"scope": "synthetic headless only; no vault/browser/real account", "binary": digest,
              "ref": frame["sha256"], "viewport": VIEWPORT, "measurements": measurements, "issues": issues}
    (out / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps({"directory": out.name, "report": report}, ensure_ascii=False))
    return 3 if issues else 0


if __name__ == "__main__":
    raise SystemExit(main())

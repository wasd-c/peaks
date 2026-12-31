"""Prove native update/notes and Local import flows against a SHA-pinned Windows debug preview."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops

ROOT = Path(__file__).resolve().parents[3]
TARGET = (ROOT / "native/rune/target").resolve()
REFERENCE = ROOT / "docs/rune-reference"
UPDATES = [(0.23, "settings"), (0.50, "settings-updates"), (0.88, "preview-update-check")]
LOCAL = [(0.23, "accounts-add"), (0.61, "account-add-local"), (1.51, "preview-session-save")]
CASES = [
    ("update-checking", ["--peaks-preview-update-case=available"], UPDATES, 0.96, ["preview-update-checking"], ["preview-update-install"]),
    ("update-available", ["--peaks-preview-update-case=available"], UPDATES, 1.65, ["preview-update-available", "preview-update-install-disabled"], ["preview-update-install"]),
    ("update-offline-error", ["--peaks-preview-update-case=error"], UPDATES, 1.65, ["preview-update-error", "preview-update-check"], ["preview-update-install"]),
    ("notes-automatic", ["--peaks-preview-unread-notes"], [], 1.00, ["preview-release-notes-dialog"], ["account-a", "settings"]),
    ("notes-ack", ["--peaks-preview-unread-notes"], [(0.60, "preview-release-notes-close")], 1.35, ["account-a", "settings"], ["preview-release-notes-dialog"]),
    ("notes-manual", [], [(0.30, "settings"), (0.71, "preview-release-notes")], 1.90, ["preview-release-notes-dialog"], ["settings-updates"]),
    ("save-pending", [], LOCAL, 1.70, ["preview-session-pending", "preview-session-cancel"], ["preview-qr-verify"]),
    ("save-cancel", [], LOCAL + [(1.74, "preview-session-cancel")], 2.67, ["preview-session-save"], ["preview-qr-verify", "preview-session-pending"]),
    ("save-ack", [], LOCAL, 2.81, ["preview-qr-verify"], ["preview-session-save"]),
    ("save-then-qr", [], LOCAL + [(2.63, "preview-qr-verify")], 3.80, ["preview-qr-ready"], ["preview-session-save"]),
]

def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def walk(node):
    yield node
    for child in node.get("children", []):
        yield from walk(child)

def smoke(exe, expected, out):
    results = []
    with tempfile.TemporaryDirectory(prefix="isolated-", dir=out) as name:
        lab = Path(name)
        run = lab / "peaks-rune.exe"
        shutil.copyfile(exe, run)
        assert sha(run) == expected
        for scene, args, buttons, at, must, absent in CASES:
            home = lab / scene
            home.mkdir()
            env = {k:v for k,v in os.environ.items() if not k.startswith(("PEAKS_", "RIOT_", "RUNE_"))}
            for key in ("APPDATA", "LOCALAPPDATA", "USERPROFILE", "HOME", "TEMP", "TMP"):
                path = home / key.lower()
                path.mkdir()
                env[key] = str(path)
            env.update(PEAKS_DEMO="1", RUNE_CPU_FIRST="only")
            script, png, tree = [out/f"{scene}.{ext}" for ext in ("script.json","png","json")]
            script.write_text(json.dumps([{"t":t,"key":key} for t,key in buttons]), encoding="utf-8")
            cmd = [str(run), "--script", str(script), "--realtime", "--size", "1080x680", "--scale", "1",
                "--prefer", "reduce-motion", "--at", str(at), "--snap", str(png), "--tree", str(tree), *args]
            p = subprocess.run(cmd, cwd=home, env=env, creationflags=subprocess.CREATE_NO_WINDOW,
                timeout=22, capture_output=True, text=True, encoding="utf-8", errors="replace")
            assert p.returncode == 0, (scene, p.stderr[-500:])
            raw = json.loads(tree.read_text(encoding="utf-8-sig"))
            assert raw["reduced_motion"] and raw["scale"] == 1
            keys = {x["key"]:x for x in walk(raw["accessibility"]) if "key" in x}
            for key in must:
                assert key in keys, (scene, "missing", key, sorted(keys))
            for key in absent:
                assert key not in keys, (scene, "unexpected", key)
            if scene.startswith("notes-") and "preview-release-notes-dialog" in keys:
                assert keys["preview-release-notes-dialog"]["name"] == "Nouveautés"
                assert keys["preview-release-notes-dialog"]["role"] == "dialog"
                assert any(x.get("name") == "Démo" for x in walk(raw["accessibility"]))
            if scene.startswith("save-"):
                current = "SignedIn#DEMO" if scene=="save-then-qr" else "Aurélïne#EUW"
                assert keys["sidebar-current-account"]["name"] == current
            with Image.open(png, formats=["PNG"]) as frame:
                assert frame.size == (1080, 680)
            results.append({"case":scene,"snapshot_sha256":sha(png)})
            print(f"{scene}: verified", flush=True)
    ref = next(x for x in json.loads((REFERENCE/"manifest.json").read_text(encoding="utf-8-sig"))["frames"] if x["file"]=="23-notes.png")
    assert ref["locale"]=="fr" and not ref["streamer"] and (ref["width"],ref["height"])==(1080,680)
    assert sha(REFERENCE/ref["file"])==ref["sha256"]
    crop=(204,15,876,665)
    with Image.open(REFERENCE/ref["file"]) as ref_image, Image.open(out/"notes-automatic.png") as new_image:
        before=ref_image.convert("RGB").crop(crop)
        after=new_image.convert("RGB").crop(crop)
        before.save(out/"23-electron-modal.png")
        after.save(out/"23-rune-modal.png")
        diff=ImageChops.difference(before,after)
        count=sum(max(px) > 8 for px in diff.get_flattened_data())
        any_count=sum(max(px) > 0 for px in diff.get_flattened_data())
        pixel_count=before.width*before.height
    summary={"exe_sha256":expected,"cases":results,"comparison":{"reference":ref["file"],"scope":"modal region only",
        "different_notes_and_versions":True,"compared_modal_pixels":pixel_count, "different_over_rgb8_pct":100*count/pixel_count,
        "different_any_rgb_pct":100*any_count/pixel_count,"full_frame_pair_count_increment":0}}
    (out/"summary.json").write_text(json.dumps(summary,ensure_ascii=False,indent=2),encoding="utf-8")
    print(f"{len(results)}/{len(CASES)} headless states; 23 is a modal-only diagnostic.")

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe",required=True,type=Path)
    parser.add_argument("--sha256",required=True)
    parser.add_argument("--out",required=True,type=Path)
    args=parser.parse_args()
    exe,out=args.exe.resolve(),args.out.resolve()
    expected=args.sha256.lower()
    if not __debug__ or sys.platform!="win32" or not exe.is_relative_to(TARGET) or exe.suffix.lower()!=".exe":
        parser.error("Use an authorized Windows debug-only preview below native/rune/target.")
    if not re.fullmatch(r"[a-f0-9]{64}",expected) or not exe.is_file() or sha(exe)!=expected:
        parser.error("The expected authorized executable hash does not match.")
    if out==TARGET or not out.is_relative_to(TARGET):
        parser.error("Output must be a fresh directory below native/rune/target.")
    out.mkdir(parents=True,exist_ok=False)
    smoke(exe,expected,out)

if __name__=="__main__":
    main()

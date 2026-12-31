
"""Exercise the actual poster save button in a disposable Windows Rune profile."""
import argparse
import importlib.util
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import uuid

from PIL import Image, ImageStat

HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("account_qa", HERE / "capture-account-pairs.py")
qa = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(qa)

PNG_NAME = "peaks-match-preview.png"
EVENTS = [
    {"t": .12, "key": "current"}, {"t": .42, "key": "live-scenes"},
    {"t": .72, "key": "live-val"}, {"t": 1.15, "key": "demo-recap-step", "wait_s": 3},
    {"t": 1.57, "key": "demo-recap-step", "wait_s": 3},
    {"t": 2.05, "key": "demo-recap-step", "wait_s": 3},
    {"t": 2.6, "key": "preview-poster-open", "wait_s": 3},
    {"t": 8.4, "key": "preview-poster-save", "wait_s": 3},
]


def capture(binary, profile, handle, out, case):
    env = {"SystemRoot": os.environ["SystemRoot"], "PATH": str(Path(os.environ["SystemRoot"])/"System32")}
    env.update(RUNE_CPU_FIRST="only", PEAKS_DEMO="1")
    for key in ("APPDATA", "LOCALAPPDATA", "USERPROFILE", "HOME", "TEMP", "TMP"):
        path = profile / key.lower()
        path.mkdir()
        env[key] = str(path)
    script, snapshot = out/(case+".events.json"), out/(case+".frame.png")
    tree = out/(case+".json")
    qa.write_json(script, EVENTS)
    arguments = [str(binary), "--script", str(script), "--realtime", "--size", "1280x720",
                 "--scale", "1", "--prefer", "reduce-motion", "--at", "10",
                 "--snap", str(snapshot), "--tree", str(tree)]
    if handle:
        arguments.insert(1, "--peaks-preview-poster-output="+handle)
    result = subprocess.run(arguments, cwd=profile, env=env, capture_output=True,
                            timeout=30, creationflags=subprocess.CREATE_NO_WINDOW |
                            subprocess.BELOW_NORMAL_PRIORITY_CLASS)
    qa.require(result.returncode == 0 and tree.is_file(), f"{case}: no valid preview tree ({result.returncode})")
    return qa.read_json(tree)["accessibility"]


def verify(exe, expected, out):
    lab = qa.TARGET/"preview-poster-lab"
    lab.mkdir(exist_ok=True)
    qa.require(lab.resolve() == lab and not lab.is_junction(), "unsafe lab directory")
    result = {}
    with tempfile.TemporaryDirectory(prefix="isolated-", dir=out) as scratch:
        scratch = Path(scratch)
        binary = scratch/"poster-qa.exe"
        shutil.copyfile(exe, binary)
        qa.require(qa.sha(binary) == expected, "exe changed during staging")
        lab_name = "qa-" + uuid.uuid4().hex
        lab_path = lab/lab_name
        lab_path.mkdir()
        # Success and collision intentionally reuse the same disposable lab.
        for case in ("save", "collision", "default"):
            isolated = scratch/case
            isolated.mkdir()
            head = capture(binary, isolated, lab_name if case != "default" else None, out, case)
            qa.keyed(head, "preview-poster-art")
            file = lab_path/PNG_NAME
            if case == "save":
                feedback = qa.keyed(head, "preview-poster-delivery")
                qa.require("profil de test" in feedback["name"], "missing confirmed file save")
                with Image.open(file,formats=["PNG"]) as poster:
                    poster.load()
                    qa.require(poster.size == (1600, 900), "incorrect output PNG dimensions")
                    qa.require(max(ImageStat.Stat(poster.convert("RGB")).stddev) > 25,
                               "PNG has no painted artwork")
                result["png_sha256"] = qa.sha(file)
                result["png_bytes"] = file.stat().st_size
                shutil.copyfile(file, out/PNG_NAME)
            elif case == "collision":
                feedback = qa.keyed(head, "preview-poster-delivery")
                qa.require(feedback.get("role") == "alert" and "écrasé" in feedback["name"],
                           "collision not reported accessibly")
            else:
                qa.require("Action fictive confirmée" in {n.get("name") for n in qa.walk(head)},
                           "default preview did not keep simulated save")
                qa.require(not list(isolated.rglob(PNG_NAME)), "non-opt-in profile wrote a poster")
                continue
            qa.require([p.name for p in lab_path.iterdir()] == [PNG_NAME], "unexpected lab file")
            qa.require(qa.sha(file)==result["png_sha256"], "poster was modified after save")
        result["lab_id"] = lab_name
    qa.write_json(out/"verification.json", {"exe_sha256": expected, "cases": 3, **result})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    exe, out = args.exe.resolve(), args.out.resolve()
    try:
        qa.require(sys.platform=="win32", "Windows native QA only")
        qa.require(exe.is_relative_to(qa.TARGET) and exe.suffix.lower()==".exe", "expected frozen worktree exe")
        qa.require(out != qa.TARGET and out.is_relative_to(qa.TARGET), "output must be inside native/rune/target")
        expected = args.sha256.lower()
        qa.require(re.fullmatch(r"[a-f0-9]{64}",expected) and qa.sha(exe)==expected, "unexpected exe SHA-256")
        out.mkdir()
        verify(exe, expected, out)
    except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
        print(f"Poster export verification failed: {exc}",file=sys.stderr)
        return 2
    print("Poster export: real PNG, collision and default simulation verified.")
    return 0


if __name__ == "__main__":
    sys.exit(main())

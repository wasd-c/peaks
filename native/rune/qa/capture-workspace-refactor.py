
"""Compare native before/after workspace renders on the same displayless fixtures."""
from __future__ import annotations

import argparse
import importlib.util
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("account_qa", HERE/"capture-account-pairs.py")
qa = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(qa)

CASES = (
    ("search", "search", "riot-id", 2.2),
    ("privacy", "settings", "preview-autolock-select", 2.2),
    ("live-standby", "current", "live-preview-state", 2.2),
    ("locked", "preview-lock", "locked-service-status", 2.2),
)


def safe_exe(path, checksum):
    resolved = path.resolve(strict=True)
    qa.require(resolved.is_relative_to(qa.TARGET) and resolved.suffix.lower() == ".exe",
               "focus-free verification requires a known debug worktree exe")
    qa.require(re.fullmatch(r"[a-f0-9]{64}", checksum) and qa.sha(resolved) == checksum,
               "exe checksum does not match")
    return resolved


def run(exe, scratch, out, case, button, witness, moment):
    scratch.mkdir()
    out.mkdir()
    env = {"SystemRoot": os.environ["SystemRoot"], "PATH": str(Path(os.environ["SystemRoot"])/"System32")}
    env.update(RUNE_CPU_FIRST="only", PEAKS_DEMO="1")
    for key in ("APPDATA", "LOCALAPPDATA", "USERPROFILE", "HOME", "TEMP", "TMP"):
        path = scratch/key.lower()
        path.mkdir()
        env[key] = str(path)
    script, snapshot, tree = [out/f"{case}{suffix}" for suffix in (".events.json", ".png", ".json")]
    qa.write_json(script,[{"t":.25,"key":button,"wait_s":3}])
    result = subprocess.run([str(exe),"--script",str(script),"--realtime","--size","1080x680","--scale","1",
                             "--prefer","reduce-motion","--at",str(moment),"--snap",str(snapshot),"--tree",str(tree)],
                            cwd=scratch,env=env,encoding="utf-8",capture_output=True,timeout=20,
                            creationflags=subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS)
    qa.require(result.returncode == 0 and snapshot.is_file() and tree.is_file(), f"{case}: no valid headless result")
    state = qa.read_json(tree)
    qa.require(state["reduced_motion"] and state["dark_system"] and not state["animating"], "wrong capture preferences")
    qa.require(any(e.get("key")==witness for e in state["elements"]),f"{case}: wrong screen")
    semantics=[(n.get("key"),n.get("role"),n.get("name"),n.get("bounds"),n.get("value"))
               for n in qa.walk(state["accessibility"])]
    return qa.sha(snapshot), semantics


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for side in ("before","after"):
        parser.add_argument("--"+side,type=Path,required=True)
        parser.add_argument("--"+side+"-sha256",required=True)
    parser.add_argument("--out",type=Path,required=True)
    args = parser.parse_args()
    checksums = [args.before_sha256.lower(),args.after_sha256.lower()]
    try:
        qa.require(sys.platform=="win32","native Windows only")
        before,after = [safe_exe(path,digest) for path,digest in zip((args.before,args.after),checksums)]
        out=args.out.resolve()
        qa.require(out != qa.TARGET and out.is_relative_to(qa.TARGET),"choose output below worktree target")
        out.mkdir()
        result=[]
        with tempfile.TemporaryDirectory(prefix="workspace-ab-",dir=out) as name:
            path=Path(name)
            binaries=[]
            for i,source in enumerate((before,after)):
                binary=path/f"stage-{i}.exe"
                shutil.copyfile(source,binary)
                qa.require(qa.sha(binary)==checksums[i],"exe changed during staging")
                binaries.append(binary)
            for case,button,witness,moment in CASES:
                captures=[run(binary,path/f"{case}-home-{i}",out/f"{case}-{i}",case,button,witness,moment)
                          for i,binary in enumerate(binaries)]
                same_paint=captures[0][0]==captures[1][0]
                same_accessibility=captures[0][1]==captures[1][1]
                result.append({"case":case,"before":captures[0][0],"after":captures[1][0],
                               "same_png_sha256":same_paint,"same_accessibility":same_accessibility})
        qa.write_json(out/"verification.json",{"exe_sha256":checksums,"cases":result})
        qa.require(all(case["same_png_sha256"] and case["same_accessibility"] for case in result),
                   "native view or accessible tree not identical; consult verification.json")
    except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
        print(f"Workspace comparison failed: {exc}",file=sys.stderr)
        return 2
    print(f"{len(result)}/{len(CASES)} routes have identical native PNG and accessible structure.")
    return 0


if __name__=="__main__":
    sys.exit(main())

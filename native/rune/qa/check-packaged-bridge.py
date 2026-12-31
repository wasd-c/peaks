
"""Build the current PeaksBridge offline and smoke its Rust packaged transport.

Explicit staging only. No browser setup, original profiles, or installer. The
child gets only locked read commands, then is reaped by the Rust host.
"""
import argparse
import hashlib
from importlib.metadata import PackageNotFoundError, version
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import tomllib
import uuid

ROOT = Path(__file__).resolve().parents[3]
TARGET = ROOT/"native/rune/target"
LAB = TARGET/"preview-packaged-bridge-lab"
SPEC = ROOT/"packaging/PeaksBridge.spec"


def require(condition, note):
    if not condition:
        raise ValueError(note)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def regular(path):
    flags = path.stat(follow_symlinks=False).st_file_attributes
    require(not flags & stat.FILE_ATTRIBUTE_REPARSE_POINT, "reparse point is not allowed in lab")
    return path.is_file()


def package_files():
    files = [SPEC, ROOT/"packaging/electron_bridge_entrypoint.py", ROOT/"pyproject.toml"]
    files += sorted(p for p in (ROOT/"src/peaks").rglob("*")
                    if p.is_file() and "__pycache__" not in p.parts and p.suffix != ".pyc")
    return {p.relative_to(ROOT).as_posix():sha(p) for p in files if regular(p)}


def lock_versions():
    data = tomllib.loads((ROOT/"pyproject.toml").read_text(encoding="utf-8"))
    pins = dict(s.split("==") for s in data["project"]["dependencies"])
    pins.update(s.split("==") for s in data["dependency-groups"]["dev"] if s.startswith("pyinstaller=="))
    for name, expected in pins.items():
        try:
            actual = version(name)
        except PackageNotFoundError:
            raise ValueError(f"{name} {expected} is not available in this Python environment") from None
        require(actual == expected, f"{name}: expected {expected}, found {actual}")
    return pins


def command(args, cwd, env, timeout):
    return subprocess.run(args,cwd=cwd,env=env,timeout=timeout,capture_output=True,
                          creationflags=subprocess.CREATE_NO_WINDOW |
                          subprocess.BELOW_NORMAL_PRIORITY_CLASS)


def source_only():
    require(sys.platform == "win32", "Windows native QA only")
    lock_versions()
    with tempfile.TemporaryDirectory(prefix="bridge-source-", dir=TARGET) as folder:
        home = Path(folder)
        env = {"SystemRoot": os.environ["SystemRoot"], "PATH": str(Path(os.environ["SystemRoot"])/"System32"),
               "PEAKS_DEMO": "1", "PYTHONUTF8": "1", "PYTHONIOENCODING": "utf-8"}
        for key in ("APPDATA","LOCALAPPDATA","USERPROFILE","HOME","TEMP","TMP","PLAYWRIGHT_BROWSERS_PATH"):
            path = home/key.lower()
            path.mkdir()
            env[key] = str(path)
        # Invoke the exact project entry point, but not a packaged executable.
        # -I drops inherited Python paths and disables the user site directory.
        body = "import runpy,sys;sys.path.insert(0,sys.argv[1]);runpy.run_path(sys.argv[2], run_name='__main__')"
        arguments = [sys.executable,"-I","-B","-c",body,str(ROOT/"src"),
                     str(ROOT/"packaging/electron_bridge_entrypoint.py")]
        result = subprocess.run(arguments,cwd=home,env=env,encoding="utf-8",capture_output=True,timeout=10,
                                input='{"id":1,"command":"state","payload":{}}\n'
                                      '{"id":2,"command":"locked_riot_status","payload":{}}\n',
                                creationflags=subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS)
        require(result.returncode == 0, "source bridge did not exit cleanly")
        replies = [json.loads(line) for line in result.stdout.splitlines()]
        require([reply.get("id") for reply in replies] == [1, 2], "unexpected read reply count or order")
        state, status = (reply.get("result") or {} for reply in replies)
        require(state.get("locked") is True
                and state.get("pinMode") == "unlock" and state.get("hasPasscode") is True
                and state.get("gameDetected") is False and "activeAccountId" in state
                and state["activeAccountId"] is None and state.get("currentMatch") == {}
                and all(state.get(key) == [] for key in ("accounts","followed","searchHistory")),
                "unexpected source demo snapshot")
        require(status.get("sessionState") == "active" and status.get("runningGames") == []
                and status.get("gameLaunchPending") is False,
                "unexpected source demo status")
        require(not any(p.is_file() for p in home.rglob("*")), "source demo wrote a sandbox data file")
    print("Current Python source: state, read-only locked status and empty sandbox verified (not packaged).")


def execute(exe, expected, locked_status=False):
    require(sys.platform == "win32", "Windows native QA only")
    require(exe.is_relative_to(TARGET) and exe.name.lower() == "peaks-rune-packaged-smoke.exe",
            "expected the dedicated worktree QA binary")
    require(re.fullmatch(r"[a-f0-9]{64}",expected) and regular(exe) and sha(exe)==expected,
            "unexpected QA executable checksum")
    pins = lock_versions()
    source = package_files()
    require(source, "source inputs missing")
    LAB.mkdir(exist_ok=True)
    require(LAB.resolve() == LAB and not LAB.is_junction(),"unsafe profile lab root")
    profile = LAB/("qa-"+uuid.uuid4().hex)
    profile.mkdir()
    resources, home, build = (profile/n for n in ("resources","sandbox","build"))
    browser, stage_home = resources/"patchright-browsers", build/"config"
    for folder in (browser, home/"roaming", home/"local", home/"home",home/"tmp",stage_home):
        folder.mkdir(parents=True)
    env = {"SystemRoot":os.environ["SystemRoot"], "PATH":str(Path(os.environ["SystemRoot"])/"System32")}
    stage_temp = build/"tmp"
    stage_temp.mkdir()
    env.update(PYINSTALLER_CONFIG_DIR=str(stage_home),TEMP=str(stage_temp),TMP=str(stage_temp),
               PYTHONHASHSEED="0",PYTHONDONTWRITEBYTECODE="1")
    for key in ("APPDATA","LOCALAPPDATA","USERPROFILE","HOME"):
        path = build/key.lower()
        path.mkdir()
        env[key] = str(path)
    # Reuse the official project spec, not the all-in-one builder (which
    # downloads a browser). All inputs/dependencies must already be on disk.
    outcome = command([sys.executable,"-I","-B","-m","PyInstaller","--workpath",str(build/"work"),
                       "--distpath",str(build/"dist"),str(SPEC)],ROOT,env,180)
    (build/"freeze.log").write_bytes(outcome.stderr)
    require(outcome.returncode==0,"PyInstaller failed; see private build/freeze.log")
    require(source==package_files(),"source inputs changed during freezing")
    bundle = build/"dist/PeaksBridge"
    # Move the fresh onedir tree into the exact Electron resource layout; no
    # prebuilt/installed sidecar or previous QA stage can be selected.
    libs = bundle/"_internal"
    require(regular(bundle/"PeaksBridge.exe") and regular(libs/"base_library.zip"),"incomplete frozen backend")
    shutil.move(bundle,resources/"backend")
    files = {}
    for entry in (resources/"backend").rglob("*"):
        if regular(entry):
            files[entry.relative_to(resources).as_posix()] = sha(entry)
    require(files, "packaged file list is empty")
    runner = profile / exe.name
    shutil.copyfile(exe, runner)
    require(sha(runner) == expected, "QA runner changed during snapshot")
    args = [str(runner),"--disposable-profile",profile.name]
    marker = b"packaged demo: initial locked snapshot verified"
    if locked_status:
        args.append("--locked-status")
        marker = b"packaged demo: locked snapshot and read-only Riot badge verified"
    result = command(args,home,env,20)
    require(result.returncode == 0 and result.stdout.strip() == marker, "failed isolated locked reads")
    require(not any(entry.is_file() for entry in home.rglob("*")), "demo wrote a sandbox data file")
    require(not list(browser.iterdir()), "unexpected browser resources")
    evidence = {"check":"locked_snapshot_and_status" if locked_status else "locked_snapshot",
                "stage":profile.name, "native_sha256":expected,
                "dependencies":pins, "sources":source, "packaged_files":files, "profile_files":0,
                "browser_resources":0}
    (profile/"verification.json").write_text(json.dumps(evidence,indent=2)+"\n", encoding="utf-8")
    print(f"Packaged bridge verified: {profile.name}, {len(files)} files attested.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check-deps",action="store_true",help="verify local pins only; no file changes")
    parser.add_argument("--source-only",action="store_true",help="run only the current source-side locked probe")
    parser.add_argument("--locked-status",action="store_true",help="also request the synthetic locked badge with the extended QA build")
    parser.add_argument("--exe",type=Path)
    parser.add_argument("--sha256")
    config = parser.parse_args()
    try:
        if config.locked_status and (config.check_deps or config.source_only or not config.exe):
            raise ValueError("--locked-status accompanies the packaged QA executable")
        if config.check_deps and not config.source_only and not config.exe and not config.sha256:
            print(json.dumps(lock_versions(),sort_keys=True))
        elif config.source_only and not config.check_deps and not config.exe and not config.sha256:
            source_only()
        elif not config.check_deps and not config.source_only and config.exe and config.sha256:
            execute(config.exe.resolve(),config.sha256.lower(),config.locked_status)
        else:
            raise ValueError("use --check-deps, --source-only or supply --exe and --sha256 for a new disposable stage")
    except (ValueError,OSError,subprocess.TimeoutExpired) as exc:
        print(f"Packaged smoke failed: {exc}",file=sys.stderr)
        return 2
    return 0


if __name__=="__main__":
    sys.exit(main())

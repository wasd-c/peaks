#!/usr/bin/env python3
"""Rune-only KO long nickname, synthetic IME and accessible clipping checks.

Not an appariement for the original #25: that frame did not retain the full
Riot ID. Use the same scenario record in a separately attested Electron lab
before reporting a new paired comparison. No OS IME, clipboard, or window.
"""
import argparse
from hashlib import file_digest
import json
import os
import shutil
from pathlib import Path
import subprocess
import sys
import tempfile

from PIL import Image

ROOT = Path(__file__).resolve().parents[3]
TARGET = ROOT / "native/rune/target"
REFERENCE = ROOT / "docs/rune-reference/25-long-ko.png"

LONG = "우리 집 협곡 원정대에서 오래 사용하는 아주 긴 연습용 계정 이름입니다"
PREEDIT = "우리"
ACCOUNT = "Aurélïne#EUW"
SCENE = dict(
    data="synthetic", reference="KO-long-v2 (not original #25)", width=1080, height=680,
    locale="ko", scale=1, reducedMotion=True, active="account-a", identity=ACCOUNT,
    order=["account-a","account-b","account-c"], nickname=LONG,
    electronActiveAccountId="own-aureline",
    identities=[ACCOUNT,"peaks#0001","serein#quiet"],
    reason="Original Riot ID is truncated in pixels and absent from the capture manifest.",
)


def sha(path):
    with path.open("rb") as file:
        return file_digest(file, "sha256").hexdigest()


def require(condition, note):
    if not condition:
        raise ValueError(note)


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def dump(path, obj):
    path.write_text(json.dumps(obj, ensure_ascii=False, indent=2)+"\n", encoding="utf-8")


def elm(view, key, prefix=None):
    nodes=[e for e in view["elements"] if e.get("key")==key and
           (prefix is None or prefix in e.get("path",""))]
    require(len(nodes)==1, f"{key}: expected one node, got {len(nodes)}")
    return nodes[0]


def walk(node):
    yield node
    for child in node.get("children",[]):
        yield from walk(child)


def exposed(view, name):
    return any(node.get("name")==name for node in walk(view["accessibility"]))


def control(view,key):
    nodes=[e for e in walk(view["accessibility"]) if e.get("key")==key]
    require(len(nodes)==1,f"Wrong accessibility node count for {key}")
    return nodes[0]


def capture(exe, out, env, name, sequence, moment):
    events, tree, shot = (out/(name+suffix) for suffix in (".events.json",".json",".png"))
    dump(events,sequence)
    p=subprocess.run([str(exe),"--script",str(events),"--realtime","--size","1080x680","--scale","1",
        "--prefer","reduce-motion","--at",str(moment),"--snap",str(shot),"--tree",str(tree)], cwd=out,
        env=env,capture_output=True,timeout=22,
        creationflags=subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS)
    require(p.returncode==0 and tree.is_file() and shot.is_file(),
            f"{name}: headless render failed ({p.returncode}): {p.stderr.decode('utf-8','replace')[-650:]}")
    frame=read(tree)
    require(frame["viewport"]==[1080.0,680.0] and frame["scale"]==1 and frame["reduced_motion"],
            "Unexpected viewport, scaling, or motion")
    all_keys={n.get("key") for n in walk(frame["accessibility"])}
    if "account-editor" in all_keys:
        require(control(frame,"account-editor").get("name")=="계정 편집"
                and control(frame,"account-nickname").get("name")=="별명"
                and "accounts" not in all_keys, "editor is not a Korean modal")
    else:
        require(control(frame,"accounts").get("name")=="계정","account navigation is not Korean")
    return frame, shot



def visible_placeholder_pixels(view, image):
    # Exclude the caret at x+11 and the border/focus ring. This region covers
    # only the placeholder while the accessibility value stays empty.
    x,y,_,h=map(round,elm(view,"account-nickname")["rect"])
    with Image.open(image,formats=["PNG"]) as frame:
        crop=frame.convert("RGB").crop((x+17,y+5,x+101,y+h-5))
        rgb=crop.tobytes()
        return sum(r>=95 and g>=95 and b>=95 for r,g,b in zip(rgb[0::3],rgb[1::3],rgb[2::3]))

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--sha256", required=True)
    modes=parser.add_mutually_exclusive_group()
    modes.add_argument("--baseline", action="store_true", help="Assert the old known 24-scalar truncation")
    modes.add_argument("--legacy-editor-control", action="store_true",
                       help="Reproduce the previous multiline, low-contrast placeholder")
    p=parser.parse_args()
    require(sys.platform=="win32","Windows synthetic renderer required")
    exe=p.exe.resolve(strict=True)
    require(exe.is_relative_to(TARGET.resolve()) and sha(exe)==p.sha256.lower(),
            "Use only a reviewed immutable preview build under target")
    ref=read(REFERENCE.parent/"manifest.json")
    descriptor=next(f for f in ref["frames"] if f["file"]==REFERENCE.name)
    require(ref["data"]=="synthetic" and descriptor["locale"]=="ko"
            and sha(REFERENCE)==descriptor["sha256"],
            "Source fixture manifest or reference bytes changed")
    out=Path(tempfile.mkdtemp(prefix="accounts-ko-long-v2-",dir=TARGET))
    with tempfile.TemporaryDirectory(prefix="isolated-",dir=out) as home:
        staged=Path(home)/"peaks-rune.exe"
        shutil.copyfile(exe,staged)
        require(sha(staged)==p.sha256.lower(),"preview changed while staging")
        verify(staged,out,Path(home)/"profile",p,descriptor)


def verify(exe,out,profile,p,descriptor):
    env={k:os.environ[k] for k in ("SystemRoot","WINDIR") if k in os.environ}
    env["PATH"]=str(Path(env["SystemRoot"])/"System32")
    env.update(RUNE_CPU_FIRST="only",PEAKS_DEMO="1",HOME=str(profile),USERPROFILE=str(profile))
    for k in ("APPDATA","LOCALAPPDATA","TMP","TEMP"):
        path=profile/k.lower()
        path.mkdir(parents=True)
        env[k]=str(path)

    tap=lambda t,key: {"t":t,"key":key,"wait_s":2}
    open_editor=[tap(.25,"locale"),tap(.72,"card-a/account-card-actions/account-edit"),tap(1.05,"account-nickname")]
    preedit=open_editor+[{"t":1.20,"type":"ime","preedit":PREEDIT,"cursor":[len(PREEDIT.encode())]*2}]
    # The OS is never asked to compose: these events are delivered to Rune's
    # headless text model. Enter during preedit must not apply the draft.
    guarded=preedit+[{"t":1.36,"type":"key","name":"Enter"}]
    entered=guarded+[{"t":1.68,"type":"ime","commit":LONG}]
    final=entered+[
        tap(2.16,"account-save") if p.baseline else {"t":2.16,"type":"key","name":"Enter"},
        {"t":2.39,"type":"pointer-leave"},
    ]

    view,poster=capture(exe,out,env,"ko-long-accounts",final,2.95)
    expected=LONG[:24] if p.baseline else LONG
    require(exposed(view,expected), "Full saved nickname is absent from accessibility")
    if p.baseline:
        require(not exposed(view,LONG), "Selected binary does not exhibit the historical truncation")
    rail=elm(view,"account-card-name","card-a")
    left, top, width, height = elm(view,"card-a")["rect"]
    x, y, w, h = rail["rect"]
    within_card=min(w,h)>0 and x>=left-0.1 and x+w<=left+width+0.1 and y>=top and y+h<=top+height+0.1
    if not p.baseline:
        require(within_card,"Long name line escaped its own card")
    require(elm(view,"sidebar-current-account").get("label")==ACCOUNT,
            "Nickname changed the underlying identity")
    for key, identity in zip(SCENE["order"],SCENE["identities"],strict=True):
        require(elm(view,key).get("label")==identity,f"Wrong identity for {key}")
    visual_order=sorted(SCENE["order"],key=lambda key:elm(view,key)["rect"][0])
    require(visual_order==SCENE["order"], "Account grid order changed")
    assert len(LONG)==39
    observed={"persistedCodepoints":len(expected),"fullAccessibleName":not p.baseline,
              "nameLineWithinCard":within_card,
              "nativeSha256":sha(poster),"sourceSha256":p.sha256.lower(),
              "originalReferenceSha256":descriptor["sha256"],"scene":SCENE,
              "paired":False,"osImeVerified":False}

    if not p.baseline:
        trigger=elm(view,"account-edit","/card-a/account-card-actions/")
        require(trigger.get("focused"),"saving did not restore focus to the same account trigger")
        field_view,field_poster=capture(exe,out,env,"ko-empty-editor",open_editor,1.30)
        initial=control(field_view,"account-nickname")
        require(initial.get("value")=="" and initial.get("placeholder")==ACCOUNT.split("#")[0],
                "nickname placeholder is not separate from the committed value")
        expected_role="multiline-text-input" if p.legacy_editor_control else "text-input"
        require(initial.get("role")==expected_role,
                f"expected {expected_role}; got {initial.get('role')!r}")
        px=visible_placeholder_pixels(field_view,field_poster)
        require((px >= 15) != p.legacy_editor_control,
                f"placeholder visibility does not match the selected build: {px} bright pixels")
        composing,_=capture(exe,out,env,"ko-ime-preedit-enter",guarded,1.55)
        field=elm(composing,"account-nickname")
        require(field.get("text")==PREEDIT and field.get("focused"),
                "synthetic Enter during composition closed or mutated the nickname editor")
        require(control(composing,"account-nickname").get("value")=="",
                "preedit was saved or exposed as the committed value")
        full,_=capture(exe,out,env,"ko-ime-commit",entered,1.99)
        require(control(full,"account-nickname").get("value")==LONG,
                "IME commit changed the composed Hangul")
        invalid=final+[tap(3.0,"card-a/account-card-actions/account-edit"),tap(3.35,"account-nickname"),
             {"t":3.55,"type":"key","name":"a","cmd":True},
             {"t":3.78,"type":"ime","commit":"가"*65},{"t":4.15,"type":"key","name":"Enter"}]
        rejected,_=capture(exe,out,env,"reject-65",invalid,4.55)
        require(control(rejected,"account-nickname").get("value")=="가"*65,
                "Invalid nickname was cut, applied, or removed from the editor")
        require("disabled" in control(rejected,"account-save").get("states",[])
                and any(node.get("role")=="alert" for node in walk(rejected["accessibility"])),
                "Nickname error is not exposed or save is not disabled")
        observed.update(syntheticIme=["preedit","guarded-enter","commit"],reject65=True,
                        saveKeyboard=True,focusRestored=True,nicknameRole=expected_role,
                        placeholderBrightPixels=px,legacyEditorControl=p.legacy_editor_control)
    dump(out/"evidence.json",observed)
    print(f"KO long nickname: {len(expected)} codepoints, synthetic only; {out}")


if __name__=="__main__":
    try:
        main()
    except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
        sys.exit(f"Unverified KO fixture: {exc}")

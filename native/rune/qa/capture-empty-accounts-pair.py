"""Headless Windows proof of a truly empty Peaks fixture and its first fake enrollment."""
import argparse
import importlib.util
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageStat

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("account_qa", HERE / "capture-account-pairs.py")
qa = importlib.util.module_from_spec(spec)
spec.loader.exec_module(qa)
require, keyed, walk, sha, read_json, write_json = (
    qa.require, qa.keyed, qa.walk, qa.sha, qa.read_json, qa.write_json
)
DIMS = (1080, 680)
NEW = "SignedIn#DEMO"
SEEDS = (qa.FIRST, qa.SECOND, qa.THIRD)
SEED_NODES = {"card-a","card-b","card-c","account-a","account-b","account-c"}

def tap(t,key):
    return {"t":t,"key":key}

def press(t,name):
    return {"t":t,"type":"key","name":name}

def capture(exe, home, out, name, events, at, empty):
    script = out / f"{name}-script.json"
    png = out / f"{name}.png"
    tree = png.with_suffix(".json")
    write_json(script,events)
    env = {k:v for k,v in os.environ.items() if not k.startswith(("PEAKS_","RIOT_","RUNE_"))}
    for key in ("APPDATA","LOCALAPPDATA","USERPROFILE","HOME","TMP","TEMP"):
        path = home / key.lower()
        path.mkdir()
        env[key]=str(path)
    env.update(RUNE_CPU_FIRST="only",PEAKS_DEMO="1")
    flags=["--peaks-preview-empty-accounts"] if empty else []
    run=subprocess.run(
        [str(exe),*flags,"--script",str(script),"--realtime","--size","1080x680","--scale","1",
         "--prefer","reduce-motion","--at",str(at),"--snap",str(png),"--tree",str(tree)],
        cwd=home,env=env,encoding="utf-8",errors="replace",capture_output=True,timeout=30,
        creationflags=subprocess.CREATE_NO_WINDOW,
    )
    require(run.returncode==0 and png.is_file() and tree.is_file(),
            f"{name}: no headless output ({run.returncode}) {run.stderr[-1200:]}")
    with Image.open(png,formats=["PNG"]) as frame:
        require(frame.size==DIMS and max(ImageStat.Stat(frame.convert("RGB")).stddev)>5,
                f"{name}: blank or wrongly sized frame")
    view=read_json(tree)
    require(tuple(view["viewport"])==DIMS and view["scale"]==1 and view["dark_system"]
            and view["reduced_motion"] and not view["animating"],f"{name}: unsettled capture")
    return view,png

def nodes(view):
    return list(walk(view["accessibility"]))

def node_keys(items):
    return {entry.get("key") for entry in items if entry.get("key")}

def rect(view,key):
    found=[entry["rect"] for entry in view["elements"] if entry.get("key")==key]
    require(len(found)==1,f"expected one rect for {key}, found {len(found)}")
    return found[0]

def names(items):
    return [entry.get("name","") for entry in items]

def no_seeds(view):
    require(not (node_keys(view["elements"]) & SEED_NODES),"seeded mock account painted in empty fixture")
    require(not any(name in str(nodes(view)) for name in SEEDS),"old mock identity leaked")

def validate_empty(view, focus=None):
    no_seeds(view)
    items=nodes(view)
    scene=view["accessibility"]
    require(keyed(scene,"accounts-empty").get("name")=="Comptes","missing genuine empty accounts view")
    require(keyed(scene,"accounts-empty-title").get("name")=="Aucun compte pour l’instant","wrong empty text")
    buttons = [
        (entry["key"],entry.get("name"))
        for entry in items if (entry.get("key") or "").startswith("accounts-add")
    ]
    require(buttons==[("accounts-add","Ajouter un compte"),("accounts-add-first","Ajouter ton premier compte")],
            "missing/duplicated empty-state add actions")
    absent={"account-enrollment","accounts-filter","accounts-carousel","accounts-grid","sidebar-current-account","account-new"}
    require(not node_keys(items)&absent,"wrong state: this is not a blank account list with no filter or active account")
    if focus:
        require("focused" in keyed(scene,focus).get("states",[]),"focus not restored to the initiating CTA")
    header=rect(view,"accounts-empty-header")
    icon=rect(view,"accounts-empty-icon")
    first=rect(view,"accounts-add-first")
    require(abs(header[0]-248)<=1 and abs(header[1]-76)<=1 and abs(header[3]-64)<=1,
            f"wrong empty heading placement {header}")
    require(abs(icon[0]-634)<=2 and abs(icon[1]-213)<=2 and icon[2:]==[48.0,48.0],
            f"wrong empty mark placement {icon}")
    require(abs(first[0]-544)<=2 and abs(first[1]-346)<=3 and first[2:]==[228.0,34.0],
            f"wrong empty action placement {first}")

def validate_sources(view, forced_empty):
    if forced_empty:
        no_seeds(view)
    items=nodes(view)
    scene=view["accessibility"]
    dialog=keyed(scene,"account-enrollment")
    require(dialog.get("role")=="dialog" and "modal" in dialog.get("states",[]),"worker source chooser not a modal")
    actions=[entry.get("key") for entry in items if entry.get("key") in {"account-add-browser","account-add-local"}]
    require(actions==["account-add-browser","account-add-local"],"Browser/Local source order changed")
    require(keyed(scene,"account-add-browser").get("name")=="Se connecter à Riot dans le navigateur","wrong Browser choice")
    require(keyed(scene,"account-add-local").get("name")=="Utiliser le compte actif du client Riot","wrong Local choice")
    require(not node_keys(items)&{"accounts-filter","account-a","accounts-add","accounts-add-first","sidebar-current-account",
                                  "account-new","preview-qr-verify"}, "modal exposes background actions or a fake early account")
    require(("accounts-empty" in node_keys(view["elements"]))==forced_empty,"wrong background provenance")
    require(rect(view,"account-enrollment")==[252.0,202.0,576.0,276.0],"modal dimensions/placement differ")

def validate_added(view, local):
    no_seeds(view)
    scene=view["accessibility"]
    items=nodes(view)
    keys=node_keys(items)
    require("enrolled-account-details" in keys and NEW in names(items),"added account not opened with confirmed identity")
    require("sidebar-current-account" not in keys and "account-enrollment" not in keys,
            "adding a record activated a client or retained a stale dialog")
    require(("preview-qr-verify" in keys)!=local,"incorrect Browser/Local saved-session capabilities")
    require(not any(key.startswith("play-") for key in keys),"unexpected launcher path")

def compare(out, captures, refs, ids):
    scenarios={
        "03-empty":"FR, no owned accounts, no active identity, true empty mode with only two add actions",
        "06-add":"FR, three unfiltered seeded accounts A/B/C, A active, Browser/Local modal after the automatic probe",
    }
    spec=out/"pair-manifest.json"
    write_json(spec,[{"id":i,"electron":i+".png","rune":i+".png","width":1080,"height":680,
                      "locale":"fr","scale":1,"state":scenarios[i]} for i in ids])
    run=subprocess.run([sys.executable,"-B",str(HERE/"compare_pairs.py"),"--manifest",str(spec),
                        "--electron",str(refs),"--rune",str(captures),"--out",str(out/"comparison")],check=False)
    require(run.returncode in(0,1),f"pixel comparator exited {run.returncode}")
    result=read_json(out/"comparison/report.json")["results"]
    require(len(result)==len(ids) and all(entry["status"] in {"different","exact"} for entry in result),
            "one or more comparisons lack verified inputs")
    return result

def verify(exe,expected,out,seeded):
    refs=qa.REFERENCES
    manifest=read_json(refs/"manifest.json")
    require((manifest["data"],manifest["network"],manifest["motion"])==("synthetic","off","reduced"),"unexpected source provenance")
    files=["03-empty.png"]+(["04-grid.png","06-add.png"] if seeded else [])
    references=[next(x for x in manifest["frames"] if x["file"]==f) for f in files]
    for ref in references:
        require((ref["locale"],ref["streamer"],ref["width"],ref["height"])==("fr",False,*DIMS)
                and sha(refs/ref["file"])==ref["sha256"],f"changed/unmatched reference {ref['file']}")
    from_top=[tap(.25,"accounts-add")]
    from_first=[tap(.25,"accounts-add-first")]
    browser=from_first+[tap(.67,"account-add-browser")]
    cases=[
        ("03-empty",[],1.28,True),
        ("empty-top-sources",from_top,1.22,True),
        ("empty-first-sources",from_first,1.22,True),
        ("empty-first-escape",from_first+[press(.75,"Escape")],1.28,True),
        ("empty-browser-pending",browser,.99,True),
        ("empty-top-cancel",from_top+[tap(.67,"account-add-browser"),tap(.96,"account-add-cancel")],2.20,True),
        ("empty-first-browser",browser,1.95,True),
        ("empty-browser-return",browser+[tap(1.76,"accounts-back")],2.14,True),
        ("empty-first-local",from_first+[tap(.67,"account-add-local")],1.72,True),
    ]
    if seeded:
        cases += [("04-seeded-control",[],1.70,False),("06-add",from_top,1.32,False)]
    captures=out/"captures";captures.mkdir()
    recorded=[]
    seed_base=None
    with tempfile.TemporaryDirectory(prefix="isolated-",dir=out) as d:
        path=Path(d); run=path/"peaks-rune.exe"
        shutil.copyfile(exe,run);require(sha(run)==expected,"executable changed during staging")
        for label,events,at,forced_empty in cases:
            home=path/label;home.mkdir()
            view,image=capture(run,home,captures,label,events,at,forced_empty)
            if label in {"03-empty","empty-first-escape","empty-top-cancel"}:
                focus={"empty-first-escape":"accounts-add-first","empty-top-cancel":"accounts-add"}.get(label)
                validate_empty(view,focus)
            elif label=="empty-browser-pending":
                no_seeds(view)
                items=nodes(view)
                status=keyed(view["accessibility"],"account-add-status")
                require(status.get("role")=="status" and status.get("name")=="Connexion du compte fictif…",
                        "Browser attempt did not enter the guarded waiting state")
                require(not node_keys(items)&{"account-new","enrolled-account-details","sidebar-current-account","preview-qr-verify"}
                        and not node_keys(view["elements"])&{"card-new","account-new"}, "account created before ACK")
            elif label.endswith("sources"):
                validate_sources(view,True)
            elif label in {"empty-first-local","empty-first-browser"}:
                validate_added(view,label=="empty-first-local")
            elif label=="empty-browser-return":
                no_seeds(view)
                items=nodes(view)
                require([entry.get("name") for entry in items if entry.get("role")=="list-item"]==[NEW],
                        "browser ACK did not create exactly one list item")
                require("account-new" in node_keys(items) and "sidebar-current-account" not in node_keys(items),
                        "new account missing or incorrectly became active")
            elif label=="04-seeded-control":
                qa.validate_snapshot(view,DIMS,list(SEEDS),False)
                seed_base={key:rect(view,key) for key in ("card-a","card-b","card-c","sidebar-current-account","accounts-filter")}
            elif label=="06-add":
                require(seed_base is not None, "06 requires 04's verified seeded state")
                validate_sources(view,False)
                require({key:rect(view,key) for key in seed_base}==seed_base,
                        "enrollment dialog background does not sit over the exact seeded grid")
                background=[n for n in view["elements"] if n.get("key") in seed_base]
                require(len(background)==len(seed_base) and all(n.get("inert") for n in background),
                        "seeded grid background is not covered by the same modal trap")
            recorded.append({"case":label,"rune_sha256":sha(image)})
            print(f"{label}: verified",flush=True)
    paired=["03-empty"]+(["06-add"] if seeded else [])
    result=compare(out,captures,refs,paired)
    write_json(out/"verification.json",{"exe_sha256":expected,"references":references,"cases":recorded,"comparisons":result})

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe",required=True,type=Path)
    parser.add_argument("--sha256",required=True)
    parser.add_argument("--out",required=True,type=Path)
    parser.add_argument("--seeded-06",action="store_true",help="also strictly verify seeded 04 before comparing its 06 overlay")
    args=parser.parse_args()
    exe,out=args.exe.resolve(),args.out.resolve()
    try:
        require(sys.platform=="win32","the recipe expects native Windows")
        require(exe.is_relative_to(qa.TARGET) and exe.suffix.lower()==".exe","not a worktree executable")
        require(out!=qa.TARGET and out.is_relative_to(qa.TARGET),"choose a fresh worktree target directory")
        expected=args.sha256.lower()
        require(re.fullmatch(r"[a-f0-9]{64}",expected) and sha(exe)==expected,"unexpected executable SHA-256")
        out.mkdir(parents=True,exist_ok=False)
        verify(exe,expected,out,args.seeded_06)
    except (ValueError,KeyError,OSError,subprocess.TimeoutExpired) as exc:
        parser.exit(2,f"Unverified empty accounts: {exc}\n")
if __name__=="__main__":
    main()

"""Verify the owned Riot profile fixture through native Rune headless, then compare reference 10."""
import argparse
import importlib.util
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
capture, walk, read_json, write_json, require, sha = (
    qa.capture, qa.walk, qa.read_json, qa.write_json, qa.require, qa.sha
)
DIMS = (1280, 720)

def tap(t,key):
    return {"t":t,"key":key}

def key(t,name):
    return {"t":t,"type":"key","name":name}

def enter():
    return [tap(.20,"account-a"),tap(.62,"open-riot-profile"),{"t":.84,"type":"pointer-leave"}]

def find(nodes, key):
    hits = [n for n in nodes if n.get("key")==key]
    require(len(hits)==1, f"expected one {key}, found {len(hits)}")
    return hits[0]

def list_nodes(view):
    return list(walk(view["accessibility"]))

def validate(view, picture):
    nodes = list_nodes(view)
    require(tuple(view["viewport"])==DIMS and view["scale"]==1 and view["reduced_motion"]
            and not view["animating"], "Riot frame is at the wrong geometry or unsettled")
    require(find(nodes,"sidebar-current-account").get("name")==qa.FIRST,"not the reference owned account")
    require(find(nodes,"riot-profile").get("name")=="Profil Riot","not the accessible Riot profile")
    require("checked" in find(nodes,"profile-game-account").get("states",[]),"Riot profile tab not selected")
    require(not any(n.get("key")=="riot-profile-loading" for n in nodes),"activity not loaded")
    for key, name in [
        ("riot-playtime","Temps de jeu : 4h 57m"),("riot-games-count","Parties : 9"),
        ("riot-active-days","Jours actifs : 3"),("riot-streak","Série quotidienne : 5"),
        ("riot-rank-league","League of Legends · Diamant IV · 62 LP"),
        ("riot-rank-valorant","VALORANT · Ascendant 2 · 74 RR"),
        ("riot-rank-tft","Teamfight Tactics · Émeraude II · 31 LP"),
        ("riot-calendar-year","Année : 2026"),
        ("riot-mix-valorant","VALORANT · 1h 45m · 35%"),
        ("riot-mix-league","League of Legends · 1h 36m · 32%"),
        ("riot-mix-tft","Teamfight Tactics · 1h 36m · 32%"),
    ]:
        require(find(nodes,key).get("name")==name,f"wrong fixture value: {key}")
    require("checked" in find(nodes,"riot-period-all").get("states",[]),"wrong time window selected")
    for date, count in [(15,2),(16,3),(17,4)]:
        key_id=f"riot-day-2026-12-{date}"
        require(find(nodes,key_id).get("name","").startswith(f"{count} parties"),f"wrong match count for {key_id}")
    painted = view["elements"]
    for key_id,y,height in [("riot-activity-highlights",169,80),("riot-rank-league",265,90),("riot-activity-calendar",371,None)]:
        node = find(painted,key_id)
        require(abs(node["rect"][0]-273)<=2 and abs(node["rect"][1]-y)<=2,
                f"wrong position for {key_id}: {node['rect']}")
        if height is not None:
            require(abs(node["rect"][3]-height)<=1,f"wrong height: {key_id}")
    dots = [p for p in painted if (p.get("key") or "").startswith(("riot-day-2026-","riot-inactive-date-"))]
    require(len(dots)==371,"year must keep 53×7 chronological cells")
    colored = [q["key"] for q in dots if (q.get("key") or "").startswith("riot-day-2026-") and q.get("fill")!="#1d1d1fff"]
    require(colored==[f"riot-day-2026-12-{d}" for d in (15,16,17)],"extra/missing active dates")
    with Image.open(picture,formats=["PNG"]) as handle:
        frame = handle.convert("RGB")
        require(max(ImageStat.Stat(frame.crop((282,280,350,335))).stddev)>10,"LoL rank emblem missing")
        require(max(ImageStat.Stat(frame.crop((616,280,685,335))).stddev)>10,"Valorant rank emblem missing")
        require(max(ImageStat.Stat(frame.crop((934,280,997,335))).stddev)>10,"TFT rank emblem missing")

def verify(exe, expected, out):
    manifest = read_json(qa.REFERENCES/"manifest.json")
    require((manifest["data"],manifest["network"],manifest["motion"])==("synthetic","off","reduced"),"unexpected reference provenance")
    ref = next(x for x in manifest["frames"] if x["file"]=="10-riot.png")
    require((ref["locale"],ref["streamer"],ref["width"],ref["height"])==("fr",False,*DIMS)
            and sha(qa.REFERENCES/ref["file"])==ref["sha256"],"unexpected reference data/SHA")
    staged=out/"captures"; staged.mkdir()
    tests={
        "10-riot": (enter(),1.90),
        "riot-keyboard-day": (enter()+[{"t":1.12,"focus_key":"riot-day-2026-12-17"},key(1.34,"Up"),key(1.58,"Enter")],1.90),
        "riot-close-day": (enter()+[tap(1.14,"riot-day-2026-12-17"),tap(1.51,"riot-day-close")],1.90),
        "riot-period-7": (enter()+[tap(1.30,"riot-period-7")],1.86),
        "riot-league-shortcut": (enter()+[tap(1.20,"riot-rank-league")],1.85),
        "riot-privacy": (enter()+[tap(1.10,"settings"),tap(1.44,"preview-streamer"),tap(1.77,"accounts")],2.20),
    }
    recorded=[]
    with tempfile.TemporaryDirectory(prefix="isolated-",dir=out) as d:
        path=Path(d); run=path/"peaks-rune.exe"
        shutil.copyfile(exe,run);require(sha(run)==expected,"executable changed during staging")
        for label,(events,at) in tests.items():
            home=path/label;home.mkdir()
            view,image=capture(run,home,staged,f"{label}.png",events,DIMS,at=at)
            nodes=list_nodes(view)
            if label=="10-riot": validate(view,image)
            elif label=="riot-keyboard-day":
                detail=find(nodes,"riot-day-detail")
                matches=[n["key"] for n in walk(detail) if n.get("key","").startswith("riot-day-match-")]
                require(matches==["riot-day-match-tft-profile-1","riot-day-match-lol-profile-1","riot-day-match-v-3"],
                        "calendar keyboard did not open the correct day's three owned matches")
            elif label=="riot-close-day":
                require(not any(n.get("key")=="riot-day-detail" for n in nodes),"day detail did not close")
                require("focused" in find(nodes,"riot-day-2026-12-17").get("states",[]),"calendar did not restore focus")
            elif label=="riot-period-7":
                require("checked" in find(nodes,"riot-period-7").get("states",[]),"7-day distribution was not selected")
                require(find(nodes,"riot-mix-valorant").get("name")=="VALORANT · 1h 45m · 35%",
                        "same-window synthetic records produced a different duration")
            elif label=="riot-league-shortcut":
                require(any(n.get("key")=="lol-hero" for n in view["elements"]),"owned LoL route not opened")
                require(not any(n.get("key")=="riot-profile" for n in nodes),"Riot route did not exit")
            elif label=="riot-privacy":
                require(not any(n.get("key") in {"riot-profile","riot-rank-league","open-riot-profile"} for n in nodes),
                        "Riot data remained reachable in streamer mode")
                require(qa.FIRST not in str(nodes),"original account identity leaked in streamer mode")
            recorded.append({"case":label,"rune_sha256":sha(image)})
            print(f"{label}: verified",flush=True)
    spec=out/"10-pair.json"
    write_json(spec,[{"id":"10-riot","electron":"10-riot.png","rune":"10-riot.png",
                     "width":1280,"height":720,"locale":"fr","scale":1,
                     "state":"Owned fixture A, Riot overview, same 9 timed matches, 3 active days, 5 day connection streak, 2026 calendar, periods All"}])
    compare=subprocess.run([sys.executable,"-B",str(HERE/"compare_pairs.py"),"--manifest",str(spec),
                            "--electron",str(qa.REFERENCES),"--rune",str(staged),"--out",str(out/"comparison")],check=False)
    require(compare.returncode in (0,1),f"pixel comparator exited {compare.returncode}")
    result=read_json(out/"comparison/report.json")["results"]
    require(len(result)==1 and result[0]["status"] in {"different","exact"},"comparison missing or invalid")
    write_json(out/"verification.json",{"reference":ref,"exe_sha256":expected,"cases":recorded,"comparison":result[0]})

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe",required=True,type=Path)
    parser.add_argument("--sha256",required=True)
    parser.add_argument("--out",required=True,type=Path)
    args=parser.parse_args()
    exe,out=args.exe.resolve(),args.out.resolve()
    try:
        require(sys.platform=="win32","the recipe expects native Windows")
        require(exe.is_relative_to(qa.TARGET) and exe.suffix.lower()==".exe","not a worktree executable")
        require(out!=qa.TARGET and out.is_relative_to(qa.TARGET),"choose a fresh worktree target directory")
        expected=args.sha256.lower()
        require(re.fullmatch(r"[a-f0-9]{64}",expected) and sha(exe)==expected,"unexpected executable SHA-256")
        out.mkdir(parents=True,exist_ok=False)
        verify(exe,expected,out)
    except (ValueError,KeyError,OSError,subprocess.TimeoutExpired) as exc:
        parser.exit(2,f"Unverified Riot profile: {exc}\n")

if __name__=="__main__":
    main()

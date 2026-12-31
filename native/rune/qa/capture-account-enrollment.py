"""Run the synthetic add-account Windows entry states in an isolated profile."""
import argparse
import hashlib, json, os, re, shutil, subprocess, sys, tempfile
from pathlib import Path
from PIL import Image,ImageStat
ROOT = Path(__file__).resolve().parents[3]
target = (ROOT / "native/rune/target").resolve()
reference = ROOT / "docs/rune-reference"
def sha(path):
 with path.open("rb") as f: return hashlib.file_digest(f,"sha256").hexdigest()
BROWSER = [(0.23,"accounts-add"),(0.61,"account-add-browser")]
LOCAL = [(0.23,"accounts-add"),(0.61,"account-add-local")]
A, N = "Aur\u00e9l\u00efne#EUW", "SignedIn#DEMO"
cases=[
 ("initial", [], 1.15),
 ("sources", [(0.23,"accounts-add")], 1.15),
 ("pending", BROWSER, 0.90),
 ("cancel", BROWSER+[(0.90,"account-add-cancel")], 1.95),
 ("browser", BROWSER, 1.95),
 ("browser-qr", BROWSER+[(1.78,"preview-qr-verify")], 2.82),
 ("browser-return", BROWSER+[(1.78,"accounts-back")], 2.10),
 ("local", LOCAL, 1.68),
 ("private", BROWSER+[(1.78,"accounts-back"),(2.07,"accounts-private")], 2.40),
]
def walk(node):
 yield node
 for c in node.get("children",[]): yield from walk(c)
def run_smoke(exe, expected, out):
 results=[]
 with tempfile.TemporaryDirectory(prefix="isolated-",dir=out) as d:
  d=Path(d); run=d/"peaks-rune.exe"; shutil.copyfile(exe,run)
  assert sha(run)==expected
  for name,events,at in cases:
   home=d/name; home.mkdir()
   env={k:v for k,v in os.environ.items() if not k.startswith(("PEAKS_","RIOT_","RUNE_"))}
   for label in ("APPDATA","LOCALAPPDATA","USERPROFILE","HOME","TMP","TEMP"):
    private=home/label.lower(); private.mkdir(); env[label]=str(private)
   env.update(PEAKS_DEMO="1",RUNE_CPU_FIRST="only")
   script=out/f"{name}-script.json"; png=out/f"{name}.png"; tree=out/f"{name}.json"
   script.write_text(json.dumps([{"t":t,"key":key} for t,key in events]),encoding="utf-8")
   p=subprocess.run([str(run),"--script",str(script),"--realtime","--size","1080x680","--scale","1","--prefer","reduce-motion","--at",str(at),"--snap",str(png),"--tree",str(tree)],cwd=home,env=env,creationflags=subprocess.CREATE_NO_WINDOW,timeout=30,encoding="utf-8",errors="replace",capture_output=True)
   assert p.returncode==0,(name,p.returncode,p.stderr[-1000:])
   with Image.open(png,formats=["PNG"]) as frame:
    assert frame.size==(1080,680) and max(ImageStat.Stat(frame.convert("RGB")).stddev)>5
   raw=json.loads(tree.read_text(encoding="utf-8-sig"))
   assert raw["reduced_motion"] and raw["scale"]==1
   ns=list(walk(raw["accessibility"]))
   active=next((x.get("name") for x in ns if x.get("key")=="sidebar-current-account"),None)
   keys={x["key"]:x for x in ns if "key" in x}
   names=[x.get("name","") for x in ns]
   tx=" ".join(names)
   if name=="initial":
    assert active==A and [x["name"] for x in ns if x.get("role")=="list-item"]==[A,"peaks#0001","serein#quiet"]
   if name=="sources":
    assert keys["account-enrollment"]["role"]=="dialog" and active is None
    assert [x.get("key") for x in ns if x.get("key") in {"account-add-browser","account-add-local"}]==["account-add-browser","account-add-local"]
    assert "account-new" not in keys and "account-add-cancel" not in keys
    assert all(x not in keys for x in ("accounts-filter","account-a","settings","preview-lock"))
   if name=="pending":
    assert "Connexion du compte fictif" in tx and "account-add-cancel" in keys and "account-new" not in keys
   if name=="cancel":
    assert active==A and "account-enrollment" not in keys and "account-new" not in keys and "accounts-add" in keys
   if name in {"browser","local"}:
    assert active==A and N in names and "enrolled-account-details" in keys and "account-enrollment" not in keys
    assert not any(x.startswith("play-") for x in keys)
    assert ("V\u00e9rifier le QR" in tx)==(name=="browser"), (name,ascii([x for x in names if "QR" in x]))
    if name=="local":
     assert "Aucune session r\u00e9utilisable" in tx
   if name=="browser-qr":
    assert active==N and "preview-qr-ready" in keys and "Aucun jeu lanc\u00e9." in tx
    assert "preview-qr-verify" not in keys and not any(x.startswith("play-") for x in keys)
   if name=="browser-return":
    assert active==A and [x["name"] for x in ns if x.get("role")=="list-item"]==[A,"peaks#0001","serein#quiet",N]
   if name=="private":
    assert N not in tx and "Joueur 4" in names and "account-new" in keys
   results.append({"case":name,"snapshot_sha256":sha(png)})
   print(name+": verified",flush=True)
 ref = next(x for x in json.loads((reference/"manifest.json").read_text(encoding="utf-8-sig"))["frames"] if x["file"]=="06-add.png")
 assert (ref["locale"],ref["streamer"],ref["width"],ref["height"]) == ("fr",False,1080,680)
 assert sha(reference/"06-add.png")==ref["sha256"]
 # 06 is a modal-only diagnostic; it must not increase the full-frame paired count.
 manifest=out/"06-modal-only.json"
 manifest.write_text(json.dumps([{"id":"06-add-modal-only","state":"Automatic probe completed; Browser/local source chooser open. Modal-only diagnostic.",
    "electron":"06-add.png","rune":"sources.png","locale":"fr","scale":1,"width":1080,"height":680}], indent=2),encoding="utf-8")
 comparison=out.with_name(out.name+"-modal-comparison")
 r=subprocess.run([sys.executable,"-B",str(Path(__file__).with_name("compare_pairs.py")),
    "--manifest",str(manifest),"--electron",str(reference),"--rune",str(out),"--out",str(comparison)],check=False)
 assert r.returncode in (0,1)
 report=json.loads((comparison/"report.json").read_text(encoding="utf-8"))
 assert report["results"][0]["status"] in {"different","exact"}
 (out/"summary.json").write_text(json.dumps({"exe_sha256":expected,"reference06_scope":"modal-only",
    "full_frame_pair_count_increment":0,"modal_comparison":str(comparison.relative_to(target)),"cases":results},indent=2),encoding="utf-8")
 print(f"{len(results)}/{len(cases)} headless enrollment states passed.")


def main():
 parser=argparse.ArgumentParser(description=__doc__)
 parser.add_argument("--exe",required=True,type=Path)
 parser.add_argument("--sha256",required=True)
 parser.add_argument("--out",required=True,type=Path)
 args=parser.parse_args()
 if not __debug__:
  parser.error("run this assertion-based recipe without Python optimization")
 exe, out = args.exe.resolve(), args.out.resolve()
 if sys.platform!="win32" or not exe.is_relative_to(target) or exe.suffix.lower()!=".exe":
  parser.error("use an authorized native Windows debug preview under native/rune/target")
 if out==target or not out.is_relative_to(target):
  parser.error("output must be a fresh directory below native/rune/target")
 expected=args.sha256.lower()
 if not re.fullmatch(r"[a-f0-9]{64}",expected) or not exe.is_file() or sha(exe)!=expected:
  parser.error("preview SHA-256 does not match the authorized build")
 out.mkdir(parents=True,exist_ok=False)
 print(out.name,flush=True)
 run_smoke(exe,expected,out)


if __name__=="__main__":
 main()
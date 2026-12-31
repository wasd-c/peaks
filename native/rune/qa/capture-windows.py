from pathlib import Path
import argparse, hashlib, json, os, subprocess, sys
from PIL import Image, ImageStat

root=Path(__file__).resolve().parents[3]
target=(root/'native'/'rune'/'target').resolve()
parser=argparse.ArgumentParser(description="Capture synthetic Rune/Windows visual QA without touching an installed profile.")
parser.add_argument("--exe",required=True,type=Path)
parser.add_argument("--sha256",required=True)
parser.add_argument("--out",required=True,type=Path)
args=parser.parse_args()
exe=args.exe.resolve()
w=args.out.resolve()
if not sys.platform.startswith("win"):
    parser.error("this harness targets a native Windows .exe")
if not exe.is_relative_to(target) or not w.is_relative_to(target) or w == target:
    parser.error("both the executable and a fresh output directory must be under native/rune/target")
if not exe.is_file() or hashlib.sha256(exe.read_bytes()).hexdigest().lower()!=args.sha256.lower():
    parser.error("supply the hash of the freshly built and authorized preview .exe")
native=w/'native-paired'
smoke=w/'synthetic-smoke'
scripts=w/'scripts'
profile=w/'synthetic-profile'
refs=root/'docs'/'rune-reference'
ref_data=json.loads((refs/'manifest.json').read_text(encoding="utf-8-sig"))
assert ref_data['data']=='synthetic' and ref_data['network']=='off'
w.mkdir(exist_ok=False,parents=True)
for d in (native,smoke,scripts,profile):
 d.mkdir(exist_ok=False)
for d in ('roaming','local','temp'):
 (profile/d).mkdir()
env={k:v for k,v in os.environ.items() if not k.startswith(('PEAKS_','RIOT_','RUNE_'))}
env.update({
 'APPDATA':str(profile/'roaming'),'LOCALAPPDATA':str(profile/'local'),
 'USERPROFILE':str(profile),'HOME':str(profile),'TEMP':str(profile/'temp'),
 'TMP':str(profile/'temp'),'RUNE_CPU_FIRST':'only','PEAKS_DEMO':'1',
})
frames={f['file']:f for f in ref_data['frames']}
pairs={
 '14-search.png': ('Recherche au repos : saisie vide et deux recherches r\u00e9centes',
    [{'t':0.12,'key':'search'}], ['Recherches r\u00e9centes','GameName#TAG','quietly#EUW','lumen#soft','search-recent-2']),
 '15-watchlist.png': ('Joueurs suivis : liste non filtr\u00e9e, trois joueurs suivis issus du m\u00eame jeu de donn\u00e9es fictifs',
    [{'t':0.12,'key':'watchlist'}], ['watch-results','quietly#EUW','lumen#soft','nori#000','Immortel 2','184 LP']),
 '16-standby.png': ('Partie en cours : aucune session, fixture sans Riot',
    [{'t':0.12,'key':'current'}], ['Aucune session','live-preview-state']),
 '17-live.png': ('Partie VALORANT fictive, Abyss 18:42, 10 joueurs',
    [{'t':0.1,'key':'current'},{'t':0.39,'key':'live-scenes'},{'t':0.71,'key':'live-val'}], ['Abyss','18:42','live-native-roster','dusk#EU','echo#808']),
 '22-settings.png': ('Paramètres : confidentialité/sécurité, fixture 15 minutes et 15 secondes',
    [{'t':0.12,'key':'settings'}], ['15 min','15 s','preview-streamer','Code de s\u00e9curit\u00e9']),
}
def capture(out,name,events,width,height,expect,exclude=(),at=1.30):
 shot=out/name
 tree=shot.with_suffix('.json')
 script=scripts/f'{shot.stem}.json'
 script.write_text(json.dumps(events,ensure_ascii=False),encoding='utf-8')
 p=subprocess.run([str(exe),'--script',str(script),'--realtime','--size',f'{width}x{height}','--scale','1','--at',str(at),'--snap',str(shot),'--tree',str(tree)],
     env=env,cwd=w,capture_output=True,encoding='utf-8',errors='replace',timeout=30,creationflags=subprocess.CREATE_NO_WINDOW)
 if p.returncode:
    raise RuntimeError(f'{name}: error {p.returncode}; stderr: {p.stderr[-1500:]}')
 with Image.open(shot,formats=['PNG']) as img:
    assert img.size==(width,height),(img.size,width,height)
    rgb=img.convert('RGB')
    assert max(ImageStat.Stat(rgb).stddev)>5,f'blank capture: {name}'
 typed=json.dumps(json.loads(tree.read_text(encoding='utf-8-sig')),ensure_ascii=False)
 for fragment in expect:
    assert fragment in typed, (name, fragment)
 for fragment in exclude:
    assert fragment not in typed, (name, fragment)
 print(f'{name}: {width}x{height} native Windows render, semantic state verified',flush=True)

for name,(state,events,expect) in pairs.items():
 f=frames[name]
 assert hashlib.sha256((refs/name).read_bytes()).hexdigest()==f['sha256']
 excluded={'14-search.png':['search-hits','search-recent-3','nori#000'],'15-watchlist.png':['watch-details']}.get(name,[])
 capture(native,name,events,f['width'],f['height'],expect,excluded)
for name,events,expect,exclude in (
 ('native-search',[{'t':0.1,'key':'search'},{'t':0.3,'key':'search-recent-1'},{'t':0.65,'type':'move','key':'search-hits','wait_s':3}],['quietly#EUW','112 RR'],[]),
 ('native-locked',[{'t':0.1,'key':'preview-lock'},{'t':0.35,'key':'locked-launch','wait_s':3}],['Peaks est verrouill\u00e9',"Aucun jeu n\u2019a \u00e9t\u00e9 lanc\u00e9."],['quietly#EUW','Aur\u00e9l\u00efne']),
 ('native-pin-invalid',[{'t':0.1,'key':'preview-lock'},{'t':0.3,'focus_key':'preview-pin'},{'t':0.45,'type':'type','text':'7896'}],['mock-pin-form','Code fictif incorrect'],['7896','account-a']),
 ('native-pin-unlock',[{'t':0.1,'key':'preview-lock'},{'t':0.3,'focus_key':'preview-pin'},{'t':0.45,'type':'type','text':'0427'}],['accounts-filter','account-a'],['mock-pin-form']),
 ('native-live-streamer',[{'t':0.1,'key':'current'},{'t':0.39,'key':'live-scenes'},{'t':0.69,'key':'live-val'},{'t':0.98,'key':'live-preview-streamer'}],['Abyss','Joueur 1'],['dusk#EU','echo#808']),
 ('native-lol-profile',[{'t':0.1,'key':'account-a'},{'t':0.53,'key':'open-league-profile'}],['League of Legends','lol-profile-scroll'],[]),
 ('native-val-profile',[{'t':0.1,'key':'account-a'},{'t':0.53,'key':'open-valorant-profile'}],['VALORANT','Ascendant 2','Historique des parties'],[]),
 ('native-tft-profile',[{'t':0.1,'key':'account-a'},{'t':0.53,'key':'open-tft-profile'}],['Teamfight Tactics','31 LP'],[]),
 ('native-recent-live',[{'t':0.1,'key':'current'},{'t':0.39,'key':'live-scenes'},{'t':0.67,'key':'live-val'},{'t':0.99,'key':'live-stats-recent'}],['Parties r\u00e9centes','21.2 / 14.6 / 6.4'],[]),
 ('native-followed',[{'t':0.1,'key':'watchlist'},{'t':0.35,'key':'watch-player-2','wait_s':3}],['lumen#soft','184 LP'],[]),
):
 capture(smoke,name+'.png',events,1080,680,expect,exclude)
capture(smoke,'native-follow-remove.png',[
 {'t':0.1,'key':'watchlist'}, {'t':0.45,'key':'watch-player-1'}, {'t':0.85,'key':'watch-toggle-follow'},
],1080,680,['watch-player-2','watch-player-3'],['watch-player-1','quietly#EUW'],at=1.5)
capture(smoke,'native-follow-restore.png',[
 {'t':0.1,'key':'watchlist'}, {'t':0.45,'key':'watch-player-1'}, {'t':0.85,'key':'watch-toggle-follow'},
 {'t':1.2,'key':'search'}, {'t':1.53,'key':'search-recent-1'}, {'t':1.87,'key':'search-toggle-follow'},
 {'t':2.3,'key':'watchlist'},
],1080,680,['watch-player-1','quietly#EUW','watch-player-3'],['Mise \u00e0 jour\u2026'],at=2.8)
report=[]
for f in ref_data['frames']:
 name=f['file']
 report.append({'id':Path(name).stem,'state':pairs[name][0] if name in pairs else 'Pas de capture Rune vérifiée dans le même état',
  'locale':f['locale'],'scale':1,'width':f['width'],'height':f['height'],'electron':name,'rune':name})
manifest=w/'parity-cases.json'
manifest.write_text(json.dumps(report,ensure_ascii=False,indent=2),encoding='utf-8')
comparison=w/'pixel-comparison'
check=subprocess.run([sys.executable,str(Path(__file__).with_name('compare_pairs.py')),
 '--manifest',str(manifest),'--electron',str(refs),'--rune',str(native),'--out',str(comparison)],env=env,cwd=w,check=False)
if check.returncode not in (0,1):
 raise RuntimeError(f'Pixel validator failed: {check.returncode}')
entries=json.loads((comparison/'report.json').read_text(encoding='utf-8'))['results']
for r in entries:
 if r['status']!='missing':
    print(r['id'],r['status'],r.get('changed_pct'),r.get('above_threshold_pct'))
print("Lock stays unpaired: the preview takes only a separate synthetic code and does not implement the recovery/reset flow.")

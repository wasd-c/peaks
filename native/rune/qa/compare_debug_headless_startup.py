#!/usr/bin/env python3
# A/B probe of debug headless startup, not native release or input-to-photon timing.
import argparse
import hashlib
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys
import time

from PIL import Image, ImageChops

root=Path(__file__).resolve().parents[3]
target=(root/'native'/'rune'/'target').resolve()
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--before',required=True,type=Path)
p.add_argument('--before-sha256',required=True)
p.add_argument('--after',required=True,type=Path)
p.add_argument('--after-sha256',required=True)
p.add_argument('--out',required=True,type=Path)
p.add_argument('--repeats',type=int,default=5,choices=range(3,10))
a=p.parse_args()
out=a.out.resolve()
if sys.platform!='win32' or not out.is_relative_to(target) or out==target:
    p.error('requires a new directory under the Windows lab target folder')
bins={k:getattr(a,k).resolve() for k in ('before','after')}
def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()
for k,x in bins.items():
    if not x.is_relative_to(target) or not x.is_file() or sha(x)!=getattr(a,k+'_sha256').lower():
        p.error('fixture binaries must be verified debug previews from this target folder')
# Rune --tree/--snap are only guaranteed headless in these debug preview builds.
# Require PE Debug assertions and the trusted proof CLI to have been checked at build time.
out.mkdir(parents=True,exist_ok=False)
raw={k:[] for k in bins}
settled={}
warnings={k:0 for k in bins}
for i in range(-1,a.repeats):
    order=('before','after') if i%2==0 else ('after','before')
    for k in order:
        scratch=out/f'{k}-{i+2}'
        for d in ('roaming','local','temp'):
            (scratch/d).mkdir(parents=True,exist_ok=False)
        env={k:v for k,v in os.environ.items() if not k.startswith(('PEAKS_','RIOT_','RUNE_'))}
        env.update(PEAKS_DEMO='1',RUNE_CPU_FIRST='only',APPDATA=str(scratch/'roaming'),
            LOCALAPPDATA=str(scratch/'local'),USERPROFILE=str(scratch),HOME=str(scratch),
            TEMP=str(scratch/'temp'),TMP=str(scratch/'temp'))
        tree=scratch/'tree.json'
        args=[str(bins[k]),'--size','1080x680','--scale','1','--tree',str(tree)]
        start=time.perf_counter_ns()
        result=subprocess.run(args,env=env,cwd=scratch,capture_output=True,encoding='utf-8',
            errors='replace',timeout=15,creationflags=subprocess.CREATE_NO_WINDOW,check=True)
        end=time.perf_counter_ns()
        layout=tree.read_text(encoding='utf-8-sig')
        assert 'accounts-filter' in layout and 'account-a' in layout, 'wrong entry point'
        if i>=0:
            raw[k].append((end-start)/1e6)
            if '`init` blocked' in result.stderr:
                warnings[k]+=1
        if i<0:
            snap=scratch/'settled.png'
            subprocess.run([*args,'--realtime','--at','0.9','--snap',str(snap)],env=env,cwd=scratch,
                capture_output=True,timeout=15,creationflags=subprocess.CREATE_NO_WINDOW,check=True)
            settled[k]=snap
imgs=[Image.open(settled[k]).convert('RGB') for k in ('before','after')]
delta=ImageChops.difference(*imgs)
r={'scope':'debug, CPU-only headless process start to semantic result and exit; not production launch',
    'binarySha256':{k:sha(x) for k,x in bins.items()},
    'wallMs':raw,'medianWallMs':{k:statistics.median(v) for k,v in raw.items()},
    'rangeMs':{k:[min(v),max(v)] for k,v in raw.items()}, 'initBlockedWarnings':warnings,
    'settledAccounts1080At900MsPixelEqual': delta.getbbox() is None}
(out/'report.json').write_text(json.dumps(r,indent=2),encoding='utf-8')
print(json.dumps(r,indent=2))

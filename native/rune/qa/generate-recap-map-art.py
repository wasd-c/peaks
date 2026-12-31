"""Deterministically re-encode bundled Electron map art, without adding a decoder.
Uses only the checked-in catalogue. No input from bridge data or network.
"""
from pathlib import Path
import hashlib,json
from PIL import Image
ROOT=Path(__file__).resolve().parents[3]
BASE=ROOT/'src/peaks/ui/assets/riot'
OUT=ROOT/'native/rune/assets/recap-maps'
OUT.mkdir(exist_ok=True)
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
index=json.loads((BASE/'valorant/index.json').read_text(encoding='utf-8'))
seen={}; aliases=[]; payloads=[]
for m in index['maps']:
    source=BASE/m['path']; digest=sha(source)
    if digest not in seen:
        id=len(payloads); slug=f'val-{id:02}'
        target=OUT/(slug+'.png')
        image=Image.open(source).convert('RGB')
        image.thumbnail((768,768),Image.Resampling.LANCZOS)
        image.quantize(colors=256,method=Image.Quantize.MEDIANCUT,dither=Image.Dither.FLOYDSTEINBERG).save(target,format='PNG',optimize=True)
        seen[digest]=id
        payloads.append(dict(id=id,path=target.relative_to(ROOT).as_posix(),source=source.relative_to(ROOT).as_posix(),source_sha256=digest,png_sha256=sha(target),width=image.width,height=image.height,bytes=target.stat().st_size))
    aliases.append(dict(id=seen[digest],displayName=m['displayName'],uuid=m['uuid'],mapUrl=m['mapUrl']))
(OUT/'manifest.json').write_text(json.dumps(dict(process={'longest_side':768,'format':'indexed PNG','palette':256,'resample':'Lanczos','dither':'Floyd-Steinberg','source':'original Electron catalogue'},maps=aliases,payloads=payloads),indent=2,ensure_ascii=False)+'\n',encoding='utf-8')
print(f'{len(aliases)} aliases / {len(payloads)} payloads / {sum(p["bytes"] for p in payloads):,} bytes')

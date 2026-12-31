"""Read the pinned, already generated QA PNG; approximate a bilinear preview.
No app, GPU, OS input or capture. The retained .png is never modified.
Requires Pillow and NumPy, used by visual QA only.
"""
import argparse
import hashlib
import json
from pathlib import Path
import numpy as np
from PIL import Image
root = Path('native/rune/target/win-preview-a931/poster-export-proof-F30AFC9C')
png=root/'peaks-match-preview.png'
sha=hashlib.sha256(png.read_bytes()).hexdigest()
assert sha == '87102048e79d3bbfbedd29c2fe6c5a56dc9fc059a100a0866bd00c1ceef2a9f2'
src=np.array(Image.open(png).convert('RGBA'))
assert src.shape==(900,1600,4)
full=(src.reshape(450,2,800,2,4).astype(np.int32))
a=full[...,3:4]
sum_a=a.sum(axis=(1,3))
half=np.divide((full*a).sum(axis=(1,3))+(sum_a//2),np.maximum(sum_a,1)).astype(np.uint8)
half[...,3:4]=(sum_a+2)//4
del full,a,sum_a

def sample(src, w,h,ow,oh, px=0,py=0):
    # At destination pixel centres, preserving the measured fractional extent.
    H,W=src.shape[:2]
    x=np.clip((np.arange(ow)+.5-px)*W/w-.5,0,W-1); y=np.clip((np.arange(oh)+.5-py)*H/h-.5,0,H-1)
    i=x.astype(int); j=y.astype(int)
    a=x-i; b=y-j
    i2=np.minimum(i+1,W-1);j2=np.minimum(j+1,H-1)
    row0=src[j[:,None],i[None,:],:3]*(1-a[None,:,None])+src[j[:,None],i2[None,:],:3]*a[None,:,None]
    row1=src[j2[:,None],i[None,:],:3]*(1-a[None,:,None])+src[j2[:,None],i2[None,:],:3]*a[None,:,None]
    return np.round(row0*(1-b[:,None,None])+row1*b[:,None,None]).astype(np.int16)
def metric(a,b):
    d=np.abs(a-b)
    return dict(mean=round(float(d.mean()),3), above_8_pct=round(float((d.max(axis=-1)>8).mean()*100),3), above_32_pct=round(float((d.max(axis=-1)>32).mean()*100),3), max=int(d.max()))
def inspect(w, dx=0,dy=0):
    h=w*9/16; ow=int(w); oh=int(h)
    a=sample(src,w,h,ow,oh,dx,dy);b=sample(half,w,h,ow,oh,dx,dy)
    areas={'all':(0,0,ow,oh),'small stats and text':(int(.1*w),int(.62*h),int(.87*w),int(.89*h)),'tags & footer':(int(.1*w),int(.76*h),int(.87*w),int(.97*h))}
    d={k:metric(a[t:b0,l:r],b[t:b0,l:r]) for k,(l,t,r,b0) in areas.items()}
    if w==796 and dx==0 and dy==0:
        ref=np.array(Image.open(root/'default.frame.png').convert('RGB')).astype(np.int16)
        ref=ref[136:136+oh,237:237+ow]
        d['full vs existing capture interior']=metric(a[20:-20,20:-20],ref[20:-20,20:-20])
        d['half vs existing capture interior']=metric(b[20:-20,20:-20],ref[20:-20,20:-20])
    return d
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--emit-raw", action="store_true", help="write fixture-only straight RGBA to ignored target lab")
args = parser.parse_args()
if args.emit_raw:
    scratch = root.parent / "profile-art-patch" / "poster-half-unit"
    scratch.mkdir(parents=True, exist_ok=True)
    (scratch / "poster-87102048.rgba").write_bytes(src.tobytes())
result = {
    "source_sha_before": sha,
    "source_sha_after": hashlib.sha256(png.read_bytes()).hexdigest(),
    "alpha_min": int(src[..., 3].min()),
    "scope": "offline encoded PNG; bilinear model, not an actual Rune capture",
    "diagnostic": {str(w): inspect(w) for w in [796, 640]},
}
assert result["source_sha_before"] == result["source_sha_after"]
print(json.dumps(result, indent=2))

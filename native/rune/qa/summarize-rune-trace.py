#!/usr/bin/env python3
# Describe the pinned Rune's JSONL trace without claiming display latencies.
import argparse
import json
import math
from pathlib import Path


def summarize(rows, controls):
    if not rows or rows[0].get('type') != 'header':
        raise ValueError('Missing Rune trace header')
    header, *events = rows
    frames = [r for r in events if type(r.get('n')) is int and type(r.get('t')) in (int,float)]
    if not frames or any(not math.isfinite(f['t']) for f in frames):
        raise ValueError('No valid Rune frame timestamps')
    if any(b['t'] < a['t'] for a,b in zip(frames,frames[1:])):
        raise ValueError('Trace frame timestamps are not monotonic')
    results = {name: [] for name in controls}
    for r in frames:
        for ev in r.get('ev',[]):
            if isinstance(ev,str) and ev.startswith('press '):
                leaf=ev.rsplit('/',1)[-1]
                if leaf in results:
                    results[leaf].append(r['t'])
    return {
        'scope': 'instrumentation only; not startup or input-to-photon timing',
        'clock': header.get('clock'),
        'platform': header.get('platform'),
        'frameCount': len(frames),
        'firstTraceFrameMs': frames[0]['t'],
        'lastTraceFrameMs': frames[-1]['t'],
        'controlFirstTraceFrameMs': {k: v[0] if v else None for k,v in results.items()},
        'compositorPresentationFrameCount': sum(type(r.get('present_ms')) in (int,float) for r in frames),
    }


if __name__ == '__main__':
    parser=argparse.ArgumentParser(description='Summarize Rune trace frames with timing limitations.')
    parser.add_argument('trace',type=Path)
    parser.add_argument('--control',action='append',default=[])
    args=parser.parse_args()
    rows=[json.loads(line) for line in args.trace.read_text(encoding='utf-8-sig').splitlines() if line.strip()]
    summary=summarize(rows,args.control)
    print(json.dumps(summary,indent=2))
    if any(v is None for v in summary['controlFirstTraceFrameMs'].values()):
        raise SystemExit(2)

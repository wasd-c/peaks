"""Verify a SHA-pinned Windows report capture, then compare its reference PNG."""
import argparse
from decimal import Decimal, ROUND_HALF_UP
import hashlib
import json
from pathlib import Path
import re
from PIL import Image, ImageChops

ROOT = Path(__file__).resolve().parents[3]
TARGET = (ROOT / 'native/rune/target').resolve()
REF = ROOT / 'docs/rune-reference'
FIXTURE = ROOT / 'native/rune/fixtures/valorant-abyss-report.json'

def sha(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f,'sha256').hexdigest()

def walk(n):
    yield n
    for child in n.get('children',[]):
        yield from walk(child)

def ratio(data,num,den,places=0):
    if data.get(num) is None or not data.get(den):
        return '—'
    frac = Decimal(data[num]) / Decimal(data[den])
    value = format(frac.quantize(Decimal(1).scaleb(-places),rounding=ROUND_HALF_UP),'f')
    return (value.rstrip('0').rstrip('.') if places else value).replace('.',',')

def measure(reference, actual, crop):
    delta = ImageChops.difference(reference.crop(crop),actual.crop(crop))
    p = delta.get_flattened_data()
    n = delta.width * delta.height
    return {'pixels':n,'any_difference_pct':100*sum(max(px)>0 for px in p)/n,
        'difference_gt_rgb8_pct':100*sum(max(px)>8 for px in p)/n}

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--capture',type=Path,required=True)
    parser.add_argument('--exe',type=Path,required=True)
    parser.add_argument('--sha256',required=True)
    args=parser.parse_args()
    exe,directory=args.exe.resolve(),args.capture.resolve()
    expected=args.sha256.casefold()
    if not __debug__ or not exe.is_relative_to(TARGET) or not directory.is_relative_to(TARGET) or not re.fullmatch('[0-9a-f]{64}',expected) or sha(exe)!=expected:
        parser.error('Use the checked Windows executable and capture directory under native/rune/target')
    run=json.loads((directory/'full-report.json').read_text(encoding='utf-8-sig'))
    assert run['scale']==1 and run['reduced_motion'] and run['viewport']==[1280.,720.],run['viewport']
    stages={n['key']:n for n in walk(run['accessibility']) if 'key' in n}
    matches=json.loads(FIXTURE.read_text(encoding='utf-8'))
    assert matches['id']=='v-1' and matches['map']=='Abyss' and matches['duration']=='34:12'
    assert 'demo-match-recap' not in stages and 'preview-poster-dialog' not in stages
    header=stages['page-title']
    names=[n.get('name') for n in walk(header)]
    assert all(v in names for v in ['Abyss','Compétition','Victoire','13 — 8','il y a 42 minutes'])
    modern_header = 'report-header-duration' in stages
    if modern_header:
        assert '34:12' in [item.get('name') for item in walk(stages['report-header-duration'])]
        assert 'il y a 42 minutes' in [item.get('name') for item in walk(stages['report-header-played'])]
        assert '◷ 34:12' not in names and names.count('34:12') == 1
        for key, label in [('val-back',"Retour à l’historique"),
                           ('val-report-scoreboard','Tableau des scores'),
                           ('val-report-performance','Performances'),
                           ('preview-poster-open','Partager la partie')]:
            control = stages[key]
            assert control['role'] == 'button' and control['name'] == label
            assert {'click', 'focus'} <= set(control.get('actions', ())), key
    else:
        assert '◷ 34:12' in names
    score_ink_x = next(n['bounds'][0] for n in walk(header) if n.get('name') == '13 — 8')
    assert abs(header['bounds'][0]-248)<=1.5 and abs(header['bounds'][2]-1020)<=2
    metrics=0
    for ti,team in enumerate(matches['teams']):
        rows=stages[f'abyss-team-{ti}']
        nodes=list(walk(rows))
        assert rows['name']==['Ton équipe','Adversaires'][ti]
        assert str(team['score']) in [x.get('name') for x in nodes]
        for i,p in enumerate(team['players']):
            card=stages[f'player-history-team-{ti}-{i}']
            assert card in nodes and card['name'].startswith(p['riotId']+',')
            bounds=card['bounds']
            assert bounds[2]>=180 and bounds[3]>200 and bounds[0]+bounds[2]<=1254 and bounds[1]+bounds[3]<=695,bounds
            approx_x=265+i*199
            assert abs(bounds[0]-approx_x)<=6 and abs(bounds[1]-[189,460][ti])<=6,bounds
            assert card['name'].endswith(f'Groupe {ti+1}') == bool(p.get('partyId'))
            desc=[n.get('name') for n in walk(card) if 'name' in n]
            assert f"{p['agent']} · Niveau {p['accountLevel']}" in desc
            assert p['currentRank'].replace('Diamond','Diamant') in desc
            assert p['peakRank'].replace('Immortal','Immortel') in desc
            assert p['peakRankSeason'] in desc
            assert p['score'] in desc
            for source in ('overallStats','stats'):
                d=p[source]
                for n,m,places in [('kills','deaths',2),('combatScore','roundsPlayed',0),('damage','roundsPlayed',0)]:
                    assert ratio(d,n,m,places) in desc,(p['name'],source,n,ratio(d,n,m,places))
                    metrics+=1
    assert stages['report-tag-0-3-0']['name']=='Marchand de têtes'
    assert stages['report-tag-0-3-1']['name']=='Jamais deux sans trois'
    assert not run.get('warnings'),run.get('warnings')
    idx=json.loads((REF/'manifest.json').read_text(encoding='utf-8-sig'))
    frame=next(f for f in idx['frames'] if f['file']=='19-report.png')
    assert idx['data']=='synthetic' and idx['network']=='off'
    ref=REF/frame['file']
    assert sha(ref)==frame['sha256']
    with Image.open(ref) as ref_im, Image.open(directory/'full-report.png') as new_im:
        a,b=ref_im.convert('RGB'),new_im.convert('RGB')
        assert a.size==b.size==(1280,720)
        d={'complete_frame':measure(a,b,(0,0,1280,720)),
            'report_surface':measure(a,b,(248,76,1268,708)),
            'report_heading':measure(a,b,(248,76,1268,141)),
            'right_header_actions':measure(a,b,(846,90,1246,129))}
    summary={'exe_sha256':expected,'scope':'Report screenshot: exact synthetic roster, values and geometry, visual comparison only after checks',
        'players':10,'stat_cells':metrics,'source_sha256':frame['sha256'],
        'header_layout':{'uses_vector_icons':modern_header,'score_layout_x':score_ink_x},'metrics':d}
    (directory/'scoreboard-comparison.json').write_text(json.dumps(summary,ensure_ascii=False,indent=2),encoding='utf-8')
    print(json.dumps(summary,ensure_ascii=False))

if __name__=='__main__':
    main()

#!/usr/bin/env python3
"""Verify live SRP assets (blockstates/models/textures promoted).
Exits non-zero on regressions; prints unresolved report path.
"""
from __future__ import annotations
import json, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MOD = ROOT / "horizon-native-mods" / "srp_core"
LIVE = MOD / "assets/srp_core"
DATA = MOD / "data/srp_core"
PROMO = ROOT / "reference/parity/promotion-report.json"
UNRES = ROOT / "reference/parity/promotion-unresolved.json"
STALE_IDS = ROOT / "reference/parity/reference-stale-lang-ids.json"

def load_json(p): return json.loads(p.read_text())
def ids(d): return sorted(p.stem for p in d.glob('*.json'))

def norm_model_id(model: str):
    if not model or not isinstance(model,str) or model.startswith('#'): return None
    ns, path = model.split(':',1) if ':' in model else ('minecraft', model)
    if ns != 'srp_core': return None
    return f'assets/srp_core/models/{path}.json'
def norm_tex_id(tex: str):
    if not tex or not isinstance(tex,str) or tex.startswith('#'): return None
    ns, path = tex.split(':',1) if ':' in tex else ('minecraft', tex)
    if ns != 'srp_core': return None
    return f'assets/srp_core/textures/{path}.png'

def collect_blockstate_refs(p):
    refs=[]
    try: d=load_json(p)
    except Exception: return [('parse_error', str(p))]
    def add_model(v):
        if isinstance(v,str):
            m=norm_model_id(v); 
            if m: refs.append(m)
        elif isinstance(v,dict):
            m=v.get('model')
            if isinstance(m,str):
                mm=norm_model_id(m)
                if mm: refs.append(mm)
        elif isinstance(v,list):
            for it in v: add_model(it)
    if isinstance(d.get('variants'),dict):
        for v in d['variants'].values(): add_model(v)
    if isinstance(d.get('multipart'),list):
        for part in d['multipart']: add_model(part.get('apply'))
    return refs

def collect_model_refs(p):
    refs=[]
    try: d=load_json(p)
    except Exception: return [('parse_error', str(p))]
    parent=d.get('parent')
    if isinstance(parent,str):
        m=norm_model_id(parent)
        if m: refs.append(m)
    tex=d.get('textures')
    if isinstance(tex,dict):
        for v in tex.values():
            if isinstance(v,str):
                t=norm_tex_id(v)
                if t: refs.append(t)
    return refs

def main():
    block_ids = ids(DATA/'horizon/block')
    all_item_ids = ids(DATA/'horizon/item')
    stale_doc = load_json(STALE_IDS) if STALE_IDS.exists() else {"ids": []}
    stale_ids = sorted({e["id"] for e in stale_doc.get("ids", []) if e.get("id")})
    item_ids = [i for i in all_item_ids if i not in stale_ids]
    live_files = {f'assets/srp_core/{p.relative_to(LIVE).as_posix()}' for p in LIVE.rglob('*') if p.is_file()} if LIVE.exists() else set()

    missing_blockstates = [bid for bid in block_ids if f'assets/srp_core/blockstates/{bid}.json' not in live_files]
    missing_item_models = [iid for iid in item_ids if f'assets/srp_core/models/item/{iid}.json' not in live_files]

    unresolved=[]
    # blockstate refs
    for bid in block_ids:
        rel=f'assets/srp_core/blockstates/{bid}.json'
        p=LIVE/ f'blockstates/{bid}.json'
        if not p.exists(): continue
        for ref in collect_blockstate_refs(p):
            if isinstance(ref,tuple): unresolved.append({'from':rel,'type':ref[0],'ref':ref[1]}); continue
            if ref not in live_files: unresolved.append({'from':rel,'type':'model','ref':ref})
    # model refs
    for p in sorted((LIVE/'models').rglob('*.json')) if (LIVE/'models').exists() else []:
        rel=f'assets/srp_core/{p.relative_to(LIVE).as_posix()}'
        for ref in collect_model_refs(p):
            if isinstance(ref,tuple): unresolved.append({'from':rel,'type':ref[0],'ref':ref[1]}); continue
            if ref not in live_files: unresolved.append({'from':rel,'type':'model_or_texture','ref':ref})

    promo = load_json(PROMO) if PROMO.exists() else {}
    totals = promo.get('totals',{})

    report = {
        'ok': len(missing_blockstates)==0 and len(missing_item_models)==0 and len(unresolved)==0,
        'counts': {
            'blocks_total': len(block_ids),
            'items_total': len(all_item_ids),
            'required_item_models': len(item_ids),
            'reference_stale_lang_ids_excluded': len(stale_ids),
            'live_files': len(live_files),
            'live_blockstates': sum(1 for f in live_files if f.startswith('assets/srp_core/blockstates/')),
            'live_models': sum(1 for f in live_files if f.startswith('assets/srp_core/models/')),
            'live_textures': sum(1 for f in live_files if f.startswith('assets/srp_core/textures/')),
            'missing_blockstates': len(missing_blockstates),
            'missing_item_models': len(missing_item_models),
            'unresolved_srp_core_refs': len(unresolved),
        },
        'promotion_totals': totals,
        'missing_blockstates': missing_blockstates[:50],
        'missing_item_models': missing_item_models[:50],
        'unresolved_refs': unresolved[:200],
        'unresolved_report': str(UNRES.relative_to(ROOT)) if UNRES.exists() else None,
    }
    print(json.dumps(report, indent=2, ensure_ascii=False))
    if not report['ok']:
        print(f"UNRESOLVED REPORT: {UNRES}", file=sys.stderr)
        return 1
    return 0

if __name__=='__main__':
    sys.exit(main())

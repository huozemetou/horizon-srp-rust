#!/usr/bin/env python3
"""Promote converted staging assets to live (local-only, owner-requested).

Copies staging/assets-converted/assets/srp_core/{blockstates,models,textures}
to horizon-native-mods/srp_core/assets/srp_core/...
Does NOT touch sounds.

Usage:
  python3 tools/promote_assets.py [--check]
"""
from __future__ import annotations
import argparse, hashlib, json, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MOD = ROOT / "horizon-native-mods" / "srp_core"
CONVERTED = MOD / "data/srp_core/staging/assets-converted/assets/srp_core"
LIVE = MOD / "assets/srp_core"
REPORT = ROOT / "reference/parity/promotion-report.json"
MANIFEST = ROOT / "reference/parity/assets-manifest.json"
KINDS = ("blockstates", "models", "textures")

def sha256(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()

def load_json(p: Path):
    return json.loads(p.read_text())

def iter_converted():
    for kind in KINDS:
        base = CONVERTED / kind
        if not base.exists(): continue
        for p in sorted(base.rglob('*')):
            if p.is_file():
                yield kind, p, p.relative_to(CONVERTED).as_posix()

def norm_model_id(model: str):
    if not model or not isinstance(model, str): return None
    if model.startswith('#'): return None
    ns, path = model.split(':', 1) if ':' in model else ('minecraft', model)
    if ns != 'srp_core': return None
    return f'assets/srp_core/models/{path}.json'

def norm_tex_id(tex: str):
    if not tex or not isinstance(tex, str): return None
    if tex.startswith('#'): return None
    ns, path = tex.split(':', 1) if ':' in tex else ('minecraft', tex)
    if ns != 'srp_core': return None
    return f'assets/srp_core/textures/{path}.png'

def collect_refs_from_model(path: Path):
    refs = []
    try: d = load_json(path)
    except Exception: return refs
    parent = d.get('parent')
    if isinstance(parent, str):
        pid = norm_model_id(parent)
        if pid: refs.append(('model_parent', pid))
    tex = d.get('textures')
    if isinstance(tex, dict):
        for v in tex.values():
            if isinstance(v, str):
                tid = norm_tex_id(v)
                if tid: refs.append(('texture', tid))
    return refs

def collect_refs_from_blockstate(path: Path):
    refs = []
    try: d = load_json(path)
    except Exception: return refs
    def add_model(v):
        if isinstance(v, str):
            mid = norm_model_id(v)
            if mid: refs.append(('model', mid))
        elif isinstance(v, dict):
            m=v.get('model')
            if isinstance(m,str):
                mid=norm_model_id(m)
                if mid: refs.append(('model', mid))
        elif isinstance(v, list):
            for it in v: add_model(it)
    if isinstance(d.get('variants'), dict):
        for v in d['variants'].values(): add_model(v)
    if isinstance(d.get('multipart'), list):
        for part in d['multipart']: add_model(part.get('apply'))
    return refs

def live_path_for(rel: str) -> Path:
    return LIVE / rel

def build():
    promoted = []
    for kind, src, rel in iter_converted():
        b = src.read_bytes()
        dst = live_path_for(rel)
        promoted.append({
            'kind': kind.rstrip('s'),
            'rel': f'assets/srp_core/{rel}',
            'source': str(src.relative_to(ROOT)),
            'live': str(dst.relative_to(ROOT)),
            'sha256': sha256(b),
            'bytes': len(b),
            'license_status': 'unverified',
            'distribution_scope': 'local-only',
        })
    return promoted

def validate(promoted):
    # file set that will exist live (promoted + existing live non-sound/lang already)
    live_set = set()
    for p in promoted:
        live_set.add(p['rel'])
    # also include existing live files
    if LIVE.exists():
        for p in LIVE.rglob('*'):
            if p.is_file():
                live_set.add(f'assets/srp_core/{p.relative_to(LIVE).as_posix()}')
    unresolved = []
    # check blockstates
    for p in promoted:
        if p['kind'] == 'blockstate':
            src = ROOT / p['source']
            for rtype, ref in collect_refs_from_blockstate(src):
                if ref not in live_set:
                    unresolved.append({'from': p['rel'], 'type': rtype, 'ref': ref})
    # check models (including parent chains reachable from promoted models)
    # build model map
    model_bytes = {}
    for p in promoted:
        if p['kind'] == 'model':
            model_bytes[p['rel']] = ROOT / p['source']
    seen = set()
    def walk_model(rel, src_path):
        if rel in seen: return
        seen.add(rel)
        for rtype, ref in collect_refs_from_model(src_path):
            if ref not in live_set:
                unresolved.append({'from': rel, 'type': rtype, 'ref': ref})
            if rtype == 'model_parent' and ref in model_bytes and ref not in seen:
                walk_model(ref, model_bytes[ref])
    for rel, src in model_bytes.items():
        walk_model(rel, src)
    # dedupe unresolved
    uniq = []
    seen_u = set()
    for u in unresolved:
        k=(u['from'],u['type'],u['ref'])
        if k in seen_u: continue
        seen_u.add(k); uniq.append(u)
    return uniq

def attempt_gap_derivations(promoted, unresolved):
    # evidence-backed only:
    # - item model from parent+texture where texture exists live
    # - blockstate variant from existing shared blockstate (converted) - not possible if not in converted
    # We'll only derive item models when texture exists in promoted/live.
    promoted_rels = {p['rel'] for p in promoted}
    derivations = []
    # load manifest to find 104 gaps
    gaps = []
    if MANIFEST.exists():
        m = load_json(MANIFEST)
        for a in m.get('assets', []):
            if a.get('kind') in ('blockstate','model','texture') and a.get('blocker') == 'missing-required':
                gaps.append(a)
    for g in gaps:
        path = g['path']
        if g['kind'] == 'model' and path.startswith('assets/srp_core/models/item/'):
            name = Path(path).stem
            tex = f'assets/srp_core/textures/item/{name}.png'
            if tex in promoted_rels:
                # evidence-backed: texture exists
                model = {"parent": "minecraft:item/generated", "textures": {"layer0": f"srp_core:item/{name}"}}
                derivations.append({'path': path, 'kind': 'model', 'status': 'derivable_generated', 'rule': 'item_generated_from_existing_texture', 'texture': tex, 'content': model})
            else:
                derivations.append({'path': path, 'kind': 'model', 'status': 'no_source', 'reason': 'no_jar_ancestor_and_texture_missing'})
        elif g['kind'] == 'blockstate':
            derivations.append({'path': path, 'kind': 'blockstate', 'status': 'no_source', 'reason': 'no_jar_ancestor_no_shared_blockstate_in_converted'})
        elif g['kind'] == 'texture':
            derivations.append({'path': path, 'kind': 'texture', 'status': 'no_source', 'reason': 'no_jar_ancestor'})
        else:
            derivations.append({'path': path, 'kind': g.get('kind'), 'status': 'no_source', 'reason': 'no_jar_ancestor'})
    return gaps, derivations

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--check', action='store_true')
    args = ap.parse_args()

    promoted = build()
    unresolved = validate(promoted)
    gaps, derivations = attempt_gap_derivations(promoted, unresolved)

    # apply derivations that are evidence-backed (write model files)
    derived_written = []
    for d in derivations:
        if d.get('status') == 'derivable_generated' and d['kind'] == 'model':
            dst = LIVE / d['path'].removeprefix('assets/srp_core/')
            b = (json.dumps(d['content'], indent=2, ensure_ascii=False) + "\n").encode()
            if args.check:
                if not dst.exists():
                    print(f'MISSING DERIVED: {dst}')
                    return 1
                if dst.read_bytes() != b:
                    print(f'DERIVED MISMATCH: {dst}')
                    return 1
            else:
                dst.parent.mkdir(parents=True, exist_ok=True)
                dst.write_bytes(b)
            derived_written.append({'path': d['path'], 'sha256': sha256(b), 'bytes': len(b), 'rule': d['rule']})
            promoted_rels_add = d['path']
            # also make it visible to live_set for unresolved computation? already validated
    # ensure derived models included in report list
    for dw in derived_written:
        promoted.append({
            'kind': 'model', 'rel': dw['path'],
            'source': 'derived:' + dw['rule'],
            'live': str((LIVE / dw['path'].removeprefix('assets/srp_core/')).relative_to(ROOT)),
            'sha256': dw['sha256'], 'bytes': dw['bytes'],
            'license_status': 'unverified', 'distribution_scope': 'local-only', 'derived': True,
        })

    # re-validate with derived included
    unresolved2 = validate(promoted)

    # write/copy promoted files
    if not args.check:
        for p in promoted:
            if p.get('derived'): continue
            src = ROOT / p['source']
            dst = ROOT / p['live']
            dst.parent.mkdir(parents=True, exist_ok=True)
            dst.write_bytes(src.read_bytes())
        # derived already written above
    else:
        # check all promoted exist and match
        for p in promoted:
            dst = ROOT / p['live']
            if not dst.exists():
                print(f'MISSING LIVE: {p["live"]}')
                return 1
            b = dst.read_bytes()
            if sha256(b) != p['sha256']:
                print(f'HASH MISMATCH: {p["live"]}')
                return 1
            if len(b) != p['bytes']:
                print(f'SIZE MISMATCH: {p["live"]}')
                return 1

    # unresolved refs report
    unresolved_path = ROOT / 'reference/parity/promotion-unresolved.json'
    report = {
        'schema': 1,
        'generated_by': 'tools/promote_assets.py',
        'distribution_scope': 'local-only',
        'owner_requested': True,
        'note': 'Live promotion owner-requested for local use. Jar-derived assets remain license_status=unverified; not cleared for redistribution/packaging.',
        'totals': {
            'promoted_total': len(promoted),
            'promoted_by_kind': {
                'blockstate': sum(1 for p in promoted if p['kind']=='blockstate'),
                'model': sum(1 for p in promoted if p['kind']=='model'),
                'texture': sum(1 for p in promoted if p['kind']=='texture'),
            },
            'derived': len(derived_written),
            'unresolved_refs': len(unresolved2),
            'gaps_total': len(gaps),
            'gaps_no_source': sum(1 for d in derivations if d.get('status')=='no_source'),
            'gaps_derivable_generated': sum(1 for d in derivations if d.get('status')=='derivable_generated'),
        },
        'unresolved_refs': unresolved2[:500],
        'gap_derivations': derivations,
        'promoted': promoted,
    }
    REPORT.parent.mkdir(parents=True, exist_ok=True)
    if not args.check:
        REPORT.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
        print(json.dumps({'ok': True, 'wrote': str(REPORT), 'totals': report['totals']}, indent=2))
    else:
        # check report exists and matches
        if not REPORT.exists():
            print(f'MISSING: {REPORT}')
            return 1
        existing = json.loads(REPORT.read_text())
        # compare key totals and promotion list hashes
        ok = (existing.get('totals') == report['totals'] and
              [(p['rel'],p['sha256']) for p in existing.get('promoted',[])] == [(p['rel'],p['sha256']) for p in promoted] and
              existing.get('unresolved_refs') == report['unresolved_refs'] and
              existing.get('gap_derivations') == report['gap_derivations'])
        if not ok:
            print('PROMOTION REPORT MISMATCH')
            return 1
        # also write unresolved snapshot
        unresolved_path.write_text(json.dumps({'unresolved_refs': unresolved2, 'gap_derivations': derivations}, indent=2, ensure_ascii=False) + "\n")
        print(json.dumps({'ok': True, 'totals': report['totals']}, indent=2))
    # always write unresolved snapshot on non-check
    if not args.check:
        unresolved_path.write_text(json.dumps({'unresolved_refs': unresolved2, 'gap_derivations': derivations}, indent=2, ensure_ascii=False) + "\n")
    return 0

if __name__ == '__main__':
    sys.exit(main())

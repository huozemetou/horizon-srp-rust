#!/usr/bin/env python3
"""Validate landed SRP resource pack (live assets) as real 26.3 resources.

Usage:
  python3 tools/verify_resourcepack.py [--check]
"""
from __future__ import annotations
import argparse, json, struct, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MOD = ROOT / "horizon-native-mods" / "srp_core"
LIVE = MOD / "assets" / "srp_core"
DATA = MOD / "data" / "srp_core"
AUDIO_UNREACHABLE = ROOT / "reference/parity/audio-unreachable.json"
OUT = ROOT / "reference/parity/resourcepack-validation.json"

def load_json(p: Path):
    return json.loads(p.read_text())

def ids(d: Path):
    return sorted(p.stem for p in d.glob('*.json'))

def is_png(p: Path) -> bool:
    b = p.read_bytes()
    if len(b) < 24: return False
    if b[:8] != b'\x89PNG\r\n\x1a\n': return False
    # IHDR chunk length+type
    if b[12:16] != b'IHDR': return False
    w,h = struct.unpack('>II', b[16:24])
    return w>0 and h>0

def norm_model_ref(model: str):
    if not model or not isinstance(model,str) or model.startswith('#'):
        return None, None
    if ':' in model:
        ns, path = model.split(':',1)
    else:
        ns, path = 'minecraft', model
    return ns, path

def model_file(ns: str, path: str) -> Path:
    # 26.3 / 1.21+ layout in this pack uses models/<path>.json
    return LIVE / 'models' / f'{path}.json' if ns == 'srp_core' else None

def tex_file(ns: str, path: str) -> Path:
    return LIVE / 'textures' / f'{path}.png' if ns == 'srp_core' else None

def collect_blockstate_model_refs(d):
    refs=[]
    def add(v):
        if isinstance(v,str): refs.append(v)
        elif isinstance(v,dict):
            m=v.get('model')
            if isinstance(m,str): refs.append(m)
        elif isinstance(v,list):
            for it in v: add(it)
    if isinstance(d.get('variants'), dict):
        for v in d['variants'].values(): add(v)
    if isinstance(d.get('multipart'), list):
        for part in d['multipart']: add(part.get('apply'))
    return refs

def collect_model_refs(d):
    parent = d.get('parent') if isinstance(d.get('parent'), str) else None
    textures = []
    if isinstance(d.get('textures'), dict):
        for v in d['textures'].values():
            if isinstance(v,str): textures.append(v)
    return parent, textures

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--check', action='store_true')
    args = ap.parse_args()

    errors = []
    known_unreachable = []
    # known unreachable sound ogg paths from audio-unreachable.json
    unreachable = load_json(AUDIO_UNREACHABLE) if AUDIO_UNREACHABLE.exists() else {}
    unreachable_rows = unreachable.get('rows', [])
    unreachable_set = set()
    for r in unreachable_rows:
        # path is like assets/srp_core/sounds/<name>.ogg
        ogg = r.get('path') or r.get('ogg_path') or ''
        if ogg:
            unreachable_set.add(ogg)

    # known missing-required asset paths from manifest (no_source gaps)
    manifest_path = ROOT / 'reference/parity/assets-manifest.json'
    known_missing_assets = set()
    if manifest_path.exists():
        try:
            m = load_json(manifest_path)
            for a in m.get('assets', []):
                if a.get('kind') in ('blockstate','model','texture') and a.get('blocker') == 'missing-required':
                    known_missing_assets.add(a.get('path'))
        except Exception:
            pass

    # 1) blockstates
    bs_files = sorted((LIVE/'blockstates').glob('*.json')) if (LIVE/'blockstates').exists() else []
    blockstate_count = 0
    for p in bs_files:
        blockstate_count += 1
        try:
            d = load_json(p)
        except Exception as e:
            errors.append({'kind':'blockstate_parse','path':p.relative_to(LIVE).as_posix(),'error':str(e)})
            continue
        for ref in collect_blockstate_model_refs(d):
            ns, path = norm_model_ref(ref)
            if ns is None: continue
            if ns != 'srp_core':
                # external model ref (minecraft:) - unusual in blockstate but allow
                continue
            mf = model_file(ns, path)
            if mf is None or not mf.exists():
                rec={'kind':'blockstate_model_missing','from':p.relative_to(LIVE).as_posix(),'ref':ref,'expected':f'models/{path}.json'}
                target=f'assets/srp_core/models/{path}.json'
                if target in known_missing_assets:
                    known_unreachable.append({**rec,'reason':'no_source_missing_required'})
                else:
                    errors.append(rec)

    # 2) models
    model_files = sorted((LIVE/'models').rglob('*.json')) if (LIVE/'models').exists() else []
    model_count = 0
    for p in model_files:
        model_count += 1
        try:
            d = load_json(p)
        except Exception as e:
            errors.append({'kind':'model_parse','path':p.relative_to(MOD/'assets'/'srp_core').as_posix(),'error':str(e)})
            continue
        parent, textures = collect_model_refs(d)
        if parent:
            ns, path = norm_model_ref(parent)
            if ns == 'srp_core':
                mf = model_file(ns, path)
                if mf is None or not mf.exists():
                    rec={'kind':'model_parent_missing','from':p.relative_to(LIVE).as_posix(),'ref':parent,'expected':f'models/{path}.json'}
                    target=f'assets/srp_core/models/{path}.json'
                    if target in known_missing_assets:
                        known_unreachable.append({**rec,'reason':'no_source_missing_required'})
                    else:
                        errors.append(rec)
            elif ns == 'minecraft':
                pass # engine-provided
            else:
                # other namespace
                pass
        for t in textures:
            ns, path = norm_model_ref(t)
            if ns is None: continue
            if ns == 'srp_core':
                tf = tex_file(ns, path)
                if tf is None or not tf.exists():
                    rec={'kind':'texture_missing','from':p.relative_to(LIVE).as_posix(),'ref':t,'expected':f'textures/{path}.png'}
                    target=f'assets/srp_core/textures/{path}.png'
                    if target in known_missing_assets:
                        known_unreachable.append({**rec,'reason':'no_source_missing_required'})
                    else:
                        errors.append(rec)
            elif ns == 'minecraft':
                pass

    # 3) PNG signatures
    png_files = sorted((LIVE/'textures').rglob('*.png')) if (LIVE/'textures').exists() else []
    png_count = 0
    bad_png = []
    for p in png_files:
        png_count += 1
        if not is_png(p):
            bad_png.append(p.relative_to(LIVE).as_posix())
            errors.append({'kind':'png_invalid','path':p.relative_to(LIVE).as_posix()})

    # 4) sounds.json
    sounds_json = LIVE/'sounds.json'
    sound_events = 0
    sound_ogg_refs = 0
    missing_oggs = []
    if sounds_json.exists():
        try:
            sd = load_json(sounds_json)
            sound_events = len(sd)
            for ev, v in sd.items():
                for sref in v.get('sounds',[]):
                    name = sref['name'] if isinstance(sref,dict) else sref
                    ns, path = (name.split(':',1) if ':' in name else ('srparasites', name))
                    ogg_rel = f'assets/srp_core/sounds/{path}.ogg'
                    sound_ogg_refs += 1
                    # live check (sounds are under assets/srp_core/sounds/...)
                    live_ogg = LIVE/'sounds'/f'{path}.ogg'
                    if not live_ogg.exists():
                        row = {'event':ev,'name':name,'ogg':ogg_rel}
                        if ogg_rel in unreachable_set:
                            known_unreachable.append({**row,'reason':'jar_unreachable'})
                        else:
                            # jar-present but not shipped (no ogg shipped policy)
                            known_unreachable.append({**row,'reason':'not_shipped_jar_present_or_unknown'})
        except Exception as e:
            errors.append({'kind':'sounds_json_parse','path':'sounds.json','error':str(e)})
    else:
        errors.append({'kind':'missing_file','path':'sounds.json'})

    # 5) lang
    lang_ok = False
    lang_path = LIVE/'lang/en_us.json'
    if lang_path.exists():
        try:
            load_json(lang_path); lang_ok = True
        except Exception as e:
            errors.append({'kind':'lang_parse','path':'lang/en_us.json','error':str(e)})
    else:
        errors.append({'kind':'missing_file','path':'lang/en_us.json'})

    # model coverage
    block_ids = ids(DATA/'horizon/block')
    item_ids = ids(DATA/'horizon/item')
    blocks_with_blockstate = [bid for bid in block_ids if (LIVE/'blockstates'/f'{bid}.json').exists()]
    items_with_model = [iid for iid in item_ids if (LIVE/'models/item'/f'{iid}.json').exists()]
    missing_block_ids = [bid for bid in block_ids if bid not in set(blocks_with_blockstate)]
    missing_item_ids = [iid for iid in item_ids if iid not in set(items_with_model)]

    report = {
        'schema': 1,
        'generated_by': 'tools/verify_resourcepack.py',
        'totals': {
            'blockstate_files': blockstate_count,
            'model_files': model_count,
            'texture_png_files': png_count,
            'sound_events': sound_events,
            'sound_ogg_refs': sound_ogg_refs,
            'sound_oggs_present_live': sound_ogg_refs - len(known_unreachable),
            'errors': len(errors),
            'known_unreachable': len(known_unreachable),
        },
        'errors': errors,
        'known_unreachable': known_unreachable,
        'model_coverage': {
            'block_ids_total': len(block_ids),
            'block_ids_with_blockstate': len(blocks_with_blockstate),
            'missing_block_ids': missing_block_ids,
            'item_ids_total': len(item_ids),
            'item_ids_with_model': len(items_with_model),
            'missing_item_ids': missing_item_ids,
        },
        'lang_ok': lang_ok,
    }

    OUT.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(report, indent=2, ensure_ascii=False) + "\n"
    if args.check:
        if not OUT.exists():
            print(f'MISSING: {OUT}')
            return 1
        existing = OUT.read_text()
        if existing != text:
            print('MISMATCH: resourcepack-validation.json is not deterministic/current')
            # show small diff hint
            try:
                old = json.loads(existing)
                if old.get('totals') != report.get('totals'):
                    print(' totals old=', old.get('totals'))
                    print(' totals new=', report.get('totals'))
            except Exception:
                pass
            return 1
        if len(errors) != 0:
            print(f'ERRORS: {len(errors)} unexpected broken refs')
            for e in errors[:10]: print(' ', e)
            return 1
        print(json.dumps({'ok':True,'totals':report['totals']}, indent=2))
        return 0
    OUT.write_text(text)
    if len(errors) != 0:
        print(f'ERRORS: {len(errors)}')
        for e in errors[:15]: print(' ', e)
        print(f'Wrote {OUT}')
        return 1
    print(json.dumps({'ok':True,'wrote':str(OUT),'totals':report['totals']}, indent=2))
    return 0

if __name__ == '__main__':
    sys.exit(main())

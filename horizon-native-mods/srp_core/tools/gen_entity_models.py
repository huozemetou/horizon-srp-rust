#!/usr/bin/env python3
"""Generate OptiFine CEM .jem models for SRP entities from decompiled CFR ModelBase classes.

Deterministic. Fails on missing texture/model source. No invented geometry: every cube comes
from a Java addBox() call in the decompiled class.

Usage:
  python3 gen_entity_models.py [--mapping /tmp/srp-ref/mapping.json] [--write-json]
"""
from __future__ import annotations
import argparse, json, os, re, hashlib, shutil, sys, math
from pathlib import Path

PORT_ET = Path('horizon-native-mods/srp_core/data/srp_core/horizon/entity_type')
ASSETS_ROOT = Path('horizon-native-mods/srp_core/assets/srp_core')
JAR_TEXTURES = Path('/tmp/srp-ref/jar/assets/srparasites/textures/entity')
MAPPING = Path('/tmp/srp-ref/mapping.json')


def parse_float_args(s: str):
    out = []
    for tok in s.split(','):
        v = parse_float_expr(tok.strip())
        if v is None:
            m = re.search(r'-?\d+(?:\.\d+)?', tok)
            v = float(m.group(0)) if m else 0.0
        out.append(v)
    return out


def parse_float_expr(s: str):
    s = s.strip().rstrip('fFdD')
    try:
        return float(s)
    except Exception:
        pass
    m = re.match(r'\(?float\)?\s*Math\.PI\s*/\s*(-?\d+(?:\.\d+)?)', s)
    if m:
        return math.pi / float(m.group(1))
    m = re.match(r'-\(?float\)?\s*Math\.PI\s*/\s*(-?\d+(?:\.\d+)?)', s)
    if m:
        return -math.pi / float(m.group(1))
    m = re.match(r'-?\(?float\)?\s*Math\.PI\s*$', s)
    if m:
        return -math.pi if s.lstrip().startswith('-') else math.pi
    m = re.match(r'\(([^)]+)\)', s)
    if m:
        return parse_float_expr(m.group(1))
    m = re.match(r'(-?\d+(?:\.\d+)?(?:[eE]-?\d+)?)', s)
    if m:
        try:
            return float(m.group(1))
        except Exception:
            pass
    return None


def parse_model(java_path: Path) -> dict:
    src = java_path.read_text()
    tw = re.search(r'(?:this\.)?(?:field_78090_t|textureWidth)\s*=\s*(\d+)', src)
    th = re.search(r'(?:this\.)?(?:field_78089_u|textureHeight)\s*=\s*(\d+)', src)
    texture_width = int(tw.group(1)) if tw else 64
    texture_height = int(th.group(1)) if th else 32
    fields = re.findall(r'ModelRenderer\s+(\w+)\s*;', src)
    parts = {name: {'name': name, 'u': 0, 'v': 0, 'rotPoint': [0.0, 0.0, 0.0],
                    'rotateAngle': [0.0, 0.0, 0.0], 'mirror': False, 'boxes': [],
                    'children': [], 'parent': None, 'rendered_root': False} for name in fields}

    def ensure(name):
        if name not in parts:
            parts[name] = {'name': name, 'u': 0, 'v': 0, 'rotPoint': [0.0, 0.0, 0.0],
                           'rotateAngle': [0.0, 0.0, 0.0], 'mirror': False, 'boxes': [],
                           'children': [], 'parent': None, 'rendered_root': False}
        return parts[name]

    ctor_m = re.search(r'public\s+\w+\s*\([^)]*\)\s*\{', src)
    if not ctor_m:
        raise ValueError(f'no constructor found in {java_path}')
    ctor_start = ctor_m.start()
    end_m = re.search(r'\n\s*public\s+void\s+(?:func_78088_a|render|setRotationAngles|func_78087_a)\s*\(',
                      src[ctor_start + 10:])
    ctor = src[ctor_start: ctor_start + 10 + end_m.start()] if end_m else src[ctor_start:]

    for raw in ctor.split('\n'):
        line = raw.strip()
        if not line:
            continue
        m = re.search(r'this\.(\w+)\s*=\s*new\s+ModelRenderer\s*\(\s*(?:\(ModelBase\))?this\s*,\s*(-?\d+)\s*,\s*(-?\d+)\s*\)', line)
        if m:
            p = ensure(m.group(1)); p['u'] = int(m.group(2)); p['v'] = int(m.group(3)); continue
        m = re.search(r'this\.(\w+)\s*=\s*new\s+ModelRenderer\s*\(\s*(?:\(ModelBase\))?this(?:\s*,\s*"[^"]*")?\s*\)', line)
        if m:
            ensure(m.group(1)); continue
        m = re.search(r'this\.(\w+)\.(?:func_78784_a|setTextureOffset)\s*\(\s*(-?\d+)\s*,\s*(-?\d+)\s*\)', line)
        if m:
            p = ensure(m.group(1)); p['u'] = int(m.group(2)); p['v'] = int(m.group(3))
        m = re.search(r'this\.(\w+)\.(?:func_78793_a|setRotationPoint)\s*\(\s*([^\)]+)\)', line)
        if m:
            p = ensure(m.group(1)); nums = parse_float_args(m.group(2))
            if len(nums) >= 3:
                p['rotPoint'] = nums[:3]
        m = re.search(r'this\.(\w+)\.(?:field_78809_i|mirror)\s*=\s*(true|false)', line)
        if m:
            p = ensure(m.group(1)); p['mirror'] = (m.group(2) == 'true')
        for mm in re.finditer(r'this\.(\w+)\.(?:func_78790_a|addBox)\s*\(\s*([^\)]+)\)', line):
            p = ensure(mm.group(1)); nums = parse_float_args(mm.group(2))
            if len(nums) >= 6:
                p['boxes'].append({'u': p['u'], 'v': p['v'], 'ox': nums[0], 'oy': nums[1], 'oz': nums[2],
                                   'sx': nums[3], 'sy': nums[4], 'sz': nums[5],
                                   'inflate': nums[6] if len(nums) > 6 else 0.0, 'mirror': p['mirror']})
        m = re.search(r'setRotateAngle\s*\(\s*this\.(\w+)\s*,\s*([^\)]+)\)', line)
        if m:
            p = ensure(m.group(1)); nums = parse_float_args(m.group(2))
            if len(nums) >= 3:
                p['rotateAngle'] = nums[:3]
        m = re.search(r'this\.(\w+)\.(?:rotateAngleX|field_78795_f)\s*=\s*([^;]+);', line)
        if m:
            p = ensure(m.group(1)); v = parse_float_expr(m.group(2))
            if v is not None:
                p['rotateAngle'][0] = v
        m = re.search(r'this\.(\w+)\.(?:rotateAngleY|field_78796_g)\s*=\s*([^;]+);', line)
        if m:
            p = ensure(m.group(1)); v = parse_float_expr(m.group(2))
            if v is not None:
                p['rotateAngle'][1] = v
        m = re.search(r'this\.(\w+)\.(?:rotateAngleZ|field_78808_h)\s*=\s*([^;]+);', line)
        if m:
            p = ensure(m.group(1)); v = parse_float_expr(m.group(2))
            if v is not None:
                p['rotateAngle'][2] = v
        m = re.search(r'this\.(\w+)\.(?:func_78792_a|addChild)\s*\(\s*this\.(\w+)\s*\)', line)
        if m:
            parent, child = m.group(1), m.group(2)
            if parent in parts and child in parts:
                parts[parent]['children'].append(child)
                parts[child]['parent'] = parent

    for m in re.finditer(r'this\.(\w+)\.(?:func_78785_a|render)\s*\(\s*\w+\s*\)', src):
        if m.group(1) in parts:
            parts[m.group(1)]['rendered_root'] = True
    roots = [n for n, p in parts.items() if p['rendered_root']]
    if not roots:
        roots = [n for n, p in parts.items() if p['parent'] is None and (p['boxes'] or p['children'])]
    return {'textureWidth': texture_width, 'textureHeight': texture_height, 'parts': parts, 'roots': roots}


def emit_box(box, rx, ry, rz):
    ox, oy, oz = box['ox'], box['oy'], box['oz']
    sx, sy, sz = box['sx'], box['sy'], box['sz']
    if sx == 0 or sy == 0 or sz == 0:
        return None
    # MC ModelRenderer (y-down, origin at pivot) -> CEM file format (invertAxis xy, y-up convention).
    # Verified against Horizon CEM parser test (zombie head/leg):
    #   translate = [rx, ry-24, rz]
    #   coordinates = [-ox-rx-sx, 24-ry-oy-sy, oz-rz, sx, sy, sz]
    # so that stored_pivot + local_box == (ox, oy, oz) relative to vanilla pivot.
    coords = [-ox - rx - sx, 24.0 - ry - oy - sy, oz - rz, sx, sy, sz]
    out = {'textureOffset': [int(box['u']), int(box['v'])], 'coordinates': coords}
    inf = box.get('inflate', 0.0)
    if inf and abs(inf) > 1e-6:
        out['sizeAdd'] = inf
    if box.get('mirror'):
        out['mirrorTexture'] = [True, False]
    return out


def part_to_submodel(part_name, parts, depth=0, assign=None, target=None):
    p = parts[part_name]
    rx, ry, rz = p['rotPoint']
    # Convert MC y-down rotationPoint to CEM file translate (invertAxis xy).
    # Verified against Horizon CEM parser test: translate = [rx, ry-24, rz]
    cry = 24.0 - ry
    translate = [rx, -cry, rz]
    ra = p['rotateAngle']
    # MC rotateAngle is radians. JEM rotate is degrees.
    # Parser stores rotation as sign(axis)*deg: with invertAxis xy effective = [-rx_deg, +ry_deg, -rz_deg]
    # which matches MC y-down -> CEM y-up (X/Z inverted, Y kept).
    rotate = [math.degrees(ra[0]), -math.degrees(ra[1]), -math.degrees(ra[2])]
    has_rot = any(abs(v) > 1e-6 for v in rotate)

    boxes = []
    for b in p['boxes']:
        eb = emit_box(b, rx, ry, rz)
        if eb:
            boxes.append(eb)
    children = []
    for c in p['children']:
        if c in parts and (assign is None or assign.get(c) == target):
            sm = part_to_submodel(c, parts, depth + 1, assign, target)
            if sm:
                children.append(sm)

    if not boxes and not children:
        return None
    node = {'id': p['name'], 'invertAxis': 'xy', 'translate': translate}
    if has_rot:
        node['rotate'] = rotate
    if boxes:
        node['boxes'] = boxes
    if children:
        node['submodels'] = children
    return node


def rebase_submodel(sm, parent_pivot_eff):
    tx, ty, tz = sm['translate']
    eff = [-tx, -ty, tz]
    local = [eff[0] - parent_pivot_eff[0], eff[1] - parent_pivot_eff[1], eff[2] - parent_pivot_eff[2]]
    sm['translate'] = [-local[0], -local[1], local[2]]
    for child in sm.get('submodels', []):
        rebase_submodel(child, eff)
    return sm


# Bones that exist in each vanilla template tree. Only these may be used as a
# jem model's `part`; the engine skips anything else with a warning.
TEMPLATE_BONES = {
    'minecraft:zombie': {'body', 'head', 'hat', 'right_arm', 'left_arm',
                         'right_leg', 'left_leg'},
    'minecraft:wolf': {'body', 'head', 'real_head', 'upper_body', 'tail', 'real_tail',
                       'right_front_leg', 'left_front_leg', 'right_hind_leg', 'left_hind_leg'},
    'minecraft:cat': {'body', 'head', 'tail1', 'tail2', 'right_front_leg',
                      'left_front_leg', 'right_hind_leg', 'left_hind_leg'},
    'minecraft:parrot': {'body', 'head', 'head2', 'beak1', 'beak2', 'feather', 'tail',
                         'right_leg', 'left_leg', 'right_wing', 'left_wing'},
    'minecraft:villager': {'body', 'jacket', 'head', 'nose', 'hat', 'hat_rim', 'arms',
                           'right_leg', 'left_leg'},
}

def world_part_info(model_info):
    """MC-space pivot and box centre of every source part, following its parents."""
    parts = model_info['parts']
    info = {}

    def visit(name, ancestor, seen):
        if name in seen or name not in parts:
            return
        seen = seen | {name}
        p = parts[name]
        rp = p['rotPoint']
        pivot = [ancestor[i] + rp[i] for i in range(3)]
        boxes = p['boxes']
        center = [pivot[i] + (sum(b[('ox', 'oy', 'oz')[i]] + b[('sx', 'sy', 'sz')[i]] / 2.0
                                  for b in boxes) / len(boxes) if boxes else 0.0)
                  for i in range(3)]
        info[name] = {'pivot': pivot, 'sum': pivot[:], 'center': center, 'rot': rp[:]}
        for child in p['children']:
            visit(child, pivot, seen)

    for root in model_info['roots']:
        visit(root, [0.0, 0.0, 0.0], set())
    for name in parts:
        if name not in info:
            visit(name, [0.0, 0.0, 0.0], set())
    return info


def assign_parts(model_info, template):
    """Map each Java ModelRenderer to a bone of the entity's animation template.

    Plain names (head/rightArm/leg1/...) are authoritative. The SRP classes mostly
    use custom names, so their position in the model decides: a leg is split by the
    median x/z of all leg-ish parts, and the remaining parts go to the nearest
    anatomical anchor. Geometry is never dropped, only re-parented.
    """
    parts = model_info['parts']
    info = world_part_info(model_info)
    tparts = dict(TEMPLATE_PARTS.get(template, ZOMBIE_PARTS))
    family = ('quad' if template in ('minecraft:wolf', 'minecraft:cat') else
              'bird' if template == 'minecraft:parrot' else 'biped')
    centers = [info[n]['center'] for n in parts if n in info]
    if not centers:
        return {}
    lo = [min(c[i] for c in centers) for i in range(3)]
    hi = [max(c[i] for c in centers) for i in range(3)]
    span = [max(hi[i] - lo[i], 1.0) for i in range(3)]

    def norm(c):
        return [(c[i] - lo[i]) / span[i] for i in range(3)]

    category = {}
    for name in parts:
        key = re.sub(r'[^a-z0-9]', '', name.lower())
        if ('mainbody' in key or key.startswith('body') or 'dec' in key
                or 'tentacle' in key or 'torso' in key or 'jacket' in key):
            category[name] = 'body'
        elif any(k in key for k in ('head', 'jointh', 'jaw', 'mouth', 'teeth', 'ear',
                                    'eye', 'hair', 'beak', 'feather', 'hat', 'neck')):
            category[name] = 'head'
        elif 'tail' in key:
            category[name] = 'tail'
        elif any(k in key for k in ('wing', 'fin')):
            category[name] = 'wing'
        elif any(k in key for k in ('arm', 'shoulder', 'hand', 'jointla', 'jointra')):
            category[name] = 'arm'
        elif any(k in key for k in ('leg', 'foot', 'jointfl', 'jointfr', 'jointbl',
                                    'jointbr', 'jointfll', 'jointfrl', 'jointbll',
                                    'jointbrl', 'jointpig', 'thigh', 'haunch')):
            category[name] = 'leg'
        else:
            category[name] = None

    def median(vals):
        vals = sorted(vals)
        return vals[len(vals) // 2] if vals else 0.0

    legs = [n for n in parts if category[n] == 'leg']
    arms = [n for n in parts if category[n] in ('arm', 'wing')]
    leg_x = median([info[n]['center'][0] for n in legs])
    leg_z = median([info[n]['center'][2] for n in legs])
    arm_x = median([info[n]['center'][0] for n in arms])

    anchors = {
        'biped': {'head': (0.5, 0.12, 0.4), 'right_arm': (0.08, 0.45, 0.5),
                  'left_arm': (0.92, 0.45, 0.5), 'right_leg': (0.3, 0.88, 0.5),
                  'left_leg': (0.7, 0.88, 0.5), 'body': (0.5, 0.5, 0.5),
                  'arms': (0.5, 0.45, 0.4)},
        'quad': {'head': (0.5, 0.2, 0.15), 'upper_body': (0.5, 0.38, 0.3),
                 'body': (0.5, 0.6, 0.6), 'tail': (0.5, 0.6, 0.95),
                 'right_front_leg': (0.25, 0.85, 0.2), 'left_front_leg': (0.75, 0.85, 0.2),
                 'right_hind_leg': (0.25, 0.85, 0.85), 'left_hind_leg': (0.75, 0.85, 0.85)},
        'bird': {'head': (0.5, 0.15, 0.35), 'body': (0.5, 0.5, 0.5),
                 'tail': (0.5, 0.6, 0.9), 'right_wing': (0.1, 0.45, 0.5),
                 'left_wing': (0.9, 0.45, 0.5), 'right_leg': (0.3, 0.9, 0.5),
                 'left_leg': (0.7, 0.9, 0.5)},
    }[family]
    anchors = {k: v for k, v in anchors.items() if k in tparts}
    if 'body' not in anchors:
        anchors['body'] = (0.5, 0.5, 0.5)
    weights = (1.0, 1.3, 0.6) if family == 'biped' else (1.0, 1.2, 1.0)

    def nearest(name):
        c = norm(info[name]['center'])
        return min(anchors, key=lambda k: sum(((c[i] - anchors[k][i]) * weights[i]) ** 2
                                              for i in range(3)))

    assigned = {}
    for name in parts:
        kind = category[name]
        center = info[name]['center']
        if kind == 'body':
            target = 'body'
        elif kind == 'head':
            target = 'head'
        elif kind == 'tail':
            target = 'tail1' if template == 'minecraft:cat' else 'tail'
        elif kind in ('arm', 'wing'):
            side = 'left' if center[0] >= arm_x else 'right'
            if template == 'minecraft:villager':
                target = 'arms'
            elif family == 'bird':
                target = side + '_wing'
            else:
                target = side + '_arm'
        elif kind == 'leg':
            if family == 'quad':
                target = ('left' if center[0] >= leg_x else 'right') + '_' + \
                         ('hind' if center[2] >= leg_z else 'front') + '_leg'
            else:
                target = ('left' if center[0] >= leg_x else 'right') + '_leg'
        else:
            target = nearest(name)
        assigned[name] = target if target in tparts else 'body'
    return assigned


def to_world_submodel(sm, ancestor_rot):
    """Re-express a detached source bone in model space before rebasing it."""
    if any(abs(v) > 1e-6 for v in ancestor_rot):
        sm['translate'] = [ancestor_rot[0], ancestor_rot[1] - 24.0, ancestor_rot[2]]
        for box in sm.get('boxes', []):
            coords = box['coordinates']
            for i in range(3):
                coords[i] -= ancestor_rot[i]
    return sm


def animations_for(part):
    """Small secondary motion; the template animator still drives each bone."""
    if part in ('right_arm', 'left_arm', 'arms', 'right_wing', 'left_wing',
                'right_leg', 'left_leg', 'right_front_leg', 'left_front_leg',
                'right_hind_leg', 'left_hind_leg'):
        return [{'this.rx': 'this.rx + sin(limb_swing) * 0.02 * limb_speed'}]
    if part in ('head', 'body', 'upper_body'):
        return [{'this.ry': 'this.ry + sin(age * 0.08) * 0.015'}]
    return []


# The part names are the engine's own names in its vanilla model trees
# (horizon-client/.../entity-models.json) and the animators in mobs/anim.rs. An SRP
# entity_type.json names the tree in its "template" field. Parts listed here are emptied
# so no vanilla limbs draw beside the generated geometry. Every part, body included,
# has a tree pivot used to rebase its source geometry.
TEMPLATE_PARTS = {
    'minecraft:zombie': [
        ('body', [0, -24, 0]), ('head', [0, -24, 0]), ('right_arm', [-5, -22, 0]), ('left_arm', [5, -22, 0]),
        ('right_leg', [-1.9, -12, 0]), ('left_leg', [1.9, -12, 0]),
    ],
    'minecraft:wolf': [
        ('body', [0, -10, 2]), ('head', [-1, -10.5, -7]), ('right_front_leg', [-2.5, -8, -4]),
        ('right_hind_leg', [-2.5, -8, 7]), ('upper_body', [-1, -10, -3]),
        ('tail', [-1, -12, 8]), ('left_hind_leg', [0.5, -8, 7]),
        ('left_front_leg', [0.5, -8, -4]),
    ],
    'minecraft:cat': [
        ('body', [0, -15, 1]), ('head', [0, -9, -9]), ('tail1', [0, -9, 8]), ('tail2', [0, -4, 14]),
        ('right_front_leg', [-1.2, -9.9, -5]), ('right_hind_leg', [-1.1, -6, 5]),
        ('left_hind_leg', [1.1, -6, 5]), ('left_front_leg', [1.2, -9.9, -5]),
    ],
    'minecraft:parrot': [
        ('body', [0, -8, 0]), ('head', [0, -8.31, -2.76]), ('left_leg', [1, -2, -1.05]),
        ('right_wing', [-1.5, -7.06, -2.76]), ('right_leg', [-1, -2, -1.05]),
        ('tail', [0, -2.93, 1.16]), ('left_wing', [1.5, -7.06, -2.76]),
    ],
    'minecraft:villager': [
        ('body', [0, -20, 0]), ('head', [0, -24, 0]), ('arms', [0, -21, -1]),
        ('left_leg', [2, -12, 0]), ('right_leg', [-2, -12, 0]),
    ],
}


ZOMBIE_PARTS = TEMPLATE_PARTS.get('minecraft:zombie')


def build_jem(model_info: dict, texture_path: str, template: str = 'minecraft:zombie') -> dict:
    parts = model_info['parts']
    template = template if template in TEMPLATE_PARTS else 'minecraft:zombie'
    tparts = dict(TEMPLATE_PARTS[template])
    info = world_part_info(model_info)
    assigned = assign_parts(model_info, template)
    buckets = {part: [] for part in tparts}

    for name, p in parts.items():
        target = assigned.get(name, 'body')
        parent = p['parent']
        if parent in assigned and assigned[parent] == target:
            continue  # part of the same target's subtree, emitted with its parent
        sm = part_to_submodel(name, parts, 0, assigned, target)
        if not sm:
            continue
        world = info[name]['sum']
        ancestor = [world[i] - p['rotPoint'][i] for i in range(3)]
        to_world_submodel(sm, ancestor)
        # Target pivot is in the template tree's y-up translate form.
        px, py, pz = tparts[target]
        rebase_submodel(sm, [-px, -py, pz])
        buckets[target].append(sm)

    models = []
    for part, translate in tparts.items():
        submodels = buckets[part]
        entry = {'part': part, 'id': 'srp_' + part, 'invertAxis': 'xy',
                 'translate': translate, 'submodels': submodels}
        # Empty entries still hide the vanilla limb so no template geometry shows.
        if submodels:
            entry['animations'] = animations_for(part)
        models.append(entry)
    return {
        'texture': texture_path,
        'textureSize': [model_info['textureWidth'], model_info['textureHeight']],
        'models': models
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--mapping', default=str(MAPPING))
    ap.add_argument('--port-et', default=str(PORT_ET))
    ap.add_argument('--assets-root', default=str(ASSETS_ROOT))
    ap.add_argument('--jar-textures', default=str(JAR_TEXTURES))
    ap.add_argument('--write-json', action='store_true')
    ap.add_argument('--dry-run', action='store_true')
    args = ap.parse_args()

    mapping = json.loads(Path(args.mapping).read_text())
    port_et = Path(args.port_et)
    assets_root = Path(args.assets_root)
    jar_textures = Path(args.jar_textures)

    ok = []
    skipped = []
    errors = []

    for row in mapping:
        eid = row['id']
        status = row['status']
        et_path = port_et / f'{eid}.json'
        if not et_path.exists():
            errors.append(f'{eid}: entity_type json missing: {et_path}')
            continue
        if status != 'ok':
            skipped.append({'id': eid, 'reason': status, 'note': row.get('note', '')})
            continue
        model_file = row.get('model_file')
        texture = row.get('texture')
        model_class = row.get('model_class')
        if not model_class or not model_file:
            errors.append(f'{eid}: missing model_class/model_file')
            continue
        if not texture:
            errors.append(f'{eid}: missing texture')
            continue
        model_file_p = Path(model_file)
        if not model_file_p.exists():
            errors.append(f'{eid}: model file missing: {model_file_p}')
            continue
        tex_rel = texture
        if tex_rel.startswith('textures/entity/'):
            tex_rel = tex_rel[len('textures/entity/'):]
        src_tex = jar_textures / tex_rel
        if not src_tex.exists():
            errors.append(f'{eid}: texture missing in jar: {src_tex} (from {texture})')
            continue

        tex_stem_noext = tex_rel[:-4] if tex_rel.endswith('.png') else tex_rel
        # model path = tex path without leading "entity/" per contract example
        model_path = tex_stem_noext
        model_field = f'srp_core:{model_path}'
        texture_field = f'srp_core:entity/{tex_stem_noext}'
        jem_out = assets_root / 'optifine' / 'cem' / f'{model_path}.jem'
        png_out = assets_root / 'textures' / 'entity' / f'{tex_stem_noext}.png'
        jem_texture_str = f'assets/srp_core/textures/entity/{tex_stem_noext}.png'

        try:
            mi = parse_model(model_file_p)
        except Exception as e:
            errors.append(f'{eid}: parse failed for {model_file_p.name}: {e}')
            continue
        et_json = json.loads(et_path.read_text())
        template = et_json.get('template', 'minecraft:zombie')
        jem = build_jem(mi, jem_texture_str, template)

        total_boxes = 0
        def count_boxes(node):
            n = len(node.get('boxes', []))
            for s in node.get('submodels', []):
                n += count_boxes(s)
            return n
        per_part = {}
        for m in jem.get('models', []):
            n = count_boxes(m)
            per_part[m['part']] = n
            total_boxes += n
        allowed = TEMPLATE_BONES.get(template, TEMPLATE_BONES['minecraft:zombie'])
        dropped = [m['part'] for m in jem.get('models', []) if m['part'] not in allowed]
        if dropped:
            errors.append(f'{eid}: parts absent from template {template}: {dropped}')
        if total_boxes == 0:
            skipped.append({'id': eid, 'reason': 'empty_model', 'note': f'{model_class} has no addBox() geometry'})
            continue

        ok.append({'id': eid, 'model_class': model_class, 'model_field': model_field,
                   'texture_field': texture_field, 'jem': str(jem_out), 'png': str(png_out),
                   'boxes': total_boxes, 'textureSize': [mi['textureWidth'], mi['textureHeight']],
                   'parts': per_part, 'dropped_parts': dropped})
        if not args.dry_run:
            jem_out.parent.mkdir(parents=True, exist_ok=True)
            png_out.parent.mkdir(parents=True, exist_ok=True)
            jem_out.write_text(json.dumps(jem, indent=2, ensure_ascii=False) + '\n')
            shutil.copy2(src_tex, png_out)
            if args.write_json:
                et_json['model'] = model_field
                et_json['texture'] = texture_field
                et_path.write_text(json.dumps(et_json, indent=2, ensure_ascii=False) + '\n')

    report = {'ok': len(ok), 'skipped': len(skipped), 'errors': len(errors),
              'error_details': errors,
              'skipped': skipped}
    print(json.dumps({'ok': len(ok), 'skipped': len(skipped), 'errors': len(errors)}, ensure_ascii=False))
    if errors:
        print('ERRORS:', file=sys.stderr)
        for e in errors:
            print(' -', e, file=sys.stderr)
    # write report
    report_path = Path('horizon-native-mods/srp_core/tools/entity_model_report.json')
    report_path.parent.mkdir(parents=True, exist_ok=True)
    report_path.write_text(json.dumps({'summary': {'ok': len(ok), 'skipped': len(skipped), 'errors': len(errors)},
                                       'ok': ok, 'skipped': skipped, 'errors': errors}, indent=2, ensure_ascii=False) + '\n')
    if errors:
        sys.exit(1)


if __name__ == '__main__':
    main()

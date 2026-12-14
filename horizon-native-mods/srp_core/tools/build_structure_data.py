#!/usr/bin/env python3
"""Regenerate src/srp_structures.rs from the reference 1.12.2 structure NBTs.

Read-only inputs: reference/structures/*.nbt, srp_core/data/srp_core/staging/structure/*.json,
srp_core/data/srp_core/horizon/block/*.json. The NBT reader is the one in tools/recover_content_facts.py.
"""
import gzip, json, os, sys
from pathlib import Path
ROOT = Path(__file__).resolve().parents[3]
MOD = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
from recover_content_facts import NBT

BLOCKS = {p.stem: json.loads(p.read_text()) for p in (MOD / "data/srp_core/horizon/block").glob("*.json")}
STAGED = MOD / "data/srp_core/staging/structure"
REF = ROOT / "reference/structures"
FACING = ("north", "east", "south", "west")
AXIS = ("x", "z")

def rotate_value(key, value, rot):
    if key == "facing" and value in FACING:
        return FACING[(FACING.index(value) + rot) % 4]
    if key == "axis" and rot % 2 and value in AXIS:
        return AXIS[(AXIS.index(value) + 1) % 2]
    return value

def vanilla(name, props, rot):
    f = lambda k: rotate_value(k, props.get(k, ""), rot)
    if name == "air": return "minecraft:air"
    if name == "torch": return "minecraft:torch[facing=" + f("facing") + "]"
    if name == "wool": return "minecraft:wool[color=" + props.get("color", "white") + "]"
    if name == "concrete_powder":
        c = props.get("color", "white")
        return "minecraft:concrete_powder[color=" + ("light_gray" if c == "silver" else c) + "]"
    if name == "snow_layer": return "minecraft:snow_layer[layers=" + props.get("layers", "1") + "]"
    if name == "chest": return "minecraft:chest[facing=" + f("facing") + "]"
    fixed = {"bookshelf", "gravel", "clay", "ice", "diamond_block", "iron_block", "gold_block", "glass"}
    if name in fixed: return "minecraft:" + name
    return None

def palette_state(entry, rot):
    name = entry.get("Name", "").split(":")[-1]
    props = dict(entry.get("Properties") or {})
    candidates = [name] + [name + "_" + str(v) for v in props.values()] + [name + "_" + "_".join(str(v) for v in props.values())]
    for candidate in candidates:
        if candidate in BLOCKS:
            meta = BLOCKS[candidate]
            allowed = meta.get("state_properties") or {}
            parts = [k + "=" + rotate_value(k, str(v), rot) for k, v in sorted(props.items()) if k in allowed]
            return "srp_core:" + candidate + ("[" + ",".join(parts) + "]" if parts else "")
        if candidate.startswith(name + "_"):
            raw = candidate[len(name) + 1:]
            meta = BLOCKS.get(name)
            if meta:
                allowed = meta.get("state_properties") or {}
                extra = {}
                for k, v in props.items():
                    if k in allowed and str(v) != raw and not (str(v) in raw):
                        extra[k] = str(v)
                parts = [k + "=" + rotate_value(k, v, rot) for k, v in sorted(extra.items())]
                return "srp_core:" + candidate + ("[" + ",".join(parts) + "]" if parts else "")
    v = vanilla(name, props, rot)
    if v: return v
    if name == "deadblood":
        return "srp_core:deadblood[level=" + str(props.get("level", 0)) + "]"
    return ""

def esc(s): return s.replace("\\", "\\\\").replace('"', '\\"')

records = []
block_entities = []
for staged in sorted(STAGED.glob("*.json")):
    d = json.loads(staged.read_text())
    pal = d["palette"]
    if isinstance(pal, dict): pal = pal.get("value", [])
    nbt = REF / (d.get("source_path") or "").split("/")[-1]
    root = NBT(gzip.decompress(nbt.read_bytes())).root()
    blocks = root.get("blocks") or []
    for b in blocks:
        if "nbt" in b:
            block_entities.append({
                "structure_id": d["id"],
                "source_path": d.get("source_path"),
                "pos": [int(v) for v in b["pos"]],
                "state": int(b["state"]),
                "tag": b["nbt"],
            })
    if len(blocks) != d["blocks_count"]:
        raise SystemExit(f"block count mismatch for {d['id']}: {len(blocks)} != {d['blocks_count']}")
    palettes = [[esc(palette_state(e, rot)) for e in pal] for rot in range(4)]
    cells = sorted((int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2]), int(b["state"])) for b in blocks)
    for x, y, z, idx in cells:
        if idx >= len(pal): raise SystemExit(f"palette index out of range in {d['id']}: {idx}")
    records.append((d["id"], d["size"], palettes, cells))

passthrough = MOD / "data/srp_core/staging/block_entity_passthrough.json"
passthrough.write_text(json.dumps({
    "schema": "srp-core.block-entities/1",
    "generated_by": "tools/build_structure_data.py",
    "note": ("Exact 1.12.2 block-entity NBT tags from reference structure NBTs. The generated "
             "StructureDef carries only id/size/palettes/blocks; no mod-facing block-entity NBT "
             "writer is exposed by the host (all block_entity_* functions are client-side), so "
             "these payloads are a documented read-only passthrough, not a runtime claim."),
    "engine_schema_supported": False,
    "block_entities": block_entities,
}, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
print(f"wrote {passthrough}: {len(block_entities)} block-entity tags")

out = [
    "// Generated by horizon-native-mods/srp_core/tools/build_structure_data.py from the",
    "// reference 1.12.2 NBTs. No block coordinate or palette state is invented.",
    "// Palette slots are serialized /setblock strings, one list per clockwise quarter-turn.",
    "pub struct StructureDef {",
    "    pub id: &'static str,",
    "    pub size: [i32; 3],",
    "    pub palettes: [&'static [&'static str]; 4],",
    "    // (x, y, z, palette index), relative to the structure's minimum corner.",
    "    pub blocks: &'static [(u16, u16, u16, u16)],",
    "}",
    "",
    "pub static SRP_STRUCTURES: &[StructureDef] = &[",
]
for sid, size, palettes, cells in records:
    out.append("    StructureDef {")
    out.append(f'        id: "{esc(sid)}", size: [{size[0]}, {size[1]}, {size[2]}],')
    out.append("        palettes: [")
    for pal in palettes:
        out.append("            &[" + ", ".join('"' + s + '"' for s in pal) + "],")
    out.append("        ],")
    out.append("        blocks: &[" + ", ".join(f"({x}, {y}, {z}, {i})" for x, y, z, i in cells) + "],")
    out.append("    },")
out.append("];")
out.append("")
target = MOD / "src/srp_structures.rs"
target.write_text("\n".join(out), encoding="utf-8")
print(f"wrote {target}: {len(records)} structures, {sum(len(r[3]) for r in records)} blocks")
print("unresolved palette states:", sum(1 for r in records for p in r[2] for s in p if s == ""))

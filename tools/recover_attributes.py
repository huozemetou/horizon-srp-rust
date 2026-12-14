#!/usr/bin/env python3
"""Recover statically determinable SRP entity attributes from the spec/classes.

Spec-only: updates reference/spec/entities.json, regenerates declared-rows.rs,
and stages the reference language union under the mod's staging tree. Never
touches src/lib.rs or the live 159-key language file.
"""
from __future__ import annotations

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = ROOT / "reference" / "spec" / "entities.json"
ROWS = ROOT / "reference" / "spec" / "declared-rows.rs"
REF = Path("/tmp/srp-ref")
DURABLE = ROOT / "reference"
MOD = ROOT / "horizon-native-mods" / "srp_core"
LIVE_LANG = MOD / "assets" / "srp_core" / "lang" / "en_us.json"
STAGE_LANG = MOD / "data" / "srp_core" / "staging" / "lang" / "en_us.reference.json"

ATTRS = ["health", "armor", "movement_speed", "attack_damage", "knockback_resistance", "follow_range", "size"]
VANILLA = {
    "health": 20.0,
    "armor": 0.0,
    "movement_speed": 0.1,
    "attack_damage": 2.0,
    "knockback_resistance": 0.0,
    "follow_range": 32.0,
}
LIVING_ENDS = {"EntityMob", "EntityCreature", "EntityLiving", "EntityLivingBase", "EntityAgeable"}
SRG = {
    "health": "field_111267_a", "armor": "field_188791_g",
    "movement_speed": "field_111263_d", "attack_damage": "field_111264_e",
    "knockback_resistance": "field_111266_c", "follow_range": "field_111265_b",
}


def ref_file(rel):
    for root in (DURABLE, REF):
        p = root / rel
        if p.exists():
            return p
    raise SystemExit(f"missing reference file: {rel}")


def java_index():
    root = REF / "decompiled"
    return {p.stem: p for p in root.rglob("*.java")} if root.is_dir() else {}


def chain(cls, idx):
    out, seen = [], set()
    while cls and cls not in seen:
        seen.add(cls)
        out.append(cls)
        p = idx.get(cls)
        if not p:
            break
        text = p.read_text(errors="ignore")
        m = re.search(r"class " + re.escape(cls) + r"(?:<[^>]*>)?\s+extends\s+([\w.$]+)", text)
        cls = m.group(1).split(".")[-1] if m else None
    return out


def java_number(path, name):
    text = path.read_text(errors="ignore")
    m = re.search(r"(?:public static [\w\[\]]+\s+)?" + re.escape(name) + r"\s*=\s*(-?[0-9.]+)[fFdD]?;", text)
    return float(m.group(1)) if m else None


def adventurer_head_health():
    attrs = REF / "decompiled/com/dhanantry/scapeandrunparasites/util/SRPAttributes.java"
    mobs = REF / "decompiled/com/dhanantry/scapeandrunparasites/util/config/SRPConfigMobs.java"
    cfg = REF / "decompiled/com/dhanantry/scapeandrunparasites/util/config/SRPConfig.java"
    base = java_number(attrs, "INFADVENTURER_HEALTH")
    parts = [java_number(cfg, "globalHealthMultiplier"), java_number(mobs, "infadventurerHealthMultiplier"), java_number(mobs, "infadventurerHealthHead")]
    if base is None or any(v is None for v in parts):
        raise SystemExit("could not resolve INFADVENTURER_HEADHEALTH defaults")
    return base * parts[0] * parts[1] * parts[2], (base, parts)


def recover(spec):
    idx = java_index()
    if not idx:
        # Durable spec already holds recovered values; volatile decompiled Java is optional.
        return 0
    head_value, head_parts = adventurer_head_health()
    changes = []
    for entity in spec["entities"]:
        cls = entity.get("java_class")
        chain_list = chain(cls, idx) if cls else []
        living = bool(chain_list) and chain_list[-1] in LIVING_ENDS
        for attr in ATTRS:
            slot = entity["registry_attributes"].get(attr) or {}
            if slot.get("status") != "unrecovered":
                continue
            if attr == "health" and entity["id"] == "sim_adventurerhead":
                slot["value"] = head_value
                slot["status"] = "recovered"
                slot["source"] = "SRPAttributes.INFADVENTURER_HEADHEALTH with default config"
                slot["evidence"] = {
                    "expression": "INFADVENTURER_HEALTH * globalHealthMultiplier * infadventurerHealthMultiplier * infadventurerHealthHead",
                    "defaults": list(head_parts),
                }
                changes.append((entity["id"], attr, head_value))
            elif living and attr in VANILLA:
                slot["value"] = VANILLA[attr]
                slot["status"] = "recovered"
                slot["source"] = "MC 1.12.2 EntityMob/EntityLivingBase default (no SRP override)"
                slot["evidence"] = {"srg_field": SRG[attr], "class_chain": " <- ".join(chain_list)}
                changes.append((entity["id"], attr, VANILLA[attr]))
            else:
                if not cls:
                    reason = "java_class unrecovered in spec; no superclass chain available"
                elif chain_list and chain_list[-1] == "Entity":
                    reason = "non-living Entity projectile: no living attribute set in reference; template default applies"
                else:
                    reason = "no statically determinable value in class hierarchy (runtime/computed only)"
                slot["reason"] = reason
    return changes


def old_rows():
    rows = []
    for line in ROWS.read_text().splitlines():
        line = line.strip().rstrip(",")
        if not (line.startswith("(") and line.endswith(")")):
            continue
        parts = [p.strip() for p in line[1:-1].split(",")]
        rows.append((parts[0].strip('"'), parts[1].strip('"'), [float(x) for x in parts[2:]]))
    return rows


def regen_rows(spec, rows):
    entities = {e["id"]: e for e in spec["entities"]}
    new_rows, changed = [], []
    for ident, template, fallback in rows:
        e = entities[ident]
        ra = e["registry_attributes"]
        def value(attr, index):
            slot = ra.get(attr) or {}
            if slot.get("status") == "recovered" and slot.get("value") is not None:
                return float(slot["value"])
            return fallback[index]
        health = value("health", 0)
        melee = e.get("attacks", {}).get("melee_damage") or {}
        if melee.get("status") == "recovered" and melee.get("value") is not None:
            attack = float(melee["value"])
        else:
            attack = value("attack_damage", 1)
        movement = value("movement_speed", 2)
        size = ra.get("size") or {}
        if size.get("status") == "recovered" and isinstance(size.get("value"), list):
            width, height = (float(size["value"][0]), float(size["value"][1]))
        else:
            width, height = fallback[3], fallback[4]
        nums = [health, attack, movement, width, height]
        new_rows.append((ident, template, nums))
        for i, name in enumerate(["health", "attack_damage", "movement_speed", "size[0]", "size[1]"]):
            if nums[i] != fallback[i]:
                changed.append((ident, name, fallback[i], nums[i]))
    lines = [f'("{ident}", "{template}", ' + ", ".join(repr(v) for v in nums) + ")," for ident, template, nums in new_rows]
    ROWS.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return changed


def stage_lang():
    keys = [line.strip() for line in ref_file("lang-all-keys.txt").read_text(errors="replace").splitlines() if line.strip() and not line.startswith("#")]
    values = {}
    for line in ref_file("lang/en_us.lang").read_text(errors="replace").splitlines():
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        k, v = line.split("=", 1)
        values[k] = v
    staged = {"$license": "Reference language union staged only; source SRP 1.10.9 extraction (upstream license.txt: MIT). Not shipped in live mod data."}
    staged.update({k: values.get(k, "") for k in keys})
    STAGE_LANG.parent.mkdir(parents=True, exist_ok=True)
    STAGE_LANG.write_text(json.dumps(staged, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    live = json.loads(LIVE_LANG.read_text(encoding="utf-8"))
    missing = [k for k in keys if k not in live]
    extra = [k for k in live if k not in staged]
    return len(keys), len(values), len(missing), len(extra)


def main():
    spec = json.loads(SPEC.read_text(encoding="utf-8"))
    recovered = recover(spec)
    SPEC.write_text(json.dumps(spec, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    rows = old_rows()
    changed = regen_rows(spec, rows)
    lang = stage_lang()
    print("recovered slots:", len(recovered))
    print("rows changed:", len(set(c[0] for c in changed)))
    for ident, attr, old, new in changed[:40]:
        print(f"  {ident}: {attr} {old} -> {new}")
    print("lang staged keys:", lang[0], "with en_us values:", lang[1], "missing vs live:", lang[2], "live-only:", lang[3])
    print("paths:", SPEC.relative_to(ROOT), ROWS.relative_to(ROOT), STAGE_LANG.relative_to(ROOT))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

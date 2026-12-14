#!/usr/bin/env python3
"""Deterministic SRP projectile-type generator for srp_core.

Emits 13 thrown entity_type JSONs (template minecraft:snowball) plus the 13
own throw-item JSONs the loader requires. The loader's `item` field is the
item that throws the entity; it names the declared `spawn_<id>` item, not the
entity id. No src/lib.rs edits, no .ogg/assets.
"""
from __future__ import annotations

import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REF = Path("/tmp/srp-ref")
DURABLE = ROOT.parents[1] / "reference"
DATA = ROOT / "data" / "srp_core"
ET = DATA / "horizon" / "entity_type"
ITEMS = DATA / "horizon" / "item"
TEMPLATE = "minecraft:snowball"
ENTITY_TEMPLATES = {
    "minecraft:snowball", "minecraft:cat", "minecraft:parrot",
    "minecraft:villager", "minecraft:wandering_trader",
    "minecraft:wolf", "minecraft:zombie",
}
ALLOWED = {
    "template", "shadow_radius", "shadow_strength", "item", "damage",
    "attributes", "passenger_attachments", "sounds",
}
THROWN_ONLY_FORBIDDEN = {
    "shadow_radius", "shadow_strength", "attributes",
    "passenger_attachments", "sounds",
}


def ref_file(rel):
    for root in (DURABLE, REF):
        path = root / rel
        if path.exists():
            return path
    raise SystemExit(f"missing reference file: {rel}")


def projectiles():
    spec = json.loads(ref_file("spec/entities.json").read_text(encoding="utf-8"))
    registry = {line.strip() for line in ref_file("registry/entity-ids.txt").read_text().splitlines() if line.strip()}
    rows = []
    for entity in spec["entities"]:
        category = (entity.get("category") or {}).get("value")
        tier = (entity.get("tier") or {}).get("value")
        if category != "projectile" and tier != "projectile":
            continue
        ident = entity["id"]
        if ident not in registry:
            raise SystemExit(f"projectile id not in registry: {ident}")
        damage = (entity.get("registry_attributes") or {}).get("attack_damage") or {}
        value = damage.get("value") if damage.get("status") == "recovered" else None
        rows.append({"id": ident, "java_class": entity.get("java_class"), "damage": value})
    rows.sort(key=lambda row: row["id"])
    if len(rows) != 13:
        raise SystemExit(f"expected 13 projectile types, found {len(rows)}")
    return rows


def generate(rows):
    ET.mkdir(parents=True, exist_ok=True)
    ITEMS.mkdir(parents=True, exist_ok=True)
    for row in rows:
        ident = row["id"]
        thrown = {"template": TEMPLATE, "item": f"srp_core:spawn_{ident}"}
        if row["damage"] is not None:
            thrown["damage"] = float(row["damage"])
        (ET / f"{ident}.json").write_text(json.dumps(thrown, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        (ITEMS / f"spawn_{ident}.json").write_text(json.dumps({"template": TEMPLATE}, indent=2) + "\n", encoding="utf-8")


def validate(rows):
    errors = []
    expected = {row["id"] for row in rows}
    files = sorted(ET.glob("*.json"))
    ids = []
    damage_used = []
    for path in files:
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except Exception as exc:
            errors.append(f"{path.name}: invalid JSON: {exc}")
            continue
        ids.append(path.stem)
        if not isinstance(data, dict):
            errors.append(f"{path.name}: not an object")
            continue
        if set(data) - ALLOWED:
            errors.append(f"{path.name}: unknown fields {sorted(set(data) - ALLOWED)}")
        if data.get("template") not in ENTITY_TEMPLATES:
            errors.append(f"{path.name}: bad template {data.get('template')!r}")
        item = data.get("item")
        if not isinstance(item, str) or item != f"srp_core:spawn_{path.stem}":
            errors.append(f"{path.name}: item must be srp_core:spawn_{path.stem}")
        if not (ITEMS / f"spawn_{path.stem}.json").is_file():
            errors.append(f"{path.name}: throw item spawn_{path.stem} is not declared")
        if set(data) & THROWN_ONLY_FORBIDDEN:
            errors.append(f"{path.name}: living-only field on thrown type")
        damage = data.get("damage", 0.0)
        if isinstance(damage, bool) or not isinstance(damage, (int, float)) or not math.isfinite(damage) or damage < 0:
            errors.append(f"{path.name}: damage must be finite >= 0")
        if "damage" in data:
            damage_used.append((path.stem, damage))
        item_path = ITEMS / f"spawn_{path.stem}.json"
        try:
            item_data = json.loads(item_path.read_text(encoding="utf-8"))
            if item_data.get("template") != TEMPLATE:
                errors.append(f"{item_path.name}: bad throw-item template")
        except Exception as exc:
            errors.append(f"{item_path.name}: invalid JSON: {exc}")
    if len(ids) != len(set(ids)):
        errors.append("duplicate entity_type ids")
    if set(ids) != expected or len(ids) != 13:
        errors.append(f"entity_type count/ids mismatch: {len(ids)} vs {len(expected)}")
    print("entity_type files:", len(ids))
    print("throw-item files:", len(list(ITEMS.glob("*.json"))))
    print("ids:", ", ".join(ids))
    print("explicit damage:", damage_used)
    print("path:", ET.relative_to(ROOT))
    if errors:
        for error in errors:
            print("ERROR:", error)
        return 1
    print("validation: OK (JSON parses, unique ids, 13/13, loader-supported entity_type/ path)")
    return 0


def main():
    rows = projectiles()
    generate(rows)
    return validate(rows)


if __name__ == "__main__":
    raise SystemExit(main())

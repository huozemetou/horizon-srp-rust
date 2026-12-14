#!/usr/bin/env python3
"""Check regenerated srp_core data against the 26.3 loader schemas.

Static only: no server. Proves the JSON is shaped for the loaders identified in
horizon-dd67b76 (crafting.rs, advancements.rs, loot.rs), not that a server load
succeeded.
"""

from __future__ import annotations
import json, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "horizon-native-mods" / "srp_core" / "data" / "srp_core"
errors: list[str] = []
counts: dict[str, int] = {}


def load(rel: str):
    return json.loads((DATA / rel).read_text(encoding="utf-8"))


# Recipes: the 11 recovered Java recipes (read-only) plus the recovered 1.12
# crafting recipes converted to the engine's shaped/shapeless format.
recipes = sorted((DATA / "recipe").glob("*.json"))
counts["recipes"] = len(recipes)
recovered = crafting = 0
for p in recipes:
    d = json.loads(p.read_text(encoding="utf-8"))
    kind = d.get("type")
    if kind in ("minecraft:crafting_shaped", "minecraft:crafting_shapeless"):
        crafting += 1
        result = d.get("result") or {}
        if not isinstance(result.get("id"), str):
            errors.append(f"{p.name}: crafting result needs id")
        if "item" in result or "data" in result:
            errors.append(f"{p.name}: 1.12 result fields left")
        if kind.endswith("shaped"):
            if not isinstance(d.get("pattern"), list) or not isinstance(
                d.get("key"), dict
            ):
                errors.append(f"{p.name}: shaped recipe needs pattern+key")
        elif not isinstance(d.get("ingredients"), list):
            errors.append(f"{p.name}: shapeless recipe needs ingredients")
        text = json.dumps(d)
        for bad in ('"data"', '"item":', '"functions"'):
            if bad in text:
                errors.append(f"{p.name}: 1.12 field {bad} left")
        continue
    recovered += 1
    if kind != "srp_core:recovered_recipe":
        errors.append(
            f"{p.name}: type must be srp_core:recovered_recipe or a crafting kind"
        )
    if not isinstance(d.get("facts"), list) or not d["facts"]:
        errors.append(f"{p.name}: no recovered facts")
    if not isinstance(d.get("source"), str) or not d["source"]:
        errors.append(f"{p.name}: missing source")

# Advancements: Advancements::parse reads criteria[*].trigger, display.icon via
# recipe_result (needs `id`, not 1.12 `item`), parent and requirements.
advs = sorted((DATA / "advancement").glob("*.json"))
counts["advancements"] = len(advs)
for p in advs:
    d = json.loads(p.read_text(encoding="utf-8"))
    crit = d.get("criteria")
    if not isinstance(crit, dict) or not crit:
        errors.append(f"{p.name}: criteria missing/empty")
    for name, c in crit.items():
        if not isinstance(c.get("trigger"), str):
            errors.append(f"{p.name}: criterion {name} trigger missing")
    icon = (d.get("display") or {}).get("icon") or {}
    if d.get("display") is not None and ("id" not in icon or "item" in icon):
        errors.append(f"{p.name}: display.icon must use id (not 1.12 item)")
    if d.get("parent") is not None and not isinstance(d.get("parent"), str):
        errors.append(f"{p.name}: parent must be a string when present")

# Loot: LootTool::roll reads pools[].entries[].type/name/modifier and conditions[].type.
loots = sorted((DATA / "loot_table" / "reference").glob("*.json"))
counts["loot_reference"] = len(loots)
for p in loots:
    d = json.loads(p.read_text(encoding="utf-8"))
    if not isinstance(d.get("pools"), list):
        errors.append(f"{p.name}: pools missing")
    for pool in d.get("pools", []):
        if "conditions" in pool:
            errors.append(f"{p.name}: plural conditions is ignored by LootTool")
        cond = pool.get("condition")
        if cond is not None and not (
            isinstance(cond, dict) and isinstance(cond.get("type"), str)
        ):
            errors.append(f"{p.name}: pool condition must be one typed object {cond!r}")
        for c in pool.get("conditions", []):
            if not str(c.get("type", "")).startswith(("minecraft:", "srp_core:")):
                errors.append(f"{p.name}: condition type invalid {c}")
        for e in pool.get("entries", []):
            if e.get("type") not in (
                "minecraft:item",
                "minecraft:empty",
                "minecraft:loot_table",
            ):
                errors.append(f"{p.name}: entry type invalid {e.get('type')}")
            if "item" in e or "functions" in e:
                errors.append(f"{p.name}: 1.12 field left in entry {e}")
            for f in e.get("modifier", []):
                if not str(f.get("type", "")).startswith(("minecraft:", "srp_core:")):
                    errors.append(f"{p.name}: modifier type invalid {f}")

counts["recipes_recovered"] = recovered
counts["recipes_crafting"] = crafting

structs = sorted((DATA / "staging" / "structure").glob("*.json"))
counts["structures_staged"] = len(structs)
for p in structs:
    d = json.loads(p.read_text(encoding="utf-8"))
    if not d.get("size") or not isinstance(d.get("palette"), list):
        errors.append(f"{p.name}: parsed NBT fields missing")

# Cross-references the mod-content loader validates before accepting the whole
# package (content.rs:1045-1072, 1283-1294, 1342-1420, 1749-1773).
HORIZON = DATA / "horizon"
ITEM_DIR = HORIZON / "item"
BLOCK_DIR = HORIZON / "block"
ET_DIR = HORIZON / "entity_type"
item_ids = {p.stem for p in ITEM_DIR.glob("*.json")}
block_ids = {p.stem for p in BLOCK_DIR.glob("*.json")}
ENTITY_TEMPLATES = {
    "minecraft:snowball",
    "minecraft:cat",
    "minecraft:parrot",
    "minecraft:villager",
    "minecraft:wandering_trader",
    "minecraft:wolf",
    "minecraft:zombie",
}


def vanilla_id(value) -> bool:
    if not isinstance(value, str):
        return False
    path = value.removeprefix("minecraft:")
    return (
        value != path
        and bool(path)
        and all(
            c.isascii() and (c.islower() or c.isdigit() or c in "_./-") for c in path
        )
    )


counts["items_declared"] = len(item_ids)
counts["blocks_declared"] = len(block_ids)
counts["entity_types_declared"] = len(list(ET_DIR.glob("*.json")))
counts["entity_type_item_refs"] = 0
counts["item_template_refs"] = 0
counts["block_template_refs"] = 0
counts["crafting_remainder_refs"] = 0
counts["block_wall_refs"] = 0
throw_items: set[str] = set()
for p in sorted(ET_DIR.glob("*.json")):
    d = json.loads(p.read_text(encoding="utf-8"))
    template = d.get("template")
    if template not in ENTITY_TEMPLATES:
        errors.append(
            f"{p.name}: template {template!r} is not a loader entity template"
        )
    if template == "minecraft:snowball":
        item = d.get("item")
        counts["entity_type_item_refs"] += 1
        if not isinstance(item, str) or not item.startswith("srp_core:"):
            errors.append(f"{p.name}: thrown type must name a srp_core: item")
        elif item.removeprefix("srp_core:") not in item_ids:
            errors.append(f"{p.name}: item {item!r} is not one of this mod's items")
        elif item in throw_items:
            errors.append(f"{p.name}: item {item!r} already throws another entity type")
        else:
            throw_items.add(item)
    elif "item" in d:
        errors.append(f"{p.name}: a living type has no item")
for p in sorted(ITEM_DIR.glob("*.json")):
    d = json.loads(p.read_text(encoding="utf-8"))
    counts["item_template_refs"] += 1
    if not vanilla_id(d.get("template")):
        errors.append(f"{p.name}: template is not a vanilla item id")
    rest = d.get("crafting_remainder")
    if rest is not None:
        counts["crafting_remainder_refs"] += 1
        if rest != "minecraft:air" and not vanilla_id(rest) and rest not in item_ids:
            errors.append(f"{p.name}: crafting_remainder {rest!r} is not a known item")
for p in sorted(BLOCK_DIR.glob("*.json")):
    d = json.loads(p.read_text(encoding="utf-8"))
    counts["block_template_refs"] += 1
    if not vanilla_id(d.get("template")):
        errors.append(f"{p.name}: template is not a vanilla block id")
    wall = d.get("wall_block")
    if wall is not None:
        counts["block_wall_refs"] += 1
        if wall not in block_ids:
            errors.append(
                f"{p.name}: wall_block {wall!r} is not one of this mod's blocks"
            )
overlap = sorted(item_ids & block_ids)
if overlap:
    errors.append(f"block and item ids overlap: {overlap[:5]}")
counts["duplicate_block_item_ids"] = len(overlap)

# Sound refs are checked against live oggs and the documented unreachable set by
# tools/verify_resourcepack.py; count them here so the cross-reference scope is explicit.
MOD = ROOT / "horizon-native-mods" / "srp_core"
sounds = json.loads(
    (MOD / "assets" / "srp_core" / "sounds.json").read_text(encoding="utf-8")
)
counts["sound_event_refs"] = sum(
    len(entry.get("sounds", [])) for entry in sounds.values()
)

# Structure palette states are the exact /setblock strings the runtime placer
# resolves through Host::block_state_id. A state emitted by the generator but
# absent from the live blockstate variants (or outside the block's declared
# state_properties) is a runtime refusal the old generator count could not see.
import re, itertools

# The runtime registry derives every legal /setblock state from the block data's
# state_properties (booleans take true/false), and the renderer further resolves
# variants/multipart from the live blockstate JSON. A generated palette string
# outside that set is a guaranteed block_state_id refusal at placement time.
ASSETS = MOD / "assets" / "srp_core" / "blockstates"
registered: set[str] = set()
declared_props: dict[str, dict[str, set[str]]] = {}
for p in sorted(BLOCK_DIR.glob("*.json")):
    d = json.loads(p.read_text(encoding="utf-8"))
    props: dict[str, set[str]] = {}
    for key, meta in (d.get("state_properties") or {}).items():
        values = (
            {"true", "false"}
            if meta.get("type") == "boolean"
            else set(str(v) for v in (meta.get("values") or []))
        )
        if values:
            props[key] = values
    declared_props[p.stem] = props
    base = "srp_core:" + p.stem
    registered.add(base)
    keys = sorted(props)
    for combo in itertools.product(*(sorted(props[k]) for k in keys)):
        registered.add(
            base + "[" + ",".join(f"{k}={v}" for k, v in zip(keys, combo)) + "]"
        )
for p in sorted(ASSETS.glob("*.json")):
    for key in json.loads(p.read_text(encoding="utf-8")).get("variants", {}):
        if "=" in key:
            registered.add("srp_core:" + p.stem + "[" + key + "]")

src = (MOD / "src" / "srp_structures.rs").read_text(encoding="utf-8")
palette_states: set[str] = set()
in_palettes = False
for line in src.splitlines():
    if line.strip() == "palettes: [":
        in_palettes = True
        continue
    if in_palettes and line.strip() == "],":
        in_palettes = False
        continue
    if in_palettes:
        palette_states.update(re.findall(r'"([^"]+)"', line))
counts["palette_states_checked"] = len(palette_states)
bad_states: list[str] = []
for state in sorted(palette_states):
    if not state.startswith("srp_core:"):
        continue  # vanilla states are owned by the engine pack
    head, _, tail = state.partition("[")
    bid = head.removeprefix("srp_core:")
    if bid not in block_ids:
        bad_states.append(f"{state}: block not declared")
        continue
    if state not in registered:
        bad_states.append(f"{state}: not a live blockstate ID")
    if tail:
        for prop in tail.rstrip("]").split(","):
            key, _, value = prop.partition("=")
            allowed = declared_props.get(bid, {}).get(key)
            if allowed is not None and value not in allowed:
                bad_states.append(
                    f"{state}: {key}={value} outside declared values {sorted(allowed)}"
                )
counts["palette_states_unregistered"] = len(bad_states)
errors.extend(bad_states[:20])

# Per-entity loot tables recovered from SRPConfigMobs (tools/recover_entity_loot.py).
# LootTool reads pools[].condition (singular) and entries[].type/name/modifier, so a
# leftover plural `conditions` key would be silently ignored at runtime.
LOOT_ENT = DATA / "loot_table" / "entities"
entity_loot = sorted(LOOT_ENT.glob("*.json"))
counts["entity_loot_tables"] = len(entity_loot)
loot_ids = {p.stem for p in entity_loot}
for p in entity_loot:
    d = json.loads(p.read_text(encoding="utf-8"))
    if not isinstance(d.get("pools"), list):
        errors.append(f"loot {p.name}: pools missing")
        continue
    for pool in d["pools"]:
        if "conditions" in pool:
            errors.append(f"loot {p.name}: plural conditions is ignored by LootTool")
        for e in pool.get("entries", []):
            if e.get("type") == "minecraft:item":
                name = e.get("name", "")
                if name.startswith("srp_core:"):
                    if name.removeprefix("srp_core:") not in item_ids:
                        errors.append(f"loot {p.name}: unknown mod item {name}")
                elif not vanilla_id(name):
                    errors.append(f"loot {p.name}: unknown item {name}")
            elif e.get("type") == "minecraft:loot_table":
                value = str(e.get("value", ""))
                if (
                    not value.startswith("srp_core:entities/")
                    or value.removeprefix("srp_core:entities/") not in loot_ids
                ):
                    errors.append(f"loot {p.name}: unresolved nested table {value}")
            else:
                errors.append(f"loot {p.name}: invalid entry type {e.get('type')}")
spec_loot = ROOT / "reference" / "spec" / "entity-loot.json"
if spec_loot.is_file():
    spec = json.loads(spec_loot.read_text(encoding="utf-8"))
    counts["entity_loot_spec_entities"] = spec.get("entity_count", 0)
    for entity in spec.get("entities", {}):
        if entity not in {p.stem for p in ET_DIR.glob("*.json")}:
            errors.append(f"entity loot spec: {entity} is not a declared entity type")
        if entity not in loot_ids:
            errors.append(f"entity loot spec: {entity} has no generated loot table")

print(json.dumps({"ok": not errors, "counts": counts, "errors": errors[:20]}, indent=2))
sys.exit(1 if errors else 0)

#!/usr/bin/env python3
"""Deterministic SRP 1:1 content generator.

Reads durable reference/spec/*.json (volatile /tmp/srp-ref/spec only as fallback) and writes only srp_core/data/srp_core/.
Every emitted id comes from a reference id, a reference java class name, or a
class name quoted in the spec's raw_args; nothing is invented. Unknown fields
are dropped (never marked with x-srp-source): BlockProperties is serde
deny_unknown_fields in horizon-mod-package, so an extra key would refuse load.
Unrecovered values are left out so the engine keeps the vanilla template's
default. Re-running overwrites generated files byte-for-byte.
"""

from __future__ import annotations

import argparse
import json
import re
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REPO_ROOT = ROOT.parents[4]
DATA = ROOT / "data" / "srp_core"
PREPARED_STATES = (
    REPO_ROOT / "horizon" / ".local" / "horizon-client" / "26.3" / "model-states.json"
)
BLOCKSTATES = (
    DATA / "staging" / "assets-converted" / "assets" / "srp_core" / "blockstates"
)
DURABLE_SPEC = ROOT.parents[1] / "reference" / "spec"
VOLATILE_SPEC = Path("/tmp/srp-ref/spec")
SPEC = DURABLE_SPEC if (DURABLE_SPEC / "entities.json").exists() else VOLATILE_SPEC


def resolve_spec(arg: str | None = None) -> None:
    global SPEC
    if arg:
        SPEC = Path(arg)
    elif not (DURABLE_SPEC / "entities.json").exists():
        SPEC = VOLATILE_SPEC


def modern_item(obj):
    """1.12 `{"item": id}` -> 26.3 `{"id": id}` (ItemStackTemplate.CODEC)."""
    if isinstance(obj, dict):
        out = {k: modern_item(v) for k, v in obj.items()}
        if "item" in out and "id" not in out and isinstance(out["item"], str):
            out["id"] = out.pop("item")
        return out
    if isinstance(obj, list):
        return [modern_item(v) for v in obj]
    return obj


def modern_loot(pools):
    """Convert 1.12 loot pools to the accepted 26.3 field names/type ids."""

    def cond(c):
        out = dict(c)
        kind = c.get("condition")
        mapping = {
            "killed_by_player": "minecraft:killed_by_player",
            "random_chance_with_looting": "srp_core:random_chance_with_looting",
            "random_chance": "minecraft:random_chance",
        }
        out["type"] = mapping.get(
            kind,
            kind if isinstance(kind, str) and ":" in kind else "minecraft:" + str(kind),
        )
        out.pop("condition", None)
        return out

    def func(f):
        out = {k: modern_item(v) for k, v in f.items()}
        name = f.get("function")
        out["type"] = (
            name if isinstance(name, str) and ":" in name else "minecraft:" + str(name)
        )
        out.pop("function", None)
        return out

    out = []
    for pool in pools or []:
        p = dict(pool)
        conds = [cond(c) for c in pool.get("conditions", [])]
        p.pop("conditions", None)
        if len(conds) == 1:
            p["condition"] = conds[0]
        elif conds:
            # LootTool parses one condition object; a list is all-of.
            p["condition"] = {"type": "minecraft:all_of", "terms": conds}
        entries = []
        for e in pool.get("entries", []):
            en = {
                k: modern_item(v)
                for k, v in e.items()
                if k not in ("functions", "conditions")
            }
            en["type"] = (
                e.get("type")
                if str(e.get("type", "")).startswith("minecraft:")
                else "minecraft:" + str(e.get("type", "item"))
            )
            en["modifier"] = [func(f) for f in e.get("functions", [])]
            econds = [cond(c) for c in e.get("conditions", [])]
            if len(econds) == 1:
                en["condition"] = econds[0]
            elif econds:
                en["condition"] = econds
            entries.append(en)
        p["entries"] = entries
        out.append(p)
    return out


def remap_namespace(obj):
    """Rewrite reference srparasites ids to the srp_core namespace for the live mod."""
    if isinstance(obj, dict):
        return {k: remap_namespace(v) for k, v in obj.items()}
    if isinstance(obj, list):
        return [remap_namespace(v) for v in obj]
    if isinstance(obj, str):
        return obj.replace("srparasites:", "srp_core:")
    return obj


BLOCK_KEYWORDS = (
    ("deadblood", "minecraft:water"),  # BlockFluid.java:47-54 extends BlockFluidClassic
    ("glass", "minecraft:glass"),
    ("leaves", "minecraft:oak_leaves"),
    ("log", "minecraft:oak_log"),
    ("planks", "minecraft:oak_planks"),
    ("bricks", "minecraft:bricks"),
    ("cobblestone", "minecraft:cobblestone"),
    ("gravel", "minecraft:gravel"),
    ("sand", "minecraft:sand"),
    ("dirt", "minecraft:dirt"),
    ("stone", "minecraft:stone"),
    ("slab", "minecraft:stone_slab"),
    ("stairs", "minecraft:stone_stairs"),
    ("fence", "minecraft:oak_fence"),
    ("door", "minecraft:oak_door"),
    ("wool", "minecraft:white_wool"),
    ("ice", "minecraft:ice"),
    ("obsidian", "minecraft:obsidian"),
    ("clay", "minecraft:clay"),
    ("grass", "minecraft:grass_block"),
    ("netherrack", "minecraft:netherrack"),
    ("soul", "minecraft:soul_sand"),
    ("lamp", "minecraft:glowstone"),
    ("bone", "minecraft:bone_block"),
    ("flesh", "minecraft:red_terracotta"),
    ("gore", "minecraft:red_terracotta"),
    ("resin", "minecraft:honeycomb_block"),
)
# BlockFluid.java:47-57 registers a fluid block with no ItemBlock; the separate
# item is SRPItems.DEADBLOOD_FLUID (a bottled-fluid item, spec item deadblood_fluid).
NO_ITEM_BLOCKS = {"deadblood"}
# Double slabs are the other half of an ItemSlab: the half slab owns the item
# (BlockHarleskinnSlab.java:91-98); a double slab block has none.
DOUBLE_SLAB = re.compile(r"(_slab_double|slabdouble)$")
MATERIAL_TEMPLATES = {
    "Material.field_151576_e": "minecraft:stone",  # ROCK
    "Material.field_151575_d": "minecraft:oak_planks",  # WOOD
    "Material.field_151571_B": "minecraft:clay",  # CLAY
    "Material.field_151578_c": "minecraft:dirt",  # GROUND
    "Material.field_151585_k": "minecraft:short_grass",  # PLANTS
    "Material.field_151588_w": "minecraft:blue_stained_glass",  # ICE
    "Material.field_151583_m": "minecraft:orange_stained_glass",  # SPONGE
    "Material.field_151580_n": "minecraft:redstone_block",  # CIRCUITS
    "Material.field_151591_t": "minecraft:glowstone",  # light material (node lamp)
    "Material.field_175972_I": "minecraft:stone",  # PORTAL
    "Material.field_151570_A": "minecraft:glass",  # TNT
    "Material.field_151573_f": "minecraft:iron_block",  # IRON
    "Material.field_151592_s": "minecraft:glass",  # GLASS
}
SOUND_BLOCKS = {
    "field_185848_a": "minecraft:oak_planks",  # WOOD
    "field_185849_b": "minecraft:sand",  # SAND
    "field_185850_c": "minecraft:grass_block",  # GRASS
    "field_185851_d": "minecraft:stone",  # STONE
    "field_185852_e": "minecraft:iron_block",  # METAL
    "field_185853_f": "minecraft:glass",  # GLASS
    "field_185854_g": "minecraft:white_wool",  # WOOL
    "field_185855_h": "minecraft:anvil",  # ANVIL
    "field_185856_i": "minecraft:snow_block",  # SNOW
    "field_185857_j": "minecraft:ladder",  # LADDER
    "field_185858_k": "minecraft:short_grass",  # PLANT
    "field_185859_l": "minecraft:slime_block",  # SLIME
}
# Best-effort Horizon mapping for SRP custom sound types (no 1:1 custom sound-set in Horizon).
# Keeps reference-recovered sound intent landed instead of dropped.
SRP_SOUND_BLOCKS = {
    "SRPSoundTypes.FLESH": "minecraft:slime_block",
    "SRPSoundTypes.FLESH_LIGHT": "minecraft:honey_block",
    "SRPSoundTypes.SOIL": "minecraft:gravel",
    "SRPSoundTypes.HEART": "minecraft:slime_block",
    "SRPSoundTypes.PURIFIER": "minecraft:iron_block",
    "SRPSoundTypes.BECKON": "minecraft:slime_block",
    "SRPSoundTypes.VOMIT": "minecraft:slime_block",
    "SRPSoundTypes.TUNNEL": "minecraft:gravel",
    "SRPSoundTypes.LURE": "minecraft:amethyst_block",
}
# Java tool class -> the vanilla block tag its `minecraft:tool` rules cover.
TOOL_RULES = {
    "ItemPickaxe": "#minecraft:mineable/pickaxe",
    "ItemAxe": "#minecraft:mineable/axe",
    "ItemShovel": "#minecraft:mineable/shovel",
    "ItemHoe": "#minecraft:mineable/hoe",
    "ItemSword": "#minecraft:sword_efficient",
}
ITEM_KEYWORDS = (
    ("greatsword", "minecraft:iron_sword"),
    ("sword", "minecraft:iron_sword"),
    ("maul", "minecraft:iron_axe"),
    ("axe", "minecraft:iron_axe"),
    ("scythe", "minecraft:iron_hoe"),
    ("hoe", "minecraft:iron_hoe"),
    ("pickaxe", "minecraft:iron_pickaxe"),
    ("bow", "minecraft:bow"),
    ("helmet", "minecraft:iron_helmet"),
    ("helm", "minecraft:iron_helmet"),
    ("chest", "minecraft:iron_chestplate"),
    ("pants", "minecraft:iron_leggings"),
    ("legs", "minecraft:iron_leggings"),
    ("boots", "minecraft:iron_boots"),
    ("bone", "minecraft:bone"),
    ("disc", "minecraft:music_disc_13"),
    ("record", "minecraft:music_disc_13"),
    ("apple", "minecraft:apple"),
    ("flesh", "minecraft:rotten_flesh"),
    ("fluid", "minecraft:potion"),
    ("bottle", "minecraft:potion"),
    ("orb", "minecraft:ender_eye"),
    ("core", "minecraft:ender_eye"),
    ("shard", "minecraft:prismarine_shard"),
    ("fragment", "minecraft:prismarine_shard"),
    ("gland", "minecraft:slime_ball"),
    ("sac", "minecraft:slime_ball"),
    ("tendril", "minecraft:string"),
    ("sinew", "minecraft:string"),
    ("claw", "minecraft:firework_star"),
    ("tooth", "minecraft:bone"),
    ("chitin", "minecraft:prismarine_shard"),
)
DEFAULT_BLOCK = "minecraft:stone"
DEFAULT_ITEM = "minecraft:iron_nugget"


def load(name: str) -> dict:
    return json.loads((SPEC / name).read_text(encoding="utf-8"))


def value(entry: dict, key: str):
    field = entry.get(key)
    return field.get("value") if isinstance(field, dict) else field


def namespace(ref_id: str) -> str:
    return "srp_core:" + ref_id.split(":", 1)[-1]


def snake(name: str) -> str:
    name = re.sub(r"[^A-Za-z0-9]+", "_", name).strip("_")
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def write(rel: str, obj: dict) -> None:
    path = DATA / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps(obj, ensure_ascii=False, sort_keys=True, indent=2) + "\n",
        encoding="utf-8",
    )


def write_ns(rel: str, obj: dict) -> None:
    """Write outside srp_core's own namespace (DATA is `<root>/data/srp_core`)."""
    path = DATA.parent / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps(obj, ensure_ascii=False, sort_keys=True, indent=2) + "\n",
        encoding="utf-8",
    )


def block_template(ref_id: str, material) -> str:
    low = ref_id.lower()
    for key, template in BLOCK_KEYWORDS:
        if key in low:
            return template
    if isinstance(material, str):
        head = material.split(",", 1)[0].strip()
        if head in MATERIAL_TEMPLATES:
            return MATERIAL_TEMPLATES[head]
    return DEFAULT_BLOCK


def item_template(ref_id: str, java_class) -> str:
    low = ref_id.lower()
    for key, template in ITEM_KEYWORDS:
        if key in low:
            return template
    if isinstance(java_class, str) and java_class.startswith("Item"):
        suffix = java_class[4:]
        for key, template in ITEM_KEYWORDS:
            if key.lower() in suffix.lower():
                return template
    return DEFAULT_ITEM


_template_state_cache: dict[str, set[str]] = {}


def template_state_keys(template: str) -> set[str]:
    """Properties the vanilla template already supplies (no duplicate declarations)."""
    if template in _template_state_cache:
        return _template_state_cache[template]
    keys: set[str] = set()
    if PREPARED_STATES.is_file():
        facts = json.loads(PREPARED_STATES.read_text(encoding="utf-8"))
        for state in facts.get(template, {}).get("states", []):
            if isinstance(state, dict):
                keys.update(state)
    _template_state_cache[template] = keys
    return keys


def state_properties_for(ref_id: str, template: str) -> dict:
    """Properties a converted Forge blockstate uses that its vanilla template lacks.

    The blockstate JSON is derived from the reference jar; the property names and
    values come from it, and the template's own properties come from the prepared
    26.3 block-state catalog. Nothing is invented, and no template property is
    duplicated (the engine refuses duplicates).
    """
    path = BLOCKSTATES / f"{ref_id}.json"
    if not path.is_file():
        return {}
    blockstate = json.loads(path.read_text(encoding="utf-8"))
    values: dict[str, set[str]] = {}
    for part in blockstate.get("multipart", []) or []:
        when = part.get("when")
        if isinstance(when, dict):
            for key, value in when.items():
                text = (
                    "true"
                    if value is True
                    else "false"
                    if value is False
                    else str(value)
                )
                values.setdefault(key, set()).add(text)
    for selector in blockstate.get("variants") or {}:
        for clause in selector.split(","):
            if "=" in clause:
                key, value = clause.split("=", 1)
                values.setdefault(key, set()).add(value)
    owned = template_state_keys(template)
    out: dict = {}
    for key in sorted(values):
        if key in owned:
            continue
        choices = sorted(values[key])
        if set(choices) <= {"true", "false"}:
            out[key] = {"type": "boolean"}
        elif choices and all(re.fullmatch(r"[a-z0-9_]+", value) for value in choices):
            out[key] = {"type": "enum", "values": choices}
    return out


def main() -> None:
    ap = argparse.ArgumentParser(
        description="Generate srp_core content from durable reference facts"
    )
    ap.add_argument(
        "--spec",
        type=Path,
        default=None,
        help="spec directory (default: durable reference/spec)",
    )
    args = ap.parse_args()
    resolve_spec(str(args.spec) if args.spec else None)
    written: list[tuple[str, str]] = []
    gaps: dict[str, Counter] = {}

    blocks = load("blocks.json")
    assert blocks["block_count"] == len(blocks["blocks"])
    g = Counter()
    for entry in blocks["blocks"]:
        ref_id = entry["id"]
        props = {}
        hardness = value(entry, "hardness")
        if isinstance(hardness, (int, float)) and not isinstance(hardness, bool):
            props["hardness"] = float(hardness)
        else:
            g["hardness_unrecovered"] += 1
        light = value(entry, "light")
        if isinstance(light, (int, float)) and not isinstance(light, bool):
            props["light"] = max(0, min(15, int(light)))
        else:
            g["light_unrecovered"] += 1
        resistance = value(entry, "resistance")
        if isinstance(resistance, (int, float)) and not isinstance(resistance, bool):
            props["explosion_resistance"] = float(resistance)
        else:
            g["resistance_unrecovered"] += 1
        friction = value(entry, "friction")
        if isinstance(friction, (int, float)) and abs(float(friction) - 0.6) > 1e-9:
            props["friction"] = float(friction)
        random_ticks = value(entry, "random_ticks")
        if isinstance(random_ticks, bool):
            props["random_ticks"] = random_ticks
        requires_tool = value(entry, "requires_tool")
        if isinstance(requires_tool, bool):
            props["requires_tool"] = requires_tool
        material = value(entry, "template_material")
        if (
            not isinstance(material, str)
            or material.split(",", 1)[0].strip() not in MATERIAL_TEMPLATES
        ):
            g["material_default_template"] += 1
        sound = value(entry, "sound")
        sound_key = (
            sound.removeprefix("SoundType.")
            if isinstance(sound, str) and sound.startswith("SoundType.")
            else sound
        )
        if isinstance(sound_key, str) and sound_key in SOUND_BLOCKS:
            props["sounds"] = SOUND_BLOCKS[sound_key]
        elif isinstance(sound, str) and sound in SRP_SOUND_BLOCKS:
            props["sounds"] = SRP_SOUND_BLOCKS[sound]
            g["sound_mapped_srp_type"] += 1
        elif isinstance(sound, str) and sound.startswith("new SoundType("):
            props["sounds"] = "minecraft:sand"
            g["sound_mapped_srp_type"] += 1
        elif sound is not None:
            g["sound_dropped"] += 1
        if value(entry, "tool") is not None:
            g["harvest_tool_recorded"] += 1
        template = block_template(ref_id, material)
        record = {"template": template, "properties": props}
        state_light = value(entry, "state_light")
        if isinstance(state_light, dict):
            record["state_light"] = state_light
        shapes = value(entry, "shapes")
        if isinstance(shapes, dict):
            record["shapes"] = shapes
        collision_shapes = value(entry, "collision_shapes")
        if isinstance(collision_shapes, dict):
            record["collision_shapes"] = collision_shapes
        if ref_id in NO_ITEM_BLOCKS or DOUBLE_SLAB.search(ref_id):
            record["item"] = False
        owned = state_properties_for(ref_id, template)
        if owned:
            record["state_properties"] = owned
        # state_light names properties the engine requires to be declared.
        if isinstance(state_light, dict):
            for prop in state_light.get("properties", []):
                record.setdefault("state_properties", {}).setdefault(
                    prop, {"type": "boolean"}
                )
        write(f"horizon/block/{ref_id}.json", record)
        written.append((f"horizon/block/{ref_id}.json", namespace(ref_id)))
    gaps["blocks"] = g

    # Vanilla tool tags: a requires_tool block only drops with the right tool
    # (horizon-client/game/blocks/player_destroy.rs:32 correct_for_drops).
    tool_groups: dict[str, list[str]] = {}
    for entry in blocks["blocks"]:
        tool = value(entry, "tool")
        if tool in ("pickaxe", "axe", "shovel"):
            tool_groups.setdefault(tool, []).append("srp_core:" + entry["id"])
    for tool, ids in sorted(tool_groups.items()):
        write_ns(
            f"minecraft/tags/block/mineable/{tool}.json",
            {"replace": False, "values": sorted(ids)},
        )
    gaps["tool_tag_blocks"] = sum(len(v) for v in tool_groups.values())

    items = load("items.json")
    assert items["item_count"] == len(items["items"])
    g = Counter()
    for entry in items["items"]:
        ref_id = entry["id"]
        obj = {"template": item_template(ref_id, value(entry, "java_class"))}
        stack = value(entry, "stack_size")
        if isinstance(stack, (int, float)) and not isinstance(stack, bool):
            obj["max_stack_size"] = int(stack)
        else:
            g["stack_size_unrecovered"] += 1
        components = {}
        max_damage = value(entry, "max_damage")
        if isinstance(max_damage, (int, float)) and not isinstance(max_damage, bool):
            components["minecraft:max_damage"] = int(max_damage)
        food = value(entry, "food")
        consume = value(entry, "consume")
        effects = value(entry, "effects") or []
        if isinstance(food, dict):
            components["minecraft:food"] = {
                "nutrition": int(food.get("nutrition", 0)),
                "saturation": float(food.get("saturation", 0.0)),
                "can_always_eat": bool(food.get("can_always_eat", False)),
            }
        animation = consume.get("animation") if isinstance(consume, dict) else None
        edible = isinstance(food, dict) or animation in ("eat", "drink")
        if edible and (isinstance(consume, dict) or effects):
            ticks = consume.get("ticks") if isinstance(consume, dict) else None
            consumable = {
                "consume_seconds": round((ticks or 32) / 20.0, 3),
                "animation": animation
                or ("eat" if isinstance(food, dict) else "drink"),
            }
            if effects:
                consumable["on_consume_effects"] = [
                    {"type": "minecraft:apply_effects", "effects": effects}
                ]
            components["minecraft:consumable"] = consumable
        modifiers = []
        slot = value(entry, "equip_slot")
        if isinstance(slot, str):
            components["minecraft:equippable"] = {
                "slot": slot,
                "asset_id": "minecraft:iron",
            }
            armor = value(entry, "armor")
            if isinstance(armor, (int, float)) and not isinstance(armor, bool):
                modifiers.append(
                    {
                        "type": "minecraft:armor",
                        "id": "minecraft:base_armor",
                        "amount": float(armor),
                        "operation": "add_value",
                        "slot": slot,
                    }
                )
            toughness = value(entry, "armor_toughness")
            if isinstance(toughness, (int, float)) and toughness:
                modifiers.append(
                    {
                        "type": "minecraft:armor_toughness",
                        "id": "minecraft:base_armor_toughness",
                        "amount": float(toughness),
                        "operation": "add_value",
                        "slot": slot,
                    }
                )
        attack_damage = value(entry, "attack_damage")
        if isinstance(attack_damage, (int, float)) and not isinstance(
            attack_damage, bool
        ):
            modifiers.append(
                {
                    "type": "minecraft:attack_damage",
                    "id": "minecraft:base_attack_damage",
                    "amount": float(attack_damage),
                    "operation": "add_value",
                    "slot": "mainhand",
                }
            )
        attack_speed = value(entry, "attack_speed")
        if isinstance(attack_speed, (int, float)) and not isinstance(
            attack_speed, bool
        ):
            modifiers.append(
                {
                    "type": "minecraft:attack_speed",
                    "id": "minecraft:base_attack_speed",
                    "amount": float(attack_speed),
                    "operation": "add_value",
                    "slot": "mainhand",
                }
            )
        if modifiers:
            components["minecraft:attribute_modifiers"] = modifiers
        tool = value(entry, "tool")
        tool_tag = TOOL_RULES.get(tool)
        if tool_tag:
            speed = value(entry, "mining_speed")
            speed = float(speed) if isinstance(speed, (int, float)) else 1.0
            components["minecraft:tool"] = {
                "rules": [
                    {
                        "blocks": tool_tag,
                        "speed": max(1.0, speed),
                        "correct_for_drops": True,
                    }
                ],
                "default_mining_speed": 1.0,
                "damage_per_block": 1,
            }
        if components:
            obj["components"] = components
        rarity = value(entry, "rarity")
        if isinstance(rarity, str):
            obj["rarity"] = rarity
        crafting_remainder = value(entry, "crafting_remainder")
        if isinstance(crafting_remainder, str):
            obj["crafting_remainder"] = crafting_remainder
        block = value(entry, "block")
        if isinstance(block, str):
            obj["block"] = block
        if value(entry, "tool") is not None:
            g["tool_recorded"] += 1
        write(f"horizon/item/{ref_id}.json", obj)
        written.append((f"horizon/item/{ref_id}.json", namespace(ref_id)))
    gaps["items"] = g

    recipes = load("recipes.json")
    assert recipes["count"] == len(recipes["recipes"])
    g = Counter()
    used = set()
    for entry in recipes["recipes"]:
        args = entry.get("raw_args") or ""
        match = re.search(r"new\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(", args)
        source_name = match.group(1) if match else Path(entry["source"]).stem
        name = snake(source_name)
        if name in used:
            raise SystemExit(f"duplicate reference recipe id: {name}")
        used.add(name)
        for field in ("ingredients", "result", "kind"):
            if value(entry, field) is None:
                g[field + "_unrecovered"] += 1
        # Loader-valid custom recipe kind: the mod registers
        # srp_core:recovered_recipe and decodes the exact recovered facts.
        definition = entry.get("reference_definition") or {}
        recipe_json = {
            "type": "srp_core:recovered_recipe",
            "id": entry["id"],
            "source": entry["source"],
            "status": entry["status"],
            "facts": entry["recovered_facts"],
            "loader_kind": "srp_core:recovered_recipe",
            "gameplay_supported": False,
            "reference_kind": definition.get("reference_kind"),
            "registered_count": definition.get("registered_count"),
            "ingredients": definition.get("ingredients", []),
            "result": definition.get("results", []),
            "pattern": definition.get("shaped_pattern"),
            "unsupported_reason": entry.get(
                "unsupported_reason",
                "No loadable engine recipe kind; read-only passthrough.",
            ),
        }
        if "cook_time" in definition:
            recipe_json["cook_time"] = definition["cook_time"]
        write(f"recipe/{name}.json", recipe_json)
        written.append((f"recipe/{name}.json", "srp_core:" + name))
    gaps["recipes"] = g
    write(
        "staging/recipe/recovered-facts.json",
        {
            "source": "CFR 0.152 decompiled facts; no data JSON for these custom recipe classes",
            "recipes": [
                {
                    "id": e.get("id"),
                    "source": e.get("source"),
                    "status": e.get("status"),
                    "facts": e.get("recovered_facts", []),
                }
                for e in recipes["recipes"]
            ],
        },
    )

    loot = load("loot.json")
    assert loot["count"] == len(loot["tables"])
    g = Counter()
    for entry in loot["tables"]:
        name = snake(entry["java_class"])
        if value(entry, "pools") is None:
            g["pools_unrecovered"] += 1
        pools = (
            modern_loot(remap_namespace(entry.get("pools")))
            if entry.get("pools") is not None
            else []
        )
        write(
            f"loot_table/reference/{name}.json",
            {"type": "minecraft:entity", "pools": pools},
        )
        written.append((f"loot_table/reference/{name}.json", "srp_core:" + name))
    g["config_entries_not_emitted"] = loot["config_loot_entry_count"]
    gaps["loot"] = g
    write(
        "staging/loot/config-loot.json",
        {
            "source": "SRPConfigMobs.java String[] loot specs (recovered, not copied source)",
            "flag_meaning_source": "SRPEventHandlerBus.java:1931-1955",
            "entries": loot.get("config_loot_entries", []),
        },
    )
    # Map config loot entries into a real loot table (faithful semantics).
    cfg_entries = loot.get("config_loot_entries", [])
    independent = [e for e in cfg_entries if e.get("flag") != "false"]
    choose_one = [e for e in cfg_entries if e.get("flag") == "false"]
    cfg_pools = []
    for e in independent:
        item = e.get("item", "stone")
        chance = max(0.0, min(1.0, float(e.get("weight", 0)) / 100.0))
        count = int(e.get("count", 1))
        cfg_pools.append(
            {
                "name": f"srp_core:config_independent/{item}",
                "rolls": 1,
                "conditions": [
                    {"type": "minecraft:random_chance", "chance": round(chance, 6)}
                ],
                "entries": [
                    {
                        "type": "minecraft:item",
                        "name": "srp_core:" + item,
                        "modifier": [{"type": "minecraft:set_count", "count": count}],
                    }
                ],
            }
        )
    if choose_one:
        cfg_pools.append(
            {
                "name": "srp_core:config_choose_one",
                "rolls": 1,
                "conditions": [],
                "entries": [
                    {
                        "type": "minecraft:item",
                        "name": "srp_core:" + e.get("item", "stone"),
                        "weight": max(0.001, float(e.get("weight", 0))),
                        "modifier": [
                            {
                                "type": "minecraft:set_count",
                                "count": int(e.get("count", 1)),
                            }
                        ],
                    }
                    for e in choose_one
                ],
            }
        )
    write(
        "staging/loot/mob_loot_config.json",
        {
            "type": "minecraft:entity",
            "status": "superseded_by_per_entity_tables",
            "source": "SRPConfigMobs String[] loot spec (reference/spec/loot.json config_loot_entries)",
            "flag_meaning_source": "SRPEventHandlerBus.java:1931-1955",
            "note": "Superseded by tools/recover_entity_loot.py's per-entity tables; kept as staging evidence only.",
            "pools": cfg_pools,
        },
    )
    g["config_entries_mapped_to_table"] = len(cfg_entries)

    advs = load("advancements.json")
    assert advs["count"] == len(advs["advancements"])
    g = Counter()
    for entry in advs["advancements"]:
        ref_id = namespace(entry["id"])
        for field in ("trigger", "title", "description"):
            source = entry.get(field)
            if source is None or value(source, "value") is None:
                g[field + "_unrecovered"] += 1
        adv = {"criteria": remap_namespace(entry.get("criteria") or {})}
        for field in ("parent", "display", "requirements"):
            if entry.get(field) is not None:
                adv[field] = modern_item(remap_namespace(entry[field]))
        write(f"advancement/{ref_id.split(':', 1)[1]}.json", adv)
        written.append((f"advancement/{ref_id.split(':', 1)[1]}.json", ref_id))
    gaps["advancements"] = g

    structs = load("structures.json")
    assert structs["count"] == len(structs["structures"])
    for entry in structs["structures"]:
        ref_id = namespace(entry["id"])
        path = f"staging/structure/{entry['id']}.json"
        write(
            path,
            {
                "id": ref_id,
                "source_path": entry["source_path"],
                "bytes": entry["bytes"],
                "format": entry["format"],
                "size": (entry.get("size") or {}).get("value"),
                "palette": (entry.get("palette") or {}).get("value", []),
                "entities": (entry.get("entities") or {}).get("value", []),
                "blocks_count": entry.get("blocks_count"),
                "nbt_root_keys": entry.get("nbt_root_keys", []),
                "target_note": entry["target_note"],
                "status": "unsupported: 1.12.2 NBT requires conversion and a registered StructureType; staging only",
            },
        )
        written.append((path, ref_id))
    gaps["structures"] = Counter(
        {"nbt_conversion_required": len(structs["structures"])}
    )

    # Owned directories contain only spec-generated ids. Superseded files are
    # moved (never deleted) to staging/legacy so counts stay exact.
    moved: Counter = Counter()
    # Only directories that gen_content alone owns are swept. recipe/ and
    # advancement/ also hold files from recover_crafting_recipes.py and
    # recover_advancements.py, so nothing there is moved.
    owned = {
        "horizon/block": "blocks",
        "horizon/item": "items",
        "loot_table/reference": "loot",
    }
    generated = {rel for rel, _ in written}
    for rel_dir, label in owned.items():
        folder = DATA / rel_dir
        if not folder.is_dir():
            continue
        for path in sorted(folder.glob("*.json")):
            rel = rel_dir + "/" + path.name
            if rel in generated or path.name.startswith("spawn_"):
                continue
            target = DATA / "staging" / "legacy" / label / path.name
            target.parent.mkdir(parents=True, exist_ok=True)
            path.replace(target)

    moved = Counter(
        {
            label: len(list((DATA / "staging" / "legacy" / label).glob("*.json")))
            for label in owned.values()
        }
    )

    # validation: JSON parses, ids unique, counts match spec
    ids = [rid for _, rid in written]
    duplicates = sorted(k for k, n in Counter(ids).items() if n > 1)
    if duplicates:
        raise SystemExit("duplicate generated ids: " + ", ".join(duplicates))
    for rel, _ in written:
        json.loads((DATA / rel).read_text(encoding="utf-8"))

    counts = Counter(
        r.split("/")[0] if r.startswith(("horizon", "staging")) else r.split("/")[0]
        for r, _ in written
    )
    expected = {
        "blocks": blocks["block_count"],
        "items": items["item_count"],
        "recipes": recipes["count"],
        "loot": loot["count"],
        "advancements": advs["count"],
        "structures": structs["count"],
    }
    # count by directory segment rather than first segment
    by_dir = Counter()
    for rel, _ in written:
        parts = rel.split("/")
        if parts[0] == "horizon":
            by_dir[parts[1]] += 1
        elif parts[0] == "staging":
            by_dir["structure"] += 1
        elif parts[0] == "loot_table":
            # count reference loot tables against spec; config-mapped tables are extra
            if len(parts) > 1 and parts[1] == "reference":
                by_dir["loot_table"] += 1
            else:
                by_dir["loot_table_extra"] += 1
        else:
            by_dir[parts[0]] += 1
    actual = {
        "blocks": by_dir["block"],
        "items": by_dir["item"],
        "recipes": by_dir["recipe"],
        "loot": by_dir["loot_table"],
        "advancements": by_dir["advancement"],
        "structures": by_dir["structure"],
    }
    if any(actual[k] != expected[k] for k in expected):
        raise SystemExit(f"count mismatch: {actual} != {expected}")

    lines = [
        "# Rewrite gaps (generated by `tools/gen_content.py`)",
        "",
        "Source: `reference/spec/*.json` (SRP 1.10.9 / Forge 1.12.2; volatile `/tmp` fallback only).",
        "All ids come from reference ids, reference class names, or class names quoted in spec `raw_args`.",
        "`x-srp-source` is deliberately NOT emitted: `BlockProperties` is serde `deny_unknown_fields`,",
        "so an extra key would refuse the file. Unrecovered values are omitted; the engine keeps its default.",
        "",
        "| category | spec count | generated (live data) | staged | legacy moved | unsupported | notes |",
        "|---|---:|---:|---:|---:|---:|---|",
        f"| blocks | {expected['blocks']} | {actual['blocks']} | 0 | {moved['blocks']} | 0 | vanilla templates; recovered hardness/resistance/light/sounds/friction/random_ticks/requires_tool/shapes/state_light |",
        f"| items | {expected['items']} | {actual['items']} | 0 | {moved['items']} | 0 | vanilla templates; recovered stack/damage/components |",
        f"| recipes | {expected['recipes']} | {actual['recipes']} | 0 | {moved['recipes']} | 0 | Java-only classes; exact facts loaded via srp_core:recovered_recipe |",
        f"| loot | {expected['loot']} | {actual['loot']} | 0 | {moved['loot']} | {expected['loot']} + {loot['config_loot_entry_count']} config entries | reference 5 have no loot JSON (Java feature classes, empty pools kept as explicit markers); config entries land per entity in loot_table/entities via tools/recover_entity_loot.py |",
        f"| advancements | {expected['advancements']} | {actual['advancements']} | 0 | {moved['advancements']} | 0 | exact jar JSON parent/display/criteria recovered |",
        f"| structures | {expected['structures']} | 0 | {actual['structures']} | 0 | {expected['structures']} | 1.12.2 NBT needs conversion + registered StructureType |",
        "",
        "## Dropped / defaulted fields",
        "",
    ]
    for cat in ("blocks", "items", "recipes", "loot", "advancements", "structures"):
        c = gaps[cat]
        lines.append(
            f"- **{cat}**: "
            + (", ".join(f"{k}={v}" for k, v in sorted(c.items())) if c else "none")
            + "."
        )
    lines += [
        "",
        "## Staging",
        "",
        "`data/srp_core/staging/structure/*.json` is not a Horizon-loaded data path; it records each source",
        "NBT path, byte size and target note until conversion is implemented. No `.nbt` bytes are copied.",
        "`data/srp_core/staging/legacy/<category>/` holds superseded port files the generator moved aside",
        "(never deleted) so each owned directory contains only spec-generated ids.",
        "",
    ]
    (ROOT / "REWRITE-GAPS.md").write_text("\n".join(lines), encoding="utf-8")

    print("generated:")
    for k in expected:
        print(f"  {k}: {actual[k]} (expected {expected[k]})")
    print(f"  total files: {len(written)}")
    print("validation: json_parse=ok duplicate_ids=0 counts=ok")


if __name__ == "__main__":
    main()

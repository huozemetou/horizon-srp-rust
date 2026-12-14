#!/usr/bin/env python3
"""Recover SRP 1.10.9 1.12 crafting recipes into srp_core.

Only recipes whose every ingredient and result can be expressed exactly are
emitted: mod ids must exist in the port's item/block registry, vanilla ids must
be unchanged in 26.3 (or listed in VANILLA_RENAMES), and metadata variants
(`data` != 0 / wildcard) are skipped until their variant id is recovered.

Derived facts go to reference/spec/crafting-recipes.json; the loader JSONs go
to srp_core/data/srp_core/recipe/. The decompiled corpus stays outside the repo.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REF_RECIPES = ROOT / "reference/assets/recipes"
OUT = ROOT / "horizon-native-mods/srp_core/data/srp_core/recipe"
SPEC = ROOT / "reference/spec/crafting-recipes.json"
MOD = ROOT / "horizon-native-mods/srp_core/data/srp_core/horizon"

# 1.12 -> 26.3 vanilla renames. Ids needing a metadata split are in METADATA_ONLY.
VANILLA_RENAMES = {
    "minecraft:hardened_clay": "minecraft:terracotta",
}
# 1.12 metadata variants that map to a distinct modern item.
VANILLA_META = {
    ("minecraft:dye", 0): "minecraft:ink_sac",
    ("minecraft:dye", 1): "minecraft:red_dye",
    ("minecraft:dye", 2): "minecraft:green_dye",
    ("minecraft:dye", 3): "minecraft:brown_dye",
    ("minecraft:dye", 4): "minecraft:lapis_lazuli",
    ("minecraft:dye", 5): "minecraft:purple_dye",
    ("minecraft:dye", 6): "minecraft:cyan_dye",
    ("minecraft:dye", 7): "minecraft:light_gray_dye",
    ("minecraft:dye", 8): "minecraft:gray_dye",
    ("minecraft:dye", 9): "minecraft:pink_dye",
    ("minecraft:dye", 10): "minecraft:lime_dye",
    ("minecraft:dye", 11): "minecraft:yellow_dye",
    ("minecraft:dye", 12): "minecraft:light_blue_dye",
    ("minecraft:dye", 13): "minecraft:magenta_dye",
    ("minecraft:dye", 14): "minecraft:orange_dye",
    ("minecraft:dye", 15): "minecraft:bone_meal",
}
METADATA_ONLY = {
    "minecraft:dye",
    "minecraft:fish",
    "minecraft:wool",
    "minecraft:stained_glass",
    "minecraft:stained_glass_pane",
    "minecraft:stained_hardened_clay",
    "minecraft:sapling",
    "minecraft:planks",
    "minecraft:log",
    "minecraft:log2",
    "minecraft:stone",
    "minecraft:skull",
    "minecraft:record",
    "minecraft:coal",
    "minecraft:tallgrass",
    "minecraft:double_plant",
    "minecraft:monster_egg",
    "minecraft:stonebrick",
    "minecraft:sand",
    "minecraft:sandstone",
    "minecraft:carpet",
}


def usable_ids() -> set[str]:
    items = {p.stem for p in (MOD / "item").glob("*.json")}
    blocks = set()
    no_item = set()
    for p in (MOD / "block").glob("*.json"):
        d = json.loads(p.read_text(encoding="utf-8"))
        blocks.add(p.stem)
        if d.get("item") is False:
            no_item.add(p.stem)
    return items | (blocks - no_item)


def resolve(raw: str, data, usable: set[str]) -> str | None:
    if data not in (None, 0):
        return VANILLA_META.get((raw, data))
    if raw.startswith("srparasites:"):
        path = raw.split(":", 1)[1]
        return f"srp_core:{path}" if path in usable else None
    if raw.startswith("minecraft:"):
        if raw in METADATA_ONLY:
            return None
        return VANILLA_RENAMES.get(raw, raw)
    return None


def convert_ingredient(value, usable: set[str]) -> str | list[str] | None:
    if isinstance(value, str):
        return resolve(value, None, usable)
    if isinstance(value, list):
        out = []
        for v in value:
            got = convert_ingredient(v, usable)
            if got is None:
                return None
            out.extend(got if isinstance(got, list) else [got])
        return out
    if isinstance(value, dict):
        if "item" in value:
            return resolve(value["item"], value.get("data"), usable)
        return None  # ore dictionary / unknown ingredient
    return None


def convert_recipe(d: dict, usable: set[str]) -> dict | None:
    kind = str(d.get("type", ""))
    if kind.startswith("forge:"):
        kind = "minecraft:" + kind.split(":", 1)[1].replace("ore_", "crafting_")
    if kind not in ("minecraft:crafting_shaped", "minecraft:crafting_shapeless"):
        return None
    out: dict = {"type": kind}
    if "group" in d:
        out["group"] = d["group"]
    if kind == "minecraft:crafting_shaped":
        key = {}
        for symbol, ing in (d.get("key") or {}).items():
            got = convert_ingredient(ing, usable)
            if got is None:
                return None
            key[symbol] = got
        out["pattern"] = d.get("pattern")
        out["key"] = key
    else:
        ings = []
        for ing in d.get("ingredients") or []:
            got = convert_ingredient(ing, usable)
            if got is None:
                return None
            ings.append(got)
        out["ingredients"] = ings
    result = d.get("result") or {}
    item = result.get("item")
    if not isinstance(item, str):
        return None
    got = resolve(item, result.get("data"), usable)
    if got is None:
        return None
    out["result"] = {"id": got, "count": int(result.get("count", 1))}
    return out


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()
    usable = usable_ids()
    existing = {p.name for p in OUT.glob("*.json")}

    landed: dict[str, dict] = {}
    skipped: list[dict] = []
    # Existing recipe files this tool did not generate (the 11 recovered Java
    # recipes) must never be overwritten by a same-named jar recipe.
    generated_before = set()
    if SPEC.is_file():
        generated_before = set(json.loads(SPEC.read_text())["landed"])
    occupied = existing - {n + ".json" for n in generated_before}
    for f in sorted(REF_RECIPES.glob("*.json")):
        name = f.stem
        d = json.loads(f.read_text(encoding="utf-8"))
        if name + ".json" in occupied:
            skipped.append(
                {
                    "recipe": name,
                    "type": d.get("type"),
                    "reason": "name already used by a port recipe",
                }
            )
            continue
        converted = convert_recipe(d, usable)
        if converted is None:
            skipped.append(
                {
                    "recipe": name,
                    "type": d.get("type"),
                    "reason": "unresolvable ingredient/result/metadata/ore",
                }
            )
            continue
        landed[name] = converted

    spec = {
        "schema": 1,
        "reference": "SRParasites 1.10.9 (Forge 1.12.2) assets/srparasites/recipes",
        "generator": "tools/recover_crafting_recipes.py",
        "reference_count": len(list(REF_RECIPES.glob("*.json"))),
        "landed_count": len(landed),
        "skipped_count": len(skipped),
        "landed": sorted(landed),
        "skipped": sorted(skipped, key=lambda s: s["recipe"]),
    }
    spec_text = json.dumps(spec, indent=2, sort_keys=True) + "\n"

    outputs: dict[Path, str] = {SPEC: spec_text}
    for name, recipe in landed.items():
        outputs[OUT / f"{name}.json"] = (
            json.dumps(recipe, indent=2, sort_keys=True) + "\n"
        )

    if args.check:
        stale = [
            str(p)
            for p, text in outputs.items()
            if not p.is_file() or p.read_text() != text
        ]
        if stale:
            sys.exit("stale crafting recipes: " + ", ".join(stale[:10]))
        print(f"crafting recipes CHECK PASS: {len(landed)} landed")
        return
    for p, text in outputs.items():
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
    print(f"crafting recipes: {len(landed)} landed, {len(skipped)} skipped")


if __name__ == "__main__":
    main()

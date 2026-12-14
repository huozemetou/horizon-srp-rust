#!/usr/bin/env python3
"""Recover SRP 1.10.9 per-entity loot tables into srp_core.

Reference semantics (SRPEventHandlerBus.setLoot -> loot(event, String[] drop)):

    for each "item;chance;quantity;always" row:
      always=true  -> roll 0..99; if roll < chance drop 1+rand(quantity) copies
      always=false -> collect rows; pick ONE uniformly; roll 0..99;
                      if roll < chance drop 1+rand(quantity) copies

The reference runs this on every parasite death (before vanilla loot) when
doMobLoot is on and the mob does not carry DEBAR / COTH-immunity NBT. The engine
already gates entity loot tables on doMobLoot; DEBAR and the COTH-immunity NBT
have no mod-facing key in Horizon and stay documented exceptions.

Inputs are the durable jar's decompiled corpus (kept outside the repo for the
clean-room policy). Run with SRP_DECOMPILED or --corpus to point at it.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = ROOT / "reference/spec/entity-loot.json"
OUT_JSONS = ROOT / "horizon-native-mods/srp_core/data/srp_core/loot_table/entities"
ITEM_DIR = ROOT / "horizon-native-mods/srp_core/data/srp_core/horizon/item"

DEFAULT_CORPUS = (
    Path.home() / ".cache/srp-ref/decompiled/com/dhanantry/scapeandrunparasites"
)


def corpus_root(arg: str | None) -> Path:
    root = Path(arg or os.environ.get("SRP_DECOMPILED") or DEFAULT_CORPUS)
    if not (root / "init/SRPEntities.java").is_file():
        sys.exit(f"corpus not found at {root}; pass --corpus or set SRP_DECOMPILED")
    return root


def parse_entities(root: Path) -> tuple[dict[str, str], dict[str, int]]:
    """class simple name -> registered entity path, and class -> parasite id."""
    text = (root / "init/SRPEntities.java").read_text(errors="replace")
    registered: dict[str, str] = {}
    for m in re.finditer(
        r'CreateEntity(?:Mob|Projectile|NoEgg)\("([^"]+)",\s*(\w+)\.class', text
    ):
        name, cls = m.group(1), m.group(2)
        if cls in registered and registered[cls] != name:
            raise SystemExit(
                f"ambiguous registration for {cls}: {registered[cls]} vs {name}"
            )
        registered[cls] = name
    ids: dict[str, int] = {}
    for f in (root / "entity").rglob("*.java"):
        m = re.search(
            r"public int getParasiteIDRegister\(\)\s*\{\s*return\s+(-?\d+);",
            f.read_text(errors="replace"),
        )
        if m:
            ids[f.stem] = int(m.group(1))
    return registered, ids


def parent_of(root: Path, cls: str) -> str | None:
    for f in (root / "entity").rglob(cls + ".java"):
        m = re.search(
            r"class\s+" + re.escape(cls) + r"\s+extends\s+(\w+)",
            f.read_text(errors="replace"),
        )
        return m.group(1) if m else None
    return None


def resolve_id(root: Path, cls: str, ids: dict[str, int], depth: int = 0) -> int | None:
    if cls in ids:
        return ids[cls]
    if depth > 10:
        return None
    p = parent_of(root, cls)
    return resolve_id(root, p, ids, depth + 1) if p else None


def parse_switch(root: Path) -> dict[int, str]:
    bus = (root / "util/handlers/SRPEventHandlerBus.java").read_text(errors="replace")
    start = bus.index("public void setLoot")
    end = bus.index("private void loot(LivingDropsEvent")
    return {
        int(m.group(1)): m.group(2)
        for m in re.finditer(
            r"case\s+(\d+):\s*\{\s*this\.loot\(event,\s*SRPConfigMobs\.([A-Za-z0-9_]+)\);",
            bus[start:end],
        )
    }


def parse_config_arrays(root: Path) -> dict[str, list[str]]:
    cfg = (root / "util/config/SRPConfigMobs.java").read_text(errors="replace")
    arrays: dict[str, list[str]] = {}
    for m in re.finditer(
        r"public static String\[\]\s+(\w+)\s*=\s*new String\[\]\s*\{([^}]*)\}", cfg
    ):
        arrays[m.group(1)] = re.findall(r'"([^"]*)"', m.group(2))
    for m in re.finditer(
        r"public static String\[\]\s+(\w+)\s*=\s*new String\[0\];", cfg
    ):
        arrays.setdefault(m.group(1), [])
    return arrays


def table_json(entity: str, entries: list[dict]) -> tuple[dict, dict[str, dict]]:
    """Main table + nested tables for the reference's uniform-then-chance group."""
    pools = []
    nested: dict[str, dict] = {}
    for e in entries:
        if not e["always"]:
            continue
        pools.append(
            {
                "rolls": 1,
                "condition": {
                    "type": "minecraft:random_chance",
                    "chance": e["chance"] / 100.0,
                },
                "entries": [
                    {
                        "type": "minecraft:item",
                        "name": e["item"],
                        "modifier": [
                            {
                                "type": "minecraft:set_count",
                                "count": {"min": 1, "max": e["quantity"]},
                            }
                        ],
                    }
                ],
            }
        )
    falses = [e for e in entries if not e["always"]]
    if falses:
        entries_out = []
        for i, e in enumerate(falses):
            sub = f"{entity}_alt{i}"
            entries_out.append(
                {
                    "type": "minecraft:loot_table",
                    "value": f"srp_core:entities/{sub}",
                    "weight": 1,
                }
            )
            nested[sub] = {
                "pools": [
                    {
                        "rolls": 1,
                        "condition": {
                            "type": "minecraft:random_chance",
                            "chance": e["chance"] / 100.0,
                        },
                        "entries": [
                            {
                                "type": "minecraft:item",
                                "name": e["item"],
                                "modifier": [
                                    {
                                        "type": "minecraft:set_count",
                                        "count": {"min": 1, "max": e["quantity"]},
                                    }
                                ],
                            }
                        ],
                    }
                ]
            }
        pools.append({"rolls": 1, "entries": entries_out})
    return {"type": "minecraft:entity", "pools": pools}, nested


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--corpus")
    ap.add_argument(
        "--check", action="store_true", help="fail if generated files are stale"
    )
    args = ap.parse_args()
    root = corpus_root(args.corpus)

    registered, ids = parse_entities(root)
    switch = parse_switch(root)
    arrays = parse_config_arrays(root)
    known_items = {p.stem for p in ITEM_DIR.glob("*.json")}

    rows: dict[str, dict] = {}
    exceptions: list[dict] = []
    for pid, arr in sorted(switch.items()):
        cls = next(
            (c for c, _ in registered.items() if resolve_id(root, c, ids) == pid), None
        )
        if cls is None:
            exceptions.append(
                {
                    "id_register": pid,
                    "config_array": arr,
                    "reason": "no registered class",
                }
            )
            continue
        entity = registered[cls]
        entries = []
        for raw in arrays.get(arr, []):
            parts = raw.split(";")
            if len(parts) != 4:
                exceptions.append(
                    {"entity": entity, "raw": raw, "reason": "not a four-field row"}
                )
                continue
            item, chance, quantity, always = (
                parts[0],
                int(parts[1]),
                int(parts[2]),
                parts[3].lower() == "true",
            )
            ns, _, path = item.partition(":")
            if ns == "srparasites":
                if path not in known_items:
                    exceptions.append(
                        {
                            "entity": entity,
                            "raw": raw,
                            "reason": f"item {path} is not declared by srp_core",
                        }
                    )
                    continue
                item = f"srp_core:{path}"
            elif ns == "srpmeshi":
                exceptions.append(
                    {
                        "entity": entity,
                        "raw": raw,
                        "reason": "item belongs to another mod (srpmeshi)",
                    }
                )
                continue
            entries.append(
                {"item": item, "chance": chance, "quantity": quantity, "always": always}
            )
        if entries:
            rows[entity] = {
                "config_array": arr,
                "id_register": pid,
                "class": f"com.dhanantry.scapeandrunparasites.entity.{cls}",
                "source": "SRPEventHandlerBus.setLoot switch; SRPConfigMobs." + arr,
                "entries": entries,
            }

    tables: dict[str, dict] = {}
    nested_tables: dict[str, dict] = {}
    for entity, row in sorted(rows.items()):
        tables[entity], nested = table_json(entity, row["entries"])
        nested_tables.update(nested)

    spec = {
        "schema": 1,
        "reference": "SRParasites 1.10.9 (Forge 1.12.2)",
        "generator": "tools/recover_entity_loot.py",
        "semantics": {
            "always_true": "independent roll per row: rand(100) < chance, then 1+rand(quantity) drops",
            "always_false": "one row chosen uniformly among all false rows, then rand(100) < chance and 1+rand(quantity) drops",
            "runtime_gates_not_reproduced": ["DEBAR effect", "COTH immunity NBT"],
        },
        "entity_count": len(rows),
        "table_count": len(tables) + len(nested_tables),
        "exception_count": len(exceptions),
        "entities": dict(sorted(rows.items())),
        "exceptions": sorted(
            exceptions, key=lambda e: (e.get("entity", ""), e.get("raw", ""))
        ),
    }
    spec_text = json.dumps(spec, indent=2, sort_keys=True) + "\n"

    outputs: dict[Path, str] = {SPEC: spec_text}
    for entity, table in tables.items():
        outputs[OUT_JSONS / f"{entity}.json"] = (
            json.dumps(table, indent=2, sort_keys=True) + "\n"
        )
    for entity, table in nested_tables.items():
        outputs[OUT_JSONS / f"{entity}.json"] = (
            json.dumps(table, indent=2, sort_keys=True) + "\n"
        )

    if args.check:
        stale = [
            str(p)
            for p, text in outputs.items()
            if not p.is_file() or p.read_text() != text
        ]
        if stale:
            sys.exit("stale generated loot files: " + ", ".join(stale))
        print(
            f"entity loot CHECK PASS: {len(rows)} entities, {len(tables) + len(nested_tables)} tables, {len(exceptions)} exceptions"
        )
        return

    OUT_JSONS.mkdir(parents=True, exist_ok=True)
    for p, text in outputs.items():
        p.write_text(text)
    print(
        f"entity loot: {len(rows)} entities, {len(tables) + len(nested_tables)} tables, {len(exceptions)} exceptions"
    )


if __name__ == "__main__":
    main()

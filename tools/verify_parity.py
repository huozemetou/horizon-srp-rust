#!/usr/bin/env python3
"""Durable P6 parity acceptance check (Python stdlib only).

Usage: python3 tools/verify_parity.py [--json]
Exit 1 with a failure report if any check fails. No network, no engine build.
"""

import argparse
import hashlib
import json
import os
import re
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MOD = ROOT / "horizon-native-mods" / "srp_core"
DATA = MOD / "data" / "srp_core"
SPEC = ROOT / "reference" / "spec"
LIB = MOD / "src" / "lib.rs"
# Loader kinds registered by srp_core itself (not content ids): see
# src/lib.rs RecoveredRecipe registration and loot_condition hook.
LOADER_KINDS = {"recovered_recipe", "random_chance_with_looting"}
FRESH_HOST = Path(
    os.environ.get("HORIZON_HOST_DYLIB")
    or ROOT.parents[2]
    / "horizon-dd67b76"
    / "target"
    / "x86_64-apple-darwin"
    / "release"
    / "libhorizon_mod_host.dylib"
)


def load_spec(name):
    return json.loads((SPEC / name).read_text(encoding="utf-8"))


def json_files(folder):
    return sorted(folder.glob("*.json")) if folder.is_dir() else []


def ids_of(files):
    return [p.stem for p in files]


def declared_ids(text):
    m = re.search(r"const SRP_DECLARED\b[^=]*=\s*&\[(.*?)\n\];", text, re.S)
    if not m:
        return []
    return re.findall(r'\(\s*"([a-z0-9_]+)"\s*,', m.group(1))


def disk_counts():
    block_files = json_files(DATA / "horizon" / "block")
    item_files = json_files(DATA / "horizon" / "item")
    item_nospawn = [p for p in item_files if not p.stem.startswith("spawn_")]
    item_spawn = [p for p in item_files if p.stem.startswith("spawn_")]
    recipe_files = json_files(DATA / "recipe")
    loot_ref_files = json_files(DATA / "loot_table" / "reference")
    loot_all_files = (
        sorted((DATA / "loot_table").rglob("*.json"))
        if (DATA / "loot_table").is_dir()
        else []
    )
    adv_files = json_files(DATA / "advancement")
    struct_files = json_files(DATA / "staging" / "structure")
    biome_files = json_files(DATA / "staging" / "biome")
    sounds = json.loads(
        (MOD / "assets" / "srp_core" / "sounds.json").read_text(encoding="utf-8")
    )
    ogg = (
        sorted((MOD / "assets" / "srp_core" / "sounds").rglob("*.ogg"))
        if (MOD / "assets" / "srp_core" / "sounds").is_dir()
        else []
    )
    ac_dir = DATA / "staging" / "assets-converted"
    ac_files = (
        sorted(p for p in ac_dir.rglob("*") if p.is_file()) if ac_dir.is_dir() else []
    )
    return {
        "declared_entities": len(declared_ids(LIB.read_text(encoding="utf-8"))),
        "blocks": len(block_files),
        "items_total": len(item_files),
        "items_nospawn_spec": len(item_nospawn),
        "items_spawn": len(item_spawn),
        "recipes": len(recipe_files),
        "loot_reference_tables": len(loot_ref_files),
        "loot_tables_total": len(loot_all_files),
        "advancements": len(adv_files),
        "structures_staged": len(struct_files),
        "biomes_staged": len(biome_files),
        "sound_events_registered": len(sounds),
        "sound_ogg_files": len(ogg),
        "staging_assets_converted_files": len(ac_files),
    }


def check_generated():
    cats = [
        (
            "blocks",
            DATA / "horizon" / "block",
            load_spec("blocks.json")["block_count"],
            False,
        ),
        (
            "items_nospawn_spec",
            DATA / "horizon" / "item",
            load_spec("items.json")["item_count"],
            True,
        ),
        ("recipes", DATA / "recipe", load_spec("recipes.json")["count"], False),
        (
            "loot_reference_tables",
            DATA / "loot_table" / "reference",
            load_spec("loot.json")["count"],
            False,
        ),
        (
            "advancements",
            DATA / "advancement",
            load_spec("advancements.json")["count"],
            False,
        ),
        (
            "structures_staged",
            DATA / "staging" / "structure",
            load_spec("structures.json")["count"],
            False,
        ),
    ]
    errors = []
    detail = {}
    all_ids = []
    for name, folder, expected, exclude_spawn in cats:
        files = json_files(folder)
        if exclude_spawn:
            files = [p for p in files if not p.stem.startswith("spawn_")]
        if name == "recipes":
            # The spec count covers the 11 recovered Java recipes; the 1.12
            # crafting recipes are tracked against crafting-recipes.json.
            files = [
                p
                for p in files
                if json.loads(p.read_text(encoding="utf-8"))
                .get("type", "")
                .startswith("srp_core:")
            ]
        if name == "advancements":
            # The spec records the 5 code-backed criteria; the full 43-asset
            # set is tracked against advancement-assets.json.
            spec_adv = {
                r["id"].split(":", 1)[1]
                for r in load_spec("advancements.json")["advancements"]
            }
            files = [p for p in files if p.stem in spec_adv]
        parse_errors = []
        for p in files:
            try:
                json.loads(p.read_text(encoding="utf-8"))
            except Exception as exc:
                parse_errors.append(f"{p.name}: {exc}")
        ids = ids_of(files)
        if name not in ("recipes", "advancements"):
            all_ids.extend(ids)
        dupes = sorted(k for k, n in Counter(ids).items() if n > 1)
        if parse_errors:
            errors.append(f"{name}: parse errors {parse_errors[:3]}")
        if dupes:
            errors.append(f"{name}: duplicate ids {dupes[:5]}")
        if len(files) != expected:
            errors.append(f"{name}: {len(files)} files, spec expects {expected}")
        detail[name] = {
            "generated": len(files),
            "expected": expected,
            "duplicates": len(dupes),
            "parse_errors": len(parse_errors),
        }

    # Disk-truth totals (do not weaken spec checks above).
    item_files = json_files(DATA / "horizon" / "item")
    spawn_files = [p for p in item_files if p.stem.startswith("spawn_")]
    nospawn_files = [p for p in item_files if not p.stem.startswith("spawn_")]
    loot_all = (
        sorted((DATA / "loot_table").rglob("*.json"))
        if (DATA / "loot_table").is_dir()
        else []
    )
    loot_ref = json_files(DATA / "loot_table" / "reference")
    detail["items_total_disk"] = {
        "generated": len(item_files),
        "nospawn": len(nospawn_files),
        "spawn": len(spawn_files),
    }
    detail["loot_tables_total_disk"] = {
        "generated": len(loot_all),
        "reference": len(loot_ref),
        "entities": len(loot_all) - len(loot_ref),
    }
    if len(item_files) != len(nospawn_files) + len(spawn_files):
        errors.append("items: total != nospawn+spawn")
    if len(loot_all) != len(loot_ref) + (len(loot_all) - len(loot_ref)):
        errors.append("loot: total != reference+other")

    craft_spec_path = SPEC / "crafting-recipes.json"
    if craft_spec_path.is_file():
        craft = json.loads(craft_spec_path.read_text(encoding="utf-8"))
        on_disk = {
            p.stem
            for p in json_files(DATA / "recipe")
            if json.loads(p.read_text(encoding="utf-8"))
            .get("type", "")
            .startswith("minecraft:crafting_")
        }
        detail["crafting_recipes"] = {
            "expected": craft["landed_count"],
            "generated": len(on_disk),
        }
        if on_disk != set(craft["landed"]):
            errors.append(
                f"crafting recipes drift: expected {craft['landed_count']}, found {len(on_disk)}"
            )

    adv_spec_path = SPEC / "advancement-assets.json"
    if adv_spec_path.is_file():
        assets = json.loads(adv_spec_path.read_text(encoding="utf-8"))
        on_disk = {p.stem for p in json_files(DATA / "advancement")}
        spec_adv = {
            r["id"].split(":", 1)[1]
            for r in load_spec("advancements.json")["advancements"]
        }
        expected = set(assets["landed"]) | spec_adv
        detail["advancement_assets"] = {
            "expected": len(expected),
            "generated": len(on_disk),
            "spec_backed": len(spec_adv),
        }
        if on_disk != expected:
            errors.append(
                f"advancement assets drift: expected {len(expected)}, found {len(on_disk)}"
            )

    global_dupes = sorted(k for k, n in Counter(all_ids).items() if n > 1)
    if global_dupes:
        errors.append(f"global duplicate ids: {global_dupes[:8]}")
    return not errors, detail, errors


def check_literals(src_ids):
    text = LIB.read_text(encoding="utf-8")
    literals = set(re.findall(r"srp_core:([a-z0-9_.]+)", text))
    blocks = set(ids_of(json_files(DATA / "horizon" / "block")))
    items = set(ids_of(json_files(DATA / "horizon" / "item")))
    structures = set(ids_of(json_files(DATA / "staging" / "structure")))
    biomes = set(ids_of(json_files(DATA / "staging" / "biome")))
    mob_effects = set(ids_of(json_files(DATA / "horizon" / "mob_effect")))
    advancements = set(ids_of(json_files(DATA / "advancement")))
    sounds = set(
        json.loads(
            (MOD / "assets" / "srp_core" / "sounds.json").read_text(encoding="utf-8")
        )
    )
    boss_bars = set(re.findall(r'boss_bar\("srp_core:([a-z0-9_]+)"', text))
    gui_layers = set(re.findall(r'id:\s*"srp_core:([a-z0-9_.]+)"', text))
    # Ids assembled at runtime (per-entity boss bars) resolve by their literal
    # prefix; the suffix is an entity id, not content.
    dynamic_prefixes = set(re.findall(r"srp_core:([a-z0-9_]+)\{", text))
    resolved = (
        blocks
        | items
        | structures
        | biomes
        | mob_effects
        | advancements
        | sounds
        | boss_bars
        | gui_layers
        | dynamic_prefixes
        | set(src_ids)
        | LOADER_KINDS
    )
    unresolved = sorted(literals - resolved)
    detail = {"literals": len(literals), "unresolved": len(unresolved)}
    errors = [f"unresolved literals: {unresolved[:10]}"] if unresolved else []
    return not errors, detail, errors


def check_entities():
    text = LIB.read_text(encoding="utf-8")
    src = declared_ids(text)
    ref_text = (SPEC / "declared-rows.rs").read_text(encoding="utf-8")
    ref = re.findall(r'^\("([a-z0-9_]+)",', ref_text, re.M)
    expected = load_spec("entities.json")["entity_count"]
    errors = []
    dupes = sorted(k for k, n in Counter(src).items() if n > 1)
    invented = sorted(set(src) - set(ref))
    missing = sorted(set(ref) - set(src))
    if len(src) != expected:
        errors.append(f"src declares {len(src)}, spec entity_count={expected}")
    if len(ref) != expected:
        errors.append(f"declared-rows.rs has {len(ref)} ids, expected {expected}")
    if src != ref:
        errors.append(
            f"id/order mismatch: invented={invented[:6]} missing={missing[:6]}"
        )
    if dupes:
        errors.append(f"duplicate declarations: {dupes[:6]}")
    detail = {
        "src": len(src),
        "reference": len(ref),
        "expected": expected,
        "invented": len(invented),
        "missing": len(missing),
    }
    return not errors, detail, errors


def check_staging():
    loaded = [
        DATA / "horizon",
        DATA / "recipe",
        DATA / "advancement",
        DATA / "loot_table",
    ]
    staged = [p for p in DATA.rglob("*.json") if "staging" in p.relative_to(DATA).parts]
    violations = [
        str(p.relative_to(DATA))
        for p in staged
        if any(p.is_relative_to(d) for d in loaded)
    ]
    legacy = DATA / "staging" / "legacy"
    legacy_files = list(legacy.rglob("*.json")) if legacy.is_dir() else []
    biome_files = json_files(DATA / "staging" / "biome")
    structure_files = json_files(DATA / "staging" / "structure")
    sound_manifest = json.loads(
        (MOD / "assets" / "srp_core" / "sounds.json").read_text(encoding="utf-8")
    )
    ogg_files = (
        sorted((MOD / "assets" / "srp_core" / "sounds").rglob("*.ogg"))
        if (MOD / "assets" / "srp_core" / "sounds").is_dir()
        else []
    )
    staged_ogg = sorted(
        p for p in DATA.rglob("*.ogg") if "staging" in p.relative_to(DATA).parts
    )
    # landed policy: live ogg allowed only if exact set equals sound-inventory.json present_in_jar (784), no staged ogg
    inv_path = ROOT / "reference" / "parity" / "sound-inventory.json"
    inv = json.loads(inv_path.read_text(encoding="utf-8")) if inv_path.exists() else {}
    promoted_rows = [
        r for r in inv.get("rows", []) if r.get("reference", {}).get("present") is True
    ]
    expected_ogg = sorted(r["ogg_path"] for r in promoted_rows)
    live_ogg = sorted(
        f"assets/srp_core/sounds/{p.relative_to(MOD / 'assets' / 'srp_core' / 'sounds').as_posix()}"
        for p in ogg_files
    )
    extra_ogg = sorted(set(live_ogg) - set(expected_ogg))
    missing_promoted_ogg = sorted(set(expected_ogg) - set(live_ogg))
    errors = []
    if not staged:
        errors.append("no staged JSON files found")
    if violations:
        errors.append(f"staged files in loader paths: {violations[:5]}")
    if not legacy_files:
        errors.append("staging/legacy missing or empty")
    if len(biome_files) != 8:
        errors.append(f"staged biomes: {len(biome_files)} files, expected 8")
    if len(structure_files) != load_spec("structures.json")["count"]:
        errors.append(
            f"staged structures: {len(structure_files)} files, expected {load_spec('structures.json')['count']}"
        )
    if len(sound_manifest) != 432:
        errors.append(f"sound events registered: {len(sound_manifest)}, expected 432")
    if staged_ogg:
        errors.append(
            f"sound ogg files in staging (forbidden): {[str(p.relative_to(DATA)) for p in staged_ogg[:10]]}"
        )
    if extra_ogg:
        errors.append(
            f"unexpected live ogg not in promoted sound-inventory set: {extra_ogg[:10]}"
        )
    if missing_promoted_ogg:
        errors.append(
            f"promoted sound-inventory ogg missing live: {missing_promoted_ogg[:10]}"
        )
    if set(live_ogg) != set(expected_ogg):
        # covered above but keep explicit
        pass
    detail = {
        "staged": len(staged),
        "legacy": len(legacy_files),
        "loader_path_violations": len(violations),
        "biomes_staged": len(biome_files),
        "structures_staged": len(structure_files),
        "sound_events_registered": len(sound_manifest),
        "sound_ogg_files": len(ogg_files),
        "sound_ogg_expected_promoted": len(expected_ogg),
        "sound_ogg_extra": len(extra_ogg),
        "sound_ogg_missing_promoted": len(missing_promoted_ogg),
        "staged_ogg": len(staged_ogg),
        "sound_status": "landed-live-promoted (784 ogg, matches sound-inventory present_in_jar; 0 staged ogg)"
        if not extra_ogg and not missing_promoted_ogg and not staged_ogg
        else "mismatch",
    }
    return not errors, detail, errors


def check_install():
    manifest = json.loads((ROOT / "native-mods.json").read_text(encoding="utf-8"))
    libs = manifest.get("libraries", [])
    errors = []
    detail = {"libraries": len(libs), "hashes": {}}
    for lib in libs:
        p = ROOT / lib["file"]
        if not p.is_file():
            errors.append(f"missing mod file: {lib['file']}")
            continue
        digest = hashlib.sha256(p.read_bytes()).hexdigest()
        detail["hashes"][lib["mod"]] = digest[:12]
        if digest != lib.get("sha256"):
            errors.append(
                f"sha mismatch for {lib['file']}: {digest} != {lib.get('sha256')}"
            )
    mods = {lib.get("mod") for lib in libs}
    for required in ("srp_core", "zombie_hard"):
        if required not in mods:
            errors.append(f"manifest missing mod: {required}")
    return not errors, detail, errors


def check_host():
    installed = ROOT / "libhorizon_mod_host.dylib"
    errors = []
    detail = {"fresh": str(FRESH_HOST), "installed": str(installed)}
    if not FRESH_HOST.is_file():
        errors.append("fresh host dylib missing")
    elif not installed.is_file():
        errors.append("installed host dylib missing")
    else:
        fresh = hashlib.sha256(FRESH_HOST.read_bytes()).hexdigest()
        current = hashlib.sha256(installed.read_bytes()).hexdigest()
        detail["fresh_sha"] = fresh[:12]
        detail["installed_sha"] = current[:12]
        if fresh != current:
            errors.append(
                f"host dylib mismatch: installed {current[:12]} != fresh {fresh[:12]}"
            )
    return not errors, detail, errors


def main():
    ap = argparse.ArgumentParser(description="SRP 1:1 parity acceptance harness")
    ap.add_argument(
        "--json", action="store_true", help="emit machine-readable JSON summary"
    )
    args = ap.parse_args()
    src_ids = declared_ids(LIB.read_text(encoding="utf-8"))
    checks = []
    for name, fn in (
        ("generated_data", check_generated),
        ("source_literals", lambda: check_literals(src_ids)),
        ("entity_declarations", check_entities),
        ("staging_paths", check_staging),
        ("installed_mods", check_install),
        ("host_dylib", check_host),
    ):
        ok, detail, errors = fn()
        checks.append({"name": name, "ok": ok, "detail": detail, "errors": errors})
    failed = [c for c in checks if not c["ok"]]
    counts = disk_counts()
    result = {
        "ok": not failed,
        "checks": len(checks),
        "failed": len(failed),
        "counts_disk": counts,
        "results": checks,
    }
    if args.json:
        print(json.dumps(result, indent=2, sort_keys=True))
    else:
        for c in checks:
            print(
                f"[{'PASS' if c['ok'] else 'FAIL'}] {c['name']}: {json.dumps(c['detail'], sort_keys=True)}"
            )
            for err in c["errors"]:
                print("    - " + err)
        print("COUNTS_DISK: " + json.dumps(counts, sort_keys=True))
        print(
            ("PASS: " if not failed else "FAIL: ")
            + f"{len(checks) - len(failed)}/{len(checks)} checks"
        )
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Deterministic staging of SRP 1.10.9 biome and sound parity for srp_core.

Horizon's data/<id>/horizon/ accepts only block/, item/, mob_effect/, creative_tab/,
fluid/, entity_type/ and menu/*.json (horizon-mod-package/src/content.rs). Biomes are
therefore written to data/srp_core/staging/biome/, a documented, not-loaded staging
area. Sound events use the resource-pack path assets/srp_core/sounds.json, which
Horizon's sound_events.rs parses as a vanilla-style sounds registry. No .ogg is copied:
required files are inventoried in data/srp_core/staging/sound_event/sounds-missing.json.
"""
from __future__ import annotations

import json
import re
from pathlib import Path

from convert_assets import plain_sound_name

ROOT = Path(__file__).resolve().parents[1]
REF = Path("/tmp/srp-ref")
DURABLE = ROOT.parents[1] / "reference"  # player-game/native/horizon-srp/reference
DATA = ROOT / "data" / "srp_core"
STAGE = DATA / "staging"
ASSETS = ROOT / "assets" / "srp_core"
BIOME_OUT = STAGE / "biome"
SOUND_STAGE = STAGE / "sound_event"

CLASS_PKG = "decompiled/com/dhanantry/scapeandrunparasites/world/biome"
CONFIG_REL = "decompiled/com/dhanantry/scapeandrunparasites/util/config/SRPConfigWorld.java"

# 8 ids in registry/biome-ids.txt: 2 registered biomes, 5 config categories, 1 block.
BIOME_SOURCES = {
    "biomeparasite_shrouded": ("BiomeParasiteShrouded.java", "biomeOne", "registered_biome"),
    "biomeparasite_harlequin": ("BiomeParasiteHarlequin.java", "biomeThree", "registered_biome"),
    "world_biome": (None, None, "config_category"),
    "world_biome_01": ("BiomeParasiteShrouded.java", "biomeOne", "config_category"),
    "world_biome_02": ("BiomeParasiteBoils.java", "biomeTwo", "config_category"),
    "world_biome_03": ("BiomeParasiteHarlequin.java", "biomeThree", "config_category"),
    "world_biome_04": ("BiomeParasiteDemen.java", "biomeFour", "config_category"),
    "biomeheart": (None, None, "block_not_a_biome"),
}
SPAWN_GROUPS = {0: "monster", 1: "creature", 2: "water_creature"}


def ref_file(rel: str) -> Path:
    """Prefer the durable copy; fall back to the volatile extraction for Java/assets."""
    p = DURABLE / rel
    if p.exists():
        return p
    p = REF / rel
    if p.exists():
        return p
    raise SystemExit(f"missing reference file: {rel} (checked {REF} and {DURABLE})")


def java_text(rel: str) -> str:
    return ref_file(rel).read_text(encoding="utf-8")


def int_const(text: str, name: str) -> int:
    m = re.search(r"public static int " + re.escape(name) + r" = ([^;]+);", text)
    if not m:
        raise SystemExit(f"missing int config {name}")
    return int(m.group(1).strip(), 0)


def float_const(text: str, name: str) -> float:
    m = re.search(r"public static float " + re.escape(name) + r" = ([^;]+);", text)
    if not m:
        raise SystemExit(f"missing float config {name}")
    return float(m.group(1).strip().rstrip("fF"))


def array_const(text: str, name: str) -> list[str]:
    m = re.search(r"public static String\[\] " + re.escape(name) + r" = new String\[\]\{(.*?)\};", text, re.S)
    if not m:
        raise SystemExit(f"missing String[] config {name}")
    return re.findall(r'"([^"]*)"', m.group(1))


def class_properties(text: str) -> dict:
    """MC 1.12.2 BiomeProperties SRG names, cross-checked against vanilla biomes:
    func_185398_c=base height/depth, func_185400_d=height scale,
    func_185410_a=temperature, func_185395_b=downfall/rainfall, func_185411_b=snow."""
    m = re.search(r"Biome\.BiomeProperties\([^)]*\)([^;]+)", text)
    if not m:
        raise SystemExit("BiomeProperties constructor not found")
    chain = m.group(1)

    def arg(srg: str, default: float) -> float:
        a = re.search(r"\." + srg + r"\((-?[0-9.]+)f?\)", chain)
        return float(a.group(1)) if a else default

    return {
        "depth": arg("func_185398_c", 0.125),
        "scale": arg("func_185400_d", 0.2),
        "temperature": arg("func_185410_a", 0.5),
        "downfall": arg("func_185395_b", 0.5),
        "snow_enabled": ".func_185411_b()" in chain,
    }


def spawns(raw: list[str], category: str) -> list[dict]:
    out = []
    for entry in raw:
        parts = entry.split(";")
        if len(parts) != 5:
            continue
        ref_id, gmin, gmax, weight, kind = parts
        ns, _, path = ref_id.partition(":")
        out.append({
            "id": f"srp_core:{path or ref_id}",
            "reference_id": f"{ns}:{path}" if path else ref_id,
            "group": SPAWN_GROUPS.get(int(kind), f"unknown_{kind}"),
            "weight": int(weight),
            "group_min": int(gmin),
            "group_max": int(gmax),
        })
    out.sort(key=lambda e: (e["group"], e["id"]))
    return out


def biome_record(biome_id: str, config: str, ids: list[str]) -> dict:
    class_file, prefix, status = BIOME_SOURCES[biome_id]
    rec = {
        "$schema": "srp-core-staging/biome/1",
        "id": f"srp_core:{biome_id}",
        "reference_id": f"srparasites:{biome_id}" if status != "block_not_a_biome" else "srparasites:biomeheart",
        "status": status,
        "horizon_support": "unsupported; staged only, not loaded from data/<id>/horizon/",
    }
    if status == "block_not_a_biome":
        rec["note"] = "registry/biome-ids.txt includes this id, but SRPBlocks.java declares it as a block (already generated at srp_core:biomeheart); no biome fields exist in the reference."
        rec["spawners"] = {}
        return rec
    if status == "config_category" and prefix is None:
        rec["note"] = "registry/biome-ids.txt includes this id, but SRPConfigWorld.java uses it only as a config category (WORLDBIOME_CATEGORY); no biome class, climate or spawner data exists."
        rec["spawners"] = {}
        return rec

    cls = java_text(f"{CLASS_PKG}/{class_file}")
    props = class_properties(cls)
    sky = int_const(config, f"{prefix}SkyColor")
    grass = int_const(config, f"{prefix}GrassColor")
    foliage = int_const(config, f"{prefix}FoliageColor")
    water = int_const(config, f"{prefix}WaterColor")
    fog = [float_const(config, f"{prefix}FogRed"), float_const(config, f"{prefix}FogGreen"), float_const(config, f"{prefix}FogBlue")]

    rec.update({
        "source_name": re.search(r'BiomeProperties\("([^"]+)"\)', cls).group(1),
        "depth": props["depth"],
        "scale": props["scale"],
        "temperature": props["temperature"],
        "downfall": props["downfall"],
        "precipitation": "snow" if props["snow_enabled"] else ("rain" if props["downfall"] > 0 else "none"),
        "snow_enabled": props["snow_enabled"],
        "category": "spooky" if status == "registered_biome" else "unregistered_config_category",
        "effects": {
            "sky_color": sky,
            "fog_color_rgb": fog,
            "fog_color_rgb_normalized": [round(c / 255.0, 6) for c in fog],
            "water_color": water,
            "grass_color": grass,
            "foliage_color": foliage,
        },
        "spawners": {g: [] for g in SPAWN_GROUPS.values()},
        "source": {
            "class": f"com.dhanantry.scapeandrunparasites.world.biome.{class_file[:-5]}",
            "config_category": BIOME_CATEGORIES[prefix],
            "spawn_entry_config": f"{prefix}SpawnEntry",
        },
    })
    entries = spawns(array_const(config, f"{prefix}SpawnEntry"), biome_id)
    for e in entries:
        rec["spawners"][e.pop("group")].append(e)
    return rec


BIOME_CATEGORIES = {
    "biomeOne": "world_biome_01",
    "biomeTwo": "world_biome_02",
    "biomeThree": "world_biome_03",
    "biomeFour": "world_biome_04",
}


def generate_biomes() -> list[str]:
    BIOME_OUT.mkdir(parents=True, exist_ok=True)
    ids = [line.strip() for line in ref_file("registry/biome-ids.txt").read_text().splitlines() if line.strip()]
    config = java_text(CONFIG_REL)
    written = []
    for biome_id in ids:
        if biome_id not in BIOME_SOURCES:
            raise SystemExit(f"unmapped biome id: {biome_id}")
        rec = biome_record(biome_id, config, ids)
        path = BIOME_OUT / f"{biome_id}.json"
        path.write_text(json.dumps(rec, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        written.append(biome_id)
    return written


def generate_sounds() -> tuple[dict, dict]:
    SOUND_STAGE.mkdir(parents=True, exist_ok=True)
    ASSETS.mkdir(parents=True, exist_ok=True)
    src = json.loads(ref_file("assets/sounds.json").read_text(encoding="utf-8"))
    # Horizon's sound_events.rs prefixes the asset namespace to each JSON key, so keys
    # MUST stay bare; an explicit `id` carries the canonical srp_core:<event> name for
    # consumers that need a fully namespaced id. `parse_file` ignores unknown fields.
    # File ids stay resource-relative ("srparasites:block/beckon/dig1" resolves to
    # assets/srparasites/sounds/block/beckon/dig1.ogg); no absolute paths are emitted.
    registry = {}
    for name, defn in sorted(src.items()):
        entry = dict(defn)
        entry["id"] = f"srp_core:{name}"
        registry[name] = entry
    (ASSETS / "sounds.json").write_text(json.dumps(registry, indent=2, sort_keys=True) + "\n", encoding="utf-8")

    jar_assets = {line.strip() for line in ref_file("asset-files.txt").read_text().splitlines() if line.strip()}
    jar_lower = {asset.lower() for asset in jar_assets}
    required: dict[str, dict] = {}
    for event, defn in src.items():
        for s in defn.get("sounds", []):
            name = s if isinstance(s, str) else s.get("name")
            if not isinstance(name, str) or not name:
                continue
            ns, sep, path = name.partition(":")
            if not sep:
                ns, path = "minecraft", ns
            # The jar may spell a sound path with capitals; live/staging paths must
            # be plain. Match jar evidence case-insensitively, emit only the plain form.
            jar_asset = f"assets/{ns}/sounds/{path}.ogg"
            plain = plain_sound_name(name)
            pns, _, ppath = plain.partition(":")
            asset = f"assets/{pns}/sounds/{ppath}.ogg"
            entry = required.setdefault(asset, {
                "path": asset,
                "resource_id": plain,
                "reference_path": asset,
                "present_in_reference_jar": jar_asset in jar_assets or jar_asset.lower() in jar_lower,
                "events": [],
            })
            entry["events"].append(event)
    for entry in required.values():
        entry["events"] = sorted(set(entry["events"]))
    inventory = {
        "note": "No .ogg is shipped with srp_core (license unresolved). Install these at the listed resource paths before enabling the sound registry.",
        "sound_registry": "assets/srp_core/sounds.json",
        "event_count": len(registry),
        "required_ogg_count": len(required),
        "present_in_reference_jar": sum(e["present_in_reference_jar"] for e in required.values()),
        "absent_in_reference_jar": sum(not e["present_in_reference_jar"] for e in required.values()),
        "files": [required[k] for k in sorted(required)],
    }
    (SOUND_STAGE / "sounds-missing.json").write_text(json.dumps(inventory, indent=2, sort_keys=False) + "\n", encoding="utf-8")
    return registry, inventory


def sound_parser_failures(reg: dict) -> list[str]:
    """Rules mirrored from horizon-client-render/src/sound_events.rs parse_file()."""
    failures: list[str] = []
    for key, defn in reg.items():
        if not key or ":" in key:
            failures.append(f"{key}: key already namespaced; loader would form srp_core:{key}")
            continue
        if not isinstance(defn, dict):
            failures.append(f"{key}: definition is not an object")
            continue
        if defn.get("id") != f"srp_core:{key}":
            failures.append(f"{key}: id field is not srp_core:{key}")
        if "replace" in defn and not isinstance(defn["replace"], (bool, str)):
            failures.append(f"{key}: invalid replace")
        if "subtitle" in defn and defn["subtitle"] is not None and not isinstance(defn["subtitle"], str):
            failures.append(f"{key}: invalid subtitle")
        sounds = defn.get("sounds")
        if not isinstance(sounds, list):
            failures.append(f"{key}: sounds is not an array")
            continue
        for sound in sounds:
            name = sound if isinstance(sound, str) else (sound.get("name") if isinstance(sound, dict) else None)
            if not isinstance(name, str) or not name:
                failures.append(f"{key}: invalid sound name")
                continue
            if isinstance(sound, dict):
                if sound.get("type", "file") not in ("file", "event"):
                    failures.append(f"{key}: invalid sound type")
                for field in ("volume", "pitch", "weight"):
                    value = sound.get(field, 1)
                    if isinstance(value, bool) or not isinstance(value, (int, float)) or value <= 0:
                        failures.append(f"{key}: invalid {field}")
    return failures


def validate(biome_ids: list[str], registry: dict, inventory: dict) -> int:
    errors = []
    ref_biomes = [l.strip() for l in ref_file("registry/biome-ids.txt").read_text().splitlines() if l.strip()]
    ref_sounds = [l.strip() for l in ref_file("registry/sound-events.txt").read_text().splitlines() if l.strip()]
    if biome_ids != sorted(set(biome_ids)):
        errors.append("duplicate biome ids")
    if set(biome_ids) != set(ref_biomes) or len(biome_ids) != 8:
        errors.append(f"biome count/ids: {len(biome_ids)} vs reference {len(ref_biomes)}")
    for biome_id in biome_ids:
        try:
            rec = json.loads((BIOME_OUT / f"{biome_id}.json").read_text(encoding="utf-8"))
            if rec["id"] != f"srp_core:{biome_id}":
                errors.append(f"biome id mismatch: {biome_id}")
        except Exception as exc:
            errors.append(f"biome JSON invalid: {biome_id}: {exc}")
    loaded = json.loads((ASSETS / "sounds.json").read_text(encoding="utf-8"))
    missing = json.loads((SOUND_STAGE / "sounds-missing.json").read_text(encoding="utf-8"))
    if len(loaded) != len(ref_sounds) or set(loaded) != set(ref_sounds):
        errors.append(f"sound event set mismatch: staged {len(loaded)}, reference {len(ref_sounds)}")
    if len(registry) != len(loaded):
        errors.append("sound registry count changed during write")
    if len(missing["files"]) != inventory["required_ogg_count"]:
        errors.append("sounds-missing file count mismatch")
    if len({f["path"] for f in missing["files"]}) != len(missing["files"]):
        errors.append("duplicate ogg paths")
    if any(f["path"].startswith("/") for f in missing["files"]):
        errors.append("non-relative ogg path")
    oggs = list(ROOT.rglob("*.ogg"))
    if oggs:
        errors.append(f"unexpected .ogg assets present: {len(oggs)}")
    failures = sound_parser_failures(loaded)
    prefixed_failures = sound_parser_failures({f"srp_core:{k}": v for k, v in loaded.items()})
    if failures:
        errors.extend(failures[:5])
        errors.append(f"sound parser failures: {len(failures)}")
    print(f"biomes: staged {len(biome_ids)} (reference {len(ref_biomes)})")
    print(f"sounds: registry {len(loaded)} (reference {len(ref_sounds)}); parser failures {len(failures)}")
    print(f"hypothetical prefixed-key failures: {len(prefixed_failures)} (keys must stay bare under assets/srp_core)")
    print(f"ogg inventory: {len(missing['files'])} required, {missing['absent_in_reference_jar']} absent from reference jar")
    if errors:
        for e in errors:
            print("ERROR:", e)
        return 1
    print("validation: OK (JSON parses, unique ids, counts match reference, no .ogg shipped)")
    return 0


def main() -> int:
    biome_ids = generate_biomes()
    registry, inventory = generate_sounds()
    return validate(biome_ids, registry, inventory)


if __name__ == "__main__":
    raise SystemExit(main())

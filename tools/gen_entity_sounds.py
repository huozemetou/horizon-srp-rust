#!/usr/bin/env python3
"""Regenerate the entity_type `sounds` fields from CFR's decompiled mobs.

Data only: models/textures/templates/attributes and every other field are left
untouched. CFR obfuscated names: func_184639_G = getAmbientSound,
func_184601_bQ = getHurtSound, func_184615_bR = getDeathSound. Sound constants
come from SRPSounds.createSound("id"); the packaged id is srp_core:<id>.
"""
import json
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DECOMP = Path(os.environ.get("SRP_CFR_DECOMPILED", "/tmp/srp-ref/decompiled"))
SPEC = ROOT / "reference" / "spec" / "entities.json"
SOUNDS = ROOT / "horizon-native-mods/srp_core/assets/srp_core/sounds.json"
ENTITIES = ROOT / "horizon-native-mods/srp_core/data/srp_core/horizon/entity_type"

SLOTS = {
    "ambient": "func_184639_G",
    "hurt": "func_184601_bQ",
    "death": "func_184615_bR",
    "step": "getStepSound",
}


def constants():
    text = (DECOMP / "com/dhanantry/scapeandrunparasites/init/SRPSounds.java").read_text()
    return dict(re.findall(r'(\w+)\s*=\s*SRPSounds\.createSound\("([^"]+)"\)', text))


def class_files():
    out = {}
    for path in DECOMP.rglob("*.java"):
        out.setdefault(path.stem, path)
    return out


def returns(cls, method, files, seen=None):
    """Sound method returns from cls or its nearest decompiled ancestor."""
    seen = set() if seen is None else seen
    path = files.get(cls)
    if path is None or cls in seen:
        return None
    seen.add(cls)
    text = path.read_text(errors="ignore")
    for m in re.finditer(r"\bSoundEvent\s+" + re.escape(method) + r"\s*\([^)]*\)\s*\{", text):
        i, depth = m.end(), 1
        while depth and i < len(text):
            depth += (text[i] == "{") - (text[i] == "}")
            i += 1
        return re.findall(r"return\s+([^;]+);", text[m.start():i])
    parent = re.search(r"class\s+\w+\s+extends\s+([\w.]+)", text)
    if parent:
        return returns(parent.group(1).split(".")[-1], method, files, seen)
    return None


def main():
    const, files = constants(), class_files()
    events = json.loads(SOUNDS.read_text())
    mapping, gaps = {}, []
    for entity in json.loads(SPEC.read_text())["entities"]:
        cls = entity.get("java_class")
        if not cls:
            continue
        slots = {}
        for slot, method in SLOTS.items():
            values = returns(cls, method, files)
            if not values:
                continue
            match = re.search(r"SRPSounds\.(\w+)", values[-1])
            if not match:
                continue  # vanilla SoundEvents / armor sound: inherit template
            key = const.get(match.group(1))
            if key is None or key not in events or not events[key].get("sounds"):
                gaps.append((entity["id"], slot, match.group(1), key))
                continue
            slots[slot] = "srp_core:" + key
        if slots:
            mapping[entity["id"]] = slots
    changed = []
    for path in sorted(ENTITIES.glob("*.json")):
        data = json.loads(path.read_text())
        if data.get("template") == "minecraft:snowball" or "item" in data:
            continue
        slots = mapping.get(path.stem)
        if not slots or data.get("sounds") == slots:
            continue
        data["sounds"] = slots
        path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n")
        changed.append(path.stem)
    print(f"mapped entities: {len(mapping)}; rewritten files: {len(changed)}")
    print("slots:", {s: sum(s in v for v in mapping.values()) for s in SLOTS})
    print("skipped returns (no packaged event/ogg):", gaps)
    return 0


if __name__ == "__main__":
    sys.exit(main())

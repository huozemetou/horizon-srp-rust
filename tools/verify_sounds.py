#!/usr/bin/env python3
"""Check entity_type sounds against sounds.json and the live ogg inventory."""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MOD = ROOT / "horizon-native-mods/srp_core"
SOUNDS = json.loads((MOD / "assets/srp_core/sounds.json").read_text())
ENTITY_DIR = MOD / "data/srp_core/horizon/entity_type"
OGG_DIR = MOD / "assets/srp_core/sounds"
UNREACHABLE = json.loads((ROOT / "reference/parity/audio-unreachable.json").read_text())
SLOTS = {"ambient", "hurt", "death", "step"}
ID = re.compile(r"^[a-z0-9_.-]+:[a-z0-9_./-]+$")

ogg = {p.relative_to(OGG_DIR).with_suffix("").as_posix() for p in OGG_DIR.rglob("*.ogg")}
known = {"srp_core:" + r["path"].split("/sounds/", 1)[1][:-4] for r in UNREACHABLE["rows"]}
known |= {"srp_core:" + r["sound"].split(":", 1)[1] for r in UNREACHABLE["excluded_stale_refs"]}

errors = []
counts = {"files": 0, "with_sounds": 0, "slots": 0, "events": set(), "known_absent_events": set()}
for path in sorted(ENTITY_DIR.glob("*.json")):
    data = json.loads(path.read_text())
    counts["files"] += 1
    slots = data.get("sounds")
    if slots is None:
        continue
    counts["with_sounds"] += 1
    if not isinstance(slots, dict) or set(slots) - SLOTS:
        errors.append(f"{path.name}: sounds has invalid slots {list(slots)}")
        continue
    if data.get("template") == "minecraft:snowball" or "item" in data:
        errors.append(f"{path.name}: thrown type cannot have sounds")
    for slot, event in slots.items():
        counts["slots"] += 1
        counts["events"].add(event)
        if not isinstance(event, str) or not ID.fullmatch(event):
            errors.append(f"{path.name}: sounds.{slot}: invalid id {event!r}")
            continue
        if not event.startswith("srp_core:"):
            errors.append(f"{path.name}: sounds.{slot}: not a packaged srp_core event {event!r}")
            continue
        key = event.split(":", 1)[1]
        entry = SOUNDS.get(key)
        if entry is None or not entry.get("sounds"):
            errors.append(f"{path.name}: sounds.{slot}: {event} missing/empty in sounds.json")
            continue
        names = [s if isinstance(s, str) else s.get("name", "") for s in entry["sounds"]]
        paths = [n.split(":", 1)[1] if ":" in n else n for n in names]
        missing = [p for p in paths if p not in ogg]
        if missing and len(missing) == len(paths) and all("srp_core:" + p in known for p in missing):
            counts["known_absent_events"].add(event)
            continue
        if missing:
            errors.append(f"{path.name}: sounds.{slot}: {event} missing ogg {missing}")

counts["events"] = len(counts["events"])
counts["known_absent_events"] = len(counts["known_absent_events"])
print(json.dumps(counts, sort_keys=True))
for error in errors:
    print("FAIL", error)
print("SOUNDS CHECK PASS" if not errors else f"SOUNDS CHECK FAIL ({len(errors)})")
sys.exit(1 if errors else 0)

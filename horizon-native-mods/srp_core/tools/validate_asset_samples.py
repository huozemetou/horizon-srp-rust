#!/usr/bin/env python3
"""Offline validation of staged samples against Horizon loader rules.

Mirrors horizon-assets/src/model.rs CuboidModel::from_json, horizon-assets/src/json.rs
identifier(), the blockstate shape in horizon-client-render/src/packs.rs (Merge::BlockStates
tests) and the sound rules in horizon-client-render/src/sound_events.rs parse_file().
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(Path(__file__).resolve().parent))
from gen_biome_sound_parity import sound_parser_failures  # noqa: E402

STAGING = ROOT / "data" / "srp_core" / "staging" / "assets-converted"
MOD = ROOT
ID_RE = re.compile(r"^[a-z0-9_.-]+:[a-z0-9_./-]+$")
PNG_MAGIC = b"\x89PNG\r\n\x1a\n"


def check_id(value, label, failures):
    if not ID_RE.match(value) or "blocks/" in value or "items/" in value or any(c.isupper() for c in value):
        failures.append(f"{label}: invalid modern id {value!r}")


def main():
    failures = []
    counts = {"blockstates": 0, "models": 0, "png": 0}
    sounds = json.loads((MOD / "assets" / "srp_core" / "sounds.json").read_text(encoding="utf-8"))
    sound_failures = sound_parser_failures(sounds)

    states = sorted((STAGING / "assets/srp_core/blockstates").glob("*.json"))
    models = sorted((STAGING / "assets/srp_core/models").rglob("*.json"))
    pngs = sorted((STAGING / "assets/srp_core/textures").rglob("*.png"))

    for path in states:
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except Exception as exc:
            failures.append(f"{path.name}: invalid JSON: {exc}")
            continue
        counts["blockstates"] += 1
        variants = data.get("variants") if isinstance(data, dict) else None
        multipart = data.get("multipart") if isinstance(data, dict) else None
        if not isinstance(variants, dict) and not isinstance(multipart, list):
            failures.append(f"{path.name}: neither variants object nor multipart array")
            continue
        entries = list(variants.values()) if isinstance(variants, dict) else []
        for entry in entries:
            candidates = entry if isinstance(entry, list) else [entry]
            for candidate in candidates:
                model = candidate.get("model") if isinstance(candidate, dict) else None
                if not isinstance(model, str):
                    failures.append(f"{path.name}: variant has no model string")
                    continue
                check_id(model, path.name, failures)

    for path in models:
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except Exception as exc:
            failures.append(f"{path.name}: invalid JSON: {exc}")
            continue
        counts["models"] += 1
        parent = data.get("parent") if isinstance(data, dict) else None
        if parent is not None:
            if not isinstance(parent, str):
                failures.append(f"{path.name}: parent is not a string")
            else:
                check_id(parent, path.name, failures)
        textures = data.get("textures") if isinstance(data, dict) else {}
        if not isinstance(textures, dict):
            failures.append(f"{path.name}: textures is not an object")
            continue
        for key, value in textures.items():
            if isinstance(value, str) and not value.startswith("#"):
                check_id(value, f"{path.name}:{key}", failures)

    for path in pngs:
        counts["png"] += 1
        if path.read_bytes()[:8] != PNG_MAGIC:
            failures.append(f"{path.name}: invalid PNG signature")

    if list(STAGING.rglob("*.ogg")):
        failures.append(".ogg present in staging")

    print("sound events:", len(sounds), "parser failures:", len(sound_failures))
    print("staged samples:", counts, "total:", sum(counts.values()))
    print("loader-shape failures:", len(failures))
    for failure in (sound_failures + failures)[:10]:
        print("FAIL:", failure)
    return 0 if not failures and not sound_failures else 1


if __name__ == "__main__":
    raise SystemExit(main())

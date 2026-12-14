#!/usr/bin/env python3
"""Recover the remaining SRP 1.10.9 advancement JSONs into srp_core.

The reference ships 43 advancement assets. Five were already recovered as
spec facts; this tool converts the whole set to the 26.3 shape the loader
accepts (`display.icon.id`, remapped ids, engine-valid parents) and skips a
file when its icon, a referenced entity type or a reward recipe cannot resolve
in this port, recording the reason instead of inventing a replacement.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REF = ROOT / "reference/assets/advancements"
OUT = ROOT / "horizon-native-mods/srp_core/data/srp_core/advancement"
SPEC = ROOT / "reference/spec/advancement-assets.json"
MOD = ROOT / "horizon-native-mods/srp_core/data/srp_core"


def usable_ids() -> set[str]:
    items = {p.stem for p in (MOD / "horizon/item").glob("*.json")}
    blocks = set()
    no_item = set()
    for p in (MOD / "horizon/block").glob("*.json"):
        d = json.loads(p.read_text(encoding="utf-8"))
        blocks.add(p.stem)
        if d.get("item") is False:
            no_item.add(p.stem)
    return items | (blocks - no_item)


def remap(value):
    if isinstance(value, str):
        return value.replace("srparasites:", "srp_core:")
    if isinstance(value, list):
        return [remap(v) for v in value]
    if isinstance(value, dict):
        return {k: remap(v) for k, v in value.items()}
    return value


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()
    usable = usable_ids()
    entities = {p.stem for p in (MOD / "horizon/entity_type").glob("*.json")}
    recipes = {p.stem for p in (MOD / "recipe").glob("*.json")}
    ref_adv = {p.stem for p in REF.glob("*.json")} | {
        p.stem for p in OUT.glob("*.json")
    }
    # The 5 code-backed advancements are written by gen_content.py from the
    # recovered spec; this tool owns the other reference assets only.
    spec_adv = {
        r["id"].split(":", 1)[1]
        for r in json.loads(
            (ROOT / "reference/spec/advancements.json").read_text(encoding="utf-8")
        )["advancements"]
    }

    landed: dict[str, dict] = {}
    skipped: list[dict] = []
    reward_drops: list[dict] = []
    icon_stand_ins: list[dict] = []
    for f in sorted(REF.glob("*.json")):
        if f.stem in spec_adv:
            skipped.append({"advancement": f.stem, "reason": "spec-backed; gen_content.py owns it"})
            continue
        d = remap(json.loads(f.read_text(encoding="utf-8")))
        icon = (d.get("display") or {}).get("icon") or {}
        if "item" in icon:
            icon["id"] = icon.pop("item")
        icon_id = str(icon.get("id", ""))
        if icon_id.startswith("srp_core:"):
            icon_path = icon_id.split(":", 1)[1]
            if icon_path not in usable:
                # The 1.12 block is one multi-variant block; the port declares
                # its variants as separate ids. Take the first variant and
                # record the stand-in instead of dropping the advancement.
                variant = next(
                    (i for i in sorted(usable) if i.startswith(icon_path + "_")), None
                )
                if variant is None:
                    skipped.append(
                        {"advancement": f.stem, "reason": f"icon {icon_id} is not declared"}
                    )
                    continue
                icon["id"] = f"srp_core:{variant}"
                icon_stand_ins.append(
                    {"advancement": f.stem, "wanted": icon_id, "used": icon["id"]}
                )
        # parent must be an advancement id (the whole reference set is landed)
        parent = str(d.get("parent", ""))
        if parent.startswith("srp_core:") and parent.split(":", 1)[1] not in ref_adv:
            skipped.append(
                {"advancement": f.stem, "reason": f"missing parent {parent}"}
            )
            continue
        # criteria predicates: entity `type` and `item` references must resolve
        bad = None

        def walk(x):
            nonlocal bad
            if isinstance(x, dict):
                for k, v in x.items():
                    if isinstance(v, str) and v.startswith("srp_core:"):
                        path = v.split(":", 1)[1]
                        if k == "type" and path not in entities:
                            bad = v
                        elif k in ("item", "items") and path not in usable:
                            bad = v
                    walk(v)
            elif isinstance(x, list):
                for v in x:
                    walk(v)

        walk(d.get("criteria") or {})
        if bad:
            skipped.append(
                {"advancement": f.stem, "reason": f"unresolved predicate id {bad}"}
            )
            continue
        rewards = (d.get("rewards") or {}).get("recipes") or []
        if rewards:
            kept = [
                r
                for r in rewards
                if r.startswith("srp_core:") and r.split(":", 1)[1] in recipes
            ]
            dropped = [r for r in rewards if r not in kept]
            if dropped:
                reward_drops.append({"advancement": f.stem, "dropped": dropped})
            if kept:
                d["rewards"]["recipes"] = kept
            else:
                d["rewards"].pop("recipes", None)
        landed[f.stem] = d

    spec = {
        "schema": 1,
        "reference": "SRParasites 1.10.9 assets/srparasites/advancements",
        "generator": "tools/recover_advancements.py",
        "reference_count": len(list(REF.glob("*.json"))),
        "landed_count": len(landed),
        "skipped_count": len(skipped),
        "landed": sorted(landed),
        "skipped": skipped,
        "reward_recipes_dropped": reward_drops,
        "icon_variant_stand_ins": icon_stand_ins,
    }
    spec_text = json.dumps(spec, indent=2, sort_keys=True) + "\n"
    outputs: dict[Path, str] = {SPEC: spec_text}
    for name, data in landed.items():
        outputs[OUT / f"{name}.json"] = (
            json.dumps(data, indent=2, sort_keys=True) + "\n"
        )

    if args.check:
        stale = [
            str(p) for p, t in outputs.items() if not p.is_file() or p.read_text() != t
        ]
        if stale:
            sys.exit("stale advancement files: " + ", ".join(stale[:10]))
        print(f"advancement assets CHECK PASS: {len(landed)} landed")
        return
    for p, t in outputs.items():
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(t)
    print(
        f"advancement assets: {len(landed)} landed, {len(skipped)} skipped, {len(reward_drops)} reward drops"
    )


if __name__ == "__main__":
    main()

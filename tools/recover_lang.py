#!/usr/bin/env python3
"""Recover SRP 1.10.9 en_us language keys into the srp_core resource pack.

The jar's 1.12 `.lang` keys are remapped to the key shapes Horizon 26.3 uses
(`block.<ns>.<id>`, `item.<ns>.<id>`, `entity.<ns>.<id>`, `effect.<ns>.<id>`,
`advancement.<ns>.<id>.*`). Keys with no modern equivalent are kept verbatim
(namespace remapped) so no reference text is lost.

Existing srp_core keys that the reference does not define are preserved.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LIVE = ROOT / "horizon-native-mods/srp_core/assets/srp_core/lang/en_us.json"
REPORT = ROOT / "reference/parity/lang-recovery.json"
JAR = ROOT / "reference/SRParasites-1.10.9.jar"
ITEM_IDS = {
    p.stem
    for p in (ROOT / "horizon-native-mods/srp_core/data/srp_core/horizon/item").glob(
        "*.json"
    )
}

NS = "srp_core"
REF_NS = "srparasites"


def parse_lang(raw: str) -> tuple[dict[str, str], list[str]]:
    out: dict[str, str] = {}
    dupes: list[str] = []
    for line in raw.splitlines():
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, value = line.split("=", 1)
        if key in out:
            dupes.append(key)
        out[key] = value
    return out, dupes


def remap_key(key: str) -> tuple[str, str]:
    """Return (modern key, mapping kind)."""
    m = re.fullmatch(r"tile\.(?:srparasites\.)?(.+)\.name", key)
    if m:
        return f"block.{NS}.{m.group(1)}", "block"
    m = re.fullmatch(r"item\.(?:srparasites\.)?(.+)\.name", key)
    if m:
        return f"item.{NS}.{m.group(1)}", "item"
    m = re.fullmatch(r"entity\.srparasites\.(.+)\.name", key)
    if m:
        return f"entity.{NS}.{m.group(1)}", "entity"
    m = re.fullmatch(r"mob_effect\.(?:srparasites\.)?(.+)", key)
    if m:
        return f"effect.{NS}.{m.group(1)}", "effect"
    m = re.fullmatch(r"advancements\.srparasites\.(.+)", key)
    if m:
        return f"advancement.{NS}.{m.group(1)}", "advancement"
    return key.replace(REF_NS, NS), "verbatim"


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--jar", default=str(JAR))
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()
    jar = Path(args.jar)
    if not jar.is_file():
        sys.exit(f"reference jar not found at {jar}")
    with zipfile.ZipFile(jar) as z:
        raw = z.read(f"assets/{REF_NS}/lang/en_us.lang").decode(
            "utf-8", errors="replace"
        )
    ref, dupes = parse_lang(raw)

    existing = json.loads(LIVE.read_text(encoding="utf-8")) if LIVE.is_file() else {}
    merged: dict[str, str] = {}
    kinds: dict[str, int] = {}
    mapped: dict[str, str] = {}
    for key, value in ref.items():
        modern, kind = remap_key(key)
        kinds[kind] = kinds.get(kind, 0) + 1
        mapped[key] = modern
        merged[modern] = value
    # Keep port-only keys (legacy aliases, own messages) the reference doesn't define.
    for key, value in existing.items():
        merged.setdefault(key, value)

    report = {
        "schema": 1,
        "source": f"assets/{REF_NS}/lang/en_us.lang in SRParasites-1.10.9.jar",
        "generator": "tools/recover_lang.py",
        "reference_keys": len(ref),
        "duplicate_reference_keys": sorted(set(dupes)),
        "mapping_kinds": dict(sorted(kinds.items())),
        "ported_keys_kept": sorted(
            k for k in existing if k not in set(mapped.values())
        ),
        "merged_keys": len(merged),
        "item_name_keys_without_declared_item": sorted(
            k.removeprefix(f"item.{NS}.")
            for k in merged
            if k.startswith(f"item.{NS}.")
            and k.count(".") == 2
            and k.removeprefix(f"item.{NS}.") not in ITEM_IDS
        ),
    }
    text = json.dumps(dict(sorted(merged.items())), indent=2, ensure_ascii=False) + "\n"
    report_text = (
        json.dumps(report, indent=2, sort_keys=True, ensure_ascii=False) + "\n"
    )

    if args.check:
        stale = []
        if not LIVE.is_file() or LIVE.read_text(encoding="utf-8") != text:
            stale.append(str(LIVE))
        if not REPORT.is_file() or REPORT.read_text(encoding="utf-8") != report_text:
            stale.append(str(REPORT))
        if stale:
            sys.exit("stale lang files: " + ", ".join(stale))
        print(f"lang CHECK PASS: {len(merged)} keys")
        return

    LIVE.parent.mkdir(parents=True, exist_ok=True)
    LIVE.write_text(text, encoding="utf-8")
    REPORT.write_text(report_text, encoding="utf-8")
    print(f"lang: {len(ref)} reference keys -> {len(merged)} merged keys ({kinds})")


if __name__ == "__main__":
    main()

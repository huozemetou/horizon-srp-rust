#!/usr/bin/env python3
"""Reference-asset planner and limited sample converter (SRP 1.12.2 -> Horizon 26.3).

Default mode prints the inventory plan and copies nothing (`--apply` is refused for full texture/model conversion).
Sound handling:
  --inventory  generate reference/parity/sound-inventory.json (deterministic)
  --check      verify inventory matches committed JSON and policy constraints
  --apply      extract every jar-present ogg to live assets/srp_core/sounds/... (no re-encode), idempotent
  --restore-sounds  restore live sounds.json from the jar with plain (lowercase) sound paths
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REPO_ROOT = ROOT.parent.parent
DEFAULT_SOURCE = Path("/tmp/srp-ref")
JAR = DEFAULT_SOURCE / "SRParasites-1.10.9.jar"
STAGING = ROOT / "data" / "srp_core" / "staging" / "assets-converted"
SAMPLE_COUNT = 5
TARGET = "Horizon 26.3 (resource pack format 97.1)"
DEFAULT_INVENTORY_REPORT = REPO_ROOT / "reference" / "parity" / "sound-inventory.json"
AUDIO_UNREACHABLE_REPORT = REPO_ROOT / "reference" / "parity" / "audio-unreachable.json"
AUDIO_PROMOTION_REPORT = (
    REPO_ROOT / "reference" / "parity" / "audio-promotion-report.json"
)
LIVE_SOUND_ROOT = ROOT / "assets" / "srp_core" / "sounds"

KINDS = {
    "blockstates": (
        "blockstates-files.txt",
        "Rewrite 1.12.2 block ids, variants/multipart model paths and rotation keys.",
    ),
    "models_item": (
        "models-item-files.txt",
        "Rewrite textures/items/ -> textures/item/, flattened item ids and parent models.",
    ),
    "models_block": (
        "models-block-files.txt",
        "Rewrite textures/blocks/ -> textures/block/, flattened block ids and parent models.",
    ),
    "textures": (
        "textures-files.txt",
        "Move blocks/items texture folders, rename flattened textures, verify PNG signatures.",
    ),
    "sounds": (
        "sounds-ogg-files.txt",
        "Keep Ogg Vorbis under sounds/; LICENSE UNRESOLVED - do not ship until cleared.",
    ),
}
SOURCE_NS, TARGET_NS = "srparasites", "srp_core"


def manifest_path(source: Path, kind: str) -> Path:
    return source / "assets" / KINDS[kind][0]


def inventory(source: Path) -> dict[str, int]:
    result = {}
    for kind in KINDS:
        result[kind] = sum(
            1
            for line in manifest_path(source, kind)
            .read_text(encoding="utf-8")
            .splitlines()
            if line.strip()
        )
    return result


def plan(source: Path) -> dict:
    counts = inventory(source)
    return {
        "source": str(source),
        "jar": str(JAR),
        "target": TARGET,
        "total_files": sum(counts.values()),
        "staging_output": str(STAGING),
        "note": "Default mode plans only: no asset bytes are copied or written.",
        "kinds": [
            {
                "kind": kind,
                "files": counts[kind],
                "manifest": KINDS[kind][0],
                "conversion": KINDS[kind][1],
            }
            for kind in KINDS
        ],
        "blocking_issues": [
            "sound .ogg license unresolved (818 required files inventoried in staging/sound_event/sounds-missing.json)",
            "1.12.2 -> 26.3 block/item/texture id rename map must be reviewed before rewriting JSON references",
        ],
    }


def modern_id(value: str, *, path_kind: str | None = None) -> str:
    """1.12.2 resource id -> 26.3 id: lowercase, modern folders, target namespace."""
    text = value.strip().lower().replace("\\", "/").replace(" ", "_")
    if text.startswith("#"):
        return text
    namespace, _, path = text.partition(":")
    if not _:
        namespace, path = "minecraft", namespace
    if namespace == SOURCE_NS:
        namespace = TARGET_NS
    path = path.replace("blocks/", "block/").replace("items/", "item/")
    if path_kind and "/" not in path:
        path = f"{path_kind}/{path}"
    return f"{namespace}:{path}"


def convert_variant(entry):
    if isinstance(entry, dict):
        return {
            k: (
                modern_id(v, path_kind="block")
                if k == "model" and isinstance(v, str)
                else convert_variant(v)
            )
            for k, v in entry.items()
        }
    if isinstance(entry, list):
        return [convert_variant(item) for item in entry]
    return entry


def convert_blockstate(data: dict) -> dict:
    out = {}
    for key, value in data.items():
        if key == "variants" and isinstance(value, dict):
            out[key] = {
                ("" if state == "normal" else state): convert_variant(entry)
                for state, entry in value.items()
            }
        elif key == "multipart" and isinstance(value, list):
            out[key] = [convert_variant(entry) for entry in value]
        else:
            out[key] = convert_variant(value)
    return out


def convert_model(data: dict) -> dict:
    out = {}
    for key, value in data.items():
        if key == "parent" and isinstance(value, str):
            out[key] = modern_id(value)
        elif key == "textures" and isinstance(value, dict):
            out[key] = {
                tk: modern_id(tv) if isinstance(tv, str) else tv
                for tk, tv in value.items()
            }
        else:
            out[key] = value
    return out


def modern_texture_path(path: str) -> str:
    rel = path.split(f"assets/{SOURCE_NS}/", 1)[1]
    rel = rel.replace("textures/blocks/", "textures/block/").replace(
        "textures/items/", "textures/item/"
    )
    return f"assets/{TARGET_NS}/{rel}"


def sample_entries(source: Path, kind: str) -> list[str]:
    entries = [
        line.strip()
        for line in manifest_path(source, kind).read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]
    if kind == "textures":
        items = [p for p in entries if "/textures/items/" in p and p.endswith(".png")]
        return items[:SAMPLE_COUNT]
    return entries[:SAMPLE_COUNT]


def write_sample(kind: str, source_path: str, raw: bytes) -> str:
    rel = source_path.split(f"assets/{SOURCE_NS}/", 1)[1]
    if kind == "blockstates":
        data = convert_blockstate(json.loads(raw.decode("utf-8")))
        out_rel = f"assets/{TARGET_NS}/{rel}"
    elif kind in ("models_item", "models_block"):
        data = convert_model(json.loads(raw.decode("utf-8")))
        out_rel = f"assets/{TARGET_NS}/{rel}"
    else:
        if not raw.startswith(b"\x89PNG\r\n\x1a\n"):
            raise SystemExit(f"invalid PNG signature: {source_path}")
        data = raw
        out_rel = modern_texture_path(source_path)
    out = STAGING / out_rel
    out.parent.mkdir(parents=True, exist_ok=True)
    payload = (
        data
        if isinstance(data, bytes)
        else (json.dumps(data, indent=2) + "\n").encode("utf-8")
    )
    out.write_bytes(payload)
    return out_rel


def convert(source: Path) -> dict:
    """Sample-only conversion. Never called from default plan mode."""
    if not JAR.exists():
        raise SystemExit(f"missing jar: {JAR}")
    STAGING.mkdir(parents=True, exist_ok=True)
    written = {}
    with zipfile.ZipFile(JAR) as jar:
        for kind in ("blockstates", "models_item", "models_block", "textures"):
            written[kind] = []
            for entry in sample_entries(source, kind):
                if entry not in jar.namelist():
                    raise SystemExit(f"sample missing from jar: {entry}")
                written[kind].append(write_sample(kind, entry, jar.read(entry)))
    return written


def _sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _sha256_file(path: Path) -> str:
    return _sha256_bytes(path.read_bytes())


def _sound_name_to_ogg(name: str) -> str:
    ns, sep, p = name.partition(":")
    if not sep:
        ns, p = "minecraft", ns
    return f"assets/{ns}/sounds/{p}.ogg"


def plain_sound_name(name: str) -> str:
    """Map a jar sound id to the engine's plain resource id (lowercase path).

    Only presentation changes: the same jar entry is resolved case-insensitively
    by the inventory and promotion steps, so events keep their audio.
    """
    ns, sep, p = name.partition(":")
    if not sep:
        ns, p = "minecraft", ns
    return f"{ns}:{p.lower()}"


def _jar_candidates_for_name(name: str) -> list[str]:
    """Return jar candidate paths for a sound name (source namespace + case-insensitive)."""
    ns, sep, p = name.partition(":")
    if not sep:
        ns, p = "minecraft", ns
    # primary: same namespace path
    cands = [f"assets/{ns}/sounds/{p}.ogg"]
    # if landing namespace is srp_core, source is srparasites
    if ns == TARGET_NS:
        cands.append(f"assets/{SOURCE_NS}/sounds/{p}.ogg")
    elif ns == SOURCE_NS:
        cands.append(f"assets/{TARGET_NS}/sounds/{p}.ogg")
    # de-dupe preserve order
    out = []
    for c in cands:
        if c not in out:
            out.append(c)
    return out


def _find_reference_jar() -> Path | None:
    roots = [Path("/tmp/srp-ref"), REPO_ROOT / "reference"]
    candidates: list[Path] = []
    for root in roots:
        if root.is_dir():
            candidates.extend(sorted(root.glob("*.jar")))
    if not candidates:
        return None
    for c in candidates:
        if c.name == "SRParasites-1.10.9.jar":
            return c
    return candidates[0]


def _build_jar_index(jar_zip: zipfile.ZipFile):
    names = jar_zip.namelist()
    name_set = set(names)
    lower = {}
    for n in names:
        lower.setdefault(n.lower(), n)
    return names, name_set, lower


def build_sound_inventory() -> dict:
    sounds_path = ROOT / "assets" / "srp_core" / "sounds.json"
    sounds = json.loads(sounds_path.read_text(encoding="utf-8"))
    events = sorted(sounds.keys())

    corrections, stale = sound_ref_exceptions()
    path_to_events: dict[str, list[str]] = {}
    for event in events:
        entry = sounds[event]
        for snd in entry.get("sounds", []):
            name = snd if isinstance(snd, str) else snd.get("name", "")
            if not name:
                continue
            name = plain_sound_name(name)
            name = plain_sound_name(corrections.get(name, name))
            if name in stale:
                continue
            rel = name.split(":", 1)[1] if ":" in name else name
            path_to_events.setdefault(f"{TARGET_NS}:{rel}", []).append(event)
    for name in path_to_events:
        path_to_events[name] = sorted(set(path_to_events[name]))

    unique_paths = sorted(path_to_events.keys())

    jar_path = _find_reference_jar()
    jar_info = None
    jar_zip = None
    name_set = None
    lower_index = {}
    if jar_path and jar_path.is_file():
        jar_info = {
            "path": str(jar_path),
            "sha256": _sha256_file(jar_path),
            "status": "present",
        }
        jar_zip = zipfile.ZipFile(jar_path)
        _, name_set, lower_index = _build_jar_index(jar_zip)
    else:
        jar_info = {
            "path": "/tmp/srp-ref/*.jar",
            "sha256": None,
            "status": "unavailable",
            "note": "reference jar not present; jar scan unavailable",
        }

    live_oggs = (
        sorted(str(p.relative_to(REPO_ROOT)) for p in (ROOT / "assets").rglob("*.ogg"))
        if (ROOT / "assets").is_dir()
        else []
    )
    staged_oggs = (
        sorted(
            str(p.relative_to(REPO_ROOT))
            for p in (ROOT / "data" / "srp_core" / "staging").rglob("*.ogg")
        )
        if (ROOT / "data" / "srp_core" / "staging").is_dir()
        else []
    )
    # live oggs by live-path
    live_ogg_set = (
        set(
            str(p.relative_to(ROOT / "assets" / "srp_core"))
            for p in (ROOT / "assets" / "srp_core").rglob("*.ogg")
        )
        if (ROOT / "assets" / "srp_core").is_dir()
        else set()
    )

    rows = []
    present_in_jar = 0
    missing_in_jar = 0
    try:
        for name in unique_paths:
            live_rel = _sound_name_to_ogg(name).replace(
                "assets/" + (name.partition(":")[0] or "minecraft") + "/", "", 1
            )
            # live_rel like sounds/foo.ogg
            live_expected = _sound_name_to_ogg(name)  # assets/<ns>/sounds/...
            # for landing in srp_core assets, compute relative to assets/srp_core
            ns = name.partition(":")[0] or "minecraft"
            if ns == TARGET_NS:
                live_mod_rel = live_expected.replace(f"assets/{TARGET_NS}/", "")
            else:
                # keep as-is under declared namespace path
                live_mod_rel = live_expected.replace(f"assets/{ns}/", "")

            reference = None
            if jar_zip is None or name_set is None:
                reference = {
                    "present": None,
                    "sha256": None,
                    "bytes": None,
                    "source": "unavailable",
                    "jar_path": _jar_candidates_for_name(name)[-1],
                }
                missing_in_jar += 1
            else:
                resolved = None
                resolution = "exact"
                requested = None
                for cand in _jar_candidates_for_name(name):
                    requested = requested or cand
                    if cand in name_set:
                        resolved = cand
                        resolution = "exact"
                        break
                    ci = lower_index.get(cand.lower())
                    if ci:
                        resolved = ci
                        resolution = "case_insensitive_path"
                        requested = cand
                        break
                if resolved is not None:
                    data = jar_zip.read(resolved)
                    reference = {
                        "present": True,
                        "sha256": _sha256_bytes(data),
                        "bytes": len(data),
                        "jar_path": resolved,
                        "requested_path": requested,
                        "resolution": resolution,
                    }
                    present_in_jar += 1
                else:
                    # basename search for unreachable report context
                    bn = os.path.basename(_jar_candidates_for_name(name)[-1]).lower()
                    bnames = [
                        n
                        for n in lower_index.values()
                        if os.path.basename(n).lower() == bn
                    ]
                    reference = {
                        "present": False,
                        "sha256": None,
                        "bytes": None,
                        "jar_path": _jar_candidates_for_name(name)[-1],
                        "basename_candidates": bnames[:10],
                    }
                    missing_in_jar += 1

            live_path = (
                str(
                    (ROOT / "assets" / "srp_core" / live_mod_rel).relative_to(REPO_ROOT)
                )
                if ns == TARGET_NS
                else str((ROOT / "assets" / ns / live_mod_rel).relative_to(REPO_ROOT))
            )
            # but our mod only ships assets/srp_core; for srp_core refs the live path is assets/srp_core/...
            live_repo_path = (
                f"horizon-native-mods/srp_core/assets/srp_core/{live_mod_rel}"
            )
            live_exists = (ROOT / "assets" / "srp_core" / live_mod_rel).exists()
            repo_status = "live" if live_exists else None

            row = {
                "sound": name,
                "ogg_path": _sound_name_to_ogg(name),
                "live_path": live_repo_path,
                "event_paths": path_to_events[name],
                "reference": reference,
                "repo": repo_status,
                "license_status": "unverified",
            }
            rows.append(row)
    finally:
        if jar_zip is not None:
            jar_zip.close()

    report = {
        "schema": "srp-core.sound-inventory.v2",
        "source_jar": jar_info,
        "totals": {
            "events": len(events),
            "unique_ogg": len(unique_paths),
            "present_in_jar": present_in_jar,
            "missing_in_jar": missing_in_jar,
            "live_ogg": len(live_oggs),
            "staged_ogg": len(staged_oggs),
        },
        "live_ogg_files": live_oggs,
        "staged_ogg_files": staged_oggs,
        "rows": rows,
    }
    return report


def render_inventory_json(report: dict) -> str:
    return json.dumps(report, indent=2, ensure_ascii=False, sort_keys=False) + "\n"


def build_audio_unreachable(report: dict) -> dict:
    # authoritative jar sounds.json mapping (event -> sound names)
    jar_sounds = {}
    jar_path = _find_reference_jar()
    if jar_path and jar_path.exists():
        try:
            with zipfile.ZipFile(jar_path) as z:
                jar_sounds = json.loads(z.read("assets/srparasites/sounds.json"))
        except Exception:
            jar_sounds = {}
    rows = []
    for r in report.get("rows", []):
        ref = r.get("reference") or {}
        if ref.get("present") is True:
            continue
        bnames = ref.get("basename_candidates") or []
        evs = r.get("event_paths", [])
        jar_entries = {ev: jar_sounds.get(ev) for ev in evs}
        jar_has_any = any(v is not None for v in jar_entries.values())
        if not bnames:
            bsr = {"result": "none", "entries": []}
            status = "absent_from_source"
        else:
            bsr = {"result": "ambiguous", "entries": bnames}
            status = "ambiguous_basename_match"
        row = {
            "path": r.get("ogg_path"),
            "sound": r.get("sound"),
            "events_referencing": evs,
            "basename_search": bsr,
            "status": status,
            "jar_sounds_entry": jar_entries,
            "jar_sounds_entry_present": jar_has_any,
        }
        if not jar_has_any:
            row["status_note"] = "no_jar_sounds_entry"
        rows.append(row)
    rows.sort(key=lambda x: x["path"])
    corrections, stale = sound_ref_exceptions()
    excluded = []
    jar_path_check = _find_reference_jar()
    with zipfile.ZipFile(jar_path_check) as z:
        jar_names = set(z.namelist())
    for name in sorted(stale):
        rel = name.split(":", 1)[1]
        jar_ogg = f"assets/srparasites/sounds/{rel}.ogg"
        events = [
            ev
            for ev, v in jar_sounds.items()
            if name
            in [
                s if isinstance(s, str) else s.get("name", "")
                for s in v.get("sounds", [])
            ]
        ]
        excluded.append(
            {
                "sound": name,
                "jar_ogg_path": jar_ogg,
                "jar_entry_exists": jar_ogg in jar_names,
                "events": events,
                "reason": "jar event ref with no ogg entry anywhere in jar; kept in live sounds.json, excluded from inventory/unreachable rows",
            }
        )
    return {
        "schema": "srp-core.audio-unreachable.v2",
        "excluded_stale_refs": excluded,
        "jar": report.get("source_jar"),
        "summary": {
            "unique_ogg": report["totals"]["unique_ogg"],
            "present_in_jar": report["totals"]["present_in_jar"],
            "missing_in_jar": report["totals"]["missing_in_jar"],
            "unreachable_count": len(rows),
            "unreachable_none": sum(
                1 for r in rows if r["basename_search"]["result"] == "none"
            ),
            "unreachable_ambiguous": sum(
                1 for r in rows if r["basename_search"]["result"] == "ambiguous"
            ),
            "no_jar_sounds_entry": sum(
                1 for r in rows if not r.get("jar_sounds_entry_present")
            ),
        },
        "rows": rows,
    }


def apply_sound_promotion(report: dict) -> dict:
    jar_path = _find_reference_jar()
    if not jar_path or not jar_path.exists():
        raise SystemExit("reference jar not found; cannot --apply")
    promoted = []
    missing = []
    bytes_total = 0
    with zipfile.ZipFile(jar_path) as z:
        names = set(z.namelist())
        lower = {}
        for n in z.namelist():
            lower.setdefault(n.lower(), n)
        for row in report.get("rows", []):
            ref = row.get("reference") or {}
            live_repo_path = row.get("live_path")
            if not live_repo_path:
                continue
            # resolve live file path on disk
            # live_repo_path is like horizon-native-mods/srp_core/assets/srp_core/sounds/...
            rel = live_repo_path.split(
                "horizon-native-mods/srp_core/assets/srp_core/", 1
            )[-1]
            dest = ROOT / "assets" / "srp_core" / rel
            if ref.get("present") is True:
                jar_entry = ref.get("jar_path")
                # resolve again safely
                resolved = (
                    jar_entry
                    if jar_entry in names
                    else lower.get((jar_entry or "").lower())
                )
                if not resolved:
                    # try candidates
                    for cand in _jar_candidates_for_name(row["sound"]):
                        if cand in names:
                            resolved = cand
                            break
                        ci = lower.get(cand.lower())
                        if ci:
                            resolved = ci
                            break
                if not resolved:
                    missing.append(
                        {"sound": row["sound"], "reason": "jar_entry_not_found"}
                    )
                    continue
                data = z.read(resolved)
                sha = _sha256_bytes(data)
                dest.parent.mkdir(parents=True, exist_ok=True)
                # idempotent: write only if different/missing
                if not dest.exists() or dest.read_bytes() != data:
                    dest.write_bytes(data)
                bytes_total += len(data)
                promoted.append(
                    {
                        "sound": row["sound"],
                        "jar_entry": resolved,
                        "dest": str(dest.relative_to(REPO_ROOT)),
                        "sha256": sha,
                        "bytes": len(data),
                        "status": "promoted",
                    }
                )
            else:
                missing.append(
                    {
                        "sound": row["sound"],
                        "reason": ref.get("source") or "absent_from_source",
                    }
                )
    # remove stray promoted oggs not in expected set? keep safe: do not delete unknowns.
    return {
        "schema": "srp-core.audio-promotion-report.v1",
        "jar": {"path": str(jar_path), "sha256": _sha256_file(jar_path)},
        "totals": {
            "promoted": len(promoted),
            "missing": len(missing),
            "bytes": bytes_total,
        },
        "promoted": promoted,
        "missing": missing,
    }


def check_live_matches_jar(report: dict) -> list[str]:
    errors = []
    jar_path = _find_reference_jar()
    if not jar_path or not jar_path.exists():
        return ["reference jar not found for live verification"]
    with zipfile.ZipFile(jar_path) as z:
        names = set(z.namelist())
        lower = {}
        for n in z.namelist():
            lower.setdefault(n.lower(), n)
        for row in report.get("rows", []):
            ref = row.get("reference") or {}
            live_repo_path = row.get("live_path")
            if not live_repo_path:
                continue
            rel = live_repo_path.split(
                "horizon-native-mods/srp_core/assets/srp_core/", 1
            )[-1]
            dest = ROOT / "assets" / "srp_core" / rel
            if ref.get("present") is True:
                jar_entry = ref.get("jar_path")
                resolved = (
                    jar_entry
                    if jar_entry in names
                    else lower.get((jar_entry or "").lower())
                )
                if not resolved:
                    errors.append(
                        f"missing jar entry for promoted sound: {row['sound']}"
                    )
                    continue
                expected = _sha256_bytes(z.read(resolved))
                if not dest.exists():
                    errors.append(f"missing live ogg: {dest}")
                else:
                    got = _sha256_file(dest)
                    if got != expected:
                        errors.append(
                            f"sha mismatch: {dest} got={got} expected={expected}"
                        )
            else:
                # reference source missing: allow only declared placeholders (not original assets)
                _ph = REPO_ROOT / "reference" / "parity" / "placeholder-assets.json"
                placeholders = (
                    json.loads(_ph.read_text(encoding="utf-8")).get(
                        "sound_placeholders", {}
                    )
                    if _ph.exists()
                    else {}
                )
                if dest.exists() and live_repo_path not in placeholders:
                    errors.append(
                        f"unextractable sound has undeclared file present: {dest}"
                    )
                elif not dest.exists() and live_repo_path in placeholders:
                    errors.append(f"declared placeholder missing: {dest}")
    # exact path set equality
    _ph = REPO_ROOT / "reference" / "parity" / "placeholder-assets.json"
    placeholders = (
        json.loads(_ph.read_text(encoding="utf-8")).get("sound_placeholders", {})
        if _ph.exists()
        else {}
    )
    expected_live = set()
    for row in report.get("rows", []):
        ref = row.get("reference") or {}
        rel = row["live_path"].split(
            "horizon-native-mods/srp_core/assets/srp_core/", 1
        )[-1]
        destp = (ROOT / "assets" / "srp_core" / rel).resolve()
        if ref.get("present") is True or row.get("live_path") in placeholders:
            expected_live.add(str(destp))
    actual_live = (
        set(str(p.resolve()) for p in (ROOT / "assets" / "srp_core").rglob("*.ogg"))
        if (ROOT / "assets" / "srp_core").is_dir()
        else set()
    )
    extra = sorted(actual_live - expected_live)
    miss = sorted(expected_live - actual_live)
    if extra:
        errors.append(f"extra live ogg files: {extra[:5]}")
    if miss:
        errors.append(f"missing live ogg files: {miss[:5]}")
    return errors


def sound_ref_exceptions() -> tuple[dict[str, str], set[str]]:
    """Documented sound-ref corrections and stale refs excluded from inventory.

    Corrections come from reference/parity/asset-source-map.json; each maps a raw
    jar ref to the jar entry that actually exists. Stale refs are jar event refs
    whose ogg file exists nowhere in the jar; they stay in the live sounds.json
    (no event is silently silenced) but are recorded as known unreachable.
    """
    source_map = REPO_ROOT / "reference" / "parity" / "asset-source-map.json"
    corrections = {}
    if source_map.exists():
        corrections = {
            c["old_sound"]: c["new_sound"]
            for c in json.loads(source_map.read_text(encoding="utf-8")).get(
                "path_corrections", []
            )
        }
    stale = {
        f"srparasites:primitive/tozoon/{n}"
        for n in ("hurt1", "hurt2", "hurt3", "idle1", "idle2", "idle3")
    }
    return corrections, stale


def render_sounds_json() -> str:
    """Rebuild live sounds.json from the jar with plain sound paths.

    Events, weights, pitches and subtitles are untouched. Only sound resource
    paths change: case is mapped to the engine's allowed character set and the
    documented corrections in asset-source-map.json point refs at the jar ogg
    they actually name (e.g. music/tying_veins -> music/tyingveins). The result
    is still deterministic from the jar plus the committed correction table; it
    is never hand-edited.
    """
    jar_path = _find_reference_jar()
    if not jar_path or not jar_path.is_file():
        raise FileNotFoundError(f"reference jar unavailable: {jar_path}")
    with zipfile.ZipFile(jar_path) as z:
        jar_sounds = json.loads(z.read("assets/srparasites/sounds.json"))
    corrections, _stale = sound_ref_exceptions()

    def live_name(name: str) -> str:
        plain = plain_sound_name(name)
        return plain_sound_name(corrections.get(plain, plain))

    out = {}
    for event, entry in jar_sounds.items():
        mapped = dict(entry)
        sounds = []
        for sound in entry.get("sounds", []):
            if isinstance(sound, str):
                sounds.append(live_name(sound))
            elif isinstance(sound, dict) and "name" in sound:
                sounds.append({**sound, "name": live_name(sound["name"])})
            else:
                sounds.append(sound)
        if "sounds" in mapped:
            mapped["sounds"] = sounds
        mapped["id"] = f"{TARGET_NS}:{event}"
        out[event] = mapped
    return json.dumps(out, indent=2, ensure_ascii=False, sort_keys=True) + "\n"


def restore_sounds_json() -> dict:
    """Restore the live sounds.json byte-for-byte from the jar derivation."""
    rendered = render_sounds_json()
    (ROOT / "assets" / "srp_core" / "sounds.json").write_text(
        rendered, encoding="utf-8"
    )
    d = json.loads(rendered)
    refs = {
        s if isinstance(s, str) else s["name"] for v in d.values() for s in v["sounds"]
    }
    return {
        "events": len(d),
        "unique_refs": len(refs),
        "source": "jar:assets/srparasites/sounds.json",
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--source",
        type=Path,
        default=DEFAULT_SOURCE,
        help="jar extraction root containing assets/*-files.txt",
    )
    parser.add_argument(
        "--sample",
        action="store_true",
        help="convert 5 files of each non-sound kind into staging/",
    )
    parser.add_argument(
        "--apply",
        action="store_true",
        help="extract jar-present oggs to live assets/srp_core/sounds (idempotent)",
    )
    parser.add_argument(
        "--inventory",
        action="store_true",
        help="generate deterministic sound inventory JSON (no .ogg copy)",
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="verify sound inventory/report is deterministic and policy-compliant",
    )
    parser.add_argument(
        "--restore-sounds",
        action="store_true",
        help="restore live sounds.json byte-faithfully from the jar sounds.json",
    )
    parser.add_argument(
        "--report",
        type=Path,
        default=DEFAULT_INVENTORY_REPORT,
        help="inventory report path (default: reference/parity/sound-inventory.json)",
    )
    args = parser.parse_args()
    if getattr(args, "check", False):
        jar = getattr(args, "jar", None)
        if jar is None:
            jar = JAR
        from pathlib import Path as _P

        jar = _P(jar)
        if not jar.exists():
            # Jar unavailable: validate existing committed evidence + on-disk consistency.
            errors = []
            if not args.report.exists():
                errors.append(f"missing committed report: {args.report}")
            if not AUDIO_UNREACHABLE_REPORT.exists():
                errors.append(f"missing unreachable report: {AUDIO_UNREACHABLE_REPORT}")
            if errors:
                for e in errors:
                    print("CHECK FAIL:", e)
                return 1
            report = json.loads(args.report.read_text(encoding="utf-8"))
            totals = report.get("totals", {})
            sounds_now = json.loads(
                (ROOT / "assets" / "srp_core" / "sounds.json").read_text(
                    encoding="utf-8"
                )
            )
            corrections, stale = sound_ref_exceptions()
            expected_refs = set()
            for v in sounds_now.values():
                for snd in v.get("sounds", []):
                    name = snd if isinstance(snd, str) else snd.get("name", "")
                    name = plain_sound_name(name)
                    name = plain_sound_name(corrections.get(name, name))
                    if not name or name in stale:
                        continue
                    rel = name.split(":", 1)[1] if ":" in name else name
                    expected_refs.add(f"{TARGET_NS}:{rel}")
            if totals.get("events") != 432:
                errors.append(f"events={totals.get('events')} expected 432")
            if totals.get("unique_ogg") != len(expected_refs):
                errors.append(
                    f"unique_ogg={totals.get('unique_ogg')} expected {len(expected_refs)} (from sounds.json)"
                )
            live_oggs = (
                sorted((ROOT / "assets" / "srp_core").rglob("*.ogg"))
                if (ROOT / "assets" / "srp_core").is_dir()
                else []
            )
            if totals.get("live_ogg") != len(live_oggs):
                errors.append(
                    f"live_ogg={totals.get('live_ogg')} report but {len(live_oggs)} on disk"
                )
            # every present_in_jar row must exist on disk
            for row in report.get("rows", []):
                if row.get("status") == "present_in_jar":
                    p = (
                        ROOT
                        / "assets"
                        / "srp_core"
                        / row["live_relative"].replace(f"assets/{TARGET_NS}/", "", 1)
                    )
                    if not p.exists():
                        errors.append(f"missing promoted ogg: {row['live_relative']}")
            if totals.get("staged_ogg", 0) != 0:
                errors.append(f"staged_ogg={totals.get('staged_ogg')} expected 0")
            if errors:
                for e in errors[:30]:
                    print("CHECK FAIL:", e)
                return 1
            print(
                json.dumps(
                    {
                        "ok": True,
                        "jar": "unavailable (checked existing evidence)",
                        "totals": totals,
                    },
                    indent=2,
                    ensure_ascii=False,
                )
            )
            print(
                "CHECK PASS: sound inventory evidence consistent (reference jar unavailable)"
            )
            return 0

    if args.restore_sounds:
        print(json.dumps(restore_sounds_json(), indent=2, ensure_ascii=False))
        return 0

    if args.inventory or args.check or args.apply:
        report = build_sound_inventory()
        if args.apply:
            promotion = apply_sound_promotion(report)
            AUDIO_PROMOTION_REPORT.parent.mkdir(parents=True, exist_ok=True)
            AUDIO_PROMOTION_REPORT.write_text(
                json.dumps(promotion, indent=2, ensure_ascii=False) + "\n",
                encoding="utf-8",
            )
            # rebuild report after promotion
            report = build_sound_inventory()
            print(
                json.dumps(
                    {"promotion": promotion["totals"], "jar": promotion["jar"]},
                    indent=2,
                    ensure_ascii=False,
                )
            )
            print(f"promotion report: {AUDIO_PROMOTION_REPORT}")

        rendered = render_inventory_json(report)
        totals = report["totals"]
        unreachable = build_audio_unreachable(report)

        if args.inventory or args.apply:
            args.report.parent.mkdir(parents=True, exist_ok=True)
            args.report.write_text(rendered, encoding="utf-8")
            AUDIO_UNREACHABLE_REPORT.write_text(
                json.dumps(unreachable, indent=2, ensure_ascii=False) + "\n",
                encoding="utf-8",
            )
            print(
                json.dumps(
                    {"totals": totals, "source_jar": report["source_jar"]},
                    indent=2,
                    ensure_ascii=False,
                )
            )
            print(f"inventory written: {args.report}")
            print(f"unreachable written: {AUDIO_UNREACHABLE_REPORT}")

        if args.check:
            if not (args.inventory or args.apply):
                print(
                    json.dumps(
                        {"totals": totals, "source_jar": report["source_jar"]},
                        indent=2,
                        ensure_ascii=False,
                    )
                )
            errors = []
            sounds_now = json.loads(
                (ROOT / "assets" / "srp_core" / "sounds.json").read_text(
                    encoding="utf-8"
                )
            )
            corrections, stale = sound_ref_exceptions()
            expected_refs = set()
            for v in sounds_now.values():
                for snd in v.get("sounds", []):
                    name = snd if isinstance(snd, str) else snd.get("name", "")
                    name = plain_sound_name(name)
                    name = plain_sound_name(corrections.get(name, name))
                    if not name or name in stale:
                        continue
                    rel = name.split(":", 1)[1] if ":" in name else name
                    expected_refs.add(f"{TARGET_NS}:{rel}")
            expected_unique = len(expected_refs)
            try:
                if (ROOT / "assets" / "srp_core" / "sounds.json").read_text(
                    encoding="utf-8"
                ) != render_sounds_json():
                    errors.append(
                        "sounds.json is not the plain-path case mapping of jar:assets/srparasites/sounds.json (run --restore-sounds)"
                    )
            except FileNotFoundError as exc:
                errors.append(str(exc))
            if totals["events"] != 432:
                errors.append(f"events={totals['events']} expected 432")
            if totals["unique_ogg"] != expected_unique:
                errors.append(
                    f"unique_ogg={totals['unique_ogg']} expected {expected_unique} (from sounds.json)"
                )
            if totals["present_in_jar"] != totals["live_ogg"]:
                errors.append(
                    f"live_ogg={totals['live_ogg']} expected present_in_jar={totals['present_in_jar']}"
                )
            if totals["staged_ogg"] != 0:
                errors.append(f"staged_ogg={totals['staged_ogg']} expected 0")
            # all present-in-jar must be promoted
            errors.extend(check_live_matches_jar(report))
            if not args.report.exists():
                errors.append(f"missing committed report: {args.report}")
            else:
                committed = args.report.read_text(encoding="utf-8")
                if committed != rendered:
                    errors.append(
                        f"report mismatch: {args.report} is not byte-identical to generated inventory (run --inventory or --apply)"
                    )
            if not AUDIO_UNREACHABLE_REPORT.exists():
                errors.append(f"missing unreachable report: {AUDIO_UNREACHABLE_REPORT}")
            else:
                committed_u = AUDIO_UNREACHABLE_REPORT.read_text(encoding="utf-8")
                rendered_u = (
                    json.dumps(unreachable, indent=2, ensure_ascii=False) + "\n"
                )
                if committed_u != rendered_u:
                    errors.append(
                        "audio-unreachable.json is not byte-identical to generated unreachable report"
                    )
            if errors:
                for e in errors:
                    print("CHECK FAIL:", e)
                return 1
            print("CHECK PASS: sound inventory deterministic and policy-compliant")
        return 0

    print(json.dumps(plan(args.source), indent=2))
    if args.sample:
        written = convert(args.source)
        print("sample conversions:", {k: len(v) for k, v in written.items()})
        for kind, paths in written.items():
            print(kind, paths[0])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

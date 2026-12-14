#!/usr/bin/env python3
"""Deterministic asset manifest (inventory only, no binary extraction/copy).

Scans disk for block/item/sound assets referenced by generated SRP data.
Outputs reference/parity/assets-manifest.json.

Usage:
  python3 tools/asset_manifest.py [--check]
"""
from __future__ import annotations
import argparse, hashlib, json, sys, zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MOD = ROOT / "horizon-native-mods" / "srp_core"
DATA = MOD / "data" / "srp_core"
ASSETS = MOD / "assets" / "srp_core"
STAGED = DATA / "staging" / "assets-converted" / "assets" / "srp_core"  # legacy name kept for STAGED.exists() checks below
STAGED_CONVERTED = DATA / "staging" / "assets-converted" / "assets" / "srp_core"
STAGED_EXTRACTED = DATA / "staging" / "assets-extracted" / "assets" / "srp_core"
SOUNDS_JSON = ASSETS / "sounds.json"
OUT = ROOT / "reference" / "parity" / "assets-manifest.json"
EXTRACTION_REPORT = ROOT / "reference" / "parity" / "extraction-report.json"
CONVERSION_REPORT = ROOT / "reference" / "parity" / "conversion-report.json"
LANDING_GAPS = ROOT / "reference" / "parity" / "landing-gaps.json"
INVENTORY = ROOT / "reference" / "parity" / "sound-inventory.json"
STALE_IDS = ROOT / "reference" / "parity" / "reference-stale-lang-ids.json"
JAR = Path("/tmp/srp-ref/SRParasites-1.10.9.jar")

SCHEMA = 3
GENERATOR = "tools/asset_manifest.py"


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def load_json(p: Path):
    return json.loads(p.read_text())


def list_ids(dirpath: Path) -> list[str]:
    return sorted(p.stem for p in dirpath.glob("*.json"))


def sound_ogg_refs() -> list[str]:
    # sound-inventory.json is the normalized authority: live sounds.json can carry raw
    # srparasites: ref names and documented path aliases, which the inventory resolves.
    inv = load_json(INVENTORY)
    return sorted("srp_core:" + r["ogg_path"].removeprefix("assets/srp_core/sounds/")[:-4]
                  for r in inv.get("rows", []) if r.get("ogg_path"))


def rel_live(p: Path) -> str:
    return p.relative_to(MOD).as_posix()


def live_lookup() -> dict[str, str]:
    out = {}
    if ASSETS.exists():
        for p in sorted(ASSETS.rglob("*")):
            if p.is_file():
                out[rel_live(p)] = rel_live(p)
    return out


def staged_lookup(root: Path) -> dict[str, str]:
    out = {}
    if not root.exists():
        return out
    for p in sorted(root.rglob("*")):
        if p.is_file():
            rest = p.relative_to(root).as_posix()
            out[f"assets/srp_core/{rest}"] = rel_live(p)
    return out


def find_asset_json(live_equiv: str, staged_converted: dict[str, str], staged_extracted: dict[str, str], live: dict[str, str]) -> Path | None:
    # prefer live, then converted, then extracted
    if live_equiv in live:
        return MOD / live[live_equiv]
    if live_equiv in staged_converted:
        return MOD / staged_converted[live_equiv]
    if live_equiv in staged_extracted:
        return MOD / staged_extracted[live_equiv]
    return None


def norm_model_id(model: str) -> str | None:
    if not model or not isinstance(model, str):
        return None
    if ":" in model:
        ns, path = model.split(":", 1)
    else:
        ns, path = "minecraft", model
    if ns != "srp_core":
        return None  # external (minecraft:...)
    return f"assets/srp_core/models/{path}.json"


def norm_texture_id(tex: str) -> str | None:
    if not tex or not isinstance(tex, str):
        return None
    if tex.startswith("#"):
        return None  # reference
    if ":" in tex:
        ns, path = tex.split(":", 1)
    else:
        ns, path = "minecraft", tex
    if ns != "srp_core":
        return None
    return f"assets/srp_core/textures/{path}.png"


def parse_blockstate_models(p: Path) -> set[str]:
    out = set()
    try:
        d = load_json(p)
    except Exception:
        return out
    def add_model(v):
        if isinstance(v, str):
            out.add(v)
        elif isinstance(v, dict):
            m = v.get("model")
            if isinstance(m, str):
                out.add(m)
        elif isinstance(v, list):
            for it in v:
                add_model(it)
    if isinstance(d.get("variants"), dict):
        for v in d["variants"].values():
            add_model(v)
    if isinstance(d.get("multipart"), list):
        for part in d["multipart"]:
            add_model(part.get("apply"))
    return out


def parse_model(p: Path) -> tuple[str | None, list[str]]:
    try:
        d = load_json(p)
    except Exception:
        return None, []
    parent = d.get("parent") if isinstance(d.get("parent"), str) else None
    textures = []
    if isinstance(d.get("textures"), dict):
        for v in d["textures"].values():
            if isinstance(v, str):
                textures.append(v)
    return parent, textures


def walk_model(model_path: str, staged_converted: dict[str,str], staged_extracted: dict[str,str], live: dict[str,str], rows: dict, required_by: str, seen: set[str]):
    if model_path in seen:
        return
    seen.add(model_path)
    key = ("model", model_path)
    row = rows.get(key)
    exists = find_asset_json(model_path, staged_converted, staged_extracted, live)
    if row is None:
        rows[key] = {
            "kind": "model",
            "id": model_path,
            "path": model_path,
            "required_by": [required_by],
            "staged": staged_converted.get(model_path),
            "staged_extracted": staged_extracted.get(model_path),
            "live": live.get(model_path),
            "source_provenance": "srp-1.12.2-reference-derived (conversion needed)",
            "license_status": "unverified",
            "blocker": None if exists else "missing-required",
        }
    else:
        if required_by not in row["required_by"]:
            row["required_by"].append(required_by)
        row.setdefault("staged_extracted", staged_extracted.get(model_path))
        row.setdefault("staged", staged_converted.get(model_path))
    if not exists:
        return
    parent, textures = parse_model(exists)
    # parent chain
    if parent:
        parent_path = norm_model_id(parent)
        if parent_path:
            walk_model(parent_path, staged_converted, staged_extracted, live, rows, f"parent:{model_path}", seen)
    for tex in textures:
        tex_path = norm_texture_id(tex)
        if not tex_path:
            continue
        tkey = ("texture", tex_path)
        tex_exists = (tex_path in live) or (tex_path in staged_converted) or (tex_path in staged_extracted)
        if tkey not in rows:
            rows[tkey] = {
                "kind": "texture",
                "id": tex_path,
                "path": tex_path,
                "required_by": [f"texture:{model_path}"],
                "staged": staged_converted.get(tex_path),
                "staged_extracted": staged_extracted.get(tex_path),
                "live": live.get(tex_path),
                "source_provenance": "srp-1.12.2-reference-derived (conversion needed)",
                "license_status": "unverified",
                "blocker": None if tex_exists else "missing-required",
            }
        else:
            req = f"texture:{model_path}"
            if req not in rows[tkey]["required_by"]:
                rows[tkey]["required_by"].append(req)
            rows[tkey].setdefault("staged_extracted", staged_extracted.get(tex_path))
            rows[tkey].setdefault("staged", staged_converted.get(tex_path))


def jar_index() -> tuple[dict[str, dict], bool]:
    idx = {}
    available = JAR.exists()
    if not available:
        return idx, False
    with zipfile.ZipFile(JAR) as z:
        for info in z.infolist():
            if info.is_dir():
                continue
            name = info.filename
            if not (name.startswith("assets/") and (name.endswith('.ogg') or name.endswith('.png') or name.endswith('.json') or name.endswith('.mcmeta'))):
                continue
            b = z.read(info)
            idx[name] = {"sha256": sha256_bytes(b), "bytes": len(b)}
    return idx, True


def attach_provenance(rows: list[dict], staged_converted: dict[str,str], staged_extracted: dict[str,str], live: dict[str,str], jar: dict[str,dict], jar_available: bool, extraction_by_path: dict[str,dict]) -> None:
    jar_lower = {name.lower(): name for name in jar}
    for r in rows:
        path = r["path"]
        r["live"] = live.get(path)
        r["staged"] = staged_converted.get(path)  # converted staging (legacy field name)
        r["staged_extracted"] = staged_extracted.get(path)
        ex = extraction_by_path.get(path)
        r["extraction_status"] = (ex or {}).get("status")
        # provenance: jar sha256 for extracted/shared-derived rows when available
        prov = None
        if ex and ex.get("status") in ("extracted", "covered_by_shared_source"):
            prov = {
                "jar": str(JAR),
                "jar_sha256": (ex.get("jar_sha256") or (jar.get((ex.get("jar_entry") or ""), {}) or {}).get("sha256")),
                "jar_entry": ex.get("jar_entry"),
                "extraction_reason": ex.get("reason"),
            }
            if ex.get("status") == "covered_by_shared_source":
                prov["shared_source"] = ex.get("shared_source")
                prov["variant_key"] = ex.get("variant_key")
        r["provenance"] = prov

        ref = None
        if jar_available:
            candidates = [path]
            if path.startswith("assets/srp_core/"):
                candidates.append("assets/srparasites/" + path[len("assets/srp_core/"):])
            found = None
            for c in candidates:
                if c in jar:
                    found = {"available": True, "present": True, "jar_path": c, **jar[c]}
                    break
            if found is None:
                # A plain live path can differ in case from the jar entry; keep the
                # jar spelling only as provenance, never as the live resource path.
                for c in candidates:
                    jar_name = jar_lower.get(c.lower())
                    if jar_name:
                        found = {"available": True, "present": True, "jar_path": jar_name, **jar[jar_name]}
                        break
            if found is None:
                ref = {"available": True, "present": False, "jar_path": candidates[-1], "sha256": None, "bytes": None}
            else:
                ref = found
        else:
            ref = {"available": False, "present": None, "jar_path": None, "sha256": None, "bytes": None}
        r["reference"] = ref

        # staged_kind by coverage order: live > converted > extracted > shared-derived > null
        if r.get("live"):
            r["staged_kind"] = "live"
        elif r.get("staged"):
            r["staged_kind"] = "converted"
        elif r.get("staged_extracted"):
            # if extraction report says shared-derived, keep that semantic
            r["staged_kind"] = "shared-derived" if (ex and ex.get("status") == "covered_by_shared_source") else "extracted"
        elif ex and ex.get("status") == "covered_by_shared_source":
            r["staged_kind"] = "shared-derived"
        else:
            r["staged_kind"] = None

        # blocker/status normalization
        if r.get("source_provenance") == "repo-authored":
            r["license_status"] = "repo-authored"
            r["blocker"] = None
            continue
        if (r.get("source_provenance") or "").startswith("reference-stale"):
            r["license_status"] = "reference-stale"
            r["parity_gap_classification"] = "reference_stale_lang_key"
            r["blocker"] = None
            continue
        r.setdefault("license_status", "unverified")
        if r["kind"] == "sound" and path.endswith('.ogg'):
            if r["reference"] and r["reference"].get("present"):
                r["blocker"] = "present in reference jar but no ogg shipped; redistribution/license unverified"
            elif r["reference"] and r["reference"].get("available"):
                r["blocker"] = "not found in reference jar; no ogg shipped; license unverified"
            else:
                r["blocker"] = "reference jar unavailable; no ogg shipped; license unverified"
        elif r.get("live"):
            r["blocker"] = "live present but license unverified"
        elif r.get("staged"):
            r["blocker"] = "staged only (not live); license unverified"
        elif r.get("staged_extracted"):
            r["blocker"] = "extracted only (not live); license unverified"
        elif ex and ex.get("status") == "covered_by_shared_source":
            r["blocker"] = "covered by shared source only (not live); license unverified"
        else:
            r["blocker"] = "missing-required"


def build_manifest() -> dict:
    block_ids = list_ids(DATA / "horizon" / "block")
    item_ids = list_ids(DATA / "horizon" / "item")
    ogg_refs = sound_ogg_refs()
    sound_events = len(load_json(SOUNDS_JSON))
    staged = staged_lookup(STAGED_CONVERTED)
    staged_extracted = staged_lookup(STAGED_EXTRACTED)
    staged_files = sum(1 for p in STAGED_CONVERTED.rglob('*') if p.is_file()) if STAGED_CONVERTED.exists() else 0
    live = live_lookup()
    jar, jar_available = jar_index()

    extraction_report = load_json(EXTRACTION_REPORT) if EXTRACTION_REPORT.exists() else {"rows": [], "totals": {}}
    conversion_report = load_json(CONVERSION_REPORT) if CONVERSION_REPORT.exists() else {}
    extraction_by_path = {r["path"]: r for r in extraction_report.get("rows", [])}
    jar_sha = extraction_report.get("jar", {}).get("sha256")
    for r in extraction_by_path.values():
        r.setdefault("jar_sha256", jar_sha)

    rows: dict[tuple[str,str], dict] = {}

    def add_row(kind, path, required_by, provenance="srp-1.12.2-reference-derived (conversion needed)", license_status="unverified", blocker="missing-required"):
        k=(kind,path)
        if k not in rows:
            rows[k] = {"kind":kind,"id":path,"path":path,"required_by":[required_by],"staged":staged.get(path),"staged_extracted":staged_extracted.get(path),"live":live.get(path),"source_provenance":provenance,"license_status":license_status,"blocker":blocker}
        else:
            if required_by not in rows[k]["required_by"]:
                rows[k]["required_by"].append(required_by)
            rows[k].setdefault("staged_extracted", staged_extracted.get(path))

    # repo-authored live assets
    add_row("lang", "assets/srp_core/lang/en_us.json", "repo", "repo-authored", "repo-authored", None)
    add_row("sound_event_registry", "assets/srp_core/sounds.json", "repo", "repo-authored", "repo-authored", None)

    # blocks
    referenced_block_models: set[str] = set()
    existing_blockstates = 0
    for bid in block_ids:
        bpath = f"assets/srp_core/blockstates/{bid}.json"
        add_row("blockstate", bpath, f"block:srp_core:{bid}")
        src = find_asset_json(bpath, staged, staged_extracted, live)
        if src:
            existing_blockstates += 1
            for m in sorted(parse_blockstate_models(src)):
                mp = norm_model_id(m)
                if mp:
                    referenced_block_models.add(mp)
                    walk_model(mp, staged, staged_extracted, live, rows, f"blockstate:{bpath}", set())

    # items
    stale_doc = load_json(STALE_IDS) if STALE_IDS.exists() else {"ids": []}
    stale_ids = {e["id"] for e in stale_doc.get("ids", []) if e.get("id")}
    stale_provenance = "reference-stale lang key (unregistered in Forge reference)"
    referenced_item_models: set[str] = set()
    existing_item_models = 0
    for iid in item_ids:
        mpath = f"assets/srp_core/models/item/{iid}.json"
        referenced_item_models.add(mpath)
        provenance = stale_provenance if iid in stale_ids else "srp-1.12.2-reference-derived (conversion needed)"
        add_row("model", mpath, f"item:srp_core:{iid}", provenance)
        src = find_asset_json(mpath, staged, staged_extracted, live)
        if src:
            existing_item_models += 1
            walk_model(mpath, staged, staged_extracted, live, rows, f"item:srp_core:{iid}", set())
        else:
            tpath = f"assets/srp_core/textures/item/{iid}.png"
            add_row("texture", tpath, f"item:srp_core:{iid}", provenance)

    # sounds
    for ref in ogg_refs:
        ns, name = ref.split(":", 1) if ":" in ref else ("srparasites", ref)
        jar_path = f"assets/{ns}/sounds/{name}.ogg"
        add_row("sound", jar_path, f"sound_event_ref:{ref}", "srp-1.12.2-reference-jar audio (zapsplat credited upstream; redistribution unverified)", "unverified", "no ogg shipped; license/redistribution unverified")

    # include staged-only files not yet represented (converted + extracted)
    for root, label in [(STAGED_CONVERTED, "staging:assets-converted"), (STAGED_EXTRACTED, "staging:assets-extracted")]:
        if root.exists():
            for p in sorted(root.rglob("*")):
                if not p.is_file():
                    continue
                rest = p.relative_to(root).as_posix()
                live_equiv = f"assets/srp_core/{rest}"
                kind = "texture" if p.suffix == ".png" else ("model" if "/models/" in live_equiv else ("blockstate" if "/blockstates/" in live_equiv else "other"))
                add_row(kind, live_equiv, label)

    # missing texture refs from conversion report (status unknown in extraction join) as required rows
    missing_tex_refs = conversion_report.get("missing_texture_refs") or []
    added_missing_tex_refs = []
    for m in missing_tex_refs:
        expected = m.get("expected")
        if not expected:
            continue
        path = f"assets/srp_core/{expected}"
        ex = extraction_by_path.get(path)
        status = ex.get("status") if ex else "unknown"
        # "status unknown" means not present in extraction report rows
        if status != "unknown":
            continue
        if (("texture", path)) in rows:
            continue
        add_row("texture", path, f"converted_model_ref:{m.get('from','')}", "srp-1.12.2-reference-derived (missing; referenced by converted model)", "unverified", "missing-required")
        added_missing_tex_refs.append(path)

    # ensure every extraction-report row exists in manifest (cross-artifact consistency)
    for er in extraction_report.get("rows", []):
        pth = er.get("path"); kind = er.get("kind")
        if not pth or not kind: continue
        k=(kind,pth)
        if k not in rows:
            add_row(kind, pth, "extraction-report:row", "srp-1.12.2-reference-derived (conversion needed)", "unverified", "missing-required")

    row_list = list(rows.values())
    # normalize required_by
    for r in row_list:
        r["required_by"] = sorted(set(r["required_by"]))
    attach_provenance(row_list, staged, staged_extracted, live, jar, jar_available, extraction_by_path)
    row_list = sorted(row_list, key=lambda r: (r["kind"], r["path"]))

    # summaries
    by_kind = {}
    by_status = {}
    by_kind_required_missing = {}
    for r in row_list:
        by_kind[r["kind"]] = by_kind.get(r["kind"], 0) + 1
        by_status[r["license_status"]] = by_status.get(r["license_status"], 0) + 1
        if r.get("blocker") == "missing-required":
            by_kind_required_missing[r["kind"]] = by_kind_required_missing.get(r["kind"], 0) + 1

    # self-consistency checks
    referenced_model_paths = set()
    referenced_texture_paths = set()
    referenced_blockstate_paths = {f"assets/srp_core/blockstates/{bid}.json" for bid in block_ids}
    for r in row_list:
        if r["kind"] == "model" and (r["path"].startswith("assets/srp_core/models/")):
            if any(x.startswith("blockstate:") or x.startswith("item:") or x.startswith("parent:") or x.startswith("staging:") or x.startswith("converted_model_ref:") for x in r["required_by"]):
                referenced_model_paths.add(r["path"])
        if r["kind"] == "texture" and r["path"].startswith("assets/srp_core/textures/"):
            if any(x.startswith("texture:") or x.startswith("item:") or x.startswith("staging:") or x.startswith("converted_model_ref:") for x in r["required_by"]):
                referenced_texture_paths.add(r["path"])
    row_model_paths = {r["path"] for r in row_list if r["kind"] == "model" and r["path"].startswith("assets/srp_core/models/")}
    row_texture_paths = {r["path"] for r in row_list if r["kind"] == "texture" and r["path"].startswith("assets/srp_core/textures/")}
    row_blockstate_paths = {r["path"] for r in row_list if r["kind"] == "blockstate"}

    # extraction/conversion consistency
    ex_rows = extraction_report.get("rows", [])
    ex_by_path = {r["path"]: r for r in ex_rows}
    bmt_kinds = {"blockstate","model","texture"}
    satisfied = []
    missing_required_rows = []
    consistency_errors = []
    for r in row_list:
        if r["kind"] not in bmt_kinds: continue
        if (r.get("source_provenance") or "").startswith("reference-stale"):
            # Reference-stale lang keys never registered an item; not a port gap.
            continue
        is_satisfied = bool(r.get("live") or r.get("staged") or r.get("staged_extracted") or r.get("staged_kind") == "shared-derived")
        if is_satisfied: satisfied.append(r["path"])
        else: missing_required_rows.append(r["path"])
        ex = ex_by_path.get(r["path"])
        if ex:
            if ex["status"] == "extracted":
                if not (r.get("staged_extracted") or r.get("staged") or r.get("live")):
                    consistency_errors.append(f"extracted_but_no_file:{r['path']}")
                # file existence check for extracted
                if r.get("staged_extracted") and not (MOD / r["staged_extracted"]).exists():
                    consistency_errors.append(f"extracted_file_missing:{r['path']}")
            elif ex["status"] == "covered_by_shared_source":
                if r.get("staged_kind") != "shared-derived" and not (r.get("staged") or r.get("live")):
                    consistency_errors.append(f"shared_derived_not_marked:{r['path']}")
            elif ex["status"] in ("absent_no_source","ambiguous"):
                if is_satisfied and not (r.get("staged") or r.get("live")):
                    # satisfied only via extracted/shared would contradict; but absent means not extracted
                    pass
    # counts match extraction report for bmt
    stale_paths = {r["path"] for r in row_list if (r.get("source_provenance") or "").startswith("reference-stale")}
    ex_absent = sorted([r["path"] for r in ex_rows if r["status"] in ("absent_no_source","ambiguous") and r["path"] not in stale_paths])
    manifest_absent = sorted([p for p in missing_required_rows if p in ex_by_path and ex_by_path[p]["status"] in ("absent_no_source","ambiguous")])
    # rows absent in extraction report but satisfied in manifest via converted/live (not via our extraction) - acceptable
    manifest_absent_satisfied_by_converted = sorted([r["path"] for r in row_list if r["kind"] in bmt_kinds and r["path"] in ex_by_path and ex_by_path[r["path"]]["status"] in ("absent_no_source","ambiguous") and r["path"] not in set(missing_required_rows) and (r.get("staged") or r.get("live")) and not r.get("staged_extracted")])
    unknown_missing = sorted([p for p in missing_required_rows if p not in ex_by_path])
    ex_extracted_or_shared = [r for r in ex_rows if r["status"] in ("extracted","covered_by_shared_source")]
    missing_extracted_or_shared = []
    for er in ex_extracted_or_shared:
        row = m_by = None
    m_by = {r["path"]: r for r in row_list}
    for er in ex_extracted_or_shared:
        row = m_by.get(er["path"])
        if not row: missing_extracted_or_shared.append(er["path"]); continue
        if not (row.get("staged_extracted") or row.get("staged") or row.get("live") or row.get("staged_kind") == "shared-derived"):
            missing_extracted_or_shared.append(er["path"])
    absent_accounted_for = sorted(manifest_absent + manifest_absent_satisfied_by_converted) == ex_absent
    consistency = {
        "extraction_report_rows": len(ex_rows),
        "extraction_absent": len(ex_absent),
        "extraction_absent_reference_stale_excluded": len(stale_paths),
        "manifest_missing_required_bmt": len(missing_required_rows),
        "manifest_missing_required_unknown_not_in_extraction_report": len(unknown_missing),
        "manifest_missing_required_in_extraction_absent": len(manifest_absent),
        "manifest_extraction_absent_satisfied_by_converted_or_live": len(manifest_absent_satisfied_by_converted),
        "absent_accounted_for": absent_accounted_for,
        "extraction_absent_accounted_for": absent_accounted_for and not unknown_missing,
        "extracted_or_shared_all_satisfied_in_manifest": len(missing_extracted_or_shared) == 0,
        "extracted_or_shared_missing_in_manifest": missing_extracted_or_shared[:20],
        "extracted_or_shared_consistent": len(consistency_errors) == 0,
        "errors": consistency_errors[:20],
    }

    # landing gap classification (reference parity vs generated extension)
    landing_gaps = load_json(LANDING_GAPS) if LANDING_GAPS.exists() else {"rows":[]}
    gap_by_id = {(r.get("id"), r.get("kind")): r for r in landing_gaps.get("rows", [])}
    gap_ref_missing = [r for r in landing_gaps.get("rows", []) if r.get("classification") == "reference_exists_missing_assets"]
    gap_extension = [r for r in landing_gaps.get("rows", []) if r.get("classification") == "generated_extension"]
    # annotate rows
    for r in row_list:
        rid = (r.get("path") or "").split("/")[-1].rsplit(".",1)[0]
        kind = "blockstate" if r.get("kind")=="blockstate" else ("item_model" if r.get("kind")=="model" and "/item/" in (r.get("path") or "") else None)
        g = gap_by_id.get((rid, kind))
        if g and r.get("blocker") == "missing-required":
            r["parity_gap_classification"] = g.get("classification")
        else:
            r["parity_gap_classification"] = None

    expected_sound_ogg_refs = load_json(INVENTORY)["totals"]["unique_ogg"] if INVENTORY.exists() else 0
    summary = {
        "blocks": len(block_ids),
        "items": len(item_ids),
        "reference_stale_lang_ids_excluded": len(stale_ids),
        "sound_events": sound_events,
        "sound_ogg_refs": len(ogg_refs),
        "staged_converted_files": staged_files,
        "staged_extracted_files": sum(1 for p in STAGED_EXTRACTED.rglob('*') if p.is_file()) if STAGED_EXTRACTED.exists() else 0,
        "rows": len(row_list),
        "by_kind": dict(sorted(by_kind.items())),
        "by_license_status": dict(sorted(by_status.items())),
        "rows_with_staged_converted": sum(1 for r in row_list if r.get("staged")),
        "rows_with_staged_extracted": sum(1 for r in row_list if r.get("staged_extracted")),
        "rows_with_live": sum(1 for r in row_list if r.get("live")),
        "rows_satisfied_bmt": len(satisfied),
        "rows_missing_required_bmt": len(missing_required_rows),
        "rows_missing_required": sum(1 for r in row_list if r.get("blocker") == "missing-required"),
        "rows_missing_required_by_kind": dict(sorted(by_kind_required_missing.items())),
        "parity_missing_reference_exists_missing_assets": len(gap_ref_missing),
        "generated_extension_missing_assets": len(gap_extension),
        "rows_present_in_reference_jar": sum(1 for r in row_list if r.get("reference") and r["reference"].get("present")),
        "reference_jar_available": jar_available,
        "added_missing_texture_refs_unknown": len(added_missing_tex_refs),
        "coverage": {
            "blockstates_expected": len(block_ids),
            "blockstates_existing_live_or_staged": existing_blockstates,
            "block_model_refs_from_existing_blockstates": len(referenced_block_models),
            "item_models_expected": len(item_ids),
            "item_models_existing_live_or_staged": existing_item_models,
            "referenced_model_paths": len(referenced_model_paths),
            "referenced_texture_paths": len(referenced_texture_paths),
        },
        "reconcile": {
            "blocks_match": len(block_ids) == load_json(ROOT / "reference/spec/blocks.json")["block_count"],
            "items_match": len(item_ids) == 298,
            "sound_events_match": sound_events == 432,
            "sound_ogg_refs_match": len(ogg_refs) == expected_sound_ogg_refs and expected_sound_ogg_refs > 0,
            "all_required_blockstates_have_rows": referenced_blockstate_paths.issubset(row_blockstate_paths),
            "all_referenced_models_have_rows": referenced_model_paths.issubset(row_model_paths),
            "all_referenced_textures_have_rows": referenced_texture_paths.issubset(row_texture_paths),
            "extraction_consistent": consistency["absent_accounted_for"] and consistency["extraction_absent_accounted_for"] and consistency["extracted_or_shared_all_satisfied_in_manifest"] and consistency["extracted_or_shared_consistent"],
        },
        "extraction_consistency": consistency,
    }
    return {
        "schema": SCHEMA,
        "generated_by": GENERATOR,
        "distribution_scope": "local-only",
        "distribution_note": "Live promotion owner-requested for local use. Jar-derived assets remain license_status=unverified; not cleared for redistribution/packaging.",
        "summary": summary,
        "assets": row_list,
    }


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()
    manifest = build_manifest()
    text = json.dumps(manifest, indent=2, ensure_ascii=False) + "\n"
    if args.check:
        if not OUT.exists():
            print(f"MISSING: {OUT}")
            return 1
        existing = OUT.read_text()
        ok = existing == text
        s = manifest["summary"]
        # cross-artifact: sound ogg rows (excluding registry file) must match sound-inventory.json
        inv_path = ROOT / "reference/parity/sound-inventory.json"
        cross = {"checked": False}
        if inv_path.exists():
            inv = load_json(inv_path)
            inv_paths = sorted(r["ogg_path"] for r in inv.get("rows", []))
            inv_unique = inv.get("totals", {}).get("unique_ogg")
            manifest_sound_rows = sorted(r["path"] for r in manifest["assets"] if r["kind"] == "sound" and r["path"].endswith(".ogg"))
            cross = {
                "checked": True,
                "inventory_unique_ogg": inv_unique,
                "manifest_sound_ogg_rows": len(manifest_sound_rows),
                "count_match": inv_unique == len(manifest_sound_rows),
                "path_set_match": inv_paths == manifest_sound_rows,
            }
            if not cross["count_match"] or not cross["path_set_match"]:
                ok = False
        s["sound_inventory_crosscheck"] = cross
        print(json.dumps({"ok": ok, "summary": s}, indent=2, ensure_ascii=False))
        if not ok:
            if cross.get("checked") and (not cross.get("count_match") or not cross.get("path_set_match")):
                print("CROSSCHECK FAIL: sound ogg rows != sound-inventory.json unique_ogg/path set")
            else:
                print("MISMATCH: manifest is not byte-identical to regenerated output")
            return 1
        bad = [k for k,v in s["reconcile"].items() if not v]
        if bad:
            print("RECONCILE FAIL:", bad)
            return 1
        return 0
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(text)
    s = manifest["summary"]
    print(json.dumps({"ok": True, "wrote": str(OUT), "summary": s}, indent=2, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())


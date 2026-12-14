#!/usr/bin/env python3
"""Deterministic asset extraction from SRP 1.12.2 jar (no live-asset writes).

Reads reference/parity/assets-manifest.json and extracts referenced
blockstate/model/texture bytes into staging/assets-extracted/.
Writes reference/parity/extraction-report.json.

Usage:
  python3 tools/extract_assets.py [--check]
"""
from __future__ import annotations
import argparse, hashlib, json, sys, zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MOD = ROOT / "horizon-native-mods" / "srp_core"
MANIFEST = ROOT / "reference" / "parity" / "assets-manifest.json"
REPORT = ROOT / "reference" / "parity" / "extraction-report.json"
_JAR_CANDIDATES = [
    Path("/tmp/srp-ref/SRParasites-1.10.9.jar"),
    ROOT / "reference" / "SRParasites-1.10.9.jar",
    ROOT / "horizon-native-mods" / "srp_core" / "reference" / "SRParasites-1.10.9.jar",
]
JAR = next((p for p in _JAR_CANDIDATES if p.exists()), _JAR_CANDIDATES[0])
EXTRACT_ROOT = MOD / "data" / "srp_core" / "staging" / "assets-extracted"
SOURCE_MAP = ROOT / "reference" / "parity" / "asset-source-map.json"

KINDS = {"blockstate", "model", "texture"}
# Provenance selection must not depend on mutable manifest blockers: promotion to live
# changes the blocker but not the need for jar source evidence.
SELECT_KINDS = KINDS


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def load_json(p: Path):
    return json.loads(p.read_text())


def jar_entries(z: zipfile.ZipFile) -> dict[str, bytes]:
    out = {}
    for info in z.infolist():
        if info.is_dir():
            continue
        name = info.filename
        if name.startswith("assets/"):
            out[name] = z.read(info)
    return out


def build_basename_index(entries: dict[str, bytes]) -> dict[tuple[str, str], list[str]]:
    idx: dict[tuple[str, str], list[str]] = {}
    for name in entries:
        p = Path(name)
        key = (p.name, p.suffix.lower())
        idx.setdefault(key, []).append(name)
    for k in idx:
        idx[k] = sorted(idx[k])
    return idx


def norm_key(name: str) -> str:
    # normalize by lowercasing and stripping _ - / separators (and extension kept separate by caller)
    return "".join(ch for ch in name.lower() if ch not in "_-/")


def build_normalized_index(entries: dict[str, bytes]) -> dict[tuple[str, str], list[str]]:
    idx: dict[tuple[str, str], list[str]] = {}
    for name in entries:
        p = Path(name)
        key = (norm_key(p.stem), p.suffix.lower())
        idx.setdefault(key, []).append(name)
    for k in idx:
        idx[k] = sorted(set(idx[k]))
    return idx


def namespace_rewrites(path: str) -> list[str]:
    out = []
    if path.startswith("assets/srp_core/"):
        out.append("assets/srparasites/" + path[len("assets/srp_core/"):])
    if path.startswith("assets/srparasites/"):
        out.append("assets/srp_core/" + path[len("assets/srparasites/"):])
    return out


def load_source_map() -> dict[str, dict]:
    if not SOURCE_MAP.exists():
        return {}
    m = load_json(SOURCE_MAP)
    out = {}
    for r in m.get("rows", []):
        rp = r.get("repo_path") or r.get("path") or r.get("id")
        if rp:
            out[rp] = r
    return out


def parse_blockstate_models_from_bytes(b: bytes) -> set[str]:
    out = set()
    try:
        d = json.loads(b)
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


def parse_model_from_bytes(b: bytes) -> tuple[str | None, list[str]]:
    try:
        d = json.loads(b)
    except Exception:
        return None, []
    parent = d.get("parent") if isinstance(d.get("parent"), str) else None
    textures = []
    if isinstance(d.get("textures"), dict):
        for v in d["textures"].values():
            if isinstance(v, str):
                textures.append(v)
    return parent, textures


def model_id_to_jar_paths(model_id: str) -> list[str]:
    if not model_id or not isinstance(model_id, str):
        return []
    if ":" in model_id:
        ns, path = model_id.split(":", 1)
    else:
        ns, path = "minecraft", model_id
    return [f"assets/{ns}/models/{path}.json"]


def texture_id_to_jar_paths(tex: str) -> list[str]:
    if not tex or not isinstance(tex, str) or tex.startswith("#"):
        return []
    if ":" in tex:
        ns, path = tex.split(":", 1)
    else:
        ns, path = "minecraft", tex
    return [f"assets/{ns}/textures/{path}.png"]


def kind_dir(kind: str) -> str:
    return {"blockstate": "/blockstates/", "model": "/models/", "texture": "/textures/"}.get(kind, "/")


def filter_kind(kind: str, cands: list[str]) -> list[str]:
    kd = kind_dir(kind)
    out = [c for c in cands if kd in c]
    return out


def loose_norm(name: str) -> str:
    s = name.lower()
    # remove only harmless infix 'block' variants to catch harleskinn_block_slab -> harleskinn_slab
    for tok in ['_block_', '_block', 'block_']:
        s = s.replace(tok, '')
    s = s.replace('__', '_')
    return "".join(ch for ch in s if ch not in "_-/")


def reference_model_texture(row: dict, entries: dict[str, bytes]) -> tuple[str | None, str, list[str]]:
    """Exact provenance: a same-named jar model names the texture to use."""
    if row.get("kind") != "texture":
        return None, "", []
    stem = Path(row["path"]).stem
    models = sorted(n for n in entries if "/models/" in n and n.endswith(".json")
                    and Path(n).stem.lower() == stem.lower())
    for model in models:
        try:
            d = json.loads(entries[model])
        except Exception:
            continue
        textures = d.get("textures") if isinstance(d, dict) else None
        if not isinstance(textures, dict):
            continue
        for v in textures.values():
            if not isinstance(v, str) or v.startswith("#"):
                continue
            ns, path = (v.split(":", 1) if ":" in v else ("minecraft", v))
            for cand in (f"assets/{ns}/textures/{path}.png", f"assets/{ns.lower()}/textures/{path}.png"):
                if cand in entries:
                    return cand, "reference_model_texture", [model, v]
    return None, "", []


def resolve(row: dict, entries: dict[str, bytes], bindex: dict, nindex: dict, source_map: dict) -> tuple[str | None, str, list[str]]:
    path = row["path"]
    rid = row.get("id") or path
    kind = row.get("kind")
    # 1) source map first
    sm = source_map.get(path) or source_map.get(rid)
    if sm and sm.get("confidence") in {"exact", "namespace", "derived_model_ref"}:
        je = sm.get("jar_entry")
        if je and je in entries:
            return je, f"source_map:{sm.get('confidence')}", [je]
    # (a) exact reference.jar_path if present
    ref = row.get("reference") or {}
    jar_path = ref.get("jar_path")
    if ref.get("present") is True and jar_path and jar_path in entries:
        return jar_path, "reference.jar_path", [jar_path]
    if jar_path and jar_path in entries:
        return jar_path, "reference.jar_path_exists", [jar_path]
    # (b) namespace/path rewrite
    for cand in namespace_rewrites(path):
        if cand in entries:
            return cand, "namespace_rewrite", [cand]
    if jar_path:
        for cand in namespace_rewrites(jar_path):
            if cand in entries:
                return cand, "jar_path_rewrite", [cand]
    jar_entry, method, candidates = reference_model_texture(row, entries)
    if jar_entry:
        return jar_entry, method, candidates
    # (c) basename index (kind-filtered)
    p = Path(path)
    key = (p.name, p.suffix.lower())
    cands = filter_kind(kind, bindex.get(key, []))
    if len(cands) == 1:
        return cands[0], "basename_unique", cands
    if len(cands) > 1:
        # prefer same semantic subdir (block/blocks, item/items, particle, gui, entity, etc.)
        pparts = path.split('/')
        if len(pparts) >= 4:
            sub = pparts[3]  # e.g. block, item
            subalts = {sub, sub+'s', sub.rstrip('s')}
            preferred = [c for c in cands if any(f"/textures/{a}/" in c or f"/{a}/" in c.split('/textures/')[-1][:len(a)+1] for a in subalts)]
            if len(preferred) == 1:
                return preferred[0], "basename_unique_subdir", preferred
            if len(preferred) > 1:
                hashes = {sha256_bytes(entries[c]) for c in preferred}
                if len(hashes) == 1:
                    return sorted(preferred)[0], "basename_ambiguous_same_hash_subdir", sorted(preferred)
                cands = preferred
        hashes = {sha256_bytes(entries[c]) for c in cands}
        if len(hashes) == 1:
            return sorted(cands)[0], "basename_ambiguous_same_hash", sorted(cands)
        return None, "basename_ambiguous", cands
    # (d) normalized matching (kind-filtered)
    nkey = (norm_key(p.stem), p.suffix.lower())
    ncands = filter_kind(kind, nindex.get(nkey, []))
    if len(ncands) == 1:
        return ncands[0], "normalized_unique", ncands
    if len(ncands) > 1:
        hashes = {sha256_bytes(entries[c]) for c in ncands}
        if len(hashes) == 1:
            return sorted(ncands)[0], "normalized_ambiguous_same_hash", sorted(ncands)
        return None, "normalized_ambiguous", ncands
    # (e) loose normalized (remove block/double/half tokens)
    lkey = (loose_norm(p.stem), p.suffix.lower())
    lcands = [c for c in filter_kind(kind, list(entries.keys())) if (loose_norm(Path(c).stem), Path(c).suffix.lower()) == lkey]
    lcands = sorted(set(lcands))
    if len(lcands) == 1:
        return lcands[0], "loose_normalized_unique", lcands
    if len(lcands) > 1:
        hashes = {sha256_bytes(entries[c]) for c in lcands}
        if len(hashes) == 1:
            return sorted(lcands)[0], "loose_normalized_same_hash", sorted(lcands)
        # keep as ambiguous with candidates
    # (f) suffix/prefix variants for textures/models (drop _drop, _icon, try alternate dirs)
    if kind == 'texture':
        stem = p.stem
        # evidence-based renames (model layer0 points to standby)
        renames = {'weapon_bow':'weapon_bow_standby','weapon_bow_sentient':'weapon_bow_sentient_standby'}
        if stem in renames:
            an = renames[stem]
            acands = filter_kind('texture', bindex.get((an + p.suffix, p.suffix.lower()), []))
            if len(acands) == 1:
                return acands[0], f"alt_name_unique:{an}", acands
        # suffix variants: only accept same-dir matches to avoid cross-domain false positives
        for suf in ['_drop','_icon']:
            if stem.endswith(suf):
                an = stem[: -len(suf)]
                acands = filter_kind('texture', bindex.get((an + p.suffix, p.suffix.lower()), []))
                same = [c for c in acands if Path(c).parent.name == p.parent.name]
                if len(same) == 1:
                    return same[0], f"alt_name_unique:{an}", same
    return (None, "ambiguous_loose", lcands) if len(lcands) > 1 else (None, "absent", [])


def variant_keys_from_blockstate_bytes(b: bytes) -> list[str]:
    try:
        d = json.loads(b)
    except Exception:
        return []
    keys = []
    if isinstance(d.get('variants'), dict):
        keys.extend(d['variants'].keys())
    if isinstance(d.get('multipart'), list):
        for part in d['multipart']:
            when = part.get('when')
            if isinstance(when, dict):
                for k,v in when.items():
                    if isinstance(v, str): keys.append(f"{k}={v}")
                    elif isinstance(v, list):
                        for vv in v: keys.append(f"{k}={vv}")
    return keys


def find_shared_blockstate_ancestor(row: dict, entries: dict[str, bytes]):
    # Return (jar_entry, variant_key, evidence) for a shared ancestor blockstate.
    path = row["path"]
    if not (path.startswith("assets/srp_core/blockstates/") and path.endswith('.json')):
        return None, None, None
    name = Path(path).stem  # e.g. evolutionlure_five
    parts = name.split('_')
    candidates = []
    for i in range(len(parts)-1, 0, -1):
        base = '_'.join(parts[:i])
        suffix = '_'.join(parts[i:])
        jar_bs = f"assets/srparasites/blockstates/{base}.json"
        if jar_bs in entries:
            keys = variant_keys_from_blockstate_bytes(entries[jar_bs])
            matched = [k for k in keys if k == suffix or k.endswith('=' + suffix) or k == f"variant={suffix}" or f"={suffix}" in k]
            if matched:
                candidates.append((jar_bs, matched[0], f"shared blockstate {base}.json has variant key matching suffix '{suffix}': {matched[0]}"))
    uniq = {}
    for je, vk, ev in candidates:
        uniq.setdefault(je, (je, vk, ev))
    cands = list(uniq.values())
    if len(cands) == 1:
        return cands[0]
    if len(cands) > 1:
        cands.sort(key=lambda x: (-len(x[0]), x[0]))
        return None, None, f"multiple shared ancestors: {[c[0] for c in cands]}"
    # fallback: any jar blockstate whose variants contain the exact suffix token
    suffixes = []
    for i in range(len(parts)-1, 0, -1):
        suffixes.append('_'.join(parts[i:]))
    matches = []
    for jname, b in entries.items():
        if not (jname.startswith('assets/srparasites/blockstates/') and jname.endswith('.json')):
            continue
        keys = variant_keys_from_blockstate_bytes(b)
        for suf in suffixes:
            matched = [k for k in keys if k == suf or k.endswith('=' + suf) or f"={suf}" in k]
            if matched:
                matches.append((jname, matched[0], f"shared blockstate {Path(jname).name} has variant key matching suffix '{suf}': {matched[0]}"))
                break
    uniq = {}
    for je, vk, ev in matches:
        uniq.setdefault(je, (je, vk, ev))
    cands = list(uniq.values())
    if len(cands) == 1:
        return cands[0]
    if len(cands) > 1:
        return None, None, f"multiple shared ancestors: {[c[0] for c in cands]}"
    return None, None, None


def build_report(manifest: dict) -> dict:
    rows = manifest.get("assets", [])
    selected = [r for r in rows if r.get("kind") in SELECT_KINDS]
    source_map = load_source_map()

    if not JAR.exists():
        report_rows = []
        for r in selected:
            report_rows.append({
                "id": r.get("id") or r["path"], "kind": r["kind"], "path": r["path"],
                "jar_entry": None, "sha256": None, "bytes": None,
                "status": "absent", "reason": "jar unavailable: /tmp/srp-ref/SRParasites-1.10.9.jar", "candidates": [],
            })
        report_rows = sorted(report_rows, key=lambda x: (x["kind"], x["path"]))
        return build_report_obj(manifest, selected, report_rows, False)

    with zipfile.ZipFile(JAR) as z:
        entries = jar_entries(z)
    bindex = build_basename_index(entries)
    nindex = build_normalized_index(entries)

    jar_blockstate_models: dict[str, set[str]] = {}
    for name, b in entries.items():
        if name.startswith("assets/") and "/blockstates/" in name and name.endswith('.json'):
            jar_blockstate_models[name] = parse_blockstate_models_from_bytes(b)

    report_rows: list[dict] = []
    resolved_paths: dict[str, dict] = {}

    def add_resolved(row, jar_entry, method, candidates, extra=None):
        b = entries[jar_entry]
        rec = {
            "id": row.get("id") or row["path"], "kind": row["kind"], "path": row["path"],
            "jar_entry": jar_entry, "sha256": sha256_bytes(b), "bytes": len(b),
            "status": "extracted", "reason": method, "candidates": candidates[:20],
        }
        if extra: rec.update(extra)
        report_rows.append(rec)
        resolved_paths[row["path"]] = rec

    def add_covered_shared(row, jar_entry, variant_key, evidence):
        b = entries[jar_entry]
        rec = {
            "id": row.get("id") or row["path"], "kind": row["kind"], "path": row["path"],
            "jar_entry": jar_entry, "sha256": sha256_bytes(b), "bytes": len(b),
            "status": "covered_by_shared_source", "reason": "shared_ancestor_blockstate",
            "shared_source": jar_entry, "variant_key": variant_key, "evidence": evidence,
            "candidates": [jar_entry],
        }
        report_rows.append(rec)
        resolved_paths[row["path"]] = rec

    def add_derived(row, evidence):
        rec = {
            "id": row.get("id") or row["path"], "kind": row["kind"], "path": row["path"],
            "jar_entry": None, "sha256": None, "bytes": None,
            "status": "derivable_generated", "reason": "reference_vanilla_item_ref",
            "evidence": evidence, "candidates": [],
        }
        report_rows.append(rec)
        resolved_paths[row["path"]] = rec

    def add_unresolved(row, method, candidates, status_override=None, extra=None):
        status = status_override or ("ambiguous" if "ambiguous" in method else "absent_no_source")
        reason = method
        if status == "absent_no_source" and method in ("absent","absent_no_source"):
            reason = "no_jar_ancestor"
        rec = {
            "id": row.get("id") or row["path"], "kind": row["kind"], "path": row["path"],
            "jar_entry": None, "sha256": None, "bytes": None,
            "status": status, "reason": reason, "candidates": candidates[:20],
        }
        if extra: rec.update(extra)
        report_rows.append(rec)

    # first pass
    unresolved = []
    for r in selected:
        sm = source_map.get(r["path"]) or source_map.get(r.get("id") or r["path"]) or {}
        if sm.get("confidence") == "derived_vanilla_ref":
            add_derived(r, sm.get("evidence") or ["source_map:derived_vanilla_ref"])
            continue
        if sm.get("confidence") == "superseded_vanilla_ref":
            # The item model resolves to a vanilla texture; no local PNG row exists.
            continue
        shared_source = sm.get("shared_source")
        variant_key = sm.get("variant_key")
        if (r.get("kind") == "blockstate" and shared_source and variant_key
                and shared_source in entries):
            # Source-map-backed variant derivation: the reference blockstate is
            # shared by several port block ids; conversion keeps only the named
            # variant. No art or geometry is invented.
            add_covered_shared(r, shared_source, variant_key,
                               sm.get("evidence") or [f"source_map:shared_variant {shared_source} {variant_key}"])
            continue
        jar_entry, method, candidates = resolve(r, entries, bindex, nindex, source_map)
        if jar_entry is None:
            unresolved.append((r, method, candidates))
        else:
            add_resolved(r, jar_entry, method, candidates)

    # second pass: derive models/textures indirectly from jar graphs
    still = []
    jar_model_paths = {name for name in entries if "/models/" in name and name.endswith('.json')}
    jar_texture_paths = {name for name in entries if "/textures/" in name and name.endswith('.png')}

    for r, method, candidates in unresolved:
        path = r["path"]
        kind = r["kind"]
        found = None
        found_method = None
        if kind == "model":
            if path.startswith("assets/srp_core/models/") and path.endswith('.json'):
                model_rel = path[len("assets/srp_core/models/"):-5]
                direct = [f"assets/srparasites/models/{model_rel}.json", f"assets/srp_core/models/{model_rel}.json"]
                for d in direct:
                    if d in entries:
                        found, found_method = d, "derived_model_direct"
                        break
                if not found:
                    bn = Path(path).name
                    mcands = sorted([n for n in jar_model_paths if n.endswith('/'+bn)])
                    mcands = filter_kind('model', mcands)
                    if len(mcands) == 1:
                        found, found_method = mcands[0], "derived_model_basename_unique"
                    elif len(mcands) > 1:
                        hashes = {sha256_bytes(entries[c]) for c in mcands}
                        if len(hashes) == 1:
                            found, found_method = sorted(mcands)[0], "derived_model_basename_same_hash"
        elif kind == "texture":
            if path.startswith("assets/srp_core/textures/") and path.endswith('.png'):
                tex_rel = path[len("assets/srp_core/textures/"):-4]
                direct = [f"assets/srparasites/textures/{tex_rel}.png", f"assets/srp_core/textures/{tex_rel}.png"]
                for d in direct:
                    if d in entries:
                        found, found_method = d, "derived_texture_direct"
                        break
                if not found:
                    bn = Path(path).name
                    tcands = sorted([n for n in jar_texture_paths if n.endswith('/'+bn)])
                    tcands = filter_kind('texture', tcands)
                    if len(tcands) == 1:
                        found, found_method = tcands[0], "derived_texture_basename_unique"
                    elif len(tcands) > 1:
                        hashes = {sha256_bytes(entries[c]) for c in tcands}
                        if len(hashes) == 1:
                            found, found_method = sorted(tcands)[0], "derived_texture_basename_same_hash"
        elif kind == "blockstate":
            if path.startswith("assets/srp_core/blockstates/") and path.endswith('.json'):
                bs_rel = path[len("assets/srp_core/blockstates/"):]
                direct = f"assets/srparasites/blockstates/{bs_rel}"
                if direct in entries:
                    found, found_method = direct, "derived_blockstate_direct"

        if found:
            add_resolved(r, found, found_method, [found])
        else:
            still.append((r, method, candidates))

    # third pass: shared blockstate ancestor
    final_still = []
    for r, method, candidates in still:
        if r["kind"] == "blockstate":
            je, vk, ev = find_shared_blockstate_ancestor(r, entries)
            if je and je in entries and vk:
                add_covered_shared(r, je, vk, ev)
                continue
            if ev and ev.startswith("multiple shared ancestors"):
                add_unresolved(r, "ambiguous_shared_ancestor", [ev])
                continue
        final_still.append((r, method, candidates))

    for r, method, candidates in final_still:
        add_unresolved(r, method, candidates)

    report_rows = sorted(report_rows, key=lambda x: (x["kind"], x["path"]))
    return build_report_obj(manifest, selected, report_rows, True)


def build_report_obj(manifest: dict, selected: list[dict], report_rows: list[dict], jar_available: bool) -> dict:
    extracted = [r for r in report_rows if r["status"] == "extracted"]
    covered_shared = [r for r in report_rows if r["status"] == "covered_by_shared_source"]
    absent = [r for r in report_rows if r["status"] in ("absent", "absent_no_source")]
    derivable = [r for r in report_rows if r["status"] == "derivable_generated"]
    ambiguous = [r for r in report_rows if r["status"] == "ambiguous"]
    shared_sources = sorted(set(r["shared_source"] for r in covered_shared if r.get("shared_source")))
    missing_required_total = sum(1 for r in selected if r.get("blocker") == "missing-required")
    staged_only_total = sum(1 for r in selected if r.get("blocker") != "missing-required")

    all_rows = manifest.get("assets", [])
    all_asset_rows = [r for r in all_rows if r.get("kind") in KINDS]
    extracted_paths = {r["path"] for r in extracted}
    shared_paths = {r["path"] for r in covered_shared}
    covered = 0
    for r in all_asset_rows:
        if r.get("live") or r.get("staged") or r["path"] in extracted_paths or r["path"] in shared_paths:
            covered += 1

    # unresolved breakdown
    by_kind_status = {}
    for r in report_rows:
        if r["status"] == "extracted":
            continue
        k = (r["kind"], r["status"])
        by_kind_status.setdefault(r["kind"], {}).setdefault(r["status"], 0)
        by_kind_status[r["kind"]][r["status"]] += 1

    summary = {
        "selected": len(selected),
        "extracted": len(extracted),
        "covered_by_shared_source": len(covered_shared),
        "shared_source_files": len(shared_sources),
        "derivable_generated": len(derivable),
        "absent_no_source": len(absent),
        "ambiguous": len(ambiguous),
    }
    return {
        "schema": 1,
        "generated_by": "tools/extract_assets.py",
        "jar": {"path": str(JAR), "available": jar_available},
        "summary": summary,
        "totals": {
            "manifest_rows_total": len(all_rows),
            "manifest_block_model_texture_rows": len(all_asset_rows),
            "selected_rows": len(selected),
            "missing_required_selected": missing_required_total,
            "staged_only_selected": staged_only_total,
            "extracted": len(extracted),
            "covered_by_shared_source": len(covered_shared),
            "shared_source_files": len(shared_sources),
            "absent_no_source": len(absent),
            "derivable_generated": len(derivable),
            "ambiguous": len(ambiguous),
        },
        "coverage": {
            "selected_extracted_pct": round(100.0 * len(extracted) / len(selected), 2) if selected else 100.0,
            "manifest_block_model_texture_covered": covered,
            "manifest_block_model_texture_total": len(all_asset_rows),
            "manifest_block_model_texture_covered_pct": round(100.0 * covered / len(all_asset_rows), 2) if all_asset_rows else 100.0,
        },
        "unresolved_by_kind": {k: v for k, v in sorted(by_kind_status.items())},
        "rows": report_rows,
    }


def run_extract() -> dict:
    manifest = load_json(MANIFEST)
    report = build_report(manifest)
    if JAR.exists():
        with zipfile.ZipFile(JAR) as z:
            entries = jar_entries(z)
        written = set()
        for r in report["rows"]:
            if r["status"] == "extracted":
                b = entries[r["jar_entry"]]
                out = EXTRACT_ROOT / r["path"]
                out.parent.mkdir(parents=True, exist_ok=True)
                out.write_bytes(b)
            elif r["status"] == "covered_by_shared_source":
                jar_entry = r.get("shared_source") or r.get("jar_entry")
                if not jar_entry or jar_entry in written:
                    continue
                b = entries[jar_entry]
                out = EXTRACT_ROOT / jar_entry
                out.parent.mkdir(parents=True, exist_ok=True)
                out.write_bytes(b)
                written.add(jar_entry)
    return report


def check_report(report: dict) -> list[str]:
    errs = []
    seen_shared = set()
    for r in report["rows"]:
        if r["status"] == "extracted":
            p = EXTRACT_ROOT / r["path"]
            if not p.exists():
                errs.append(f"missing extracted file: {p}")
                continue
            b = p.read_bytes()
            if sha256_bytes(b) != r["sha256"]: errs.append(f"sha256 mismatch: {r['path']}")
            if len(b) != r["bytes"]: errs.append(f"size mismatch: {r['path']}")
        elif r["status"] == "covered_by_shared_source":
            jar_entry = r.get("shared_source") or r.get("jar_entry")
            if not jar_entry or jar_entry in seen_shared:
                continue
            seen_shared.add(jar_entry)
            p = EXTRACT_ROOT / jar_entry
            if not p.exists():
                errs.append(f"missing shared extracted file: {jar_entry}")
                continue
            b = p.read_bytes()
            if sha256_bytes(b) != r["sha256"]: errs.append(f"sha256 mismatch: {jar_entry}")
            if len(b) != r["bytes"]: errs.append(f"size mismatch: {jar_entry}")
    return errs


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()

    if not JAR.exists():
        if args.check and REPORT.exists():
            report = load_json(REPORT)
            errs = check_report(report)
            if errs:
                for e in errs[:20]:
                    print(e)
                return 1
            print(json.dumps({"ok": True, "jar": "unavailable (checked existing evidence)", "totals": report["totals"], "coverage": report.get("coverage"), "unresolved_by_kind": report.get("unresolved_by_kind")}, indent=2, ensure_ascii=False))
            return 0
        print(f"MISSING REFERENCE INPUT: {JAR} (reference jar unavailable; refusing to write or validate extraction evidence)")
        return 1
    manifest = load_json(MANIFEST)
    report = build_report(manifest)
    text = json.dumps(report, indent=2, ensure_ascii=False) + "\n"

    if args.check:
        if not REPORT.exists():
            print(f"MISSING: {REPORT}")
            return 1
        existing = REPORT.read_text()
        if existing != text:
            print("MISMATCH: extraction-report.json is not byte-identical to regenerated report")
            print(json.dumps(report["totals"], indent=2))
            return 1
        errs = check_report(report)
        if errs:
            for e in errs[:20]:
                print(e)
            return 1
        print(json.dumps({"ok": True, "totals": report["totals"], "coverage": report["coverage"], "unresolved_by_kind": report.get("unresolved_by_kind")}, indent=2, ensure_ascii=False))
        return 0

    report = run_extract()
    text = json.dumps(report, indent=2, ensure_ascii=False) + "\n"
    REPORT.parent.mkdir(parents=True, exist_ok=True)
    REPORT.write_text(text)
    print(json.dumps({"ok": True, "wrote": str(REPORT), "totals": report["totals"], "coverage": report["coverage"], "unresolved_by_kind": report.get("unresolved_by_kind")}, indent=2, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())


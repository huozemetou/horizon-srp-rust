#!/usr/bin/env python3
"""Import missing SRP reference assets into a USER-LOCAL, unshipped asset dir.

Sources: a SRP mod jar, an .mrpack (including nested jars/zips) or a directory.
Targets are the 26 missing .ogg names from reference/parity/audio-unreachable.json
and the 8 missing PNGs from reference/parity/promotion-unresolved.json.

No asset is generated. Every imported file is copied byte-for-byte from a real
archive/file, SHA-256 verified, and recorded in the destination manifest. Files
not recorded as imports are never overwritten. Nothing is written inside the
repository package output.

Usage:
  python3 tools/import_reference_assets.py --check --source <jar|mrpack|dir>
  python3 tools/import_reference_assets.py --source <jar|mrpack|dir> [--dest DIR]
"""
from __future__ import annotations
import argparse, hashlib, io, json, os, sys, zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
AUDIO = ROOT / "reference/parity/audio-unreachable.json"
UNRESOLVED = ROOT / "reference/parity/promotion-unresolved.json"
SCHEMA = "srp-core.local-asset-import/1"

def default_dest() -> Path:
    override = os.environ.get("HORIZON_SRP_ASSET_DIR")
    if override:
        return Path(override).expanduser().resolve()
    if sys.platform == "darwin":
        return (Path.home() / "Library/Application Support/horizon/srp-local-assets").resolve()
    return (Path.home() / ".local/share/horizon/srp-local-assets").resolve()

def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()

def load_json(p: Path):
    return json.loads(p.read_text(encoding="utf-8"))

def targets():
    out = []
    for r in load_json(AUDIO).get("rows", []):
        rel = r["path"].split("/sounds/", 1)[1]
        out.append({
            "kind": "sound",
            "id": r["sound"],
            "dest_rel": "assets/srp_core/sounds/" + rel,
            "source_candidates": [
                "assets/srparasites/sounds/" + rel,
                "sounds/" + rel,
                rel,
            ],
            "origin": "audio-unreachable.json",
        })
    for r in load_json(UNRESOLVED).get("unresolved_refs", []):
        ref = r["ref"]
        name = Path(ref).name
        kind = "block" if "/textures/block/" in ref else "item"
        plural = "blocks" if kind == "block" else "items"
        out.append({
            "kind": "texture",
            "id": Path(name).stem,
            "dest_rel": f"assets/srp_core/textures/{kind}/{name}",
            "source_candidates": [
                f"assets/srparasites/textures/{plural}/{name}",
                f"assets/srparasites/textures/{kind}/{name}",
                f"textures/{plural}/{name}",
                f"textures/{kind}/{name}",
            ],
            "origin": "promotion-unresolved.json",
        })
    return out

def entries(source: Path):
    """Yield (visible_path, reader, label) for every real file in source."""
    if source.is_dir():
        for p in sorted(source.rglob("*")):
            if p.is_file():
                yield p.relative_to(source).as_posix(), (lambda q=p: q.read_bytes()), str(p)
        return
    if not zipfile.is_zipfile(source):
        raise SystemExit(f"unsupported source (expected jar, mrpack zip or directory): {source}")
    def walk(outer: Path, inner: str | None, data: bytes | None, depth: int):
        try:
            z = zipfile.ZipFile(io.BytesIO(data)) if data is not None else zipfile.ZipFile(outer)
        except Exception as exc:
            print(f"warning: cannot open {outer}{'!' + inner if inner else ''}: {exc}", file=sys.stderr)
            return
        label = str(outer) + (("!" + inner) if inner else "")
        with z:
            for name in z.namelist():
                if name.endswith("/"):
                    continue
                visible = name if not inner else f"{inner}::{name}"
                if depth < 2 and name.lower().endswith((".zip", ".jar")):
                    try:
                        walk(outer, (inner + "::" if inner else "") + name, z.read(name), depth + 1)
                    except Exception as exc:
                        print(f"warning: cannot read nested {label}!{name}: {exc}", file=sys.stderr)
                yield visible, (lambda o=outer, i=inner, d=data, n=name: read_member(o, i, d, n)), label
    yield from walk(source, None, None, 0)

def read_member(outer: Path, inner: str | None, data: bytes | None, name: str) -> bytes:
    if inner is None:
        with zipfile.ZipFile(outer) as z:
            return z.read(name)
    parts = inner.split("::")
    blob = None
    with zipfile.ZipFile(outer) as z:
        blob = z.read(parts[0])
    for part in parts[1:]:
        with zipfile.ZipFile(io.BytesIO(blob)) as z:
            blob = z.read(part)
    with zipfile.ZipFile(io.BytesIO(blob)) as z:
        return z.read(name)

def scan(source: Path):
    index = []
    for visible, reader, label in entries(source):
        index.append((visible, reader, label))
    resolved = {}
    for t in targets():
        best = None
        for rank, cand in enumerate(t["source_candidates"]):
            matches = [(v, r, l) for v, r, l in index
                       if v == cand or v.endswith("/" + cand) or v.endswith("::" + cand)]
            if matches:
                best = (rank, min(matches, key=lambda m: (len(m[0]), m[0])))
                break
        if best:
            visible, reader, label = best[1][1:] if False else best[1]
            resolved[t["dest_rel"]] = {"visible": visible, "reader": reader, "label": label}
    return index, resolved

def check_dest(dest: Path):
    forbidden = [ROOT / "horizon-native-mods", ROOT / "bin", ROOT / "lib", ROOT / "target",
                 ROOT / "assets", ROOT / "data"]
    for base in forbidden:
        if dest == base or base in dest.parents:
            raise SystemExit(f"refusing to write into package output: {dest}")
    if dest == ROOT or ROOT in dest.parents:
        raise SystemExit(f"refusing to write inside the repository: {dest}")

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--source", required=True, type=Path)
    ap.add_argument("--dest", type=Path, default=None)
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()
    source = args.source.expanduser().resolve()
    if not source.exists():
        raise SystemExit(f"source not found: {source}")
    dest = (args.dest or default_dest()).expanduser().resolve()
    if not args.check:
        check_dest(dest)
    index, found = scan(source)
    ts = targets()
    report = {
        "schema": SCHEMA,
        "source": str(source),
        "dest": str(dest) if not args.check else None,
        "mode": "check" if args.check else "import",
        "archive_members_scanned": len(index),
        "targets_total": len(ts),
        "supplied": len(found),
        "missing": len(ts) - len(found),
        "assets": [],
    }
    for t in ts:
        hit = found.get(t["dest_rel"])
        report["assets"].append({
            "kind": t["kind"], "id": t["id"], "expected_path": t["dest_rel"],
            "status": "supplied" if hit else "missing",
            "source_member": hit["visible"] if hit else None,
            "source_archive": hit["label"] if hit else None,
        })
    if args.check:
        print(json.dumps(report, indent=2))
        return 0
    dest.mkdir(parents=True, exist_ok=True)
    manifest_path = dest / "import-manifest.json"
    manifest = load_json(manifest_path) if manifest_path.exists() else {
        "schema": SCHEMA, "source": str(source), "imports": {}
    }
    if manifest.get("schema") != SCHEMA:
        raise SystemExit(f"refusing to use unknown manifest: {manifest_path}")
    copied = 0
    for t in ts:
        hit = found.get(t["dest_rel"])
        if not hit:
            continue
        data = hit["reader"]()
        digest = sha256(data)
        dest_file = dest / t["dest_rel"]
        recorded = manifest["imports"].get(t["dest_rel"])
        if dest_file.exists():
            if not recorded:
                raise SystemExit(f"refusing to overwrite non-imported file: {dest_file}")
            if recorded.get("sha256") != digest or sha256(dest_file.read_bytes()) != digest:
                raise SystemExit(f"refusing to overwrite changed imported file: {dest_file}")
            continue
        dest_file.parent.mkdir(parents=True, exist_ok=True)
        tmp = dest_file.with_suffix(dest_file.suffix + ".tmp")
        tmp.write_bytes(data)
        if sha256(tmp.read_bytes()) != digest:
            tmp.unlink(missing_ok=True)
            raise SystemExit(f"SHA256 verification failed: {hit['visible']}")
        tmp.replace(dest_file)
        manifest["imports"][t["dest_rel"]] = {
            "source_archive": hit["label"], "source_member": hit["visible"],
            "sha256": digest, "bytes": len(data),
        }
        copied += 1
    manifest["source"] = str(source)
    manifest_path.write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    report["copied"] = copied
    report["manifest"] = str(manifest_path)
    print(json.dumps({k: report[k] for k in ("schema","source","dest","mode","archive_members_scanned","targets_total","supplied","missing","copied","manifest")}, indent=2))
    return 0

if __name__ == "__main__":
    raise SystemExit(main())

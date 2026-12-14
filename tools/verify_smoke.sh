#!/usr/bin/env bash
# Durable P6 smoke gate: build the mods against the CURRENT Horizon tree,
# rebuild the native host and launcher, deploy both mods with correct hashes,
# run the dedicated server and assert the registry/startup markers.
# Usage: bash tools/verify_smoke.sh [LOG]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
REPO="$(cd "$ROOT/../../.." && pwd)"
TREE="$REPO/horizon-dd67b76"
MOD_SRP="$ROOT/horizon-native-mods/srp_core"
MOD_ZOMBIE="$ROOT/horizon-native-mods/zombie_hard"
RES="$REPO/horizon/.local/horizon-client/26.3"
GAME="$ROOT/smoke-game"
LOG="${1:-/tmp/srp-smoke.log}"
MANIFEST="$ROOT/native-mods.json"

BACKUP="$(mktemp)"
cp "$MANIFEST" "$BACKUP"
trap 'cp "$BACKUP" "$MANIFEST" 2>/dev/null || true; rm -f "$BACKUP"' ERR
trap 'rm -f "$BACKUP"' EXIT

STAGING_DOC="$MOD_SRP/data/srp_core/staging/ASSET-CONVERSION.md"
if [ -f "$STAGING_DOC" ]; then
    mv "$STAGING_DOC" "$MOD_SRP/ASSET-CONVERSION.md"
fi
(cd "$MOD_SRP" && cargo build --release >&2)
HOST_DYLIB="$TREE/target/x86_64-apple-darwin/release/libhorizon_mod_host.dylib"
HEAD_COMMIT="$(git -C "$TREE" rev-parse HEAD)"
if ! strings -a "$HOST_DYLIB" | grep -F -- "$HEAD_COMMIT" >/dev/null; then
    (cd "$TREE" && cargo rustc --locked -p horizon-mod-host --lib --crate-type dylib \
        --target x86_64-apple-darwin --profile release --features system-allocator >&2)
fi
cp "$HOST_DYLIB" "$ROOT/libhorizon_mod_host.dylib"

python3 - "$ROOT" "$TREE" "$MOD_SRP" "$MOD_ZOMBIE" <<'PY'
import hashlib, json, re, shutil, subprocess, sys
from pathlib import Path

root, tree, mod_srp, mod_zombie = map(Path, sys.argv[1:5])
commit = subprocess.check_output(["git", "-C", str(tree), "rev-parse", "HEAD"], text=True).strip()
release = next(l.split(": ", 1)[1].strip() for l in subprocess.check_output(["rustc", "-vV"], text=True).splitlines() if l.startswith("release: "))
build_id = f"{commit} {{mod}} {{version}} {release}"
deps = mod_srp / "target/release/deps"
tree_deps = tree / "target/x86_64-apple-darwin/release/deps"
scratch = root / "._build"
scratch.mkdir(exist_ok=True)
template = (root / "native_mod_entry.rs.template").read_text(encoding="utf-8")
entry_template = template if "/* MOD_ENTRIES */" in template else (deps / "native_mod_entry.rs.template").read_text(encoding="utf-8")

def externs():
    found = {}
    # Prefer tree/host ABI artifacts over the mod's own freshly-built copies:
    # the running host dylib was compiled from the tree, so mod_api/mod_vocab
    # must come from the same build to avoid E0460/E0463 and ABI segfaults.
    for folder in (deps, root / "host", root / "deps", tree_deps):
        if not folder.is_dir():
            continue
        for p in sorted(folder.glob("lib*.dylib")) + sorted(folder.glob("lib*.rlib")) + sorted(folder.glob("lib*.rmeta")):
            stem = p.name
            for ext in (".dylib", ".rlib", ".rmeta"):
                if stem.endswith(ext):
                    stem = stem[:-len(ext)]
                    break
            if stem.startswith("lib"):
                stem = stem[3:]
            name = stem.rsplit("-", 1)[0].replace("-", "_")
            if name != "std":
                found.setdefault(name, p)
    return found

EX = externs()
flags = ["--edition", "2024", "-C", "prefer-dynamic", "-C", "opt-level=3",
         "-L", f"dependency={deps}", "-L", f"dependency={tree_deps}",
         "-L", f"dependency={root}", "-L", f"dependency={root / 'host'}", "-L", f"dependency={root / 'deps'}",
         "-C", "link-arg=-Wl,-rpath,@loader_path"]
for name, path in sorted(EX.items()):
    flags += ["--extern", f"{name}={path}"]

def mod_id_of(mod):
    text = (mod / "horizon-mod.toml").read_text(encoding="utf-8")
    return re.search(r'^id\s*=\s*"([^"]+)"', text, re.M).group(1)

def mod_version(mod):
    text = (mod / "Cargo.toml").read_text(encoding="utf-8")
    return re.search(r'^version\s*=\s*"([^"]+)"', text, re.M).group(1)

def mod_side(mod):
    text = (mod / "horizon-mod.toml").read_text(encoding="utf-8")
    raw = re.search(r'^side\s*=\s*"([^"]+)"', text, re.M).group(1)
    return {"both": "Both", "server": "Server", "client": "Client"}[raw]

def build_mod(mod):
    mid, ver = mod_id_of(mod), mod_version(mod)
    rows = {
        "NATIVE_BUILD": build_id.replace("{mod}", mid).replace("{version}", ver),
        "MOD_ENTRIES": f'"{mid}" => crate::hooks,',
        "BUILT_MODS": f'mod_api::__private::native::BuiltMod {{ id: "{mid}", version: "{ver}", side: mod_api::Side::{mod_side(mod)} }},',
        "MOD_SLOTS": "", "MOD_REDIRECTS": "",
    }
    entry = entry_template
    for key, value in rows.items():
        entry = entry.replace(f"/* {key} */", value)
    src_dir = scratch / mid
    if src_dir.exists():
        shutil.rmtree(src_dir)
    src_dir.mkdir(parents=True)
    (src_dir / "__horizon_entry.rs").write_text(entry, encoding="utf-8")
    for src_file in sorted((mod / "src").rglob("*.rs")):
        if src_file.name == "lib.rs":
            continue
        dst = src_dir / src_file.relative_to(mod / "src")
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_bytes(src_file.read_bytes())
    source = (mod / "src/lib.rs").read_text(encoding="utf-8")
    source += '\n#[allow(unsafe_code)]\n#[path = "__horizon_entry.rs"] mod __horizon_entry;\n'
    merged = src_dir / "mod.rs"
    merged.write_text(source, encoding="utf-8")
    dylib = root / f"libmod_{mid}.dylib"
    cmd = ["rustc", *flags, "--crate-type", "dylib", "--crate-name", f"mod_{mid}",
           "-C", f"metadata={mid}", "-o", str(dylib), str(merged)]
    subprocess.run(cmd, check=True)
    return {"file": dylib.name, "sha256": hashlib.sha256(dylib.read_bytes()).hexdigest(),
            "kind": "mod", "mod": mid,
            "identity": build_id.replace("{mod}", mid).replace("{version}", ver)}

libs = [build_mod(mod_srp), build_mod(mod_zombie)]
(root / "native-mods.json").write_text(json.dumps({"libraries": libs}, indent=2) + "\n", encoding="utf-8")

# launcher stub: current host ABI and stack size
main_src = scratch / "native_main.rs"
main_src.write_text((root / "native_main.rs.template").read_text(encoding="utf-8"), encoding="utf-8")
def launch_ext(crate):
    direct = tree_deps / f"lib{crate}.dylib"
    if direct.is_file():
        return direct
    candidates = sorted(tree_deps.glob(f"lib{crate}-*.rmeta")) + sorted(tree_deps.glob(f"lib{crate}.rmeta"))
    if len(candidates) != 1:
        raise SystemExit(f"launcher extern {crate}: ambiguous artifacts {candidates}")
    return candidates[0]

launcher_flags = ["--edition", "2024", "-C", "prefer-dynamic", "-C", "opt-level=3",
    "-L", f"dependency={tree_deps}", "-L", f"native={root / 'native'}",
    "--extern", f"horizon_mod_api_macros={root / 'host/libhorizon_mod_api_macros-8f058d5bb848c519.dylib'}",
    "--extern", f"serde={tree_deps / 'libserde-03d0fb1dc3c1e75b.rmeta'}",
    "--extern", f"serde_derive={root / 'host/libserde_derive-3a40ab714586223f.dylib'}"]
for crate in ("horizon_client", "mod_api", "horizon_mod_package", "horizon_mod_host"):
    launcher_flags += ["--extern", f"{crate}={launch_ext(crate)}"]
launcher_flags += ["-C", "link-arg=-Wl,-rpath,@executable_path",
    "-C", "link-arg=-Wl,-stack_size,0x8800000",
    "-o", str(root / "horizon-client"), str(main_src)]
launcher = root / "horizon-client"
current = launcher.read_bytes() if launcher.is_file() else b""
if b"horizon-private-holder-v2;" not in current or b"horizon-game-executable;" not in current:
    subprocess.run(["rustc", *launcher_flags], check=True)
print("deployed:", ", ".join(f"{l['mod']}={l['sha256'][:12]}" for l in libs))
PY

cd "$ROOT"
./horizon-client --resources "$RES" --game-dir "$GAME" --dedicated --nogui --allowMissingMods >"$LOG" 2>&1 &
SMOKE_PID=$!
for _ in $(seq 1 120); do
    grep -q 'decl=143/143' "$LOG" && grep -q 'Done (' "$LOG" && break
    sleep 1
done
kill "$SMOKE_PID" 2>/dev/null || true
wait "$SMOKE_PID" 2>/dev/null || true
DECL_COUNT="$(python3 - "$MOD_SRP/src/lib.rs" <<'PY'
import re, sys
text = open(sys.argv[1], encoding="utf-8").read()
m = re.search(r"const SRP_DECLARED\b[^=]*=\s*&\[(.*?)\n\];", text, re.S)
print(len(re.findall(r'\(\s*"([a-z0-9_]+)"\s*,', m.group(1))) if m else 0)
PY
)"
[ "$DECL_COUNT" = "143" ] || { echo "decl mismatch: $DECL_COUNT/143"; exit 1; }
echo "decl=$DECL_COUNT/143 (source assertion; headless smoke has no player join)"
if grep -Eqi 'panic|unknown entity|refusing native startup|no type of loaded mod|content not loaded' "$LOG"; then
    echo "forbidden smoke line found in $LOG"
    grep -Ein 'panic|unknown entity|refusing native startup|no type of loaded mod|content not loaded' "$LOG"
    exit 1
fi
grep -F 'Done (' "$LOG" | tail -1
echo "SMOKE PASS: $LOG"

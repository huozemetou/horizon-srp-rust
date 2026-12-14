# BUILD-STATUS — srp_core native mod (horizon-srp)

Checked 2026-12-05. Read-only build-health check; no source edits, no deployment, no Minecraft server started by this check. Pre-existing logs from the 23:24 smoke run were inspected only.

## 1. Layout / build expectation

Commands:
```bash
cd /Users/guish/horizon-local/player-game/native/horizon-srp
cat Cargo.toml                         # only [patch."crates-io"] entries; no workspace members
cat .cargo/config.toml .cargo/config   # absent
cat horizon-native-mods/srp_core/Cargo.toml
cat tools/verify_smoke.sh              # line 27 contains the documented mod build
```

Key facts:
- `horizon-native-mods/srp_core/Cargo.toml`: `[package] name = "mod-srp-core"`, `version = "0.1.0"`, `edition = "2024"`; own `[workspace]`; dependency `horizon-mod-api = { path = ".horizon/sdk/api/crates/horizon-mod-api" }` (present).
- Workspace root for the crate is `horizon-native-mods/srp_core` itself; the parent `Cargo.toml` only pins patches.
- `tools/verify_smoke.sh:27`: `(cd "$MOD_SRP" && cargo build --release >&2)` where `MOD_SRP="$ROOT/horizon-native-mods/srp_core"`.
- `horizon-native-mods/srp_core/README.md:29`: prebuilt SDK rebuild is blocked by `-D warnings` on the unused `Result` in SDK `helpers.rs:46`; the deployed artifact came from the direct static-rustc rebuild in `verify_smoke.sh` (lines 100-116).

## 2. Actual build run

Command (exact):
```bash
cd /Users/guish/horizon-local/player-game/native/horizon-srp/horizon-native-mods/srp_core && cargo build --release 2>&1 | tail -40; echo "PIPE_STATUS=${PIPESTATUS[0]}"
```

Result: PASS, exit 0 (`PIPE_STATUS=0`). Toolchain: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`. The run was a warm/cached build (0.53 s); warnings below are the actual diagnostics Cargo replays for this source.

Verbatim warning summary and finish lines:
```
warning: unused `std::result::Result` that must be used
  --> .horizon/sdk/api/crates/horizon-mod-api/src/helpers.rs:46:5
warning: `horizon-mod-api` (lib) generated 1 warning
warning: unused import: `AtomicBool`
  --> src/lib.rs:18:25
warning: unused import: `Hand`
  --> src/lib.rs:24:20
warning: function `smoke_options` is never used
    --> src/lib.rs:1181:4
warning: `mod-srp-core` (lib) generated 3 warnings (run `cargo fix --lib -p mod-srp-core` to apply 2 suggestions)
    Finished `release` profile [optimized] target(s) in 0.53s
PIPE_STATUS=0
```

Warning count: **4 total** (1 in SDK crate `horizon-mod-api`, 3 in `mod-srp-core`). No errors. Root cause of the SDK warning is the known unused `Result` from `host.messages().broadcast(...)` in `helpers.rs:46`.

## 3. Artifact locations, hashes, sizes, mtimes

Commands:
```bash
cd /Users/guish/horizon-local/player-game/native/horizon-srp
find horizon-native-mods/srp_core/target/release -maxdepth 2 -iname "*srp*" -exec stat -f "%N size=%z mtime=%Sm" {} \;
shasum -a 256 libmod_srp_core.dylib
grep -A1 libmod_srp_core native-mods.json
```

Verbatim key output:
```
horizon-native-mods/srp_core/target/release/libmod_srp_core.rlib size=544248 mtime=Dec  5 21:58:02 2026
horizon-native-mods/srp_core/target/release/deps/libmod_srp_core-af35d8a93634c2d8.rlib size=544248 mtime=Dec  5 21:58:02 2026
d8d056882fafd07d82ceebc8049662a489b93197bad47d39dc0957f857b938ca  libmod_srp_core.dylib
      "file": "libmod_srp_core.dylib",
      "sha256": "d8d056882fafd07d82ceebc8049662a489b93197bad47d39dc0957f857b938ca",
```

- `cargo build --release` produces an **rlib** (`target/release/libmod_srp_core.rlib`), not a dylib: the crate has no `[lib] crate-type = ["dylib"]`.
- The deployable dylib is produced by the static-rustc path in `tools/verify_smoke.sh` (lines 108-114): source merged into `._build/srp_core/mod.rs`, `rustc --crate-type dylib -o root/libmod_srp_core.dylib`, then its sha written to `native-mods.json`.
- Installed dylib: `libmod_srp_core.dylib`, size **11871656** bytes, mtime **Dec 5 23:24:20 2026**, sha256 **d8d056882fafd07d82ceebc8049662a489b93197bad47d39dc0957f857b938ca** — exactly the hash pinned in `native-mods.json` (REWRITE.md:54 records the same short hash `d8d05688…b938ca`).
- `libhorizon_mod_host.dylib`: size 169042712, mtime Dec 5 23:24:16 2026; `libmod_zombie_hard.dylib` sha `aae10aae…542575` also matches its manifest row.

## 4. How the host loads mods / current load evidence

Commands:
```bash
cd /Users/guish/horizon-local/player-game/native/horizon-srp
cat native-mods.json
grep -rn --include="*.rs" -m 3 "native-mods.json" /Users/guish/horizon-local/horizon-dd67b76/crates
sed -n "1,100p" /Users/guish/horizon-local/horizon-dd67b76/crates/horizon-mod-host/src/native_libraries.rs
grep -n -i "srp_core" smoke-game/logs/latest.log
for f in smoke-game/logs/*.log.gz; do echo "$f: $(zcat "$f" | grep -c -i srp_core)"; done
```

Host mechanism (`crates/horizon-mod-host/src/native_libraries.rs`): reads `native-mods.json` beside the launcher, checks each row's build identity (first token vs `GAME_BUILD_ID`, last vs `RUSTC_VERSION`), rejects symlinks, checks sha256 of file bytes, then `libloading::Library::new(&path)` and leaks the handle for process lifetime. Manifest row identity is `a8de75faf2323bd710a15b47317664f7d1190a57 srp_core 0.1.0 1.99.1`; engine HEAD is `a8de75faf2323bd710a15b47317664f7d1190a57` and rustc release is `1.99.1`, so identity and hash checks pass. `strings -a libhorizon_mod_host.dylib | grep -F "$HEAD"` matched (host built against current engine commit).

Log evidence — `smoke-game/logs/latest.log` (mtime Dec 5 23:24:29 2026), verbatim:
```
2:[23:24:23] [unnamed/WARN]: Horizon: mod srp_core content not loaded: "assets/srp_core/sounds/elviaDeath.ogg" is not a plain assets/ or data/ path
9:[23:24:25] [Server thread/WARN]: srp_core (saved with 0.1.0): its blocks
20:[23:24:28] [Server thread/INFO]: Done (5.347s)! For help, type "help"
24:[23:24:28] [Server thread/INFO]: §4[SRP]§r Evolution Phase §c0§r (Dormant) — day 0. Parasites grow stronger. §7[kp=0 decl=143/143 gtd=0 ead=0]
25:[23:24:28] [Server thread/INFO]: §4[SRP]§c Parasite nodes have rooted (1 nodes, phase 0).
```

- The `[SRP]` phase-transition and node-root lines are emitted by the native mod's own hooks: direct evidence that the loaded `libmod_srp_core.dylib` executed under the Horizon engine in the last recorded smoke run. `decl=143/143` matches the 143 declared ids.
- Warnings show two content gaps, not native load failures: one sound path rejected as non-plain `assets/`/`data/` path, and missing blocks in the saved world (expected with `--allowMissingMods`).
- `smoke.log` (older, 17:07) also contains `srp_core` lines, including `Horizon: mod srp_core content not loaded: "data/REWRITE-GAPS.md" is not a plain assets/ or data/ path` and `srp_core (saved with 0.1.0): its blocks`.
- All seven rotated `smoke-game/logs/*.log.gz` files contain **0** occurrences of `srp_core`; only `latest.log` (the run that deployed this dylib) shows it.

## 5. Verdict

**Compiles: PASS** (0 errors, 4 warnings, warm cached release build). **Loads under Horizon: YES** for the deployed dylib whose sha matches `native-mods.json`; host loader checks (identity + sha256 + non-symlink) are satisfied, and the latest pre-existing smoke log shows native SRP hooks running with `decl=143/143` and a clean `Done (5.347s)`. Note the cargo command alone yields an rlib; the dylib is produced by the separate static-rustc step documented in `tools/verify_smoke.sh`, whose prebuilt-SDK route is blocked by the known `-D warnings` issue in SDK `helpers.rs:46`. No server was started during this check.

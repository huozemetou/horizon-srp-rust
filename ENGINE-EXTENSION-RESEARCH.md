# Horizon Engine Extension Research (SRP / horizon-local workspace)

**Date:** 2026-12-14  
**Update 2026-12-16:** the mod was migrated to the stock Horizon mod API; the four endpoints PR
#23723 added were closed as duplicates of stock calls. This document is kept as the research
record of the local extension era. Current status: [UPSTREAM-STATUS.md](UPSTREAM-STATUS.md).
**Scope:** local workspace `/Users/guish/horizon-local` (not a network audit).  
**Question:** "Horizon 官方游戏文件不知道有没有将引擎扩展，这一块你需要研究" — determine whether official Horizon game files extended the engine, with evidence, and implications for the SRP Rust native mod.

## Bottom line (evidence-backed)

1. **"Official Horizon game/prebuilt" in this workspace is the dd67b76ff2 build artifact (`prebuilt-dd67b76/` + matching metadata).** It is a Horizon 26.3 client prebuilt package with an existing native-mod system (host/runtime/wasm/engine-slots/hooks). I found **no evidence** that separate "official game files" patched/extended the engine beyond that dd67b76 prebuilt.
2. **The engine/mod API *was* extended locally in this workspace, on top of official dd67b76.** Git repo `horizon-dd67b76` (origin `https://github.com/horizon-rust/horizon.git`) is at local WIP commit `a8de75faf2` on top of `dd67b76ff2`, adding 5 mod-API/vocab endpoints (`read_block_state`, `place_block`, `entity_dimension_id`, `level_set_day_time`, `level_set_difficulty`) plus helpers. These commits are local (`OMP Agent <omp-agent@localhost>`, 2026-12-04) and are **not** part of dd67b76ff2.
3. **SRP's native mod is built against that locally extended API/SDK, not the official dd67b76 API surface.** The SRP SDK copy contains the new endpoints; the SRP source calls `read_block_state`/`place_block`; the built `libmod_srp_core.dylib` identity embeds `a8de75faf2...`.
4. **The 165MB `horizon-client` in `player-game/native/horizon-srp/` is a locally built client (srp-nolto target) from the extended source, not an official distributed game binary.** Its embedded strings contain `a8de75faf2...` and local build paths under `/Users/guish/horizon-local/horizon-dd67b76/target/srp-nolto/...`.
5. **Implication/risk:** SRP native mod is compatible with the locally extended engine build, but **is not proven compatible with an unmodified official dd67b76 prebuilt/game** because it uses mod-API endpoints absent from dd67b76ff2. Portability to "official Horizon game files" requires either those API additions upstreamed/present in the target engine, or SRP code adapted to the stock API.

## Evidence

### 1) What exists in this workspace (official/prebuilt/source/game runtime)

| Path | What it is (evidence) |
|---|---|
| `/Users/guish/horizon-local/horizon-dd67b76/` | Horizon engine source repo. `git remote -v` = `origin https://github.com/horizon-rust/horizon.git`. `git log`: `a8de75faf2` (local WIP) -> `96ab565350` (local WIP) -> `dd67b76ff2 feat(rendering): ... (#18351)` (official). |
| `/Users/guish/horizon-local/prebuilt-dd67b76/` | Prebuilt package. Contains `horizon-prebuilt.json`, `bin/horizon-client` (9,312 bytes), `deps/*.rmeta`, `host/lib*.dylib` (proc-macros incl. `libhorizon_mod_api_macros-...dylib`), `patches/`, `functions.json/loops.json/points.json/internals.json/Cargo.lock/Cargo.toml`. |
| `/Users/guish/horizon-local/prebuilt-dd67b76/horizon-prebuilt.json` | `"package_format":6`, `"commit":"dd67b76ff23e28c6d8e21859df600d31572f81a0"`, `"side":"client"`, `"target":"x86_64-apple-darwin"`, `"profile":"release"`, rustc `1.99.1 (58cf8f9c3 2026-10-13)`. |
| `/Users/guish/horizon-local/player-game/` | Game runtime data (saves/config/options/resourcepacks/shaderpacks/horizon-mods.txt). `horizon-mods.txt`: `mod.srp_core:true`, `mod.zombie_hard:true`. No `horizon-mods/` payloads present (dir empty). |
| `/Users/guish/horizon-local/player-game/native/horizon-srp/` | SRP native-mod workspace. Contains 165MB `horizon-client`, 161MB `libhorizon_mod_host.dylib`, `libmod_srp_core.dylib`, `native-mods.json`, `horizon-prebuilt.json` (same commit dd67b76ff2), `.horizon/sdk` absent here but present under `horizon-native-mods/srp_core/.horizon/sdk`. |
| `/Users/guish/horizon-local/player-game/native/horizon-srp/horizon-prebuilt.json` | Identical metadata to prebuilt-dd67b76 (same commit dd67b76ff2, same fields/crate list). |

### 2) Official prebuilt (dd67b76ff2) is a Horizon engine build with mod system (not "vanilla MC")

`prebuilt-dd67b76/horizon-prebuilt.json` evidence:

- `commit`: `dd67b76ff23e28c6d8e21859df600d31572f81a0` (= official git commit dd67b76ff2).
- `game_features`: `["audio","controllers","friends","horizon-extras","system-allocator"]`.
- `facade_crates` (298 total) include **43 horizon crates**, including mod/engine extension surface:
  - `horizon_mod_host`, `horizon_mod_runtime`, `horizon_mod_wasm`, `horizon_mod_package`, `horizon_mod_point_emit`
  - `horizon_engine_slots`, `horizon_hooks`, `horizon_guest_stack`
  - `horizon_client*`, `horizon_core`, `horizon_gameplay`, `horizon_world`, `horizon_assets`, `horizon_shader_api`, `horizon_shaders`, etc.
- `facade_crates` does **not** list `horizon_mod_api` / `horizon_mod_sdk` (SRP instead consumes `horizon-mod-api` source from an SDK path). [INFERENCE] mod API is provided as source/SDK crate while host/runtime are engine/prebuilt components.
- `native_links`: `hidapi 2.6.7`, `libmimalloc-sys 0.1.49`, `objc-sys 0.3.5`, `rayon-core 1.13.0`, `ring 0.17.14_...`.
- `bin/horizon-client` in prebuilt is a 9,312-byte stub (`ls -lh`: 9.1K), sha256 `2fb7b7fdcc0e41bc216a0d13435037bef1dfc2ffbe9bedbdb6dd672b578f503e` (same as `player-game/native/horizon-srp/horizon-client.bak-prepatched`). Not a full game client binary.

Interpretation [INFERENCE]: this prebuilt is an official Horizon build/package for dd67b76 (SDK/link/runtime artifact), and Horizon itself already includes a native/WASM mod system; that is an engine capability, not evidence of "game files extending the engine" after the fact.

### 3) Local engine/mod-API extension (concrete diff)

Repo: `/Users/guish/horizon-local/horizon-dd67b76` (origin horizon-rust/horizon).

Local commits on top of official dd67b76ff2:

```text
a8de75faf2 wip: add read_block_state/place_block/entity_dimension_id for local srp_core build
96ab565350 feat(mod-api): add read_block_state, place_block, entity_dimension_id endpoints
dd67b76ff2 feat(rendering): an HDR Color Boost slider for wide-gamut displays (#18351)   [official]
```

`git show --stat` evidence:

- `96ab565350`: 1 file changed, 52 insertions — `crates/horizon-mod-api/src/helpers.rs` (new). Adds helpers `set_block`, `set_block_by_name`, `broadcast`, `level_day` over `ServerHost`/`BlockEdit` API.
- `a8de75faf2`: 15 files changed, 374 insertions(+), 16 deletions(-). Touches mod vocab/API generation and client-side native modding glue:
  - `crates/horizon-mod-vocab/src/host/world_edit.rs` (+`place_block`, +`read_block_state`)
  - `crates/horizon-mod-vocab/src/host/entities.rs` (+`entity_dimension_id`)
  - `crates/horizon-mod-vocab/src/host/levels.rs` (+`level_set_difficulty`, +`level_set_day_time`)
  - `crates/horizon-mod-api-gen/src/host.rs`
  - `crates/horizon-mod-api/src/lib.rs` (exposes `pub mod helpers;`)
  - client glue: `crates/horizon-client/src/game/modding/native_world_edit.rs`, `native_world_columns.rs`, `native_entity_refs.rs`, `native_living_refs.rs`, `native_player_inventory.rs`, `native_level_world.rs`, `native_goal_ticks/live_entity.rs`, `game/world/world_rest.rs`, etc.

Endpoint signatures added (from local source / commit):

- `WorldEditServerHost::place_block(&mut self, dimension: &str, pos: [i32; 3], block: BlockState) -> Result<bool, String>` (`horizon-mod-vocab/src/host/world_edit.rs:25`)
- `WorldEditServerHost::read_block_state(&self, dimension: &str, pos: [i32; 3]) -> Option<BlockState>` (`horizon-mod-vocab/src/host/world_edit.rs:89`)
- `EntitiesBackend::entity_dimension_id(&self, entity: EntityRef) -> Option<String>` (`horizon-mod-vocab/src/host/entities.rs:178`)

**Not present in official dd67b76ff2:** `git show dd67b76ff2:crates/horizon-mod-vocab/src/host/world_edit.rs | grep read_block_state|place_block` => no match; `git show dd67b76ff2:crates/horizon-mod-vocab/src/host/entities.rs | grep entity_dimension_id` => no match.

### 4) SRP mod depends on the local extension

SRP source: `/Users/guish/horizon-local/player-game/native/horizon-srp/horizon-native-mods/srp_core/`

- `Cargo.toml`: depends on `horizon-mod-api = { path = ".horizon/sdk/api/crates/horizon-mod-api" }`.
- SDK copy exists: `horizon-native-mods/srp_core/.horizon/sdk/api/crates/...` (real dir, not symlink). That SDK contains the extended endpoints:
  - `.../horizon-mod-vocab/src/host/world_edit.rs:25` `place_block`
  - `.../horizon-mod-vocab/src/host/world_edit.rs:89` `read_block_state`
  - `.../horizon-mod-vocab/src/host/entities.rs:178` `entity_dimension_id`
  - `.../horizon-mod-api/src/helpers.rs` exists.
- SRP code actually uses the new endpoints (`src/lib.rs`): `read_block_state` at lines 2819, 5880, 6155, 6218, 6221, 6565, 6582, 6884, 10384, 10387, 15953, 15997, 17889; `place_block` at 5768; comment references `entity_dimension_id` at 6983 ("Prefer the engine API endpoint (entity_dimension_id) when available").

Built mod identity evidence (`player-game/native/horizon-srp/native-mods.json`):

```json
{"file":"libmod_srp_core.dylib","mod":"srp_core","identity":"a8de75faf2323bd710a15b47317664f7d1190a57 srp_core 0.1.0 1.99.1"}
```

Also `libmod_zombie_hard.dylib` carries the same `a8de75faf2...` identity.

### 5) The "game client" binaries are locally built (extended), not official dd67b76 game files

| File | Size/date | SHA256 (prefix) | Evidence |
|---|---:|---|---|
| `prebuilt-dd67b76/bin/horizon-client` | 9.1K, 2026-12-03 | `2fb7b7f...` | Small stub; same hash as `srp/horizon-client.bak-prepatched`. |
| `player-game/native/horizon-srp/horizon-client.bak-base-prebuilt` | 9.7K, 2026-12-05 | `3dc06ba...` | Small stub (different). |
| `player-game/native/horizon-srp/horizon-client` | 165M, 2026-12-14 | `5aa892f...` | Mach-O x86_64 executable. Strings contain `a8de75faf2323bd710a15b47317664f7d1190a57`, `horizon_mod_host::loading`, `horizon-mods`, and local build paths `/Users/guish/horizon-local/horizon-dd67b76/target/srp-nolto/release/build/...` and `/Users/guish/horizon-local/horizon-dd67b76/crates/horizon-client/src/...`. |
| `horizon-dd67b76/target/release/horizon-client` | 137M, 2026-12-03 | `9614bd8...` | Local build artifact. |
| `horizon-dd67b76/target/current-runtime/release/horizon-client` | 137M, 2026-12-14 | `1a06ee5...` | Local build artifact (different hash). |
| `player-game/native/horizon-srp/libhorizon_mod_host.dylib` | 161M, 2026-12-10 | (not hashed here) | Present alongside client; consistent with local native-mod runtime packaging. |

[INFERENCE] The 165M srp `horizon-client` was built from the locally modified horizon-dd67b76 source (srp-nolto target) and embeds the local WIP commit identity; it should be treated as a locally extended engine build, not an official Horizon game file.

### 6) Existing SRP docs already note engine-extension dependency (corroboration)

- `player-game/native/horizon-srp/REWRITE.md` (P5 "Engine extensions — PARTIAL") lists added APIs including `attack_target`, `living_hurt`, `break_block_status`, `is_climbing`/`climb`, `mob_age`/`mob_in_love`/`mob_set_in_love` and states "Still missing: `biome`, `dimension` and `sound_event` as loader data kinds ... boss bars, GUIs and custom projectile flight/hit behavior."
- `player-game/native/horizon-srp/RECON.md` / parity docs similarly treat engine extension as an explicit phase/risk. (Corroborative; primary evidence above is code/git/binaries.)

## Conclusions

### A. "Horizon 官方游戏文件" (what it means here)

- **Official/authoritative base identified:** Horizon source at `horizon-rust/horizon` commit `dd67b76ff2` and the matching prebuilt package `prebuilt-dd67b76` (`horizon-prebuilt.json` commit `dd67b76ff23e28c6d8e21859df600d31572f81a0`). 
- **Not official game files:** the 165M `player-game/native/horizon-srp/horizon-client` is a locally built binary from modified source (evidence: embedded a8de75f identity + local srp-nolto build paths). The prebuilt `bin/horizon-client` is only a 9.1K stub.
- **Player data files** (`player-game/saves`, `options.txt`, `horizon-mods.txt`, etc.) are runtime/user data, not engine code extensions.

### B. Did official Horizon game files extend the engine?

- **No evidence of post-hoc engine extension by "official game files".** The official prebuilt is itself the Horizon engine build (dd67b76ff2) and already includes a mod system (`horizon_mod_host/runtime/wasm/engine_slots/hooks/guest_stack/...`).
- **Yes, there is a local engine extension in this workspace** (not official): commits `96ab565350` + `a8de75faf2` on top of dd67b76 add mod-API endpoints/helpers needed for local SRP development.

### C. Mod API surface (relevant)

- **Engine-side mod system present in official dd67b76 prebuilt:** host/runtime/wasm/package/point-emit/engine-slots/hooks/guest-stack (per `facade_crates`).
- **Native mod SDK/API consumed by SRP as source:** `horizon-mod-api` (path dep into `.horizon/sdk/api/crates/horizon-mod-api`), with vocab/host generated surface.
- **Locally extended API used by SRP:** `read_block_state`, `place_block`, `entity_dimension_id` (+ helper functions `set_block*`/`broadcast`/`level_day` in local commit). Official dd67b76ff2 lacks these endpoints.

### D. Implications for SRP Rust mod

1. **Compatibility assumption (current):** SRP native mod targets a Horizon engine/build that exposes the locally extended mod-vocab endpoints (a8de75f). This is satisfied by the local extended source/build in this workspace.
2. **Compatibility risk (official dd67b76):** running the same SRP mod against a stock dd67b76ff2 engine/API is **not proven** and is likely incompatible at compile/API level because SRP calls `read_block_state`/`place_block` (and expects related SDK surface) that are absent from official dd67b76ff2. [INFERENCE: likely incompatible; not runtime-tested here.]
3. **Binary identity coupling:** `native-mods.json` pins SRP to identity `a8de75faf2... srp_core 0.1.0 1.99.1`; the 165M local client embeds the same commit identity. Mixing mismatched client/mod-host/mod builds is risky.
4. **Packaging/portability:** the "prebuilt" used for mod linking is dd67b76-labeled, but the SDK copy used by SRP is a local source SDK with extra endpoints. For reproducible/portable builds, the SDK and engine commit must match (either upstream the API extensions into Horizon or carry a clearly versioned fork).
5. **No evidence game-content files extend engine:** the observed engine extension is in Rust source/API (horizon-dd67b76 commits), not in player-game content files.

## Open questions / limits

- I did not run the game/client; conclusions are from source/git, metadata, binary strings, and file hashes.
- I did not compare against a network "official Horizon release" manifest; "official" is identified here as dd67b76ff2 (origin horizon-rust/horizon) and the local `prebuilt-dd67b76` package.
- The prebuilt package contains large `patch_files`/`registry_lock`/`files` payloads; I did not inspect their full contents (only metadata and structure).

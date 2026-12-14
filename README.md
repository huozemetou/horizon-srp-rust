# Horizon SRP (Rust native mod)

A Rust-native rewrite of the *Scape and Run: Parasites* (SRP) mod for the Horizon native-mod runtime. It targets behavioral parity with the reference mod; it is not a line-by-line port of the original Java code.

This is an experimental, local project. Several systems are still incomplete (see [Limitations](#limitations)).

## Status

- `cargo check` passes for the main crate (`mod-srp-core`). The last recorded release build finished with 0 errors and 4 warnings ([BUILD-STATUS.md](BUILD-STATUS.md)).
- Library tests: 89 passed, 0 failed in a recent local run (see [BUILD-STATUS.md](BUILD-STATUS.md)).
- A locally built `libmod_srp_core.dylib` loaded under the Horizon native-mod host in smoke runs ([BUILD-STATUS.md](BUILD-STATUS.md), [FINAL-GATES.md](FINAL-GATES.md)).

## Compatibility

This mod depends on a **locally extended Horizon mod API/SDK**, not the stock official one.

- Engine source `horizon-dd67b76` is at local commit `a8de75faf2` on top of official `dd67b76ff2`. The local commits add mod-API endpoints used by this mod: `read_block_state`, `place_block`, and `entity_dimension_id` (plus `level_set_day_time`/`level_set_difficulty` and helpers).
- The crate `horizon-native-mods/srp_core` (package `mod-srp-core`) depends on the matching vendored SDK and calls `read_block_state` and `place_block`. `native-mods.json` pins the mod to `a8de75faf2... srp_core 0.1.0 1.99.1`.
- The official `dd67b76ff2` prebuilt is the base, but there is no evidence that official game files include these local engine extensions. The stock `dd67b76ff2` API does not expose the endpoints above, so compatibility with an unmodified official prebuilt/game is not proven and is likely to fail at the API level.

Details and evidence: [ENGINE-EXTENSION-RESEARCH.md](ENGINE-EXTENSION-RESEARCH.md).

## Upstream / compatibility (worst case)

Official Horizon (`horizon-rust/horizon`, `main`) did **not** include the required mod-API endpoints when checked on 2026-12-14. See [OFFICIAL-ENGINE-CHECK.md](OFFICIAL-ENGINE-CHECK.md).

An upstream PR is open: [horizon-rust/horizon#23723](https://github.com/horizon-rust/horizon/pull/23723) (`7719408292`, 9 files, minimal patch). As checked on 2026-12-14, the PR is **open and not merged**; its GitHub checks were green.

The patch adds only the 4 endpoints SRP needs:

- `read_block_state(dimension, pos) -> Option<BlockState>`
- `place_block(dimension, pos, block) -> Result<bool, String>`
- `entity_dimension_id(entity) -> Option<String>`
- `living_hurt(living, amount, damage_type, source) -> bool`

Other local WIP extensions in the local engine tree are not required by SRP.

**If the PR is not merged**, this mod will not build/run against a stock Horizon that lacks these endpoints. Options (all require an engine build that includes the patch):

1. Build Horizon from a branch that includes PR #23723 (or the PR branch/fork).
2. Cherry-pick commit `7719408292` (or the equivalent patch) onto your Horizon base and build.
3. Use the local extended engine commits this repo was developed against (`a8de75faf2` on top of `dd67b76ff2`), if you have that local tree.

There is no merge commitment implied here; treat the PR as pending. For the exact patch scope and check status, see [UPSTREAM-PLAN.md](UPSTREAM-PLAN.md). For the local extension commits and evidence, see [ENGINE-EXTENSION-RESEARCH.md](ENGINE-EXTENSION-RESEARCH.md). For a short status summary, see [UPSTREAM-STATUS.md](UPSTREAM-STATUS.md).

## Build

```bash
cd horizon-native-mods/srp_core
cargo check                     # type check
cargo test --offline --release  # library tests
```

`cargo check` is the fast path. `cargo build` by itself produces an rlib; the deployable `libmod_srp_core.dylib` is produced by the static-`rustc` step in [`tools/verify_smoke.sh`](tools/verify_smoke.sh). Rebuilding through the prebuilt-SDK route is currently blocked by a `-D warnings` failure on an unused `Result` in SDK `helpers.rs:46` ([BUILD-STATUS.md](BUILD-STATUS.md)).

## Layout

| Path | Contents |
| --- | --- |
| `horizon-native-mods/srp_core/` | Main crate (`mod-srp-core`, own workspace, edition 2024) |
| `horizon-native-mods/srp_core/src/lib.rs` | Runtime hooks, commands, spawning/waves, game state |
| `horizon-native-mods/srp_core/src/srp_*.rs` | Data tables, helpers, and machine logic (e.g. `srp_infuser.rs`) |
| `horizon-native-mods/srp_core/.horizon/sdk/` | Vendored `horizon-mod-api` source SDK (locally extended) |
| `reference/` | Reference specs and data used for parity work |
| `tools/` | Build, verification, and asset scripts |
| `*.md` | Build, parity, audit, and research notes |

## Limitations

- The infuser machine logic exists (`src/srp_infuser.rs`) and is wired to `/srp infuse` and `/srp infuser`, but there is no container block-entity or GUI hook. Infuser interaction is command-only.
- `/srp demo` is manual. Auto-demo on player join has reported zero spawned entities/marker blocks and is not reliable.
- GUI/HUD screens, audio, biome data, and some crafting/recipe behaviors are incomplete.
- Other partial systems and parity gaps are tracked in [RUNTIME-GAPS.md](RUNTIME-GAPS.md), [FINAL-GATES.md](FINAL-GATES.md), and [COMPLETENESS-AUDIT.md](COMPLETENESS-AUDIT.md).

## License

MIT. See [LICENSE](LICENSE).

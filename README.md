# Horizon SRP (Rust native mod)

A Rust-native rewrite of the *Scape and Run: Parasites* (SRP) mod for the Horizon native-mod runtime. It targets behavioral parity with the reference mod; it is not a line-by-line port of the original Java code.

This is an experimental, local project. Several systems are still incomplete (see [Limitations](#limitations)).

## Status

- `cargo check` passes for the main crate (`mod-srp-core`). The last recorded release build finished with 0 errors and 4 warnings ([BUILD-STATUS.md](BUILD-STATUS.md)).
- Library tests: 89 passed, 0 failed in a recent local run (see [BUILD-STATUS.md](BUILD-STATUS.md)).
- A locally built `libmod_srp_core.dylib` loaded under the Horizon native-mod host in smoke runs ([BUILD-STATUS.md](BUILD-STATUS.md), [FINAL-GATES.md](FINAL-GATES.md)).

## Compatibility

The mod builds on the **stock Horizon mod API**. It was first developed against a locally
extended Horizon tree, but every host call it needs is now composed from stock methods
(see `horizon-native-mods/srp_core/src/srp_stock_compat.rs`).

- Upstream PR [horizon-rust/horizon#23723](https://github.com/horizon-rust/horizon/pull/23723)
  added `read_block_state`, `place_block`, `entity_dimension_id` and `living_hurt`; it was
  **closed** because stock already covers those calls: `level_block_state`,
  `level_set_block`/`edit_blocks`, `entity_level(e)?.dimension_id()` and `entity_hurt`.
- The crate `horizon-native-mods/srp_core` (package `mod-srp-core`) compiles against stock
  Horizon `origin/main` with no errors, and against the local extended dev tree used for smoke
  runs (which is stock plus extra WIP API).
- A few local-engine conveniences have no stock equivalent and are approximated or dropped:
  mob in-love state (breeding can find a partner but cannot set love), forcing the climbing
  flag (the engine already climbs on climbable blocks), and exact mob age (only the
  adult/baby split is readable).

Details and evidence: [ENGINE-EXTENSION-RESEARCH.md](ENGINE-EXTENSION-RESEARCH.md),
[OFFICIAL-ENGINE-CHECK.md](OFFICIAL-ENGINE-CHECK.md).

## Upstream / compatibility (worst case)

Official Horizon (`horizon-rust/horizon`, `main`) did **not** include the four mod-API
endpoints when checked on 2026-12-14, so PR #23723 was opened. It was closed on 2026-12-15:
the maintainer pointed out all four are already expressible with stock calls, and the mod
now uses those.

The local extended engine tree (`a8de75faf2` on top of official `dd67b76ff2`) is still what
the local smoke harness builds against; it is a development convenience, not a requirement.

For the exact patch scope and check status, see [UPSTREAM-PLAN.md](UPSTREAM-PLAN.md). For the
local extension commits and evidence, see [ENGINE-EXTENSION-RESEARCH.md](ENGINE-EXTENSION-RESEARCH.md).
For a short status summary, see [UPSTREAM-STATUS.md](UPSTREAM-STATUS.md).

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

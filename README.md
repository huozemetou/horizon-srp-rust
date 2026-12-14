# Horizon SRP (Rust native mod)

Rust-native rewrite of the *Scape and Run: Parasites* (SRP) mod for the Horizon native mod runtime. This is a local, experimental reimplementation aimed at behavioral parity with the reference mod, not a port of the original Java source.

## Status

- The canonical crate (`mod-srp-core`) compiles: the release build passes with 0 errors (4 warnings); `cargo check` is the fast type-check command. See [BUILD-STATUS.md](BUILD-STATUS.md).
- The library test suite (89 `#[test]` functions) passes in recent local work.
- A locally built `libmod_srp_core.dylib` loads under the Horizon native-mod host in smoke runs; see [BUILD-STATUS.md](BUILD-STATUS.md) and [FINAL-GATES.md](FINAL-GATES.md).

## Layout

| Path | Contents |
| --- | --- |
| `horizon-native-mods/srp_core/` | Canonical crate, package `mod-srp-core` (own workspace, edition 2024) |
| `horizon-native-mods/srp_core/src/lib.rs` | Runtime hooks, commands, spawning/waves, game state |
| `horizon-native-mods/srp_core/src/srp_*.rs` | Data tables, helpers and machine logic (e.g. `srp_infuser.rs`) |
| `horizon-native-mods/srp_core/.horizon/sdk/` | Vendored `horizon-mod-api` source SDK (locally extended) |
| `reference/` | Recovered reference specs/data used for parity work |
| `tools/` | Build, verification and asset scripts |
| `*.md` | Build, parity, audit and research notes |

## Compatibility — read before building

This mod is built against a **locally extended Horizon mod API**, not the stock official one:

- The engine source repo `horizon-dd67b76` is at local commit `a8de75faf2` on top of official `dd67b76ff2`. Those local commits add mod-API endpoints including `read_block_state`, `place_block` and `entity_dimension_id` (plus `level_set_day_time`/`level_set_difficulty` and helpers).
- `srp_core` depends on the matching vendored SDK and actually calls `read_block_state`/`place_block`. `native-mods.json` pins the mod identity to `a8de75faf2... srp_core 0.1.0 1.99.1`.
- The official/prebuilt `dd67b76ff2` artifact is the base; there is no evidence that official game files post-hoc extended the engine. The stock `dd67b76ff2` API surface does **not** contain the endpoints above, so compatibility with an unmodified official prebuilt/game is **not proven** and is likely to fail at the API level.

Full evidence and reasoning: [ENGINE-EXTENSION-RESEARCH.md](ENGINE-EXTENSION-RESEARCH.md).

## Build / check

```bash
cd horizon-native-mods/srp_core
cargo check                     # type check
cargo test --offline --release  # library tests
```

The deployable `libmod_srp_core.dylib` is produced by the separate static-`rustc` step in [`tools/verify_smoke.sh`](tools/verify_smoke.sh); `cargo build` alone yields an rlib. Rebuilding through the prebuilt-SDK route is currently blocked by a `-D warnings` failure on an unused `Result` in SDK `helpers.rs:46` (see [BUILD-STATUS.md](BUILD-STATUS.md)).

## Notes and limitations

- Experimental, local-only rewrite; several systems remain partial. See [RUNTIME-GAPS.md](RUNTIME-GAPS.md), [FINAL-GATES.md](FINAL-GATES.md) and [COMPLETENESS-AUDIT.md](COMPLETENESS-AUDIT.md).
- The infuser furnace's machine logic exists (`src/srp_infuser.rs`) and is wired to the `/srp infuse` / `/srp infuser` command, but there is **no container block-entity/GUI hook**; the menu is command-only.
- The demo is a **manual** `/srp demo` command. Auto-demo on player join reports zero spawned entities/marker blocks and is not reliable.
- GUI/HUD screens, audio, biome data and some crafting/recipe behaviors are incomplete; see the audit docs above.

## License

MIT — see [LICENSE](LICENSE).

# Upstream status (SRP mod-API endpoints)

Quick reference for the Horizon engine dependency. Last checked 2026-12-16.

## Summary

| Item | Value |
| --- | --- |
| Official repo | [horizon-rust/horizon](https://github.com/horizon-rust/horizon) (`main`) |
| Upstream PR | [#23723](https://github.com/horizon-rust/horizon/pull/23723) |
| PR commit | `7719408292` (9 files, minimal patch) |
| PR state | **Closed** (2026-12-15) by the maintainer: the endpoints duplicate stock calls |
| Mod state | **Migrated to stock API** (2026-12-16); compiles against official `origin/main` |

## What replaced the four endpoints

| PR endpoint | Stock call now used |
| --- | --- |
| `read_block_state(dimension, pos)` | `host.level(dimension)` + `level.block_state(host, pos)` |
| `place_block(dimension, pos, state)` | `level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS)` |
| `entity_dimension_id(entity)` | `entity.level(host)?.dimension_id()` |
| `living_hurt(living, amount, type, source)` | `living.entity().hurt(host, type, amount, source, source)` |
| `place_structure_template(dimension, snapshot)` | `host.edit_blocks(dimension, &BlockEdit { .. })` |

The shims live in `horizon-native-mods/srp_core/src/srp_stock_compat.rs`; call sites are unchanged.

## Genuine stock gaps (approximated)

- Mob in-love state: stock has no read or write. The breed goal still finds a valid adult
  partner, but cannot set love (so vanilla breeding is not triggered).
- Forcing the climbing flag: stock has none; the engine already climbs on climbable blocks.
- Exact mob age: only `LivingEntity.isBaby` is exposed (adult/baby split).

If one of these blocks a real use case, the maintainer asked for a `mod API: ...` issue on
horizon-rust/horizon naming the gap.

## Local development

The local smoke harness still builds against the extended dev tree
(`/Users/guish/horizon-local/horizon-dd67b76`, `a8de75faf2` on top of official `dd67b76ff2`).
That tree is a convenience for local runs, not a requirement of the mod source.

## Details

- [OFFICIAL-ENGINE-CHECK.md](OFFICIAL-ENGINE-CHECK.md) - live check that official `main` lacked the endpoints.
- [UPSTREAM-PLAN.md](UPSTREAM-PLAN.md) - the PR patch scope and check notes.
- [ENGINE-EXTENSION-RESEARCH.md](ENGINE-EXTENSION-RESEARCH.md) - local extension commits and evidence.

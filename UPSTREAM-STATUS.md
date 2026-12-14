# Upstream status (SRP mod-API endpoints)

Quick reference for the Horizon engine dependency. Checked 2026-12-14.

## Summary

| Item | Value |
| --- | --- |
| Official repo | [horizon-rust/horizon](https://github.com/horizon-rust/horizon) (`main`) |
| Required endpoints on official `main` (2026-12-14 check) | **Not present** |
| Upstream PR | [#23723](https://github.com/horizon-rust/horizon/pull/23723) |
| PR commit | `7719408292` (9 files, minimal patch) |
| PR state (2026-12-14) | Open, not merged |
| PR checks (GitHub, 2026-12-14) | Green |
| Endpoints SRP needs | 4 (see below) |

## Required endpoints (only these)

- `read_block_state(dimension, pos) -> Option<BlockState>`
- `place_block(dimension, pos, block) -> Result<bool, String>`
- `entity_dimension_id(entity) -> Option<String>`
- `living_hurt(living, amount, damage_type, source) -> bool`

Other local WIP extensions in the local engine tree are not required by SRP.

## If the PR is not merged

Build/run SRP against a Horizon build that includes this patch. Options:

1. Build Horizon from a branch that includes PR #23723.
2. Cherry-pick `7719408292` (or the equivalent patch) onto your Horizon base and build.
3. Use the local extended engine commits this repo was developed against (`a8de75faf2` on top of official `dd67b76ff2`), if you have that local tree.

No merge commitment is implied. Recheck PR state before relying on it.

## Details

- [OFFICIAL-ENGINE-CHECK.md](OFFICIAL-ENGINE-CHECK.md) — live check that official `main` lacks the endpoints.
- [UPSTREAM-PLAN.md](UPSTREAM-PLAN.md) — patch scope, files, and check notes.
- [ENGINE-EXTENSION-RESEARCH.md](ENGINE-EXTENSION-RESEARCH.md) — local extension commits and evidence.

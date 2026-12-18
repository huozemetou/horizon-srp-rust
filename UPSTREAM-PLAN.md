# Horizon upstream plan: SRP-needed mod-api extensions

Status: **PR closed (2026-12-15); mod migrated to the stock API (2026-12-16).**

The maintainer closed https://github.com/horizon-rust/horizon/pull/23723 because every
endpoint it added is already expressible with stock calls (`level_block_state`,
`level_set_block`/`edit_blocks`, `entity_level(e)?.dimension_id()`, `entity_hurt`).
`horizon-native-mods/srp_core` now builds against stock Horizon; see
[UPSTREAM-STATUS.md](UPSTREAM-STATUS.md) and
`horizon-native-mods/srp_core/src/srp_stock_compat.rs`. The section below is kept as the
record of the closed PR.

## Final state

- Worktree: `/Users/guish/horizon-local/horizon-upstream-ext`
- Branch: `feat/mod-api-srp-core-endpoints` (tracks `fork/feat/mod-api-srp-core-endpoints`)
- Base: `origin/main` @ `6b8cc6ea387b fix(mods): bound armour extraction checks creative mode (#22528)` (fetched via `gh auth git-credential`)
- Commit: `7719408292 feat(mod-api): add block state, entity dimension, and living hurt endpoints`
- PR: https://github.com/horizon-rust/horizon/pull/23723 (`feature(mod-api): add block state, entity dimension, and living hurt endpoints`)

## Patch (9 files, 129 insertions / 1 deletion)

SRP-needed endpoints only:

- `read_block_state(dimension, pos) -> Option<BlockState>` (vocab `world_edit.rs`, impl `native_world_columns.rs`)
- `place_block(dimension, pos, block) -> Result<bool, String>` (vocab `world_edit.rs`, impl `native_world_edit.rs`)
- `entity_dimension_id(entity) -> Option<String>` (vocab `entities.rs`, impl `native_entity_refs.rs`, goal-tick view `native_goal_ticks/live_entity.rs`, added to `GOAL_VIEW_READS` in `mod-api-gen`)
- `living_hurt(living, amount, damage_type, source) -> bool` (vocab `living.rs`, impl `native_living_refs.rs`)

Also included (required by `place_block` checked-write arg conversion): `crates/horizon-mod-api-gen/src/host.rs` maps checked-write boundary conversion errors to `String` when the method returns `Result<_, String>`.

Excluded (per plan): helpers (`set_block`/`set_block_by_name`/`broadcast`/`level_day`), `world_rest.rs` SRP-fallback WIP, `living_knockback`, `player_clear_inventory`, `level_set_difficulty`/`level_set_day_time`, and all unrelated dirty-worktree changes from `horizon-dd67b76`.

## Checks

- `git fetch origin main`: OK (with `gh auth git-credential`); branch reset/rebased onto latest `origin/main`.
- `rustfmt --edition 2024 --check` on the 9 touched files: **PASS** (after a small fmt fix, amended before PR).
- Manual review: signatures/patterns match existing host endpoints (`entity_level`, `edit_blocks`, `hurt_target`).
- `cargo check -p horizon-mod-vocab -p horizon-mod-api-gen -p horizon-mod-api -p horizon-client`: **BLOCKED in this environment** (crates.io/index network transfer failures; offline cache missing some deps such as `ab_glyph`/`errno`/`clap 4.6.10`).
- `python3 tools/pr_ready.py --base origin/main --quick`: **BLOCKED in this environment** for the same network/cache reason (ran but failed during compile/test steps; no clean self-check block produced).
- Targeted tests: not run (same env blocker).

## Notes / risks

- `place_block` is implemented as a one-block `BlockEdit` wrapper (`edit_blocks`) and inherits its semantics (ticked level only, no neighbour notification, whole-chunk sync, block-entity drop/create as `edit_blocks` does).
- `read_block_state` returns `None` for non-ticked dimension, unloaded chunk, or out-of-layout Y.
- `entity_dimension_id` follows `entity_level` resolution pattern; goal-tick view returns current level id for a valid mob.
- `living_hurt` validates finite/positive amount, resolves target/source, delegates to engine `hurt_target`.
- If CI/maintainer requests, split into smaller PRs (world block read/write vs entity dimension vs living_hurt) — currently one focused commit.

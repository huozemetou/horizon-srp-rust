# OFFICIAL Horizon Engine Check

Date: 2026-12-14 (checked live against GitHub)
Update 2026-12-16: the upstream PR built on this check (#23723) was closed by the maintainer;
stock already exposes equivalents for all four endpoints, and the mod now uses them.

Scope: answer "官方的引擎是否有扩展？" for the mod-API extensions we care about (`read_block_state`, `place_block`, `entity_dimension_id`).

## Bottom line

- **No.** The official engine repo (`horizon-rust/horizon`, default branch `main`) does **not** contain the three mod-API extensions `read_block_state`, `place_block`, or `entity_dimension_id` as of the latest checked main commit.
- The local commits that add these extensions (`96ab565350`, `a8de75faf2`) exist only in the local clone `/Users/guish/horizon-local/horizon-dd67b76` and are **not** on official GitHub.
- The official base commit referenced locally (`dd67b76ff23e28c6d8e21859df600d31572f81a0`) **does** exist on official main (it is an older main commit). Official main has moved far ahead of that base.

## Evidence

### 1) Official repo / branch / latest state (GitHub API / gh)

Source: `gh repo view horizon-rust/horizon --json name,defaultBranchRef,url,pushedAt,latestRelease`

- Repo: https://github.com/horizon-rust/horizon
- Default branch: `main`
- pushedAt: `2026-12-14T11:40:48Z`
- Latest stable release: `Horizon 0.2.97: Prepare, signs and 16 more fixes` (tag `v0.2.97`, published `2026-10-28T20:57:32Z`, https://github.com/horizon-rust/horizon/releases/tag/v0.2.97)

Recent main commits (source: `gh api repos/horizon-rust/horizon/commits --jq '.[:10] | .[] | .sha, .commit.author.date, .commit.message'`):

- `7255e4cbbb5f` 2026-12-14T11:28:14Z `Regions: tick a level's regions on their own threads (#16273)`
- `cfeb0e5bc8c1` 2026-12-14T09:31:37Z `fix(launcher): a new server's panel port never lands on its game port (#23609) (#23610)`
- `25545b43af98` 2026-12-14T09:31:36Z `fix(launcher): discover installer Javas newest-name-first (#23611) (#23612)`
- `3d62ae373a53` 2026-12-14T09:31:34Z `fix(launcher): bring lang/en.json back in step with the strings the code asks for (#23629)`
- `94b3cdd74a0e` 2026-12-14T09:31:33Z `fix(server): say the game is stopped at once instead of waiting five minutes (#23656) (#23657)`
- `48a9f6d48a5b` 2026-12-14T09:31:31Z `fix(server): refuse a backup while the game is still restarting (#23658) (#23659)`
- `95beb8fa8893` 2026-12-14T05:00:12Z `perf(rendering): fix terrain autotuner clock-drop bias and scale fixture to far-RD workloads (#23619)`
- `65d1fa42161d` 2026-12-14T04:13:08Z `perf(rendering): synthesize @mesh wrapper for Horizon Shader API v0.2 [material] packs (#22279)`
- `347248e94191` 2026-12-14T03:54:31Z `fix(mobs): claim only real POI blocks in the parallel tick planner (#15519) (#23606)`
- `d393e3a6e19d` 2026-12-14T03:06:46Z `extra(rendering): 3D Rust Edition title banner with optional idle parallax (#21545)`

### 2) dd67b76 is present on official (base commit matches)

Source: `gh api repos/horizon-rust/horizon/commits/dd67b76ff23e28c6d8e21859df600d31572f81a0`

- SHA: `dd67b76ff23e28c6d8e21859df600d31572f81a0`
- Date: `2026-11-18T22:35:42Z`
- Message: `feat(rendering): an HDR Color Boost slider for wide-gamut displays (#18351)`
- URL: https://github.com/horizon-rust/horizon/commit/dd67b76ff23e28c6d8e21859df600d31572f81a0

This matches the local base commit exactly.

### 3) Local-only extension commits are NOT on official

Local clone inspected: `/Users/guish/horizon-local/horizon-dd67b76` (`origin https://github.com/horizon-rust/horizon.git`).

Local log (top):
- `a8de75faf2` `wip: add read_block_state/place_block/entity_dimension_id for local srp_core build` (local only)
- `96ab565350` `feat(mod-api): add read_block_state, place_block, entity_dimension_id endpoints` (local only)
- `dd67b76ff2` `feat(rendering): an HDR Color Boost slider for wide-gamut displays (#18351)` (matches official)

GitHub lookup:
- `gh api repos/horizon-rust/horizon/commits/96ab565350b9566fd9a9863f7fb0de537c8f0ef4` -> **422 "No commit found for SHA..."**
- `gh api repos/horizon-rust/horizon/commits/a8de75faf2` -> **422 "No commit found for SHA..."**

Conclusion: neither local extension commit exists in official horizon-rust/horizon.

### 4) Official main code does NOT contain the three symbols (file-level check)

Checked official `main` via `gh api repos/horizon-rust/horizon/contents/<path>?ref=main` (decoded content) on 2026-12-14:

- `crates/horizon-mod-vocab/src/host/world_edit.rs` (sha `43790b653f3f015683777cad772c275f19e4124d`, 7783 bytes)
  - contains: `edit_blocks`, `upgrade_block_entity_nbt`, `upgrade_entity_nbt`, `upgrade_block_state_nbt`, `data_fix`, `surface_heights`, `read_columns`, `terrain_surface`, `structure_template`
  - **no `read_block_state`**, **no `place_block`**
- `crates/horizon-mod-vocab/src/host/entities.rs` (sha `cd5ec405fb9c90375ba4055fa78af058b6ca36cb`, 78121 bytes)
  - contains `entity_dimensions(&self, entity: EntityRef) -> Option<[f64; 2]>` etc.
  - **no `entity_dimension_id`** (and no `dimension_id` method on entity ref API)
- `crates/horizon-mod-api-gen/src/host.rs` (sha `ea13d4b4d08128816594104e56cd50537492b78d`)
  - **no `read_block_state` / `place_block` / `entity_dimension_id`**
- `crates/horizon-client/src/game/modding/native_world_edit.rs` (sha `c9c84f8b0600ea3f16b75415f3806546f0dba5dc`)
  - exposes `chunk_write_gate(...)` only (no read/place block state API)
- `crates/horizon-client/src/game/modding/native_entity_refs.rs` (sha `7dca1cc1323e7e1b1a9b978c2cd19f69c15a79a1`)
  - has `dimension_key_id(...)` and uses `level.dimension_id()`; **no `entity_dimension_id(...)`**
- `crates/horizon-mod-api/src/lib.rs` exists on official (sha `a8b8229256a21bac1240df684c86dd906b8980af`), but `crates/horizon-mod-api/src/helpers.rs` requested on official main returns **404 Not Found**.

Code search (`gh search code 'read_block_state repo:horizon-rust/horizon'` / `place_block` / `entity_dimension_id`) returned no matching code results.

### 5) Releases / tags / prebuilts (official)

Source: `gh api repos/horizon-rust/horizon/releases --jq ...` and `gh api repos/horizon-rust/horizon/tags`

- Latest stable release: `v0.2.97` (2026-10-28), see above.
- Recent prerelease/nightly SDK artifacts visible:
  - `sdk-7ec3f5b46c2cd06bff377e8080bffef3e7edff19` ("Mod SDK 7ec3f5b46c", prerelease, 2026-12-14T01:05:33Z) https://github.com/horizon-rust/horizon/releases/tag/sdk-7ec3f5b46c2cd06bff377e8080bffef3e7edff19
  - `nightly` ("Nightly 2026-12-13 · 7ec3f5b", prerelease, 2026-12-14T01:08:56Z) https://github.com/horizon-rust/horizon/releases/tag/nightly
- Recent tags (top 10): `v2026.10.23`, `v2026.10.22.16` ... `v2026.10.22.08` (no newer stable tag than v0.2.97 observed; nightly/sdk tags exist as releases).

## What the local (non-official) commits add (delta)

Local-only commits on top of `dd67b76ff2`:

1. `96ab56535080004328b028c3b8c60b7360ec3a8d` (2026-12-04 local author date) "feat(mod-api): add read_block_state, place_block, entity_dimension_id endpoints"
   - Adds `crates/horizon-mod-api/src/helpers.rs` with convenience helpers (`set_block`, `set_block_by_name`, `broadcast`, `level_day`).
   - Note: despite the message, the diff for this commit itself only adds `helpers.rs`; the actual API surface wiring appears in the next commit.

2. `a8de75faf2323bd710a15b47317664f7d1190a57` (2026-12-04 local author date) "wip: add read_block_state/place_block/entity_dimension_id for local srp_core build"
   - Touches (local): `crates/horizon-mod-vocab/src/host/world_edit.rs`, `crates/horizon-mod-vocab/src/host/entities.rs`, `crates/horizon-mod-api-gen/src/host.rs`, `crates/horizon-mod-api/src/lib.rs`, `crates/horizon-client/src/game/modding/native_world_edit.rs`, `crates/horizon-client/src/game/modding/native_entity_refs.rs`, plus related native modding files (`native_living_refs.rs`, `native_player_inventory.rs`, `native_world_columns.rs`, `native_goal_ticks/live_entity.rs`, `native_level_world.rs`, `world_rest.rs`).
   - Intended delta (per commit name + local research context): expose `read_block_state`/`place_block` on world-edit host path and `entity_dimension_id` on entity host path.

## Delta summary (official vs local-needed)

| Capability | Official main (7255e4cbbb5f / 2026-12-14) | Local dd67b76+patches |
|---|---:|---:|
| `read_block_state` (mod API world-edit read) | Missing | Present in local WIP commit `a8de75faf2` (not official) |
| `place_block` (mod API world-edit place) | Missing | Present in local WIP commit `a8de75faf2` (not official) |
| `entity_dimension_id` (mod API entity dimension lookup) | Missing | Present in local WIP commit `a8de75faf2` (not official) |
| Base dd67b76 (`#18351`) | Present | Present (base) |

## Notes / limits

- "Official latest" was interpreted as latest commit on official default branch (`main`) at check time: `7255e4cbbb5f` (2026-12-14T11:28:14Z). Official main is much newer than dd67b76.
- This check confirms symbol/commit presence on official GitHub; it does not prove there is no differently named equivalent. No differently named equivalent was identified in the inspected world_edit/entities host files.
- Local `a8de75faf2` is marked `wip` and was described locally as "for local srp_core build"; it should not be treated as upstreamed/official.

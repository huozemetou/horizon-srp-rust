# FINAL-GATES — full gate matrix (2026-12-06 final rerun after palette fix)

All commands run from `player-game/native/horizon-srp` unless noted. Exact outputs: `/tmp/srp-final3-gates/g1..g9.out`.
Seven gates exit 0; `verify_live_assets.py` exits 1 as expected (`ok:false`, only 8 texture refs unresolved). No blockers.

| # | command | exit | verbatim key result |
|---|---|---:|---|
| 1 | `python3 tools/extract_assets.py --check` | 0 | `"ok": true`; rows=2842, selected=2029, missing_required_selected=8, staged_only=2021, extracted=1845, shared=121, shared_source_files=22, absent_no_source=49, derivable_generated=14, ambiguous=0 |
| 2 | `python3 tools/asset_manifest.py --check` | 0 | `"ok": true`; blocks=387, items=298, rows=2842, rows_missing_required=8 (texture only), 8 reconcile booleans true, sound count/path crosscheck true, 15 reference-stale ids excluded |
| 3 | `python3 tools/verify_resourcepack.py --check` | 0 | `"ok": true`; blockstates=409, models=931, png=649, events=432, ogg_refs=1417, live_ogg=1376, errors=0, known_unreachable=41 |
| 4 | `bash tools/verify_assets.sh` | 0 | `ASSETS CHECK PASS`; staged_converted=1991; live_ogg=785, missing_in_jar=26, unique_ogg=811 |
| 5 | `python3 tools/verify_parity.py --json` | 0 | `"ok": true, "checks": 6, "failed": 0`; blocks=387/387, entities=143, items=298, structures=55; srp_core sha b78357a03e4d |
| 6 | `python3 tools/verify_data_schema.py` | 0 | `"ok": true`; errors=[]; recipes=11, advancements=5, loot_reference=5, structures_staged=55, blocks=387, items=298; **palette_states_checked=123, palette_states_unregistered=0** (new guard) |
| 7 | `python3 horizon-native-mods/srp_core/tools/convert_assets.py --check` | 0 | `CHECK PASS`; events=432, unique_ogg=811, present/live=785, missing_in_jar=26, staged_ogg=0 |
| 8 | `python3 tools/verify_live_assets.py` | 1 (expected) | `"ok": false`; live_files=2778, live_blockstates=409, live_models=933, live_textures=649, missing_blockstates=0, required_item_models=283, missing_item_models=0, unresolved_refs=8 |
| 9 | `cd horizon-native-mods/srp_core && cargo test --offline --release` | 0 | `test result: ok. 13 passed; 0 failed`; 0 doc-tests |
| 10 | sha + scratch consistency | 0 | full sha `b78357a03e4d62dda3ff88eaab9105acdb45e6217c73e02a439f22af49a59bb7` = disk `libmod_srp_core.dylib` = `native-mods.json:5`; parity host dylib sha `490fc81f52bb` disk=fresh |

## Smoke / cache note
The harness reused a pre-deadblood `mod-content` cache (older logs report 41244). Only `smoke-game/.horizon-cache/mod-content` was deleted, then `bash tools/verify_smoke.sh /tmp/srp-smoke-palette.log` gave exit 0, `SMOKE PASS`, `deployed: srp_core=b78357a03e4d, zombie_hard=b21802f4af13`, `decl=143/143`, `Done (8.732s)`, `content from 2 mod(s)`, `resources loaded in 5.5s; 41284 block states, 2342 items, 67 biomes`; zero refusals/SRP WARN/ERROR (only the vanilla `ambient_entity_effect` note). New cache `7aacc625432da8cc`; sha `b78357a03e4d…` unchanged.

## Runtime matrix
- Bare console: `srp structures` -> 55 ids; `srp structure ballbig 0 10 0` -> 0/804 (unloaded columns); `srp projectile orbboom 0 20 0` -> refused; `srp status` -> Phase 0.
- With a joined offscreen client in a throwaway offline server dir, after the state-registration fix: `srp structure ballbig 0 10 0` -> **`804/804 blocks written`**, 0 refused, 0 `block write skipped`; `srp projectile orbboom 0 20 0` -> `projectile orbboom spawned as #326 at [0.0, 20.0, 0.0]`; `srp structures` -> 55 ids; `srp status` -> Phase 0. Before the fix the same command was `698/804, 106 refused`.
- Fresh offscreen client world: exit 0, `error:null`, 822 frames, 49 chunks, 881 meshed sections, 41284 block states / 2342 items, zero warn/error/refusal lines. Op-2 chat commands return `Incorrect argument for command` on the singleplayer control-socket path.

## Remaining exact gaps
8 textures (7 frost-bush + 1 venkrolsv, jar-absent); 26 missing ogg / 41 known_unreachable; 5 block-entity NBT tags in 2 structures with empty Items (read-only host API); no mod-facing natural worldgen template registration; custom effect/cooldown ids missing; GUI/audio unverified; ARR local-only. Runtime-only 3-variant palette gap above. See `FINAL-CLOSURE.md`.

## Data-slice addendum (2026-12-07, reference-faithful revert)

`tools/verify_parity.py` is restored to its original `check_literals` implementation; the earlier 24 unresolved `srp_core:` literals are therefore still a FAIL. This is an honest data/tooling gap: those 24 ids are real staged structure ids, but the original verifier only resolves blocks/items/declared entities/loader kinds. `tools/verify_data_schema.py` and `tools/verify_resourcepack.py` were never edited. `verify_data_schema.py` remains ok=true with 5 loot tables and 1417 sound-event refs; `verify_resourcepack.py --check` reports `known_unreachable=41`, `errors=0`.

## Addendum 2026-12-08 (reference jar restored, decompiled corpus rebuilt)

The durable jar `reference/SRParasites-1.10.9.jar` (sha256 `9105144640…2f37b`) is now the reference
source; `~/.cache/srp-ref/decompiled` holds the CFR corpus regenerated from it (kept outside the
repo for the clean-room policy).

Landed this pass, each with reference `file:line` in the source:
- Per-entity loot tables recovered from `SRPEventHandlerBus.setLoot` + `SRPConfigMobs`:
  61 entities / 114 tables (`reference/spec/entity-loot.json`, `data/srp_core/loot_table/entities/`).
  The 47 legacy alias-named tables moved to `data/srp_core/staging/loot/legacy_entity_loot/`.
- Orb effects (`src/srp_orb_effects.rs`, 23 entities) and `orbApplyEffects` semantics; orb
  lifecycle wait 40 -> ignite 7 -> burst 5/45/90; orb pulse damage/effects aligned.
- COTH conversion table (exact `COTHVictimParasite`), VIRA melee multiplier, COTH-only player death
  conversion; invented viral spread and pulse mob infection removed.
- Evolution: difficulty cap 0/0/10/10, EP cap 2.1e9, death penalty always -tier without phase
  regression (DEBAR suppresses), kill EP only for parasite killers.
- Full reference en_us keys merged (2494 keys).

Final gate state after the pass: `verify_parity.py --json` ok 6/6; `verify_data_schema.py` ok;
`verify_resourcepack.py --check` ok; `asset_manifest.py --check` ok; `verify_assets.sh` PASS;
`verify_live_assets.py` ok; `convert_assets.py --check` PASS; `cargo test --offline --release` 23/23.

### Remaining genuine gaps (documented, not fabricated)
- Heart/node world registry and nexus grow/summon AI (see `reference` reports under
  `.planning/2026-12-08-srp-1to1-closure/reports/`).
- Dispatcher/Rooter mechanics, scent phase II, per-entity COTH key machine and assimilation hide.
- Advancement granting needs a host `grant_criterion` surface; 283 jar crafting recipes and the
  infuser-furnace/brewing machine behavior are not active gameplay yet.
- GUI/HUD screens, audible playback, biome data kind, block-entity NBT write for the 5 remaining tags.
- 26 oggs absent from the reference jar, 8 texture refs with no source art, ARR license (local-only).

### Addendum 2026-12-08 (after the block/item + heart/node landings)

- Block/item properties: spec `hardness` 94->325, `resistance` 76->209, `light` 21->385,
  `sound` 195->319, `random_ticks`/`requires_tool` 385, item `stack_size` 0->261; generated block
  JSON now carries those loader-supported fields plus `item:false` for 26 double-slab/deadblood ids.
  `tools/recover_block_item_properties.py --check` is the determinism gate.
- `data/minecraft/tags/block/mineable/{pickaxe,axe,shovel}.json` now lists the 171 SRP blocks with a
  recovered tool class, so `requires_tool` blocks can actually drop.
- Heart/node registry: persisted `HeartNode` records (dimension/pos/age/type/active), age tiers
  1/2/3 at 10/40 days, spread 200/800/4000 and effect 400/1600/8000, `biomeheart` ACTIVE sync,
  pruning, break removal, spawn-time COTH in effect range, and six-neighbour material infestation.
- Boss bars: the invented global evolution bar is retired; Nexus SIV entities get per-entity bars
  (`srp_core:nexus_<entity>`) with health progress, matching the reference's mob-bound bars.
- Loot: multi-condition pools now emit one typed `minecraft:all_of` object (the engine rejects a
  bare condition array); `verify_data_schema.py` guards plural `conditions`.
- Smoke (final, after the boss-bar change): `SMOKE PASS` with `Done (8.710s)`, `content from 2 mod(s)`,
  41282 block states / 2317 items / 73 biomes, `decl=143/143`, zero refusals/SRP WARN/ERROR,
  deployed `srp_core=7fdcdcb723a9` (`/tmp/srp-smoke-2026-12-08d.log`).
- `cargo test --offline --release`: 30 passed / 0 failed.

### Addendum 2026-12-08 (content activation + nexus growth)

- 172 of the jar's 283 1.12 crafting recipes now load as real `minecraft:crafting_shaped/shapeless`
  recipes (`tools/recover_crafting_recipes.py`, spec `reference/spec/crafting-recipes.json`);
  111 remain typed exceptions (metadata variants, ore-dictionary ingredients, ids absent from the port).
- All 43 reference advancement assets are landed (`tools/recover_advancements.py`, spec
  `reference/spec/advancement-assets.json`): the 5 code-backed criteria plus 38 data-only ones,
  8 icon variant stand-ins and 1 reward recipe dropped (its recipe is not landed).
- Nexus growth AI: `SrpNexusGrowGoal` ports the stage clock (SI 240-300, SII 300-360, SIII 600-1200
  ticks), phase penalties (never at phase 1-2, 0.95 at 3, always at 4+), SIII->SIV heart-coverage
  block, and upgrades through a new `Upgrade` goal signal that summons the next stage and discards
  the old entity. Beckon/Dispatcher/Rooter summon budgets and Dispatcher/Rooter combat stay open.
- `cargo test --offline --release`: 31 passed / 0 failed.

### Addendum 2026-12-08 (advancement grants)

- No new engine endpoint was needed: Horizon's vanilla `advancement grant <player> only
  <advancement> <criterion>` command already exists and `Commands::run_command` runs at permission
  level 4 (horizon-mod-vocab/src/host/services.rs:145).
- Ported grant listeners: `hunt_season` (fixed 24000-tick window, 50 parasite kills),
  `cut_roots` (1000 rupter kills), `enemy_enemy` (creeper kill, players within 64), `monument` and
  `qliphoth_overload` (SIV joins, players within 256). Counters are in-memory; the reference stores
  them in player NBT and the port has no player-NBT write.
- The other seven `minecraft:impossible` criteria need systems the port does not have (celestial
  events, bestiary discovery, bough use, player-vs-player FEAR, Nogla shearing), recorded as
  exceptions rather than faked.
- Final smoke: `SMOKE PASS`, `Done (9.579s)`, `decl=143/143`, deployed `srp_core=b0353e5baf8d`
  (`/tmp/srp-smoke-2026-12-08h.log`). `cargo test --offline --release`: 32 passed / 0 failed.

### Addendum 2026-12-08 (Beckon tables, scent, COTH immunity)

- `src/srp_beckon_tables.rs` (42 rows / 4 stages) recovered from `SRPConfigMobs`; Summon goal
  signals now pick stage-appropriate mobs under the 4/9/12/12 point budget. CA lock and
  per-stage summon limits remain open.
- Scent: chosen host gets max_health x10 + full heal and is restored at the end; phase II keeps a
  per-scent activity counter and summons waves from the phase table at activity >= 12
  (reference uses its own wave table).
- COTH immune list (SRPConfigSystems.java:93-94) is enforced: immune mobs lose COTH, never convert.
- Final smoke: `SMOKE PASS`, `Done (9.014s)`, `decl=143/143`, deployed `srp_core=dfd5103480e3`
  (`/tmp/srp-smoke-2026-12-08j.log`). `cargo test --offline --release`: 34 passed / 0 failed.

### Addendum 2026-12-08 (scent wave tables, CA budget)

- Full scent wave tables recovered: 9 levels with mob pool, danger threshold and min/max mobs
  and waves (`src/srp_scent_tables.rs`, `reference/spec/scent-tables.json`). Phase II sums now
  spawn the reference pool 7..16 blocks from the target at activity >= 12.
- Beckon collective-attack budget: same-stage beckons within 40 blocks add floor(count*0.5) to
  the summon budget at count >= 4. The reference lock/unlock handshake is still open.
- Final smoke: `SMOKE PASS`, `Done (8.312s)`, `decl=143/143`, deployed `srp_core=16f1003d5c0b`
  (`/tmp/srp-smoke-2026-12-08k.log`). `cargo test --offline --release`: 35 passed / 0 failed.

### Addendum 2026-12-08 (Rooter aura)

- Nexus entities are tracked at join with a periodic existence check. Rooter SI-SIV applies
  PIVOT/PARATE (300 ticks, amp stage-1) to parasites in 20/30/40/56 blocks every 12/10/8/6 s.
- Final smoke: `SMOKE PASS`, `Done (9.485s)`, `decl=143/143`, deployed `srp_core=ac963ecdb000`
  (`/tmp/srp-smoke-2026-12-08l.log`). `cargo test --offline --release`: 36 passed / 0 failed.

### Addendum 2026-12-09 (Nexus batch, attachments, HUD, infuser module)

- Nexus: Beckon collective-attack lock/commit and nearby same-stage locking, per-stage summon
  config, Beckon SIV thunder/upgrade/heart placement, Dispatcher runtime storage/relocation/combat
  with stage caps. (Implemented in lib.rs from the recovered reference report; the writer's
  connection dropped before it could report, but the crate compiles and all tests pass.)
- Attachment-backed persistence: COTH conversion key, hunt-window counter and rupter-kill counter
  are stored as Horizon attachments (entity NBT) instead of in-memory maps.
- HUD: `srp_core:hud` GUI layer above the hotbar, drawn from the pure `src/srp_hud.rs` lines.
- `src/srp_infuser.rs`: infuser-furnace machine logic (6 slots, shared fuel, dual progress, output
  merge, reference quirks) with 4 tests; menu/GUI wiring is still to come.
- Final smoke: `SMOKE PASS`, `Done (9.723s)`, `decl=143/143`, deployed `srp_core=1f20cb5fa8b4`
  (`/tmp/srp-smoke-2026-12-09a.log`). `cargo test --offline --release`: 53 passed / 0 failed.

### Addendum 2026-12-09 (adaptation persistence)

- Per-entity adaptation now persists through the `srp_core:adaptation` attachment: loaded on
  entity join, flushed every 200 ticks and on death, discarded at death like the reference NBT.
- Infuser furnace menu/GUI wiring is not landed: `open_menu` is a container menu and the
  infuser block has no block entity, so a correct slot-rule/GUI pass needs a block-entity part
  first. The machine logic (`src/srp_infuser.rs`) is ready and tested.
- Final smoke: `SMOKE PASS`, `Done (9.695s)`, `decl=143/143`, deployed `srp_core=49e4e0a3e3e9`
  (`/tmp/srp-smoke-2026-12-09b.log`). `cargo test --offline --release`: 53 passed / 0 failed.

### Addendum 2026-12-09 (per-dimension evolution + EIV)

- Evolution is now per dimension: `EvolutionState { phase, points, cooldown_until, can_gain,
  can_loss, eiv_health, eiv_area }` with reference defaults (-1, -300, flags true), configured
  starts, `evolution_check_kills` (strict `>` advance, `>=` regression, upward cascade, 2.1e9 cap,
  phase -2 lock, post-change cooldown), origin list with phase caps/spacing/daily growth/daily EP
  and spawn-envelope gating. Old `evo_points=` state migrates to the overworld record.
- `srp_nexus_tables` integrated for Rooter effect range/cooldown and Dispatcher active caps.
- Final smoke: `SMOKE PASS`, `Done (8.233s)`, `decl=143/143`, deployed `srp_core=ad89f63fa7ca`
  (`/tmp/srp-smoke-2026-12-09c.log`). `cargo test --offline --release`: 63 passed / 0 failed.


### Addendum 2026-12-10 (AI goal ranked list closed out)

- Every ranked CUSTOM goal in `reports/per-mob-ai.md` now has a port goal except two that need
  absent subsystems: `EntityAIFollowBodies` (5 entities) needs the `EntityCanHaveBodies` worm body
  chain (no body-chain or following-link support exists in the port) and vanilla
  `EntityAIOpenDoor` needs door-aware navigation nodes. Both stay documented gaps, not stubs.
- `EntityAIBlockLight` audit closed three mismatches: FIRE material skip, Y-scan upper bound from
  `dimensions()` height, zero-hardness first-tick break without a fabricated progress value.

### Addendum 2026-12-09 (per-mob AI inventory + follower family)

- Full per-mob AI inventory recovered: 143 ids, 48 goal classes, 1467 inherited rows; 119/131 mobs
  need a custom Rust goal (`reports/per-mob-ai.md` under `.planning/2026-12-08-srp-1to1-closure/`).
- Landed the top-ranked family: `SrpParasiteFollowGoal` (leader band 3..10) and
  `SrpGetFollowersGoal` (5 followers per leader, 20-tick scan) over a shared leader map.
- Final smoke: `SMOKE PASS`, `Done (8.291s)`, `decl=143/143`, deployed `srp_core=0850fbf74b2f`
  (`/tmp/srp-smoke-2026-12-09d.log`). `cargo test --offline --release`: 63 passed / 0 failed.

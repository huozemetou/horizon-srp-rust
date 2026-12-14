# SRP behavior parity — final status (2026-12-06)

Scope: `player-game/native/horizon-srp/horizon-native-mods/srp_core`. Only `src/lib.rs` and this
record were changed by this workstream; srp-plan's recipe/loot/advancement/attribute loader hooks
were left intact. No Minecraft server was started.

## Summary

- 8/8 previously unrecovered goal lists recovered from the CFR 0.152 corpus and wired into
  `SRP_GOAL_TABLE`; `SRP_UNRECOVERED` is down from 18 to 10 typed non-living projectile records.
- Target selection now writes through `GoalContext::set_target`; breeding requires two distinct
  same-kind adults; custom projectile damage/fuse/cooldown is ported where the engine has APIs.
- Blocked (exact missing symbols below): true explosion destruction, area-effect clouds, custom
  projectile flight and effect application. The faithful subset is implemented; nothing is faked.

## CFR corpus

`/tmp/srp-ref/decompiled/com/dhanantry/scapeandrunparasites/` — 1,094 SRP `.java` files.
Class/registry ground truth: `init/SRPEntities.java:241` and
`reference/registry/lang-entity-value-map.txt` (language-only ids `done`, `sim_dragonhead`,
`beckon_sv` resolve to `EntityDone`, `EntityInfDragonEHead`, `EntityVenkrolSV`).

## Per-item status

| Item | Status | CFR evidence | Rust evidence |
|---|---|---|---|
| `anc_dreadnaut_ten` | DONE | `entity/monster/ancient/EntityOroncoTen.java:18,26-27,52-58`; inherited `EntityParasiteBase.java:163-166,198-201` | `SRP_GOAL_TABLE` row: Wander 0 / Leap 5 / Summon 5 (Wait→Wander, Jump→Leap) |
| `anc_pod` | DONE | `entity/projectile/EntityDropPod.java:26,33-35,79,120-128` | Row: Wander 0 / Leap 5; fuse 80 + blast 4 via `SRP_PROJECTILE_TUNING`/`resolve_due_projectiles` |
| `rooterball` | DONE | `entity/monster/deterrent/EntityLeemB.java:12,28-29,46-48`; `EntityPStationary.java:57-70`; `EntityPMalleable.java:91-92` | Row: Target 4 ×2 / HurtBy 1 / Dig 7 |
| `worm` | DONE | `entity/monster/deterrent/EntityRof.java:24,56-57,93-101,131-159` | Row: Target 4 ×2 / HurtBy 1 / Dig 7 / Summon 4 |
| `done` (Dredge) | DONE | `entity/monster/crude/EntityDone.java:57,70-78,107-113`; registered as `dredge` | Row mirrors `dredge`: Target 4 ×2 / HurtBy 1 / Wander 0 / Melee 3 / Look 8 / Target 6 |
| `beckon_sv` | DONE | `entity/monster/deterrent/nexus/EntityVenkrolSV.java:19,51-53` | Row: HurtBy 1; `beckon_stage_*` pressure defaults kept on stage IV |
| `sim_dragonhead` (Walking Dragon Head) | DONE | `entity/monster/infected/head/EntityInfDragonEHead.java:36,55-63,110-152`; registered as `sim_dragonehead` | Row mirrors `sim_dragonehead`: Ranged 6 / HurtBy 1 / Wander 0 / Look 8 / Leap 2 / Melee 3 / Target 5; 15-tick cooldown in `projectile_tuning` |
| `tendril` | DONE | `entity/monster/EntityTendril.java:10-17`; `SRPEntities.java:241` registers it as projectile id 202 | Ambiguity resolved: projectile category, base Wait/Jump only → Wander 0 / Leap 5, no attack/target goals |
| Target selection | DONE | `EntityAINearestAttackableTargetStatus.java:79-97`; `EntityPStationary.java:60-70` | `goal_target` reads `cx.attack_target()`, else `nearest_attackable` + `cx.set_target`; `attackable_kind`/`attackable_kind_flags` filter via `Host::entity_type_in_tag` |
| Breeding | DONE | No `EntityAIBreed` class exists (`goal-taxonomy.json` breed refs = 0); two-adult requirement is the closest correct vanilla path | `valid_breed_pair` + `nearest_breed_partner`; `drain_goal_signals` Breed arm sets in-love on both; self-love branch deleted |
| Projectiles | PARTIAL — see blockers | `EntityBomb.java:106-180` (fuse 80, blast 4); `EntityOrbScary.java:188-218` / `EntityOrbBoom.java:152-194` (fuse 7, ×5 damage); `EntityProjectileDragonE.java:45-65` (cloud on impact); `EntityAIAttackRangedStatus.java:103-115` (rage/cooldown) | `SRP_PROJECTILE_TUNING`, `projectile_tuning`, `projectile_due`, `LaunchedProjectile`, `resolve_due_projectiles`; uses `ServerHost::spawn_projectile_from_rotation` + `living_hurt` |

## Projectile behavior actually ported

- Ranged launches now use the recovered owner/projectile tuning for offset, power, inaccuracy and
  cooldown instead of a flat snowball shot; 15-tick cooldown for `sim_dragonhead`.
- Fused orbs and bombs are tracked by spawned entity id; at fuse expiry the mod applies
  `living_hurt` in the recovered radius (orbs ×5 owner damage, bombs ×1), excluding parasites and
  the owner. This preserves the damage timing/semantics of `dyingBurst`/`explode`.
- Remaining projectile ids (`biomass`, `gore`, `meteor`, `nade`, `remain`, `scent`, `wave`,
  `waveshock`) still launch through the engine's registered projectile types; their bespoke
  flight/hit code cannot be reproduced with the exposed API (blockers below).

## Blocked — exact missing symbols

- No mod-facing `ServerHost::create_explosion`: block destruction/griefing cannot be reproduced.
  Only `living_hurt` area damage is applied.
- `BackendMut::living_add_effect` (`.horizon/sdk/api/crates/horizon-mod-vocab/src/host/living.rs:357`)
  is a hidden backend method, not available on `ServerHost`: area-effect clouds (wither/COTH/VIRA)
  cannot be spawned or applied.
- `EntitiesBackendMut::entity_set_velocity` (`host/entities.rs:665`) and
  `EntitiesBackend::entity_classification` (`host/entities.rs:139`) are hidden backend methods:
  custom homing/flight and category-based targeting are unavailable. Target filtering instead uses
  the mod-facing `Host::entity_type_in_tag` (`host/items.rs:51`).
- No projectile impact/hit hook and no mod-defined projectile subclass registration: only the 13
  pre-generated types in `SRP_RANGED_PROJECTILES` can be launched.

## Verification (all run, results observed)

- `cd horizon-native-mods/srp_core && cargo build --offline --release` → success (BUILD_OK; 4 warnings:
  SDK unused-Result, two pre-existing unused imports, dead `UnrecoveredKind` variants, unused
  `smoke_options`).
- `cd horizon-native-mods/srp_core && cargo test --offline --release` → 8 passed, 1 failed on the
  first run (stale `SRP_UNRECOVERED.len() == 18` assertion), corrected to 10; rerun → **8 passed**,
  0 failed. Narrow tests added: `breed_pair_requires_two_distinct_adults_of_same_kind`,
  `target_candidate_filter_matches_reference_predicate`,
  `projectile_fuse_and_cooldown_follow_reference_classes`.
- `python3 tools/verify_parity.py --json` → `ok=true`, `failed=0`, **6/6** checks; 43 literals
  resolved, 143/143 declared entities, host dylib hash `490fc81f52bb`.
- `python3 tools/verify_data_schema.py` → `ok=true`, 0 errors (11 recipes, 5 advancements,
  5 reference loot, 55 staged structures).
- Minecraft server smoke was deliberately not run.

## Files changed

- `horizon-native-mods/srp_core/src/lib.rs` — goal table, unrecovered table, target/breed helpers,
  projectile tuning + timed damage, tests.
- `BEHAVIOR-PARITY.md` — this record. No other crate files, loader hooks, data or assets touched.

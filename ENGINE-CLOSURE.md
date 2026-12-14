# ENGINE-CLOSURE.md — srp_core behavior closure (2026-12-06)

Scope: `horizon-native-mods/srp_core/src/lib.rs`, new `src/srp_structures.rs`,
new `horizon-native-mods/srp_core/tools/build_structure_data.py`. Loader hooks,
recipes, loot, advancements and assets untouched. Final rerun did start the smoke
server and console/client commands; see `FINAL-CLOSURE.md`.

## Corrected API finding

BEHAVIOR-PARITY.md / LANDING.md called explosion, cloud effects, velocity and
projectile writes "engine-blocked". That conclusion was wrong for the current
generated host surface. The real mod-facing methods are:

- `LevelRef::explode` — generated host line 2622; source
  `.horizon/sdk/api/crates/horizon-mod-vocab/src/host/levels.rs:2622`, types
  `world/explosion_settings.rs:9-70`, `world/types.rs:562`.
- `LevelRef::add_particle` / `send_particles` — generated host 2562/2556;
  source `host/levels.rs:1334-1346`.
- `EntityRef::set_velocity` / `teleport_to` / `discard` — generated host
  1199 / 1206 / 1310; source `host/entities.rs:665`.
- `LivingRef::add_effect` — generated host 3168; source `host/living.rs:357`.
- `ProjectileRef::set_base_damage` — generated host 5050; source
  `host/projectiles.rs:147` (getter at :75).
- `LevelRef::set_block` — generated host 2277; the mod already used
  `ServerHost::place_block` (`host/world_edit.rs:25`) via `set_block_safe`.
- `Host::block_state_id` / `effect_key` — `host/block_states.rs:19`,
  `host/keys.rs:28`.

These are `ServerHost` extensions, not hidden backend methods; calling them
compiles and passes the read-only gates.

## Item 1 — 10 non-living projectile records

Before: `SRP_UNRECOVERED` listed 10 typed ids with no goals/behaviors; 8 of the
18 original records had goal lists, orbs/bombs only had fuse damage.

After: all 10 are mapped by `projectile_kind` to CFR classes and have real
fuses, motion, despawn and hit behavior in `launch_motion`,
`tick_launched_projectile`, `detonate_projectile` and
`spawn_srp_projectile`:

| id | CFR | implemented |
|---|---|---|
| biomass | `entity/projectile/EntityProjectileBiomass.java:24-82`, `entity/monster/EntityBiomass.java:181-196,244,258-291` | spawn with owner/target, COTH-like wither 200/1 every 10 ticks, 80 grounded ticks, despawn |
| bomb | `entity/projectile/EntityBomb.java:38-39,59-72,90-112,148-181` | fuse 80, velocity 0.02 horizontal/0.2 up, -0.04 gravity, 0.98 drag, ground bounce, blast 4, VIRA-like poison 300, toxic cloud (5 wait + 60 duration) |
| cloudtoxic | `entity/EntityToxicCloud.java:66,156,233-291` | 65-tick life, radius shrink, 5-tick effect cadence, 10 damage + wither 300 / poison 3600 |
| gore | `entity/projectile/EntityGore.java:52-64,78-96,139-181,301-317` | same ballistic profile, 200-tick cap, water despawn, gore block placement by type 1..6 |
| meteor | `entity/projectile/EntityMeteor.java:67-75,109-135,158-190`, `util/spawn/ParasiteSummon.java:326-335` | normalized acceleration 0.1, velocity damping 0.95, impact at y<=0 or 1200 ticks, falloff 450 damage, wither 1200, crater blast + staged structure |
| orbboom | `entity/EntityOrbBoom.java:92-120,146-195,199-220` | owner-follow, fuse 7, 10-tick pulse, x5 owner damage, portal/smoke particles, despawn |
| orbscary | `entity/EntityOrbScary.java:91-156,182-253` | owner-follow, fuse 7, cooldown pulses, x5 owner damage, particles |
| orbvoid | `entity/EntityOrbVoid.java:125-189,215-313`, `entity/monster/derived/EntityKirin.java:441-448` | fuse 8, owner y+height+10, target pull via velocity, 10 damage within 25, portal particles |
| remain | `entity/EntityRemain.java:39-88` | 20-tick pulse, DEBAR-like blindness 400, despawn when its block is gone |
| scent | `entity/ParasiticScent.java:108-175` | 600-tick life; from age 300 every 20 ticks one nearby parasite host gets Blindness(currentL, 3); despawn |

Spawn commands: `/srp projectile <id> [x y z]` (op 2); ranged goals continue
to use `ServerHost::spawn_projectile_from_rotation` with the recovered tuning.
Owner cooldowns (including 15 ticks for `sim_dragonhead`) are preserved.

## Item 2 — 55 structures

Before: 55 staged JSON rows with size/palette/blocks_count but no coordinates;
`ServerHost::structure_template` stayed read-only.

After: `horizon-native-mods/srp_core/tools/build_structure_data.py` re-reads the
55 raw `reference/structures/*.nbt` files with the existing
`tools/recover_content_facts.py:20-68` NBT reader and emits
`src/srp_structures.rs`: 55 definitions, 12,030 real block cells, 4 rotated
palettes each (465 distinct palette entries per rotation set), verified against each staged
`blocks_count`. No NBT or block coordinate was invented.

`place_structure` writes each cell with `set_block_safe` using
`Host::block_state_id`; rotation is Minecraft structure-block clockwork around
+Y (x,z)->(size_z-1-z,x) per quarter-turn, with facing/axis palette values
rotated at generation time. Command: `/srp structure <id> [x y z] [rot]` (op
2), `/srp structures` lists ids; omitted coordinates use the invoking
player's position. Meteor impact reuses `srp_core:meteor` via the same placer.

Palette entries: vanilla 1.12 ids map to their `minecraft:`
equivalents (concrete_powder silver -> light_gray). `deadblood` is now the
recovered 387th block with a real live blockstate and textures, and all 12030
NBT cells resolve in the static generator (0 unresolved). In a loaded column
the console placer initially wrote 698/804 `ballbig` cells: the rotated
`half=bottom` and `axis=y|z` palette states were outside the declared
`state_properties` (`half:[top]`, `axis:[x]`), so the host registry never
registered them. Root-cause fix: expanded those declarations and added the
matching live blockstate variants with the existing bottom-slab and rotated
trunk models; the same command now writes **804/804, 0 refused**. The static
check in `verify_data_schema.py` now fails on any unregistered palette state.
No fake block is substituted. Block-entity NBT (chests etc.) is not transcribed.

### Natural generation without engine template registration

Engine template registration stays read-only; deterministic placement is done
mod-side in `src/lib.rs`. Each 8x8-chunk region (128 blocks) is evaluated once
per world, keyed by the level seed from `LevelRef::seed(host)` (with a
dimension-id hash fallback). A region either rolls "no structure" (1/3) or
tries 8 seeded sites in the 48-128 block annulus around the visiting player's
chunk; arrival in a region evaluates its immediate 3x3 region neighbourhood.
Each site picks one of 24 staged harlequin/deadhead/beckon/village ids and a
quarter-turn, requires a surface, a non-aquatic biome and loaded target chunks,
refuses any site within 128 blocks of an already placed SRP structure, and
skips occupied/liquid cells during the write. A partially unloaded site is deferred, not written. Accepted cells
use the same rotated 12,030-cell palette writer, now with an occupied/liquid
filter so no existing block is overwritten. The seed, evaluated regions and
placed entries (id, region, origin, rotation) persist in
`srp_core_state.txt`; a changed seed resets the index. Every placement logs
`SRP: natural_structure id=... at=... chunk=...` and `/srp placed` lists the
index. Verified by 23/23 `cargo test --offline` (deterministic site, spacing,
rotation bounds, cell filter) and fresh-cache `verify_smoke` PASS
(`srp_core=ba865b761299`, cache `75cd315a05fe`, decl=143/143, 0 errors). Fresh client world seed 12345 generated `harlequin_rock_02` at (167,137,-121) and `harlequin_rock_06` at (135,121,55), 0 crashes/refusals, screenshot `/tmp/srp-natural-structure-1.png`.

## Items 3 & 4 — explosion, clouds, flight

Explosion griefing now calls the real `LevelRef::explode` with
`ExplosionInteraction::Mob` (reference `ForgeEventFactory.getMobGriefingEvent`)
and `ExplosionSettings::default()`, plus the recovered direct damage/effect
loop. Clouds apply real `ActiveEffect` instances through `LivingRef::add_effect`
and emit particles through `LevelRef::add_particle`. Custom flight writes
velocity through `EntityRef::set_velocity` and positions through
`EntityRef::teleport_to`; despawn uses `EntityRef::discard`.

## Remaining true engine/data gaps (with evidence)

1. No mod-facing template registration: `ServerHost::structure_template` at
   `host/world_edit.rs:104-121` is read-only and the generated host has no
   `place_structure`/`generate_structure` method. Natural worldgen placement
   therefore needs a data-pack structure file pointing at a registered
   `StructureType`; exact 1:1 worldgen cannot be invoked from the mod. Command
   placement covers all 55 definitions and every palette state now resolves in
   the host registry (804/804 `ballbig` cells; see FINAL-CLOSURE.md).
2. `world/structure_type.rs:55-72` exposes `find_generation_point`/`load_piece`
   but no way to feed the parsed NBT into the engine's template registry.
3. No custom COTH/VIRA/DEBAR/RAGE effect ids are registered by this mod and no
   data kind for effects exists here; wither/poison/blindness are the
   documented nearest vanilla analogues (durations/amplifiers preserved).
4. `EntityBiomass.java:267` chooses the spawned parasite from a config string
   absent from the CFR data; no parasite id is invented.
5. Force fields and player cooldown tracking (`EntityOrbScary.java:238-245`)
   have no mod-facing API; the damage/effect cadence is implemented, item
   cooldown writes are not.

## ENGINE-REVIEW dispositions (all PARTIALs resolved)

- OrbBoom 10-tick pulse: `tick_launched_projectile` lib.rs:1907 gates on `ORB_PULSE_TICKS=10` (lib.rs:1660), applies pulse damage and poison to non-SRP entities using the projectile's LevelRef.
- OrbScary cooldown pulses: the same 10-tick gate applies `minecraft:hunger(100,0)`, the closest mod-facing analogue of `scaryOrbEffect`'s food steal / 100-tick item cooldown; item cooldown writes remain an engine gap.
- OrbVoid pull + within-25 damage: lib.rs:1918-1954 reads target velocity, adds normalized `VOID_PULL_STRENGTH=0.2`, teleports and zeroes velocity within 4 blocks, and applies 10 damage within 25 blocks (CFR EntityOrbVoid.java:287-313).
- x5 owner damage for all orb paths: `orb_damage_value` (lib.rs:1673) is used by `spawn_srp_projectile` (lib.rs:421) and `detonate_projectile` (lib.rs:1775), so command-spawned orbs no longer use the blast value 2.0 as damage. Fuses stay 7/8 (`projectile_tuning` and test).
- Scent: `SCENT_HOST_STAGE_TICK=300`, `SCENT_LIFE_TICKS=600`, `SCENT_BLINDNESS_AMPLIFIER=3` and `scent_blindness_duration(age)` (lib.rs:1661-1674) reproduce CFR line 127: one nearby parasite host, duration=currentL (age), amplifier 3.
- Actual dimension: `dimension_of` (lib.rs:1670) reads `EntityRef::dimension_id`; explosions, clouds, gore blocks, structure writes and area effects take the projectile entity's `LevelRef` / dimension string (lib.rs:1682-1846).
- Failure reporting: `report_bool` / `report_result` (lib.rs:1666) and explicit warn logs cover explode, particles, effects, velocity, teleport, discard, living_hurt, summon and meteor structure writes.
- `/srp structures` lists all 55 ids; deadblood resolves as the 387th block. After the state-registration fix there are no runtime palette refusals (804/804 `ballbig`); block-entity NBT remains untranscribed by the generator.


## Re-review dispositions (second pass, 2026-12-06)

- OrbVoid 25-block reach: `VOID_DAMAGE_RADIUS=25.0` (lib.rs:1667) and `scan_radius` (lib.rs:1926) now drive the pull/damage scan independently of the 2-block blast radius; test asserts 25.0.
- Scent host tag: `scent_should_select_host` (lib.rs:1689) selects once (`host_id` on LaunchedProjectile), applies Blindness(currentL, 3) once at selection, and despawns when the tagged host dies; tests assert host-once and life boundaries.
- Silent writes: `set_base_damage`, launch `set_velocity` (both), ranged `set_velocity` and node `add_particle` now use `report_bool`; `report_result` (lib.rs:1683) is implemented and used for both `level.explode` calls, so the docs' citation is true.
- Dimension fallback: `dimension_or_fallback` (lib.rs:1673) warns with the entity id when `dimension_id` is absent; tests assert real dimension preservation and the explicit fallback.
- Re-verified: cargo build ok, cargo test 13 passed / 0 failed, verify_parity ok=true (6/6, 51 literals, 0 unresolved), verify_data_schema ok=true.

## Commands and results

- `cd horizon-native-mods/srp_core && cargo build --offline --release`:
  Finished release profile, 0 errors.
- `cd horizon-native-mods/srp_core && cargo test --offline --release`:
  13 passed, 0 failed (new: projectile timing/motion, orb pulse/scent values, structure palette/rotation).
- `cd player-game/native/horizon-srp && python3 tools/verify_parity.py --json`:
  ok=true, checks=6, failed=0, literals=51 unresolved=0, entities=143.
- `python3 tools/verify_data_schema.py`: ok=true, errors=[] (55 staged structures).
- Smoke server rerun after the palette fix with a fresh derived mod-content cache: `SMOKE PASS`, 41284 block states, sha `b78357a03e4d…` (see `FINAL-CLOSURE.md`).

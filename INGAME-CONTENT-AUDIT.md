# In-game content audit — does SRP appear without commands?

2026-12-06, read-only audit of `horizon-native-mods/srp_core` (lib.rs 3566 lines, srp_structures.rs 563)
against the CFR SRP 1.10.9 corpus in `/tmp/srp-ref/decompiled/com/dhanantry/scapeandrunparasites/`.

## Verdict
**No.** In a fresh world every SRP mob, block, item and structure is command-only or waits for in-game
day 24 (~8 h of continuous play). The only day-0 "natural" effect is renamed/buffed vanilla mobs.

## What actually runs without a command
- `server_tick` runs only on `ServerTickStart` (lib.rs:2598). Phase = `(day_time/24000)/12`, clamped
  0..6, plus EP/KP bonuses (lib.rs:604-610). Day 0-11 = phase 0 "Dormant".
- On the first tick `LAST_ANNOUNCED_PHASE` goes -1 -> 0, so it broadcasts once and calls
  `place_phase_nodes` (lib.rs:2613-2618). The smoke marker `Parasite nodes have rooted (1 nodes, phase 0)`
  is `place_phase_nodes` (lib.rs:1171-1176), not a command — evidence /tmp/srp-final2b-client.log:53-56.
- That "node" is an armor stand with `Invisible:1b,Marker:1b,NoGravity:1b` at golden-angle (24,80,0),
  y=80 (lib.rs:1139-1176). Phase N places N+1 of them; none is visible or interactable.
- `node_tick` returns immediately below phase 2 (lib.rs:1180-1183). Every other spawn path is gated:
  spread phase>=2 (lib.rs:2752), COTH phase>=2 (2637), nest phase>=2 (2619-2626), horde phase>=4 (2734),
  ambient phase>=5 (2703), Beckon phase>=6 (2777).
- `finalize_spawn` only edits already-spawned vanilla mobs whose path matches `profile_for`
  (lib.rs:2555-2596, 894): zombie/husk/drowned/skeleton/spider/creeper/... get SRP stats, tags and the
  name `§c[SRP P0] Assimilated Human` (lib.rs:998-1029). Models stay vanilla.
- `player_logged_in` broadcasts one banner (lib.rs:3267-3276). No join-time spawn, item or block.

## Fresh-world timeline (no commands)
- Minute 1 and minute 10: nothing visible. Day 0, phase 0, node invisible. Chat shows only the phase
  banner (often before the player joins) and "A survivor joined..." (/tmp/srp-final2b-client.log:53-57).
- Night of day 0: vanilla hostiles spawn and are renamed/buffed. The 150 s offscreen run logged 71
  `spawn_class` rewrites and zero SRP summons (client log:59-130).
- Day 12 (~4 h): phase 1 banner + node #2. Still nothing spawns.
- Day 24 (~8 h): phase 2 — first SRP mobs (node pressure rupter every 3600 ticks, infection at 2400,
  COTH at 3600, nest at fixed y=72 coords).
- Phase 2 cannot be reached by playing normally: 150 kills give only the kp bonus +1 (lib.rs:608) and
  parasite kills subtract 2 EP (lib.rs:2938); `/srp setphase` also caps at phase 1 (`base=day/10`,
  `kp=(n-base)*100`, `kp/150` -> <=1; lib.rs:3089-3104). Only `/srp ep 400` (or repeated phase-1
  player deaths, +15+3*phase at lib.rs:2897) reaches phase 2.

## Reference 1.10.9 natural mechanics
- A custom spawner runs *every world tick* and draws from per-phase weighted lists; phase 0 is
  `buglin;2;6;30` (SRPConfigSystems.java:169; SRPWorldParasiteSpawner.java:44-56, 372-407;
  SRPEventHandlerBus.java:1394-1409, 1465-1468).
- Phase advances on evolution points, not days: the first point moves -1 -> 0 (SRPSaveData.java:873-876),
  800 points -> phase 1 (SRPConfigSystems.java:180); points come from parasite kills
  (EntityParasiteBase.java:933).
- Nodes/origins exist in the world: 1-in-3 chance per day to create an EIV 1000-10000 blocks from a
  player (EIVUtil.java:16-40; SRPEventHandlerBus.java:1428-1439); nodes are recorded BiomeHeart blocks,
  not marker entities (SRPWorldData.checkHeartExistance).
- Meteors tick with the world once phase>=0 (SRPEventHandlerBus.java:1417-1423). Structures do not
  worldgen in the reference either (WorldGenCustomStructures.java:21-22 is empty).

## Implemented vs missing
Implemented: phase state file, announcements, node markers, command-driven structures/entities/
projectiles, vanilla-mob assimilation, goals/combat/loot for summoned mobs.
Missing (no natural path):
- No spawn-list injection: zero `declare_biome_modifier`/`AddSpawns` and zero
  `declare_spawn_placement` calls in src/, though the SDK supports both
  (horizon-mod-vocab/src/world/biome_modifier.rs:120; parts/spawn_placements.rs).
- All 143 types use `GeneralEntityCategory::Misc` (lib.rs:2488) -> category "misc", which the natural
  spawner's `SPAWNING` list excludes (world_rest.rs:137-141; spawn_selection.rs:99-108).
- No worldgen: no `register_structure_type`, chunk generator or features; the 55 NBT structures are
  command-only (admitted in PLAYABILITY.md:28).
- No mod biomes: the 8 staged biomes say "staged only, not loaded" (data/srp_core/staging/biome/*.json).
- No EIV/origin or node-heart block system; no meteor tick; no per-phase spawn groups/weights.

## Why a normal player sees nothing
1. Mechanics: every trigger is phase>=2; phase is wall-clock `day/12`; nothing at phase 0/1 grants EP;
   and there are no biome spawn entries, spawn placements or worldgen, so the engine cannot produce an
   SRP mob/block on its own.
2. Launch: both `启动 Horizon + zombie_hard.command` files (SRP root and native/zombie_hard) `cd` to
   `player-game/native/zombie_hard`, whose native-mods.json lists only zombie_hard. A double-click player
   loads no srp_core at all. Launch `<srp-root>/horizon-client` (PLAYABILITY.md:31).

## Essential files
- `horizon-native-mods/srp_core/src/lib.rs` — hooks, phase, nodes, summon gates
- `horizon-native-mods/srp_core/src/srp_structures.rs` — NBT-derived palettes/placement
- `.horizon/sdk/.../parts/{spawn_placements,biome_modifiers,structures}.rs` — unused registration APIs
- `horizon/crates/horizon-client/src/{game/world/world_rest.rs,mod_content_biomes.rs}` — engine side
- `/tmp/srp-ref/decompiled/.../{init/SRPSpawning,world/SRPWorldParasiteSpawner,util/handlers/SRPEventHandlerBus,util/EIVUtil,world/SRPSaveData}.java`

# Horizon natural-spawn / worldgen API map (read-only survey, 2026-12-06)

All paths repo-relative. Pinned engine/SDK = `dd67b76ff23e28c6d8e21859df600d31572f81a0` (`player-game/native/horizon-srp/horizon-native-mods/srp_core/horizon-mod.toml:11`).

## 1. zombie_hard: NOT a natural-spawn example
- `.../horizon-native-mods/zombie_hard/src/lib.rs:11` imports only `FinalizeSpawnEvent, Flow, Hooks, Host, Identifier`.
- `:30-37`: the only spawn code is `#[mod_api::horizon_mod] impl Hooks for Mod { fn finalize_spawn(&self, host: &dyn Host, event: &mut FinalizeSpawnEvent<'_>) -> Flow { ... } }`, editing max_health/attack_damage/movement_speed and adding a tag.
- Zero `register`, `declare_biome_modifier`, `declare_spawn_placement`, `AddSpawns` in that file; the `.forge-work/{build,verify}/.../zombie_hard/src/lib.rs` copies are identical or stubs.
- `.../zombie_hard/horizon-mod.toml:1-10`: `id="zombie_hard"`, `api="0.2"`, `side="server"`, `capabilities=["registries"]`, `horizon="dd67b76..."`. `player-game/native/zombie_hard/native-mods.json` lists one dylib. No spawn-related config.

## 2. SDK API — exact signatures (`horizon-dd67b76/crates/horizon-mod-vocab`)
- `src/parts/biome_modifiers.rs:28` trait `BiomeModifiersRegistrar`; `:46`: `fn declare_biome_modifier(&mut self, path: &str, modifier: crate::BiomeModifier) -> Result<(), crate::BiomeModifierError>;`
- `src/parts/spawn_placements.rs:21` trait `SpawnPlacementsRegistrar`; `:35`: `fn declare_spawn_placement(&mut self, path: &str, rule: crate::SpawnPlacementRule) -> Result<(), crate::SpawnPlacementError>;`
- Both are methods on the combined `dyn Registrar` passed to `Hooks::register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext)` (`srp_core/src/lib.rs:2464`; SDK test `horizon-mod-api/src/parts/biome_modifiers.rs:22-28`).
- Required fields:
  - `BiomeModifier { biomes: Vec<String>, operation: BiomeModifierOperation }` — `src/world/biome_modifier.rs:200-205`; biomes are ids or `#tag`s.
  - `BiomeModifierOperation::AddSpawns { spawners: Vec<BiomeModifierSpawner> }` — `:120-123`.
  - `BiomeModifierSpawner { entity: String, weight: u32, min_count: u32, max_count: u32 }` — `:25-33`; renders as `type/weight/minCount/maxCount` (`:773-784`).
  - `SpawnPlacementRule { placement: SpawnPlacementType, heightmap: Heightmap, spawnable_on: Option<String>, light: SpawnLight, biome_tag: Option<String> }` — `src/world/types.rs:974-990`; `OnGround/InWater/InLava/NoRestrictions` at `:941-950`, `Any/Dark/Bright` at `:956-966`.
- Validation: ids must be in the mod's namespace; duplicates, empty lists, tags written with `#`, `min_count > max_count`, non-finite costs are refused at startup (`parts/biome_modifiers.rs:31-43`, `parts/spawn_placements.rs:30-36`). Docs also say weight 0 is refused (`docs/modding/src/how-to/content-mods.md:993`) — use weight >= 1.
- Working examples (SDK tests/docs; no shipped mod uses these): `docs/modding/src/how-to/world/spawning.md:16-24`, `horizon-mod-api/src/parts/spawn_placements.rs:17-29`, `horizon-mod-api/src/parts/biome_modifiers.rs:12-28`, `horizon-mod-vocab/src/world/biome_modifier.rs:773-784`.

COPY-PASTE PATTERN (inside `Hooks::register`):
```rust
use mod_api::{BiomeModifier, BiomeModifierOperation, BiomeModifierSpawner,
              SpawnPlacementRule, SpawnPlacementType, SpawnLight, Heightmap};
r.declare_spawn_placement("parasite", SpawnPlacementRule {
    placement: SpawnPlacementType::OnGround,
    heightmap: Heightmap::MotionBlockingNoLeaves,
    spawnable_on: None,
    light: SpawnLight::Dark,
    biome_tag: Some("minecraft:is_overworld".to_owned()),
}).unwrap();
r.declare_biome_modifier("natural_spawns", BiomeModifier {
    biomes: vec!["#minecraft:is_overworld".to_owned()],
    operation: BiomeModifierOperation::AddSpawns { spawners: vec![
        BiomeModifierSpawner { entity: "srp_core:parasite".to_owned(),
            weight: 10, min_count: 1, max_count: 3 },
    ]},
}).unwrap();
```

## 3. srp_core today and what must change
- `.../srp_core/src/lib.rs:684` `SRP_DECLARED`; `:2462-2497` `Hooks::register` declares all types via `r.declare_general_entity(..., GeneralEntityCategory::Misc at :2488, ...)`; no spawn placement or biome modifier (`INGAME-CONTENT-AUDIT.md:56-63` confirms).
- Hard blocker: pinned engine maps that enum to `"misc"` (`horizon-dd67b76/crates/horizon-client/src/game/world/world_rest.rs:31`), and `AddSpawns` files spawners under `entity_categories[id]`, defaulting to `"misc"` (`crates/horizon-client/src/mod_content_biomes.rs:1119-1130`; categories read from `entity-types.json` at `mod_content.rs:2551-2570`). `Misc` is excluded from natural spawning.
- `horizon/crates/.../world_rest.rs:136-141` shows `Monster/Creature/...`, but that copy is stale (old `GeneralSavePolicy::Normal/...`) and inconsistent with its own vocab enum (`horizon/crates/horizon-mod-vocab/src/parts/entity_types.rs:38-43`); do not rely on it.

## 4. Engine caps/cadence — do not duplicate
- `crates/horizon-client/src/mobs/spawn_selection.rs:99-108`: `SPAWNING` = 7 categories, all but `Misc`.
- `:1159-1172`: global cap `count < max * spawnable_chunks / 289`, plus per-player local cap; `:1174-1186` filters by flags; `:1-6` doc says three packs of up to four attempts per category; `:1693-1695` 4 position attempts per mob; `:1482-1483` 128-block reach / 64 margin.
- `crates/horizon-mod-vocab/src/world/types.rs:770-780`: `SpawnLimits::VANILLA` monster 70, creature 10, ambient 15, axolotls 5, underground/water creature 5, water ambient 20.
- Add no tick loops or caps; use `mob_spawn_placement_check` / `finalize_spawn` hooks for per-spawn edits (`docs/modding/src/how-to/world/spawning.md:3-10`).
- `/tmp/srp-ref/decompiled/com/dhanantry/scapeandrunparasites/` has no `SpawnGroupData` or `EntityCategory`; those are Java-side names, not Horizon API.

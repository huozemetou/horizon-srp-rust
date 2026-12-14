# SRP 1.10.9 Port — Completeness Audit (read-only)

Scope: `player-game/native/horizon-srp` @ working tree (mod `horizon-native-mods/srp_core`, 4548 LOC: `lib.rs` 3838, `srp_attributes.rs` 147, `srp_structures.rs` 563). Reference jar `/tmp/srp-ref/SRParasites-1.10.9.jar` (sha 91051446…, not re-hashed), CFR `/tmp/srp-ref/decompiled/...`, `reference/{spec,registry}`. No code edited, no server run.

## Evidence anchors
- Declared entities: 143 in `SRP_DECLARED` (`lib.rs:745`, "Generated from /tmp/srp-ref/spec/entities.json (SRP 1.10.9 / MC 1.12.2); 143 reference ids"); 143 `horizon/entity_type/*.json`.
- Goal wiring: 133 `SRP_GOAL_TABLE` entries, 10 `SRP_UNRECOVERED` all `ProjectileNoGoals` (counted via `/tmp/srp_count.py` on `lib.rs:76/2353`); 13 intents wired, `SRP_INTENT_EXCEPTIONS` empty (`lib.rs:2353,2553`).
- Data/assets: 387 block + 298 item + 143 entity_type jsons (`data/srp_core/horizon/`); recipes 11, loot_tables 52, advancements 5; 785 ogg, 784 png; 137/143 entity types now bind CEM `.jem` models under `assets/srp_core/optifine/cem` (6 intentional model-less projectile-class entries); no animation JSON (static pose/root sway only).
- Reference registry: 285 item-ids, 432 sound-events, 11 loot-class-ids, 14 recipe-class-ids (`reference/registry/*`).
- Closure docs: `FINAL-CLOSURE.md` ("Honest remaining floor: GUI visual fidelity and audible playback unverified; ARR license is local-only; generators still read volatile /tmp/srp-ref"); `CONTENT-PARITY.md` (static asset gates not green; 1.12.2 loot/advancement trigger runtime unverified); `ENGINE-CLOSURE.md` ("structure_template stayed read-only"); `README.md` ("behavior-core expansion, not a full SRP port; registry parity only, no behavior parity claim").

## Matrix

| Category | Shipped | Missing (player-visible) | Impact | Effort | Class | Evidence |
|---|---|---|---|---|---|---|
| Entity registry | 143 declared template-cloned entities with attrs/spawn placement/goal attachment (`declare_general_entity` + `declare_entity_attributes` + `declare_spawn_placement`). | Per-mob reference AI/behavior; only generic 13-intent goals (`SrpGeneratedGoals`, goal table). | Mobs exist but behave generically, not SRP-authentic. | L | a/b | `lib.rs:76,2380-2415,2546-2645`, README. |
| Entity models/animations | 137/143 entity types map to converted CEM `.jem` models + matching textures under `assets/srp_core/optifine/cem`, including wolf-native part layouts (`sim_wolf`, `sim_wolfhead`, `fer_wolf`); auto-demo buglin renders the lodo silhouette. | 6 intentional model-less entries (`cloudtoxic`, `remain`, `scent`, `wave`, `waveshock`, `seeker`); no animation JSON, static pose/root sway only. | SRP silhouettes present; per-limb walk/attack animation still absent. | M (animation only) | b | entity_type jsons; CEM load log; `/tmp/srp-wolf-fix-*.png`; smoke PASS 2 mods. |
| Hitboxes/scale | Width/height declared from spec; spawn finalization applies stand-in scaling/stat/tag edits. | No per-mob animation-driven hitbox; no renderer scale verification. | Mostly OK mechanically; visual mismatch likely. | M | b | `lib.rs:1059-1090,2668-2720`. |
| Boss mobs / boss bars | Ancient/nexus ids declared; EP-loss tiers recognize beckon/dispatcher/anc/nexus. | No boss bar API usage, no boss phases/attacks beyond generic goals, no nexus/beckon boss mechanics. | Bosses feel like normal mobs; no boss UX. | L | b | `lib.rs:3065-3075`; grep boss_bar empty. |
| COTH / assimilation | Death hooks infect nearby blocks and spawn `sim_human` on parasite/player death; `infect_block_near` swaps some blocks. | No real COTH infection system, no assimilation tree/conversion into specific assimilated forms, no overlay/progression. | Core infection-takeover fantasy largely absent. | L | a/b | `lib.rs:1205-1250,3004-3145`; README. |
| Beckon / reinforcements | `beckon_stage_for_phase`/EP tiers reference beckons; summon command exists. | No beckon summoning/upgrade/reinforcement network, no dispatcher stages, no beckon growth. | No escalation mechanic. | L | a/b | `lib.rs:696-712,3068,3167`. |
| Meteor / nodes / hearts | `build_nest` places parasitic blocks at phase milestones; node-related commands exist. | `place_phase_nodes`/`node_tick` explicit no-ops ("reference SRP has no invisible marker armor-stand node"). No meteor fall, no functional node/heart world system. | No world colonization/meteor events. | L | a/b | `lib.rs:1199-1204,1252-1295,2748-2758`. |
| Evolution / phases / EP | EP persisted, phase from EP, gain/loss on deaths, difficulty cap, `/srp setphase|ep|setkp|phase|status`. | No full cooldown/regression/parity rules, no scent parity, no EIV/origin mechanics, limited evolution messaging. | Progression exists but simplified/non-authentic. | M | a | `lib.rs:512-700,2725-2805,3004-3125`. |
| Natural spawning / biomes | Mod-tick spawner: overworld only, dark/night check, near-player, cap 20+5*players, `srp_phase_spawn_table` stages phases 0-10. | No biome-specific spawns, no per-phase biome tables, no dimensions; one weighted id per 200-tick eval. | World lacks biome-precise distribution. | M | a | `lib.rs:2407-2555,2760`; `/tmp/srp-rf2.log:691,696`. |
| Structures / worldgen | 55 structures embedded (`srp_structures.rs`, 12,030 blocks, 4 rotations per test); `/srp structure` command places by id. | No natural structure generation/biome placement; staging NBT not loaded. | Structures only manual/command. | M | b | `REWRITE-GAPS.md` (structures staged 55), `lib.rs:1140-1188,3820-3838`, ENGINE-CLOSURE. |
| Blocks/items content | 387 block + 298 item horizon jsons generated; some runtime behavior (infect_block_near/block reactions). | Many spec fields unrecovered/defaulted (hardness/light/material/resistance/sound/stack sizes); item textures present but "no custom textures" noted by rewrite gaps; functional parity unverified. | Items/blocks present but many feel generic/wrong. | M | a/b | `REWRITE-GAPS.md`. |
| Recipes | 11 `srp_core:recovered_recipe` jsons with Java facts; serializer registered. | Only 11 recipes vs 14 registry recipe-class-ids; facts are recovered metadata, not full parity proof; craftability unverified at runtime. | Limited crafting; some recipes absent/unproven. | M | a | `data/srp_core/recipe/*.json`, `reference/registry/recipe-class-ids.txt`. |
| Loot/drops | 52 entity loot_table jsons with real pools (e.g. adapted_arachnid -> `parasitic_chitin` 30%). Hardcoded death drops also exist. | 166 config loot entries not emitted; dual loot path (json + hardcoded command drop) may diverge; runtime loot-table wiring unverified. | Drops partly present but inconsistent/incomplete. | M | a | `REWRITE-GAPS.md`, `lib.rs:3095-3125`, loot json. |
| Advancements | 5 advancement jsons recovered. | Only 5; `minecraft:impossible` trigger/runtime behavior unverified. | Minimal progression UI. | S | a | `data/srp_core/advancement/*.json`, CONTENT-PARITY. |
| UI/UX (GUI/bossbar/toast/sounds) | Chat broadcasts for phase/player death, commands, particles (smoke/dust/portal/flame/effect). 785 sound oggs in assets. | No GUIs, no boss bars, no advancement toasts, no sound playback code, no music, no death-message customization beyond chat, no scent HUD. | Silent/CLI-feeling; missing SRP atmosphere. | M/L | b+a | no boss_bar/screen; FINAL-CLOSURE honest floor. |

## Remaining backlog (max "complete SRP experience" per effort)

Completed and removed: spawn tables (phases 0-10, dark/night gate, cap `20+5*players`), kill EP (`+1` per player kill), permission-0 `/srp` commands, ground snap (`srp_ground_y`), CEM models (137/143 including wolf-native parts).

1. **[M,a] Make loot table drops primary.** Stop hardcoded command loot on parasite death; rely on 52 entity loot_table jsons and add missing 166 config loot entries. Evidence: `lib.rs:3095-3125`, `REWRITE-GAPS.md`.
2. **[M,a] Complete recipe parity (14 classes) and verify craftability.** Turn recovered facts into real craftable recipes where engine serializer supports them; add missing 3. Evidence: `recipe/*.json`, `reference/registry/recipe-class-ids.txt` (14).
3. **[M,a] Make evolution/scent progression coherent.** Kill-EP reward is done; scent decay/use, fuller phase feedback, EIV/origin basics remain. Evidence: `lib.rs:512-700,2725-2805,3004-3125`.
4. **[M,a] Implement functional node/heart/world pressure.** Replace no-op `place_phase_nodes/node_tick` with real node block/entity placement + periodic spawn/infection pressure using existing primitives. Evidence: `lib.rs:1199-1204,1252-1295`.
5. **[M,b+a] Wire sound playback for key events.** Play existing 785 oggs for spawn/death/phase/projectile/beckon; needs engine sound API hookup. Evidence: `assets/srp_core/sounds/*.ogg`; no play_sound calls.
6. **[L,a] Real COTH/assimilation conversion.** Convert killed mobs/villagers into matching assimilated/sim forms by mapping table; add infection progression rules, not just sim_human fallback + block swap. Evidence: `lib.rs:1205-1250,3004-3095`.
7. **[L,b+a] Beckon/dispatcher/nexus mechanics + boss bars.** Add summon waves, stage escalation, nexus effects, boss-bar presentation (needs engine boss-bar/UI API). Evidence: `lib.rs:696-712,3068`, no boss_bar.
8. **[L,b] Structure natural generation / worldgen placement.** Convert staged structure data to engine-placeable format and add biome/phase placement rules. Evidence: `REWRITE-GAPS.md` (55 staged, NBT conversion required), `ENGINE-CLOSURE.md`.
9. **[M,b] Add per-limb animation to the existing CEM models.** Binding is proven; only static pose/root sway exists, no animation JSON/walk cycle. Evidence: `assets/srp_core/optifine/cem/*.jem`, live CEM load log.

## Blocked-by-engine summary
- **Boss bars / GUI screens / advancement toasts / scent HUD:** no mod API usage available in code; needs engine UI API. (b)
- **Audio playback:** 785 ogg assets exist but no playback wiring; needs engine sound API surface/confirmation. (b)
- **Natural structure worldgen:** staged NBT not loadable; `ENGINE-CLOSURE.md` states `ServerHost::structure_template` stayed read-only. (b)
- **Entity animations:** CEM model assets/binding are proven (137/143); only static pose/root sway is available, so per-limb walk/attack animation still needs engine work. (b)
- **Biome-precise spawning/dimensions:** current spawner is overworld+darkness approximation; richer biome/dimension rules may need engine hooks. (a/b)

## Honest gaps (not fixable in this mod alone / reference limits)
- `FINAL-CLOSURE.md`: GUI visual fidelity and audible playback unverified; ARR license local-only; generators read volatile `/tmp/srp-ref`.
- `CONTENT-PARITY.md`: static asset gates not green at closure; 1.12.2 loot/advancement trigger runtime unverified against 26.3 runtime [INFERENCE].
- Smoke has since PASSED on final deploy: `content from 2 mod(s)`, `decl=143/143`, `srp_core` sha `f4354068…`, host `710ecd62…`, cache `96754ea91fe2e038…`; `LANDING.md` absent (only FINAL/CONTENT/BEHAVIOR/ENGINE closure docs present).

## Combined-verification update (2026-12-06 final; supersedes prior unresolved rows)
- Per-limb CEM animation: verified live (buglin/rupter/sim_human; frame pair `/tmp/srp-anim-1.png` → `/tmp/srp-anim-2.png` ~1 s apart while walking); part-to-bone mapping and pivot rebasing retained in `gen_entity_models.py`. No longer just static/root sway.
- Entity sounds: 106 entities / 330 slots data-wired; live client cache `srp_core:pri_devourer.sounds` resolves ambience/hurt/death to `srp_core:lum.*`; summon + hit produced no sound/audio error lines. Row marked resolved for data/wiring; AUDIBLE playback still unverified (no engine playback log).
- Natural structures: 2 generated for seed 12345 (`harlequin_tree_02` at 100,136,-108 and `harlequin_ruin_03` at 167,151,39), with `natural_structure` log lines, `/srp placed` output and screenshot `/tmp/srp-structure-2.png`.
- Combined smoke PASS with `content from 2 mod(s)`, cache `75cd315a05fedaf5`, `srp_core` `ba865b761299…`, host `710ecd62…`; no panic / content-not-loaded / ERROR in either log.
- Backlog that remains genuine: reference-exact spacing and biome heuristics; audible audio verification; boss bars/GUI; deep COTH and simplified assimilation; 37 entities with template sounds; 6 model-less projectiles.



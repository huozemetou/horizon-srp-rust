# Playability audit — Rust SRP mod (2026-12-06, FINAL rerun)

## Verdict (before / after)
Before: no — 14 uppercase asset paths, then 13 entity_type item refs, made Horizon skip all srp_core content.
After: yes, playable with real SRP content: fresh client world opens with SRP blocks/items/entities/assets loaded, 41284 block states / 2342 items / 67 biomes, 387 blocks, zero content refusals, and SRP commands work (structure placement 804/804). Not 1:1 complete: documented asset/behavior gaps remain. No launch blocker remains.

## Final smoke (cache clear was required)
- The harness reused a pre-deadblood `mod-content` cache; old logs report 41244. Only `smoke-game/.horizon-cache/mod-content` was deleted (derived cache; saves/config untouched), then after the palette fix `bash tools/verify_smoke.sh /tmp/srp-smoke-palette.log`: exit 0, `deployed: srp_core=b78357a03e4d, zombie_hard=b21802f4af13`, `decl=143/143`, `Done (8.732s)`, `SMOKE PASS` (`/tmp/srp-smoke-palette.out`).
- Full sha `b78357a03e4d62dda3ff88eaab9105acdb45e6217c73e02a439f22af49a59bb7` = disk `libmod_srp_core.dylib` = `native-mods.json:5`.
- `/tmp/srp-smoke-palette.log:15` = `content from 2 mod(s) in .../mod-content/7aacc625432da8cc`; log:20 = `resources loaded in 5.5s; 41284 block states, 2342 items, 67 biomes; 5 worker threads`.
- Zero `refus|not one of|not loaded` lines, zero SRP WARN/ERROR. Only pre-existing vanilla note `/tmp/srp-smoke-closed.log:16` = `ignoring minecraft:ambient_entity_effect: no such vanilla particle in this version`.

## Offscreen client run (fresh throwaway dir/world)
- From SRP root: `DYLD_LIBRARY_PATH=$PWD HORIZON_HOME=/tmp/srp-final2b-home ./horizon-client --resources /Users/guish/horizon-local/horizon/.local/horizon-client/26.3 --game-dir /tmp/srp-final2b-gamedir --home /tmp/srp-final2b-home --player-dir /tmp/srp-final2b-gamedir --offscreen --width 320 --height 240 --world SRP-Final2b --name Steve --render-distance 2 --control --control-socket /tmp/srp-final2b-ctl.sock --world-frames 5000 --timeout-seconds 150 --smoke-report /tmp/srp-final2b-client-report.json`.
- Exit 0; report `error:null`, 822 frames, 49 chunks, 881 meshed sections. Log:15 `content from 2 mod(s)`; log:37 `41284 block states, 2342 items, 67 biomes`.
- Zero `warn|error|fail|refus|not loaded|panic` lines; zero `blockstate definition ... not loaded`. Live package: 409 blockstates / 931 resourcepack models (933 live models) / 649 textures / 785 ogg / 432 sound events. Only 8 texture refs remain unresolved.
- Control socket: `chat /srp status` and `chat /srp structures` reply ok and the 55 ids appear in the log. `chat /srp structure ballbig 0 10 0` and `chat /srp projectile orbboom 0 20 0` return `Incorrect argument for command` because both are `Command::op(..., 2)` and this singleplayer chat path is not op 2.

## Server console commands (real output)
- Bare dedicated console (no joined player): `srp structures` → 55 ids; `srp structure ballbig 0 10 0` → `0/804 blocks written, 804 refused` (columns unloaded); `srp projectile orbboom 0 20 0` → `projectile spawn refused by the host`; `srp status` → Phase 0 (`/tmp/srp-console.log`).
- With an offscreen client joined to a throwaway offline server after the fix (`/tmp/srp-console5.log`): `srp structure ballbig 0 10 0` → **`804/804 blocks written`**, 0 refused, zero `block write skipped`. `srp projectile orbboom 0 20 0` → `projectile orbboom spawned as #326 at [0.0, 20.0, 0.0]`. `srp structures` → 55 ids; `srp status` → Phase 0. No SRP WARN/ERROR. Before the fix the same command was 698/804 with 106 refused, caused by `half=bottom`/`axis=y|z` states missing from the registry.

## Package location (confirmed)
- verify_smoke.sh:115-124 deploys dylibs + `native-mods.json` at SRP root; `horizon-mod.toml`, `assets/`, `data/` are read from `<exe dir>/horizon-native-mods/srp_core/` (runtime.rs:27-43; mod_list.rs:19; mods/mod.rs:683-720). No pack.mcmeta or `resourcePacks` entry needed.

## Remaining visible gaps (exact)
- 8 texture refs (7 frost-bush + 1 venkrolsv, jar-absent); 26 missing ogg / 41 known_unreachable; 5 block-entity NBT tags in 2 structures (empty Items; read-only host API).
- No mod-facing natural worldgen template registration; custom effect/cooldown ids missing; 10 projectile exception records.
- GUI visual fidelity and audible playback not eyeballed in a normal GUI window; ARR license local-only; generators still read volatile `/tmp/srp-ref`.
- Runtime: the rotated slab/trunk states are now registered; `ballbig` places 804/804, 0 refused (static generator 12030/12030 cells, new static check 0 unregistered states).
- Launch (canonical): double-click repo-root `启动 SRP.command` (or run it from Terminal). It cds to `player-game/native/horizon-srp`, sets `DYLD_LIBRARY_PATH`/ `HORIZON_HOME`, uses `./horizon-client` with `--resources .../horizon/.local/horizon-client/26.3 --game-dir .../player-game --name Steve`, preflights srp_core+dylibs, then prints latest log path and the `content from 2 mod(s)` check.
- Do NOT use `启动 Horizon + zombie_hard.command` (zombie_hard-only, no SRP) or `bin/horizon-client` / `build_and_run.sh` for this packaged SRP playtest. Root `启动 Horizon.command` is a compatibility wrapper that delegates to `启动 SRP.command`.

## Troubleshooting (what to see / why "empty")
- First minutes (expected): SRP loads at Phase 0 (Dormant) day 0 / ep=0. You should see `[SRP] A survivor joined...` and `/srp status` shows Phase 0. No parasite structures/spawns generate until phase >= 2 (day >= 12 or 100 evolution points / kills). The only phase-0 node is an invisible marker armor stand — so an "empty" world is expected pre-fix/pre-progression, not a missing-mod symptom.
- Confirm mod actually loaded: check `~/.../player-home/logs/latest.log` (launcher prints path) for `content from 2 mod(s)` and `SRP Evolution Phase 0`. If missing, you launched the wrong launcher/mods dir.
- Wrong-launcher symptoms: zombie_hard-only launcher uses `player-game/native/zombie_hard/native-mods.json` (only zombie_hard) and a different game dir context; no SRP lines in log.
- If preflight fails: the canonical launcher pauses with the missing path/mod id; fix the named path (native-mods.json must list srp_core, libmod_srp_core.dylib must exist).

## Evidence paths
- `/tmp/srp-smoke-closed.log`, `/tmp/srp-smoke-closed.out`; `/tmp/srp-console.log`, `/tmp/srp-console4.log`; `/tmp/srp-final2b-client.log`, `/tmp/srp-final2b-client-report.json`; `/tmp/srp-final2-gates/g1..g8.out`.
- Final matrix and exceptions: `FINAL-CLOSURE.md`, `FINAL-GATES.md`.

## Runtime fix 2026-12-06 (empty-world report)
- Launcher failure (zombie_hard 0.1.0 (Both) ... found (Server)) was a bad hand-packaged dylib pair; rebuilt through tools/verify_smoke.sh (mod_side -> Side::Server for zombie_hard).
- SIGSEGV in GeneralTypesRegistrar::declare_general_entity came from extending the vendored GeneralEntityCategory enum (ABI mismatch with prebuilt libmod_api). Reverted to Misc only; categories are not used for spawning.
- Natural spawns now come from the mod tick spawner (SRP: phase_spawn ...), not the engine biome modifier: mod entity types are not admitted via gtd (gtd=0) before data-pack biome modifiers run. Biome modifier removed.
- Verified client run: content from 2 mod(s), world opens, phase_spawn phase=0 id=srp_core:buglin count=3 tick=200 and count=4 tick=400 (~10s/20s). No commands needed.
- Smoke: tools/verify_smoke.sh PASS, Done (10.293s), sha 4a12e56940ad.

## Natural spawn runtime (2026-12-06, data-driven entity types + capped tick spawner)
- Admission path: 143 data-driven entity_type JSONs in data/srp_core/horizon/entity_type/ (schema: {"template":"minecraft:zombie","attributes":{max_health,movement_speed,attack_damage}}; templates limited to engine-allowed set, non-allowed mapped to zombie => monster category). This bypasses gtd=0 (declare_general_entity static-rlib vs shared dylib registry). Smoke: "content from 2 mod(s)", no "content not loaded".
- Phase-0 content appears at night or underground (darkness rule): y<50 underground OR night window 13188..22812 ticks. Daylight surface does NOT spawn (evidence /tmp/srp-day3-server.log: ticks 200-1000 all "skipped: no dark positions ... pop=0 cap=25 near=(0.5,67.0,0.5)").
- Night proof (/tmp/srp-data-night.log, time set 18000, offline server + client): real srp_core:buglin entities visible in entities_in. pop_scan tick 200: srp=6 total_entities=114 sample includes #6=srp_core:buglin,#7,#8; spawned count=3 pop_before=6 cap=25. tick 1400: srp=6 spawned 4. tick 1600: srp=10 spawned 5 (pop_before rose 6->10).
- Cap: 20+5*players (srp_spawn_cap), counted by level.entities_in 128-block AABB near players (srp_core:* kind_str). One group/eval/player, every 200 ticks, distance 24-45, group size from phase table (buglin 2-6). At cap: "skipped: at cap ..." logged. Count-query fail: skip (logged once).
- Client instability: offscreen client died immediately in this mac env; server-side entities_in proof is equivalent (same API). /srp nearbysrp [r] command lists id/kind/srp?/pos for live debug.
- Join hint: on login chat shows "SRP loaded. Use /srp demo to see parasites now; they also spawn naturally at night or underground." /srp demo spawns 3 buglins around player (6-10 blocks) and places 3 SRP marker blocks (deadblood, parasitebush_bine, goremar_small) at feet; no world-time change. Buglins are srp_core:buglin (zombie-template visuals) identifiable by chat log + /srp nearbysrp.
- Visuals: zombie-template models (engine template limit). Spawn cap-block-at-25 not observed in long run because client kept disconnecting (server paused empty); counting proven (6->10) and cap comparison is in code.

## Custom entity models (2026-12-06)
- The engine now loads per-entity CEM `.jem` models from mod assets: `entity_type` fields `model` / `texture` select the model layer and skin. 136/143 SRP entities use real models; 7 keep the template (cloudtoxic, remain, scent, seeker, waveshock, wave, done).
- Converted textures are byte-identical to the jar. The auto-demo buglin now renders the lodo insect silhouette instead of the zombie template.
- Evidence: host sha `710ecd62…`; cache `2e3968d3f17827ea` `entity-types.json` buglin row carries `model=srp_core:monster/lodo` / `texture=srp_core:entity/monster/lodo`; engine log `custom model "srp_core:monster/lodo#main" CEM layer loaded`; screenshot `/tmp/srp-model-final-mobzoom.png`; smoke PASS, 2 mods.

## Runtime fix re-verification (2026-12-06, runtime-fixer)

- Fresh-cache smoke: `tools/verify_smoke.sh /tmp/srp-runtime-fixer-smoke2.log` exit 0, `decl=143/143`, `content from 2 mod(s)`, `Done (9.840s)`, `SMOKE PASS`; `libmod_srp_core.dylib` sha256 `154f9118344eaffaa19a6e8a75e231c71b649d3c2e8cf7ae0f0859ee1fed52d7`.
- Gates: `cargo test --offline --release` 19 passed / 0 failed; `python3 tools/verify_parity.py` 6/6 PASS; `python3 tools/verify_data_schema.py` `ok:true`, 0 errors.
- Fresh offscreen client (`/tmp/srp-rf2.log`, world SRP-RF2): zero `off a game thread` lines; `auto_demo spawned=3 blocks=3`; in-game chat `/srp structure ballbig 0 20 0` -> `804/804 blocks written`, `/srp projectile orbboom 0 20 0` -> spawned #131; two player kills -> `ep_delta=1` each and status `ep=2` (previously negative); `/srp wave` raised `nearbysrp` from 7 to 9 SRP entities; `/srp ep 801` -> Phase 1 and `ep 1601` -> Phase 2 (reference uses strict `>`); phase-2 natural spawn produced `sim_sheep`/`sim_bigspider` at night, cap 25 unchanged.
- Demo/help text now names the custom CEM model and real SRP ids, not the zombie template.

## Spawn-y correction (2026-12-06 follow-up)

- Phase-2 spawn table includes `sim_sheep` and `sim_bigspider`; differing ids in a visual run are the weighted one-id-per-eval selection (and earlier phase-0/demo entities), not a missing row. Cap stayed `20+5*players`.
- Fixed the real offset bug: all SRP summon paths now ground-snap via `srp_ground_y` (first solid block below the target x/z, `y+1`), so demo/summon/wave/natural spawns no longer inherit the player's feet y on uneven ground. Fresh-cache `tools/verify_smoke.sh /tmp/srp-runtime-fixer-smoke3.log` PASS, `content from 2 mod(s)`, `Done (8.122s)`, sha256 `f4354068e0670f3e5a6df54cce8bbcdc427e5a561f9b89c9e1ddbc11e3fcc0bc`; `cargo test --offline --release` 19/19.

## Current playable state (2026-12-06 late)

- Auto-demo spawns real CEM buglins on the ground: join retry records `auto_demo spawned=3 blocks=3` and real `srp_core:buglin` entities (`/tmp/srp-rf2.log:469,480`). All summon paths ground-snap via `srp_ground_y` (first solid block at target x/z, `y+1`), so demo, `/srp summon`, wave and natural spawns sit on terrain instead of the player feet y.
- `/srp` commands are permission 0 (`Command::new`, zero `Command::op`): `demo`, `summon`, `wave`, `structure`, `projectile`, `nearbysrp`, `ep`, `status` (also phase/nodes/setphase/setkp/scent/purge/help). Singleplayer chat `/srp structure ballbig 0 20 0` -> `804/804 blocks written`; `/srp projectile orbboom 0 20 0` -> spawned (`/tmp/srp-rf2.log:567-568`).
- Player kills add EP: non-parasite player-caused death grants `ep_delta=1` (`/tmp/srp-rf2.log:706,716`), status `ep=0 -> 2` (`:721`); regression test `parasite_death_player_kill_awards_ep`.
- Phases use strict `>` reference thresholds: `ep=801` -> Phase 1, `ep=1601` -> Phase 2; 800/1600 stay in the previous phase. `srp_phase_spawn_table` covers phases 0-10 with night/underground darkness gate and cap `20+5*players` (128-block AABB count, one weighted id per 200-tick eval).
- Custom models: 137/143 entity types map to CEM `.jem` models plus matching textures; 6 intentional model-less entries (`cloudtoxic`, `remain`, `scent`, `wave`, `waveshock` are projectiles; `seeker` is spec-classified mob but also left model-less). Wolf-derived entities (`sim_wolf`, `sim_wolfhead`, `fer_wolf`) use native wolf part layout (`srp_body`, `srp_head`, four legs, tail, `srp_upper_body`) in `wolf.jem` / `wolfh.jem` / `ferwolf.jem`; screenshots `/tmp/srp-wolf-fix-*.png`.
- Final deploy identity: `srp_core` sha256 `f4354068e0670f3e5a6df54cce8bbcdc427e5a561f9b89c9e1ddbc11e3fcc0bc` (disk = `native-mods.json`), host `libhorizon_mod_host.dylib` sha256 `710ecd623475e1ac3e5abe20e9f8d033ddd616bca2bdb457d6659ff5578ab9a9`, content cache `96754ea91fe2e038…` (`/tmp/srp-wolf-client.log`, `/tmp/srp-wolf-fixed-deploy.log`). Fresh-cache smoke PASS with `content from 2 mod(s)`, `decl=143/143`, `Done (8.846s)`; `cargo test --offline --release` 19/19.
- Remaining known limits after the natural-structure work: per-limb CEM animation now mapped (template limb bones; still no attack JSON), sounds not wired by the mod (785 oggs shipped but unused at runtime), no boss bars/GUI/HUD, and simplified COTH/assimilation (no real conversion tree). Reference-asset gaps also remain: 8 texture refs, 26 missing ogg / 41 unreachable, 5 block-entity NBT tags in 2 structures.

## Natural structure generation (2026-12-06)

- Algorithm: on every 20th server tick a player's 8x8-chunk region (128 blocks) and its 8 neighbours are evaluated once per world seed. 2/3 of regions roll a structure; 8 deterministic sites in the 48-128 block annulus are tested for staged id, rotation, surface ground, non-aquatic biome, loaded chunks and >=128 block spacing from prior SRP structures; occupied/liquid cells are skipped by the writer. Unloaded sites defer; accepted sites write rotated NBT cells through the existing palette placer with an occupied-cell filter. State (seed, evaluated regions, placed id/origin/rotation) is in `srp_core_state.txt`; `/srp placed` lists it and each placement logs `SRP: natural_structure id=... at=... chunk=...`.
- Gates: `cargo test --offline` 23/23 PASS; `verify_parity.py --json` ok=true/failed=0; `verify_data_schema.py` errors=[] (55 structures, 12,030 cells); fresh-cache `tools/verify_smoke.sh` EXIT=0 / SMOKE PASS, deployed srp_core sha `ba865b761299`, cache `75cd315a05fe`, decl=143/143, 41284 block states / 2342 items / 67 biomes, 0 refusals/errors.
- Fresh client world `SRP-Natural4` (seed 12345, offscreen render distance 12): control-socket walking crossed regions and generated two distinct structures: `SRP: natural_structure id=srp_core:harlequin_rock_02 at=(167,137,-121) chunk=(5,-3) region=(-1,-2) rot=0` and `SRP: natural_structure id=srp_core:harlequin_rock_06 at=(135,121,55) chunk=(8,-1) region=(2,-2) rot=3`. Both persisted as `natural_structure=` rows, `/srp placed` listed them, screenshot `/tmp/srp-natural-structure-1.png` (640x360), report `error:null`, 9025 frames / 637 chunks, zero panic/error/refusal lines; client exited before a second screenshot.
### Per-limb animation and lodo y-range check (2026-12-06)

- Exporter `horizon-native-mods/srp_core/tools/gen_entity_models.py` maps Java parts to template bones by name/position, rebases each part to its template pivot, and hides only empty template parts. Regenerated 137 jems: 0 dropped part warnings, box counts/textureSize unchanged; fresh-cache `tools/verify_smoke.sh` PASS (`decl=143/143`, no forbidden lines).
- Evidence: summoned buglin/rupter/sim_human in the live client; screenshot pairs 1 s apart while walking: `/tmp/srp-anim1.png`, `/tmp/srp-anim2.png`, `/tmp/srp-move-a.png`, `/tmp/srp-move-b.png` show separately posed head/arms/legs. Buglin close crop `/tmp/srp-buglin-crop.png` shows a low ground bug.
- Raw-vs-rendered y: a `.jem` box coordinate is in y-up file space and may read as high as 27.1 for `lodo` (`dec_4/5/6`); the engine mirrors it and adds the inverted bone translate (`rendered_y = -sum(translate_y) - coordinate_y`). Rendered lodo range is −3.0..1.0 overall and −0.5..0.5 for those decorative boxes (5 px tall), matching the pre-animation corrected model — the raw 27 is not a tall rendered shape.
- Cleanup: `demo_done=0`, noAi gate restored, client killed; no model redeploy needed for structures work. If structures changes require redeploy, rerun `tools/verify_smoke.sh` after regenerating jems.

## Combined verification (2026-12-06 final — supersedes earlier per-feature evidence)
- Fresh-cache smoke: deleted only `smoke-game/.horizon-cache/mod-content`; `bash tools/verify_smoke.sh /tmp/srp-combined.log` → SMOKE PASS, `Done (9.209s)!`, `content from 2 mod(s)` in cache `75cd315a05fedaf5`; `srp_core` sha `ba865b761299…`, host dylib sha256 `710ecd62…` (tree HEAD `a8de75fa…`). Live client on fresh world `VerifyCombined12345`, seed 12345, also reported `content from 2 mod(s)` (client cache `d236af753aa99153`).
- Per-limb animation: summoned buglin/rupter/sim_human; screenshot pair ~1 s apart while walking `/tmp/srp-anim-1.png` → `/tmp/srp-anim-2.png` shows per-limb CEM parts (Java part → template bone mapping by name/position, parts rebased to template pivots) changing pose independently, not a rigid root-only sway; buglin stayed small and on ground (y=128 track).
- Sounds: 106 entities / 330 slots data-wired; live mod-cache `entity-types.json` row `srp_core:pri_devourer` resolves `sounds={ambient:srp_core:lum.growl, hurt:srp_core:lum.hurt, death:srp_core:lum.death}`; `/srp summon pri_devourer` ok and attack returned `hit:true`. No sound/audio error lines in client or server logs. Audible playback remains unverified: the engine does not log playback.
- Natural structures: deterministic deferred placement created 2 in seed 12345 — `srp_core:harlequin_tree_02` at (100,136,-108), chunk (6,-2), region (-1,-2), rot=1; `srp_core:harlequin_ruin_03` at (167,151,39), chunk (6,-2), region (-1,-1), rot=2. `/srp placed`: 2 placed, 9 regions evaluated, seed=12345. Screenshot `/tmp/srp-structure-2.png` shows the placed structure.
- Remaining limits: exact reference spacing and biome heuristics not matched; audible audio unverified; 37 entities still use template sounds; 6 model-less projectiles; no boss bars/GUI; assimilation simplified. Cleanup confirmed: `demo_done=0` in player-game and smoke state files; no Horizon client/ctl process remains.



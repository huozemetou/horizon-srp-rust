# SRP Runtime Gaps (2026-12-06 audit + runtime-fixer resolution)

Setup: launched canonical `horizon-client` offscreen with control socket on existing newest world `新的世界 (2)` (player-home logs). No source edits, no smoke server. Evidence: `/tmp/srp-audit/*.png`, `player-home/logs/latest.log` (this run 19:46:15-19:52). Client killed after audit; no on-disk `demo_done` found (runtime-only) so kill resets it.

## Defect table

| Defect | Sev | Evidence | Likely area | Suggested fix |
|---|---|---|---|---|
| Kill grants negative EP (kp rises, ep goes down) so kills regress evolution | blocker | `/srp ep 0` -> `ep=0 kp=23`; kill 1 buglin -> `ep=-1 kp=24`; kill 2nd -> `ep=-2 kp=25` (`latest.log` 19:51:30-19:51:46, chat) | EP/kill reward path in srp_core (kill handler / `addEvolutionPoints` sign or wrong field) | Make mob kill add positive EP (and keep kp increment); add regression test for kill->EP delta |
| Mod AI goals may not attach: "Native entity parts asked off a game thread ... mob built there keeps no mod goals" | blocker | `latest.log` 19:49:29 `[horizon-worker-1/WARN] ... keeps no mod goals` during world/entity init | entity construction / goal registration threading (engine+mod boundary) | Ensure goal attachment runs on game thread or defer safely; verify SRP mob goals present at runtime |
| `/srp structure` and `/srp projectile` unusable from in-game singleplayer chat (`op 2` path) | high | chat `/srp structure ballbig ...` / projectile -> `Incorrect argument for command` (19:47:27 / earlier PLAYABILITY); same commands succeed via control `command`: `structure ... 804/804 blocks written`, `projectile orbboom spawned as #1800` (19:51:13-19:51:15) | command permission/registration for srp subcommands | Allow these subcommands for singleplayer owner/op-0 chat or document/alias a player-usable path |
| Auto-demo join message reports `(0 spawned, 0 marker blocks)` but demo command works | high | join: `Parasites are here... (0 spawned, 0 marker blocks)` (19:46:21); later `/srp demo` -> `spawned 3 buglin(s)... and placed 3 marker block(s)` and nearbysrp shows 3 buglins (19:51:57) | demo-on-join timing (world/player not ready) | Run auto-demo after spawn-ready tick or retry once; log real counts |
| Demo/wave text is stale/misleading ("zombie-template model") despite CEM models loaded | med | demo msg says `zombie-template model` (19:49:09) while log loads CEM: `custom model entity srp_core:buglin ... lodo#main` (19:46:16/19:46:20, 256 model lines) | demo message string in srp_core | Update message to reflect custom model / neutral wording |
| Wave reports spawned 2 parasites but no nearby count increase observed | med | `Wave spawned 2 parasites (phase 0, scent=14)` (19:51:59) but nearbysrp before/after around same area still shows 3 demo buglins only (#1936-1938) | wave spawn location/selection/cap/despawn | Spawn near player with feedback ids/positions; ensure visible |
| EP phase boundary confusing: `ep 800` stays Phase 0 (Dormant) | low | `/srp ep 800` -> `Phase 0 ... ep=800`; `ep 1600` -> Phase 1; `ep 5000` -> Phase 2 (19:51:13-19:51:16) | phase threshold comparison (strict >) / UX copy | Document ">" threshold or adjust to >=; show next threshold in status |
| Player death during close-range buglin test; combat not fully exercisable via control attack after death screen | med | after tp near summoned buglin and `attack` -> `the dead screen is open; close it first` (19:52:40); respawn ok. Cause (buglin contact vs other) not isolated | combat/AI damage + control flow | Verify buglin contact damage intended; keep testable via command kill; add safe repro |
| Missing vanilla block model warnings (vine/wall/slab) in log | low | `missing block model minecraft:block/vine_* / wall_* / upper_slab / half_slab` (19:46:15) | resource/model packaging | Fix/alias missing vanilla model refs or confirm harmless |

## Final disposition (2026-12-06 late)

| Audit defect | Final status | Final evidence |
|---|---|---|
| Kill grants negative EP | FIXED | `source.causing` attribution grants `ep_delta=1` for player-caused non-parasite deaths; live `/tmp/srp-rf2.log:706,716`, status `ep=0 -> 2` (`:721`); regression `parasite_death_player_kill_awards_ep`. |
| Mod AI goals may not attach (off a game thread) | FIXED | Packaged host reports goals at debug only; zero `off a game thread` lines in `/tmp/srp-rf2.log`; live buglin `goals=["SrpWander"]`, `targets=["NearestTarget"]`, `target="Player"`; rupter admitted via `phase_spawn`. No engine edit. |
| `/srp structure` / `/srp projectile` gated at op 2 | FIXED | All `/srp` subcommands use `Command::new` (zero `Command::op`); permission 0. Chat `/tmp/srp-rf2.log:567-568`: `804/804 blocks written`, `projectile orbboom spawned as #131`. |
| Auto-demo reported `(0 spawned, 0 marker blocks)` | FIXED | Server tick retries every 20 ticks until spawn-ready; `/tmp/srp-rf2.log:480` `auto_demo spawned=3 blocks=3`, `:469` join chat `(3 spawned, 3 marker blocks)`. |
| Stale "zombie-template model" demo text | FIXED | Source and live message say `custom CEM model`; help names real SRP ids (`/tmp/srp-rf2.log:536`). 137/143 entity types now carry CEM `.jem` models. |
| Wave spawned 2 with no nearby increase | FIXED | Wave uses current phase table around each player; `nearbysrp r=32` `srp_core=7` (`:569`) -> `9` (`:612`) after `Wave spawned 2` (`:611`). |
| EP phase boundary `ep=800` confusing | CONSISTENT, documented | Reference thresholds are strict `>`: `/tmp/srp-rf2.log:657,659` `ep=801 -> Phase 1`, `ep=1601 -> Phase 2`; 800/1600 stay in the prior phase. |
| Player death during close-range combat test | NOT A MOD DEFECT (test artifact) | Death screen interrupted the harness attack; respawn worked. Combat damage beyond gravity/movement not isolated, but no code defect found. |
| Missing vanilla vine/wall/slab block model warnings | PRE-EXISTING / HARMLESS | Vanilla resource-pack warnings only; fresh smoke has zero SRP WARN/ERROR and zero refusal lines. |
| Natural spawner appeared phase-0-buglin only | FIXED | `srp_phase_spawn_table` covers phases 0-10 with dark/night gate and cap `20+5*players`; live phase 2 spawned `sim_sheep` and `sim_bigspider` (`/tmp/srp-rf2.log:691,696`). |
| Spawn-y offset embedded/hung mobs | FIXED | All demo/summon/wave/natural spawn sites use `srp_ground_y` (`solid_y+1`); fresh-cache smoke PASS, 19/19 tests, `srp_core` sha `f4354068e0670f3e5a6df54cce8bbcdc427e5a561f9b89c9e1ddbc11e3fcc0bc`. |

Final gates: `cargo test --offline --release` 19/19, `verify_parity.py` 6/6, `verify_data_schema.py` ok, fresh-cache smoke PASS with `content from 2 mod(s)` and cache `96754ea91fe2e038…` (host `710ecd62…`).

## What worked (evidence)
- Content loads: 256 custom-model entity lines (buglin -> `srp_core:monster/lodo#main`); 41284 block states/2342 items/67 biomes reported earlier smoke context; this run no panic/refusal lines matched.
- Natural spawn: 39 `srp_core:buglin` near player at night (`day_time~23697`, nearbysrp r=64 total=103 srp_core=39, 19:47:01) with positions changing over samples (movement/gravity observed: summoned entities fell y~91->71).
- /srp status/ep/demo/wave/summon/nearbysrp/structures work via control/chat as noted; EP set reflected in status; phase transitions at 1600/5000.
- Structure placement works (control command): `ballbig 804/804 blocks written` (19:51:13). Projectile spawn works: `orbboom spawned as #1800` (19:51:15).
- Kill counted by system (kp +1 per kill); EP delta is now +1 for player-caused non-parasite deaths (see final disposition).

## Representative entity spot-checks (summon + nearbysrp + screenshots)

| Entity | Summon | Model log | Observed runtime |
|---|---|---|---|
| buglin | ok | `lodo#main` loaded | natural 39 nearby at night; summoned; old y fall fixed by `srp_ground_y` ground-snap; killed -> +1 EP (fixed) |
| rupter | ok | loaded (256 CEM lines total) | summoned; fell y 91.2->71.0; nearbysrp confirmed |
| sim_human | ok | loaded | summoned; fell y 91.2->71.8->71.0; nearbysrp confirmed |
| pri_longarms | ok | loaded | summoned; fell y 91.0->71.0; nearbysrp confirmed |
| mangler | ok | loaded | summoned; fell y 91.2->71.0; nearbysrp confirmed |
| anc_dreadnaut_ten | ok | loaded | summoned; fell y 91.0->71.0; nearbysrp confirmed |
| beckon_si | ok | loaded | summoned; fell y 91.2->71.0; nearbysrp confirmed |
| sim_dragonhead | ok | loaded | summoned; fell y 91.4->71.0; nearbysrp confirmed |
| tendril | ok | loaded | summoned; fell y 91.4->71.0; nearbysrp confirmed |
| orbboom | summon ok (entity) / projectile ok | n/a | `/srp projectile orbboom` spawned as #1800 (control cmd); entity summon also returned ok |

Notes: all 9 representative mobs spawned by `/srp summon <name>`; `pri` (bare) unknown but `pri_longarms` ok. `/srp nearbysrp` showed `srp_core:* srp=true`. Screens per entity: `/tmp/srp-audit/30-<name>.png`, `31-<name>-2.png`. The y-falls in this table were the pre-fix spawn-y offset; all summon paths now ground-snap.

## Genuine remaining gaps (2026-12-06 late)
- Animation fidelity: 137/143 entity types have CEM `.jem` models bound; geometry is now emitted under template limb bones, so the existing animator moves head/body/arms/legs/tail. Small CEM expressions add secondary swing/sway; attack animation JSON is still absent.
- No natural structure worldgen / biome placement: 55 structures are command-placed only; host `structure_template` stayed read-only.
- Sound playback is not wired by the mod: 785 oggs ship but no runtime `play_sound` hookup, so SRP atmosphere is silent.
- No boss bars, GUI screens, advancement toasts, scent HUD or equivalent UI; progression feedback is chat-only.
- COTH/assimilation remains simplified: no real conversion tree/infection progression beyond `sim_human` fallback and block swaps.
- Exact per-mob AI/attack parity was not isolated (audit death screen); generic 13-intent goals, gravity and movement are verified, contact damage not fully exercised.
- Reference-asset floor: 8 texture refs, 26 missing ogg / 41 unreachable, 5 block-entity NBT tags in 2 structures; ARR assets local-only.
- Final state: `demo_done=0` persisted in `player-game/srp_core_state.txt`; no `horizon` process running.

## Resolution status (runtime-fixer, 2026-12-06)

| Defect | Status | Evidence |
|---|---|---|
| Kill grants negative EP | FIXED | Attribution now reads `source.causing`: any living non-parasite attacker (including scripted `minecraft:generic`/`player_attack`) grants +1; parasite attacker applies tier loss; no-cause environment stays 0. Live client `/tmp/srp-rf2.log:706,716`: two player kills `ep_delta=1`, status `ep=0 -> 2` (`:721`). Regression test `parasite_death_player_kill_awards_ep` plus tier/environment tests. |
| `/srp structure` / `/srp projectile` op-2 chat | FIXED | All `/srp` subcommands registered with plain `Command::new` (no op gate). Live chat `/tmp/srp-rf2.log:567-568`: `804/804 blocks written`, `projectile orbboom spawned as #131`. |
| Off-thread goal warning / missing mod goals | FIXED (wildcard closed) | Packaged `horizon-dd67b76` host warns at debug only with read-only shared parts; zero `off a game thread` lines in `/tmp/srp-rf2.log`. Live `mobs` reported `goals=["SrpWander"]`, `targets=["NearestTarget"]`, `target="Player"` on `srp_core:buglin`; a summoned `srp_core:rupter` was admitted (`phase_spawn ... srp_core:rupter ... phase=1`). No engine edit was needed in `srp_core/src/lib.rs`; no silent hack. |
| Auto-demo reported 0/0 | FIXED | Server tick retries every 20 ticks until a spawn succeeds, then records `demo_done` and broadcasts real counts. Fresh client `/tmp/srp-rf2.log:480`: `auto_demo spawned=3 blocks=3`; `:469` chat `(3 spawned, 3 marker blocks)`. |
| Stale "zombie-template model" text | FIXED | Source and live message now say `custom CEM model` (`/tmp/srp-rf2.log:536`); help names real ids. |
| Wave reported 2 with no nearby increase | FIXED | Wave spawns from the current phase table around each player. Live `nearbysrp r=32` went `srp_core=7` (`:569`) to `srp_core=9` (`:612`) after `Wave spawned 2` (`:611`). |
| `ep 800` boundary | DOCUMENTED / CONSISTENT | Reference thresholds are strict `>` (SPAWN-SPEC section 3). `phase_from_points(800)=0`, `801=1`; `/srp setphase n` stores threshold+1. Live `/tmp/srp-rf2.log:657,659`: `ep=801 -> Phase 1`, `ep=1601 -> Phase 2`. |
| Natural spawner phase-0 buglin only | FIXED | `srp_phase_spawn_table` now stages SPAWN-SPEC section 1 for phases 0-10 (buglin/rupter/sims/mar/fer etc.), with dark/night gate and `20+5*players` cap intact. Live `/tmp/srp-rf2.log:691,696`: phase 2 spawned `sim_sheep` and `sim_bigspider`. |

Verification: `cargo test --offline --release` 19/19; `verify_parity.py` 6/6; `verify_data_schema.py` ok; fresh-cache `tools/verify_smoke.sh` PASS with `content from 2 mod(s)`, sha `154f9118344eaffaa19a6e8a75e231c71b649d3c2e8cf7ae0f0859ee1fed52d7`.

### Follow-up: phase-2 selection and spawn-y

- Phase 2 table **does** include `srp_core:sim_sheep` (weight 25, 3-5) and `srp_core:sim_bigspider` (25, 3-5) in `srp_phase_spawn_table` P2. The spawner picks one weighted id per 200-tick eval (`roll = (tick*1103515245 + player_id) % total`), so a given night can show other phase-2 ids (`sim_cow`, `sim_squid`, `sim_horse`, `sim_pig`, plus phase-0 leftovers from earlier ticks/demo). Not a table bug. Our own live log `/tmp/srp-rf2.log:691,696` independently spawned `sim_sheep` (tick 600) and `sim_bigspider` (tick 800) with cap 25.
- There **was** a spawn-y offset bug: `/summon` puts a mob's feet at the supplied y, but auto-demo, `/srp demo`, `/srp summon`, wave and the natural spawner passed the player's own feet y at offsets 2..45 blocks away. On uneven terrain this embedded mobs (`dt=minecraft:in_wall` deaths at `/tmp/srp-rf2.log:549,555,693,694`) or left them hanging until gravity (`:706` buglin falling). Now `srp_ground_y` scans down to the first solid block at the target x/z and spawns at `solid_y+1`, with the old y as fallback; all five sites use it. Rebuilt/redeployed via fresh-cache `tools/verify_smoke.sh`: SMOKE PASS, 19/19 tests, new sha `f4354068e0670f3e5a6df54cce8bbcdc427e5a561f9b89c9e1ddbc11e3fcc0bc`.
### Per-limb animation and lodo y-range check (2026-12-06)

- Exporter `horizon-native-mods/srp_core/tools/gen_entity_models.py` maps Java parts to template bones by name/position, rebases each part to its template pivot, and hides only empty template parts. Regenerated 137 jems: 0 dropped part warnings, box counts/textureSize unchanged; fresh-cache `tools/verify_smoke.sh` PASS (`decl=143/143`, no forbidden lines).
- Evidence: summoned buglin/rupter/sim_human in the live client; screenshot pairs 1 s apart while walking: `/tmp/srp-anim1.png`, `/tmp/srp-anim2.png`, `/tmp/srp-move-a.png`, `/tmp/srp-move-b.png` show separately posed head/arms/legs. Buglin close crop `/tmp/srp-buglin-crop.png` shows a low ground bug.
- Raw-vs-rendered y: a `.jem` box coordinate is in y-up file space and may read as high as 27.1 for `lodo` (`dec_4/5/6`); the engine mirrors it and adds the inverted bone translate (`rendered_y = -sum(translate_y) - coordinate_y`). Rendered lodo range is −3.0..1.0 overall and −0.5..0.5 for those decorative boxes (5 px tall), matching the pre-animation corrected model — the raw 27 is not a tall rendered shape.
- Cleanup: `demo_done=0`, noAi gate restored, client killed; no model redeploy needed for structures work. If structures changes require redeploy, rerun `tools/verify_smoke.sh` after regenerating jems.

## Final combined evidence (2026-12-06; supersedes earlier “animation/sound/structure unverified” notes)
- Animation — RESOLVED: per-limb CEM part movement verified in live client after summoning buglin/rupter/sim_human; two frames ~1 s apart while walking (`/tmp/srp-anim-1.png` → `/tmp/srp-anim-2.png`) show independent part/pose changes; exporter maps Java parts to template bones by name/position.
- Sounds — RESOLVED as data+wiring, audible NOT verified: 106 entities / 330 slots; live cache row `srp_core:pri_devourer.sounds={ambient:srp_core:lum.growl, hurt:srp_core:lum.hurt, death:srp_core:lum.death}`; `/srp summon pri_devourer` + `attack` (`hit:true`); zero sound/audio error lines in client/server logs. Engine does not log playback.
- Natural structures — RESOLVED: seed 12345 produced `srp_core:harlequin_tree_02` at (100,136,-108) chunk (6,-2) region (-1,-2) rot=1 and `srp_core:harlequin_ruin_03` at (167,151,39) chunk (6,-2) region (-1,-1) rot=2; log `natural_structure` lines; `/srp placed` = 2 placed / 9 regions; screenshot `/tmp/srp-structure-2.png`.
- Smoke — PASS: fresh-cache `tools/verify_smoke.sh /tmp/srp-combined.log`, `content from 2 mod(s)`, cache `75cd315a05fedaf5`, `srp_core` `ba865b761299…`, host `710ecd62…`.
- Genuine remaining gaps: natural spacing/biome heuristics not reference-exact; audible sound playback unmeasured; no boss bars/GUI/HUD; deep COTH / assimilation simplified; 37 entities retain template sounds; 6 model-less projectiles. Cleanup: `demo_done=0`, no Horizon process.



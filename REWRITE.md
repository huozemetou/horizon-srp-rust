# SRP 1:1 rewrite plan (canonical)

Verified status as of 2026-12-05. This document tracks the 1:1 rewrite only; it does not claim behavior parity where a phase is still open.

## 1. Target and reference surface

- **Behavior/content reference:** SRP 1.10.9 for Forge 1.12.2. No official 1.20.x/1.21.x SRP line exists.
- **Reference jar:** `/tmp/srp-ref/SRParasites-1.10.9.jar`, SHA-256 `91051446401d0a7f346f53fc5f3f07658d4b8b36d22f19f4dfefae511a52f37b` (Modrinth `MJX7HTHx` / `GqXT1zbV`, CF mirror `8787918`).
- **Runtime target:** Horizon 26.3 (`horizon-dd67b76`), native mod `srp_core` in `player-game/native/horizon-srp/`.
- **Durable reference copy:** `reference/` holds `spec/`, `registry/`, `parity/`, `srp-ref-report.md` and `README.md`; originals were temp `/tmp/srp-ref/`, `/tmp/srp-ref-report.md`, `/tmp/srp-matrix/` (volatile). The 112 MB jar, decompiled classes and extracted assets were not copied.
- **Recovered spec:** `reference/spec/{blocks,items,entities,recipes,loot,advancements,structures}.json` plus `portability-matrix.json` (field → Horizon consumer); the temp dir also had `assets.csv`, `build_spec.py`, `enrich.py`.
- **Id lists:** `reference/registry/*` (entity/block/item/biome/sound ids, lang value maps, class lists, `counts.tsv`).
- **Goal taxonomy:** `reference/spec/goal-taxonomy.json`, `reference/spec/goal-taxonomy.md`, `reference/spec/goal-table.rs` (recovered goal lists; clean-room derived facts).
- **Generated content:** `srp_core/data/srp_core/{horizon/block,horizon/item,recipe,loot_table/reference,advancement,staging/structure}/*.json`, generated deterministically by `srp_core/tools/gen_content.py`; gaps in `srp_core/data/REWRITE-GAPS.md`.
- **Parity:** `reference/parity/{parity.md, mapping.md, gap_by_category.json, current_*.csv, counts.json, README.md}`.
- **Deployed native mod:** `player-game/native/horizon-srp/libmod_srp_core.dylib`, SHA-256 `402528fa28ba057128c91704a3d336cb9429eca2db26b19383d9ca74db611d95`, matched in `native-mods.json`.

## 2. Definition of 1:1 used here

1. **Id coverage:** every reference id exists on the Horizon side for entities, blocks, items, biomes, sounds, recipes, loot, advancements and structures; namespace changes (`srparasites:` → `srp_core:`) and documented `mapping.md` equivalences are allowed, invented ids are not.
2. **Behavior:** each entity's AI goal list matches the recovered reference goal list per type; unrecovered goals are logged, not silently replaced.
3. **World systems:** COTH, nodes, beckon, evolution and assimilation/root spread reproduce the reference rules and are observable in runtime traces.
4. **Assets:** textures/models/sounds/blockstates are converted to current Horizon formats; no placeholder textures — vanilla template assets only until conversion is complete.
5. **Verification:** the parity matrix is filled for every id and category, and runtime smoke/behavior traces are retained for each accepted gate.
6. **License caveat:** Modrinth marks the project `LicenseRef-All-Rights-Reserved`; the jar bundles MIT `LICENSE.txt` and MixinExtras MIT, and 930 sounds are credited to zapsplat.com. Behavior is reimplemented clean-room from recovered facts; shipping converted assets requires explicit permission.

## 3. Phases and verified status

### P0 — Reference freeze — DONE
- Jar downloaded, hashed and extracted; `srp-ref` report and `spec/` + `registry/` frozen.
- Gate: jar hash reproducible; spec counts equal registry counts; report exists.

### P1 — Registry parity — PARTIAL
- Entities: 143/143 declared in `src/lib.rs`; reference attributes recovered in `reference/spec/entities.json` for 131/143 entities on health, armor, movement_speed, attack_damage, knockback_resistance and follow_range (size 138/143); the remaining 12 are non-living projectiles or types with no recovered `java_class`, each with a recorded reason. Runtime smoke reports `decl=143/143`; no unknown/panic/refusing lines.
- Blocks 386/386, items 298 total on disk (285 spec non-spawn + 13 spawn_*), spec 285/285 generated; recipes 11/11, loot 52 total on disk (5 reference + 47 entity loot tables), spec 5/5 reference tables generated; advancements 5/5 generated; structures 55 staged (unsupported as live data).
- Biomes 8/8 staged under `data/srp_core/staging/biome/` (biome JSON is not a loader data kind), sound events 432/432 registered in `assets/srp_core/sounds.json` with 818 required ogg paths inventoried in `staging/sound_event/sounds-missing.json` (no .ogg shipped), and 20 converted asset samples staged. Legacy content staged under `data/srp_core/staging/legacy/`; superseded ids are still resolved from generated reference-equivalent ids.
- Gate: generated JSON parses; ids unique; every `srp_core:` literal in `src/lib.rs` resolves into generated block/item ids or `SRP_DECLARED`; counts match spec; staged paths are outside loader declaration paths.

### P2 — Behavior parity — PARTIAL
- Recovered AI goal lists for 125/143 entities; 18 unrecovered types carry typed per-id exception records (10 projectile/no-goals, 7 mob-needs-decomp, 1 ambiguous) with per-id + summary log and `spawn_class` trace (replaces generic log). Decompilation still needed for the 7 mob-needs-decomp + 1 ambiguous.
- Implemented intents: 13/13 wired (no silent drop) — melee, hurt-by, ranged, leap, flee, look, wander, infect, summon, dig, target, climb, breed. `target` is a read-only selector shim (`attack_target()` / `goal_target()`, look-only; no writable target-selector API). `climb` uses `is_climbing/climb` (goal-table currently 0 entries). `breed` is self-love state only via `mob_age/mob_in_love/set_in_love` (no partner spawn). Blocked: full breed partner spawn and SRP-specific custom projectile behavior (flight/hit/explosion/cloud effects). Summon/infect/breed-state side effects run through ServerHost signal queue, not from `GoalContext`.
- Ranged projectile switch: `GoalSignalKind::Ranged` launches `srp_core:orbscary` via `host.spawn_projectile_from_rotation` with a vanilla snowball stack and recovered ranged power default (`src/lib.rs:1133-1145`); no SRP-specific flight/hit behavior recovered.
- Melee uses `host.living_hurt(victim, dmg, "minecraft:mob_attack", Some(attacker.entity()))` (`src/lib.rs:1170`) after `attack_target()`; the former command-window workaround is gone from the live path.
- Gate: 125/143 goal lists recovered and wired; 18 unrecovered have typed per-id exception records implemented (10 projectile/no-goals, 7 mob-needs-decomp, 1 ambiguous) + trace; all 13 intents wired with no silent drop (target read-only shim, breed self-love only); per-type behavior traces recorded; P1 gate still green.

### P3 — World systems — PARTIAL
- COTH/nodes/beckon/evolution/assimilation/root-spread exist as legacy implementations keyed to reference ids. Reference-backed fix: beckon stage mapping now reaches declared `beckon_siv` (6->si, 7->sii, 8+->siv; stage V unrecovered/exception). Deterministic interval traces: `phase_transition`, `node_root`, `node_pressure`, `node_scent`, `beckon_spawn`, `coth_pulse`, `spread_pulse`.
- Unresolved numeric/reference rules recorded as explicit exceptions in `reference/parity/p3_rules.md` (no durable SRP rule table in ref). Gate: each system has a documented rule source/exception and an observable runtime trace; no behavior depends on staged legacy ids.

### P4 — Assets/models — LANDED (local, unverified)
- Manifest: `reference/parity/assets-manifest.json` (schema3, distribution_scope=local-only, 2828 rows: blockstate 407, model 935, texture 667, sound 817, sound_event_registry 1, lang 1; 2826 unverified + 2 repo-authored), deterministic `--check`. Policy: `reference/parity/ASSETS-LICENSE.md`; live pack contains unverified jar-derived assets for local use only (owner-requested), distribution still gated (no clearance).
- Live assets: 2684 files (405 blockstate / 906 model / 587 texture / 784 ogg + 2 repo-authored). Promotion: `tools/promote_assets.py` (idempotent, byte-verified) + `promotion-report.json`; verify: `tools/verify_live_assets.py`, `tools/verify_resourcepack.py` (errors 0, known_unreachable 42 = 34 jar-unreachable sound refs + 8 no_source texture refs). Manifest rows_with_staged_converted 1864 / rows_with_staged_extracted 1802.
- Gaps (31 ids, classified in `reference/parity/landing-gaps.json`): 18 reference_exists_missing_assets (2 blockstates, 16 item models; in ref spec/lang, no jar model/texture) + 13 generated_extension (spawn_* item ids; not in ref spec/lang, not parity gaps). BMT satisfied 1898, missing 111.
- Build/smoke: mod dylib rebuilt sha `d8d05688…b938ca`; server smoke PASS decl=143/143. Client rendering not verified.
- Gate: blockstates/models/textures/sounds converted to 26.3 formats, tied to reference ids, no placeholder textures, license clearance recorded.

### P5 — Engine extensions — PARTIAL
- APIs added: `attack_target`, `living_hurt`, `break_block_status`, `is_climbing`/`climb`, `mob_age`/`mob_in_love`/`mob_set_in_love` used by the goal/queue path; 13 projectile entity types declared with the `minecraft:snowball` template plus 13 throw items.
- Still missing: `biome`, `dimension` and `sound_event` as loader data kinds (biomes/sounds staged instead), boss bars, GUIs and custom projectile flight/hit behavior.
- Gate: each extension has an accepted API path or a signed exception; no hidden native-only dependency.

### P6 — Verification harness — PASS
- `tools/verify_parity.py` (stdlib only) checks generated JSON parse/ids/counts against `reference/spec/*.json`, every `srp_core:` literal in `src/lib.rs`, 143 entity ids against `reference/spec/declared-rows.rs`, staging isolation and installed dylib hashes. Usage: `python3 tools/verify_parity.py` or `--json`.
- `tools/verify_smoke.sh [LOG]` rebuilds `srp_core` through the documented static-rustc path (`build_native_mod.py` + `prebuilt-dd67b76`), merges the other mod into `native-mods.json`, runs the dedicated server and asserts `decl=143/143`, no panic/unknown entity/refusing-native-startup/no-type-of-loaded-mod, and prints the Done line.
- Status: `python3 tools/verify_parity.py --json` PASS 6/6 including `host_dylib`; `tools/verify_smoke.sh` PASS (exit 0, `decl=143/143`, 18 per-id unrecovered lines, phase_transition+node_root traces present). Matrix and dashboard are durable at `reference/parity/`.
- Gate: both scripts pass from a durable repo path on a clean checkout.

## 4. Known blockers (from `reference/srp-ref-report.md`)

1. Authoritative target is Forge 1.12.2 while Horizon is 26.3; data, NBT and registry formats are incompatible.
2. 2,728 Java classes hold the behavior; there are no JSON registry, recipe, loot or advancement files to port directly.
3. AI goals are native-only and closed relative to 143 custom Java mob behaviors.
4. Custom screens/widgets and mob-bound boss bars have no 1:1 mod-facing API surface.
5. 1.12.2 assets need conversion to modern/NeoForge formats, and sound/texture redistribution rights are ambiguous.

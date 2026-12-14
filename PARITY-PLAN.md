# SRP 1:1 full landing — execution plan

Read-only analysis, 2026-12-06. All paths below are relative to `player-game/native/horizon-srp/` unless prefixed otherwise. Authoritative inputs: `REWRITE.md`, `reference/README.md`, `reference/srp-ref-report.md`, `reference/spec/`, `reference/registry/`, `reference/parity/`, `tools/verify_parity.py`, `tools/asset_manifest.py`, `horizon-native-mods/srp_core/src/lib.rs`. This document is a plan, not a status claim: only checks quoted as PASS are evidenced.

## 0. Which reference data the port consumes, and is it present or stubbed

The durable copy is `reference/` (copied 2026-12-05 from volatile `/tmp/srp-ref/`); the 112 MB jar, decompiled Java and extracted assets were deliberately NOT copied (`reference/README.md:3-10`). Durable top-level entries are exactly `README.md, parity/, registry/, spec/, srp-ref-report.md`. `/tmp/srp-ref/` still exists on this machine today (jar + decompiled + assets + lang-all-keys.txt + asset-files.txt), but is volatile.

| Durable source | What the port reads it for | Consumer (file:line) | Present / complete? |
|---|---|---|---|
| `reference/spec/entities.json` (143 entities; `entity_count` at :5) | ids, vanilla template selection, 7 attribute slots, AI goals | `horizon-native-mods/srp_core/tools/gen_content.py:136`, `gen_projectile_types.py:44`, `tools/recover_attributes.py:15`, `tools/verify_parity.py:145` | **Present, partly complete**: 143 ids; 131/143 recovered for health/armor/movement_speed/attack_damage/knockback_resistance/follow_range, 138/143 for size; 125/143 have `ai_goals`; 18 typed unrecovered records (`REWRITE.md:34,40`; `src/lib.rs:197-218`). |
| `reference/spec/declared-rows.rs` (143 rows) | authoritative entity id list + order | `tools/verify_parity.py:143-155` | **Present, complete** (143 ids; byte-compared against `SRP_DECLARED` below). |
| `reference/spec/blocks.json` (`block_count` 386, :3) | generated block JSONs | `gen_content.py:136,167` | **Ids complete (386), fields partial**: 429 recovered field instances vs 2659 unrecovered (hardness/resistance/light/sound/tool/...). |
| `reference/spec/items.json` (`item_count` 285, :3) | generated item JSONs, manifest rows | `gen_content.py:171-181`, `tools/asset_manifest.py:310-311,360-370` | **Ids complete (285)**; most property fields unrecovered; 13 extra `spawn_*` ids are Horizon extensions. |
| `reference/spec/goal-taxonomy.json` (`entity_goal_lists` 125 :4, `goal_references` 734 :5, 44 classes :6, 13 intents :7) + `goal-taxonomy.md`, `goal-table.rs` | per-mob goal priorities/selectors -> `SRP_GOAL_TABLE` | `src/lib.rs:37-38,1533-1560` | **Present, complete for 125/143**; goal-table.rs has 125 rows and is text-identical to the 125 rows in `src/lib.rs:38-166` (checked). 18 ids lack goals. |
| `reference/spec/recipes.json` (11 rows) | generated recipe JSONs | `gen_content.py:185-201` | **STUB**: all 11 rows `status:"unrecovered"`, `id:null`, `ingredients:null`, `result:null` (e.g. :7). Generator emits inert `minecraft:crafting_shapeless` files (see its :303). |
| `reference/spec/loot.json` (`count` 5 :46, `config_loot_entries` 161 :47) | generated loot tables | `gen_content.py:204-212` | **STUB**: 5/5 tables `id:null, pools:null, entries:null, status:"unrecovered"`; 161 config entries are partial (`item/weight/count` known, flag meaning and pools unknown). Generator emits `"pools":[]`. |
| `reference/spec/advancements.json` (`count` 5 :70) | generated advancement JSONs | `gen_content.py:216-226` | **STUB-ish**: 5 ids known, all `status:"partial"`, `trigger.value:null`, title/description null; generator emits `"criteria":{}`. |
| `reference/spec/structures.json` (`count` 55 :1050) | staged structure records | `gen_content.py:229-233` | **Partial**: 55 ids + `source_path` + NBT `bytes` known; `size/entities/palette/target_*` unrecovered; staged only. |
| `reference/spec/portability-matrix.json` (`statuses` :4, `fields` :9) | feasibility classification (supported/partial/engine-blocked) | design reference; `reference/parity/p3_rules.md:3` | **Present, complete as a matrix**; it is an engineering classification, not SRP data. |
| `reference/registry/entity-ids.txt` (143), `block-ids.txt` (386), `item-ids.txt` (285), `biome-ids.txt` (8), `sound-events.txt` (432), `counts.tsv` (20 lines) | id authority and count reconciliation | `gen_projectile_types.py:45`, `gen_biome_sound_parity.py:187,287-288`, `REWRITE.md:12,31` | **Present, complete as id lists**; note `counts.tsv` says biome_ids 7 while `biome-ids.txt` has 8 (REWRITE uses 8). |
| `reference/registry/lang-*-value-map.txt`, `advancement-*-ids.txt`, config/recipe/loot class lists | mapping evidence, lang staging | `reference/parity/mapping.md:25-55`, `recover_attributes.py:166` (uses `lang-all-keys.txt`, **not durable**) | **Partial**: value maps present; `lang-all-keys.txt` (2486 keys) and `assets/sounds.json` / `asset-files.txt` exist only in volatile `/tmp/srp-ref/`. |

Note: `gen_content.py:4,21` still hard-codes `/tmp/srp-ref/spec`; `recover_attributes.py:17,49,73-75` and `gen_biome_sound_parity.py:18,26-27` need volatile decompiled Java/assets. Regeneration on a clean checkout is therefore **not yet self-contained**, even though `verify_parity.py` is durable.

## 1. Exact parity contract (what "1:1" means here)

**One sentence:** every recovered SRP 1.10.9 id and fact (143 entities, 386 blocks, 285 items, 8 biomes, 432 sound events, 11 recipes, 5 loot tables, 5 advancements, 55 structures, 2486 lang keys, 1326 textures, 667+711 models, 930 ogg) must exist under `srp_core:` with documented `srparasites:` equivalence, per-type goal lists and attributes must match the recovered facts, all assets must be converted into live 26.3 resource paths with no fabricated placeholders, and every category must pass the static + smoke gates (`REWRITE.md:18-25`, `reference/srp-ref-report.md:39-52`, `reference/registry/counts.tsv`).

Concrete lists/keys encoded in the scripts:

- `tools/verify_parity.py:76-83` — six counted categories, each file stem an id, no duplicates, JSON must parse: `blocks`=386, `items_nospawn_spec`=285 (exclude `spawn_*`), `recipes`=11, `loot_reference_tables`=5, `advancements`=5, `structures_staged`=55. `:109-124` additionally asserts total = non-spawn + spawn and global id uniqueness; `:140-160` requires `SRP_DECLARED` == `reference/spec/declared-rows.rs` in exact order, 143 ids, no invented/missing/duplicate ids.
- `tools/verify_parity.py:128-137` — every literal `srp_core:<id>` in `src/lib.rs` must resolve to a generated block/item id or a declared entity id.
- `tools/verify_parity.py:163-218` — staging isolation: no staged JSON under `data/horizon`, `/recipe`, `/advancement`, `/loot_table`; `staging/legacy` non-empty; exactly 8 staged biomes; 55 staged structures; exactly 432 keys in `assets/srp_core/sounds.json`; staged `.ogg` forbidden; live ogg set must equal the 784 `present:true` rows of `reference/parity/sound-inventory.json`.
- `tools/verify_parity.py:221-239` — `native-mods.json` must contain `srp_core` and `zombie_hard` with matching SHA-256; `:242-257` requires installed `libhorizon_mod_host.dylib` to hash-match the fresh build at `/Users/guish/horizon-local/horizon-dd67b76/target/x86_64-apple-darwin/release/libhorizon_mod_host.dylib`.
- `tools/asset_manifest.py:329-340` — row key is `(kind, path)`; mandatory repo-authored rows `assets/srp_core/lang/en_us.json` (kind `lang`) and `assets/srp_core/sounds.json` (kind `sound_event_registry`). `:345-376` — one `blockstate` row per block id (`assets/srp_core/blockstates/<id>.json`), one `model` row per item id (`models/item/<id>.json`), recursive parent/model/texture closure via `walk_model` (`:154-213`), fallback `textures/item/<id>.png`, one `sound` row per ogg ref (`assets/<ns>/sounds/<name>.ogg`).
- `tools/asset_manifest.py:551-560` — reconcile booleans: blocks 386, items 298, sound events 432, sound ogg refs 817, all required blockstate/model/texture rows present, extraction consistency. `:611-614` fails on any false. `:590-609` crosschecks sound rows against `sound-inventory.json` unique_ogg and path set. `:563-569` fixes `schema:3`, `distribution_scope:"local-only"`, row list.
- `tools/asset_manifest.py:90,101,140-152,231-270,390-405` — model/texture id normalisation, jar provenance attach, and required rows for missing texture refs from `conversion-report.json`; `:506-518` annotates rows with `parity_gap_classification` from `landing-gaps.json`.
- `tools/verify_resourcepack.py:219-224,226-249` — every generated block id needs a live blockstate, every item id a live item model; pass requires `errors==0` and byte-identical `resourcepack-validation.json` (`:254-275`). `tools/verify_live_assets.py:94-117` requires zero missing blockstates/item models and zero unresolved `srp_core:` model/texture refs.
- `tools/verify_smoke.sh:151-165` — server smoke passes on `decl=143/143`, `Done (`, no panic/unknown/refusing markers, source assertion 143.
- Attribute contract: `reference/spec/entities.json:22+` exposes `health, armor, movement_speed, attack_damage, knockback_resistance, follow_range, size`; `reference/spec/portability-matrix.json:9+` maps them to `minecraft:max_health`, `minecraft:attack_damage`, `minecraft:movement_speed`, attribute modifiers etc. Current registration declares only 3: `src/lib.rs:1595-1603`.
- Id equivalence rules: namespace `srparasites:` -> `srp_core:`, tier-prefix and stage aliases documented in `reference/parity/mapping.md:5-19,25-55`; no invented ids (`REWRITE.md:20`).

## 2. Landed vs missing (disk cross-check)

Evidenced as landed:
- **P0 reference freeze DONE**, **P6 harness PASS** (`REWRITE.md:29-31,62-66`): `verify_parity.py` 6/6 PASS including `host_dylib`; `verify_smoke.sh` PASS, `decl=143/143` (`REWRITE.md:65`, `reference/parity/LANDING.md:12-14`).
- **Registry presence**: 143/143 declared ids in exact reference order; 386/386 blocks, 285/285 spec items (+13 `spawn_*`), 11/11 recipes, 5/5 reference loot (+47 entity loot = 52), 5/5 advancements, 55/55 structures, 8/8 staged biomes, 432/432 sound events (`REWRITE.md:33-37`, `reference/parity/counts.json`, `gap_by_category.json`). Attribute values checked here: all 393 recovered health/attack_damage/movement_speed slots match `SRP_DECLARED` exactly (0 mismatches); goal table 125/125 rows text-identical.
- **P4 assets landed locally**: manifest schema3, 2828 rows = 407 blockstate / 935 model / 667 texture / 817 sound / 1 + 1 repo-authored; live 2684 files = 405 blockstate / 906 model / 587 png / 784 ogg; 1898 staged-converted, 1802 staged-extracted, 2684 rows with live; `verify_resourcepack.py --check` PASS errors 0 / known_unreachable 42 (`REWRITE.md:50-55`, `reference/parity/assets-manifest.json` summary, `reference/parity/resourcepack-validation.json` totals, `LANDING.md:5-14`).
- **Behavior partial**: 125 goal lists wired, 18 typed exceptions (10 projectile / 7 needs-decomp / 1 ambiguous), 13/13 intents wired with `target` a read-only shim and `breed` self-love only (`REWRITE.md:39-44`; `src/lib.rs:1090-1102,1268-1509,1533-1560`). P3 systems exist with traces but numeric rules are exceptions (`REWRITE.md:46-48`, `p3_rules.md`).

Missing / open:
- **Spec stubs**: recipes/loot/advancements/structures are count-and-id skeletons (section 0); generated JSONs are inert, so "11/11 present" is id coverage, not behavior.
- **Attributes**: 4 recovered slots (armor, knockback_resistance, follow_range, size) are not registered; only 3 health/damage/speed are (`src/lib.rs:1595-1603` vs `entities.json:22+`); 12 entities have no recovered living attributes (`REWRITE.md:34`).
- **AI**: 7 mobs need decompilation + 1 ambiguous decision; custom projectile flight/hit/cloud/explosion behavior, writable target selector and breed partner spawn are unavailable (`REWRITE.md:40-44,58-59`).
- **World systems**: numeric phase/COTH/node/spread rules are unverified exceptions, beckon stage V unrecovered (`p3_rules.md`, `REWRITE.md:46-48`).
- **Assets**: 111 BMT rows missing (2 blockstate, 29 model, 80 texture), of which 18 ids are real reference gaps and 13 are `spawn_*` extensions; 33 unextractable ogg; 8 unreachable texture refs; 2327 of 2486 lang keys absent (`assets-manifest.json` summary, `landing-gaps.json`, `LANDING.md:16-27`, `DASHBOARD.md`). Client rendering/audio unverified (`LANDING.md:29-31`).
- **Engine surface**: biomes/structures staged-not-loadable; no GUIs/boss bars/dimension data kind (`REWRITE.md:57-60`, `srp-ref-report.md:62-65`).
- **Reproducibility/licensing**: generators still read volatile `/tmp`; 2826/2828 manifest rows are license `unverified` and `distribution_scope=local-only` (`ASSETS-LICENSE.md:5-18`).

## 3. Phased implementation plan (dependency order)

### Phase A — Freeze durable inputs (before any regeneration)
- Files: `horizon-native-mods/srp_core/tools/gen_content.py:4,21`, `gen_biome_sound_parity.py:18-27,43-51`, `gen_projectile_types.py:14-16,36-45`, `tools/recover_attributes.py:17-21,40-49,73-75,166`, `tools/extract_assets.py:19`, `horizon-native-mods/srp_core/tools/convert_assets.py:21-29`. Add durable fallbacks for `spec/`, `registry/`, `lang-all-keys.txt`, `assets/sounds.json`, `asset-files.txt`, decompiled Java or recorded extracts; keep jar paths optional.
- Acceptance: `python3 tools/verify_parity.py --json`, `bash tools/verify_assets.sh` from a checkout with `/tmp/srp-ref` removed (simulate by pointing source at an empty dir).
- Risk: changed regeneration could rewrite generated JSON byte-for-byte differently; mitigate with `--check` determinism first.

### Phase B — Data/spec completeness and registration
- Files: `reference/spec/{recipes,loot,advancements,structures}.json`, `gen_content.py:185-233`, `src/lib.rs:1595-1603`, `reference/parity/p3_rules.md`, `reference/parity/counts.json`, `DASHBOARD.md`. Recover real recipe ingredients/results, loot pools/entries, advancement criteria and structure palettes from the volatile decompiled jar while it exists, or record per-row typed exceptions; add armor/knockback_resistance/follow_range/size to `declare_entity_attributes` where the 26.3 attribute registry accepts them.
- Acceptance: `python3 tools/verify_parity.py --json` (6/6 still green) + a new spec-backed check that asserts non-null recovered fields, not just counts; `bash tools/verify_smoke.sh /tmp/srp-phase-b.log`.
- Risk: engine rejects unknown attribute names (`portability-matrix.json:9+` marks follow_range/knockback partial) -> signed exception, not silent drop.

### Phase C — Assets/manifest gap closure and promotion
- Files: `tools/asset_manifest.py`, `reference/parity/assets-manifest.json`, `landing-gaps.json`, `audio-unreachable.json`, live `assets/srp_core/`, `tools/promote_assets.py`, `horizon-native-mods/srp_core/tools/convert_assets.py`. Close the 18 real reference ids (list in appendix), decide the 13 `spawn_*` extensions, resolve/author 33 ogg and 8 texture refs, and move the 2327 lang keys from staged union to live lang if policy permits.
- Acceptance: `python3 tools/asset_manifest.py --check` (reconcile all true), `python3 tools/promote_assets.py --check`, `python3 tools/verify_live_assets.py`, `python3 tools/verify_resourcepack.py --check` (errors 0, known_unreachable should drop to 0), `bash tools/verify_assets.sh`.
- Risk: license clearance is a blocker for distribution, not for local promotion; authoring new assets is not 1:1 and must be labelled extension.

### Phase D — Behavior/engine implementation
- Files: `src/lib.rs:38-166,197-218,1090-1102,1268-1560,1563-2110`, `reference/spec/goal-taxonomy.json`, `reference/parity/p3_rules.md`, `native-mods.json` after rebuild. Decompile the 7 + 1 unrecovered goals; implement projectile flight/hit/explosion/cloud behavior and writable target selection only if host API gains it; convert verified numeric P3 rules; add boss bars/GUI bridges via native mixins or signed exceptions.
- Acceptance: `bash tools/verify_smoke.sh /tmp/srp-phase-d.log` with `decl=143/143` and per-type goal/behavior traces; `python3 tools/verify_parity.py --json`; compare traces against `p3_rules.md`.
- Risk: 1.12.2 bytecode behavior has no data equivalent; several surfaces are engine-blocked (`srp-ref-report.md:62-65`).

### Phase E — Live verification and parity record
- Files: `reference/parity/{parity.md,counts.json,DASHBOARD.md,mapping.md,README.md}`, `REWRITE.md`, `native-mods.json`. Refresh counts after C/D, add client-render screenshots/audio capture, re-run hash checks, update statuses from PARTIAL to LANDED only with evidence.
- Acceptance: full verification matrix (below) green; no `PARTIAL` phase left without a signed exception.
- Risk: dashboard formula currently weights models 0.00 and treats staged ids as present, so its 75.5% overstates shipped parity (`DASHBOARD.md`).

## 4. Verification matrix

| Check | Command | Static / server | Pass criteria | Current evidence |
|---|---|---|---|---|
| Registry/count parity | `cd player-game/native/horizon-srp && python3 tools/verify_parity.py --json` | Static | `ok:true, failed:0`, 6 checks; counts 143/386/298/11/5/432 | PASS 6/6 (`REWRITE.md:65`) |
| Manifest determinism | `python3 tools/asset_manifest.py --check` | Static | byte-identical file; 8 `reconcile` booleans true; sound crosscheck path/count match | PASS (`LANDING.md:11`) |
| Resource pack | `python3 tools/verify_resourcepack.py --check` | Static | `errors=0`; blockstate/model coverage complete; deterministic report | PASS, 405/906/587 files, 42 known_unreachable |
| Live asset refs | `python3 tools/verify_live_assets.py` | Static | `ok:true`, zero missing blockstates/item models/unresolved refs | Used in asset gate (`REWRITE.md:52`) |
| Asset bundle | `bash tools/verify_assets.sh` | Static | prints `ASSETS CHECK PASS` | PASS (`LANDING.md:12`) |
| Audio inventory | `python3 horizon-native-mods/srp_core/tools/convert_assets.py --check` | Static | deterministic `sound-inventory.json` | PASS (`LANDING.md:13`) |
| Promotion | `python3 tools/promote_assets.py --check` | Static | idempotent byte-equal live files | PASS (`LANDING.md:14`) |
| Build + deploy + load | `bash tools/verify_smoke.sh /tmp/srp-smoke.log` | **Requires dedicated server** and current `horizon-dd67b76` tree | exit 0, `SMOKE PASS`, `decl=143/143`, `Done (`, no panic/unknown/refusing markers | PASS (`LANDING.md:14`) |
| Client rendering/audio | manual client launch with mod + pack | **Requires running client** | no missing-texture/pink blocks, models bind to reference ids, sounds play | NOT VERIFIED (`LANDING.md:29`) |
| Behavior traces | inspect smoke log for `phase_transition/node_root/node_pressure/node_scent/beckon_spawn/coth_pulse/spread_pulse` and 18 `unrecovered_goal` lines | **Requires server** | all traces present; exception kinds match `SRP_UNRECOVERED` | traces present (`REWRITE.md:47,65`) |

## 5. Blockers and assumptions

- **B1 (evidenced):** authoritative target is Forge 1.12.2 / SRP 1.10.9; no 1.20.x/1.21.x SRP exists, so "modern line parity" is undefined (`srp-ref-report.md:13`, `REWRITE.md:7`).
- **B2 (evidenced):** 2,728 Java classes hold behavior; no JSON registry/recipes/loot/advancements; data-only port cannot be 1:1 (`srp-ref-report.md:69`, spec stubs in section 0).
- **B3 (evidenced):** AI goals native-only; GUIs/boss bars have no 1:1 mod-facing API; custom projectile logic unsupported (`srp-ref-report.md:60-65`).
- **B4 (evidenced):** 2826/2828 asset rows license `unverified`, scope `local-only`; redistribution needs author clearance (`ASSETS-LICENSE.md:5-18`, `srp-ref-report.md:34-37`).
- **B5 (evidenced):** `/tmp/srp-ref` is volatile but still present today; several generators require it, so clean-checkout regeneration is not yet reproducible (section 0).
- **[INFERENCE]** Full 1:1 is unattainable without engine changes for GUIs, mob-bound boss bars, writable target selectors and arbitrary projectile flight; the defensible target is "all recovered facts landed + signed exceptions".
- **[INFERENCE]** The 75.5% dashboard score is an upper bound: models weight 0.00, staged-only biomes/structures/sounds count as present, and inert recipe/loot stubs count as 11/11 and 5/5 (`DASHBOARD.md`). A stricter "live + functional" score would be materially lower.
- **[INFERENCE]** Phase A should be done first even though assets are already promoted, because regenerating from volatile inputs could silently diverge from the committed manifest.
- **[INFERENCE]** The 12 non-living/no-`java_class` entities using vanilla template defaults are acceptable only if documented as reference-equivalent; they are not recovered 1:1 values (`REWRITE.md:34`).

## Appendix — exact reference-existing asset gaps (`reference/parity/landing-gaps.json`)

`reference_exists_missing_assets` (18): `parasiterubble_boneslabdouble`, `parasiterubble_boneslabhalf` (blockstates); `ada_burrower_drop`, `bow_core`, `bow_grip`, `bow_lowerlimb`, `bow_string`, `bow_upperlimb`, `itemmobspawner_flam`, `itemmobspawner_worker`, `relay_report`, `scan_report`, `scythe_back`, `scythe_blade`, `scythe_core`, `scythe_handle`, `scythe_head`, `vector_report` (item models). Each has empty `jar_asset_paths_by_name` and `jar_texture_paths_by_name` but lang/spec evidence, so none can be copied from the jar.

`generated_extension` (13, not parity gaps): `spawn_biomass`, `spawn_bomb`, `spawn_cloudtoxic`, `spawn_gore`, `spawn_meteor`, `spawn_orbboom`, `spawn_orbscary`, `spawn_orbvoid`, `spawn_remain`, `spawn_scent`, `spawn_tendril`, `spawn_wave`, `spawn_waveshock`.

# RECON — SRP "skin mod" 1:1 full landing (2026-12-05)

Read-only reconnaissance. No code, data, or build artifacts were modified. Build/smoke status is
deliberately excluded (another workstream owns it); this report covers reference spec, asset
pipeline, and gaps. All paths are relative to `/Users/guish/horizon-local` unless absolute.

## 1. Target, reference, and definition of 1:1

- "SR皮模组" is read as **Scape and Run: Parasites (SRP)**, modid `srparasites`; the canonical
  workstream document is `player-game/native/horizon-srp/REWRITE.md` ("SRP 1:1 rewrite plan").
  [INFERENCE] The Chinese label is a colloquial shortening; the repo has no file literally named
  "SR皮模组".
- Authoritative reference: `/tmp/srp-ref/SRParasites-1.10.9.jar` (Forge 1.12.2, SHA-256
  `91051446401d0a7f346f53fc5f3f07658d4b8b36d22f19f4dfefae511a52f37b`), Modrinth `MJX7HTHx` /
  `GqXT1zbV`; there is no official 1.20.x/1.21.x SRP release (`reference/srp-ref-report.md` §1;
  `REWRITE.md:7-8`). The jar still exists locally (116,798,138 B).
- Durable reference copy: `player-game/native/horizon-srp/reference/` (`README.md:3-13`):
  - `reference/spec/` (11 files): `blocks.json`, `items.json`, `entities.json`, `recipes.json`,
    `loot.json`, `advancements.json`, `structures.json`, `portability-matrix.json`,
    `goal-taxonomy.json`, `goal-taxonomy.md`, `goal-table.rs`, plus `declared-rows.rs`.
  - `reference/registry/` (22 files): `entity-ids.txt` (143), `block-ids.txt` (386),
    `item-ids.txt` (285), `biome-ids.txt`, `sound-events.txt` (432), `counts.tsv`, lang maps,
    bytecode-confirmed id lists. `reference/registry/counts.tsv` also records 2728 classes,
    700 entity classes, 930 ogg, 1326 textures, 55 structure NBT, 2486 lang keys.
  - `reference/parity/` (28 files): `parity.md` (15/16-section matrix), `mapping.md`,
    `gap_by_category.{json,md}`, `current_*.csv`, `counts.json`, asset reports (see §2),
    `p3_rules.md`, `LANDING.md`, `DASHBOARD.md`, `ASSETS-LICENSE.md`, `README.md`.
- "1:1 full landing" is defined in `REWRITE.md:18-25` with six criteria: (1) all reference ids
  present for entities/blocks/items/biomes/sounds/recipes/loot/advancements/structures, allowing
  only documented `srparasites:` → `srp_core:` equivalences (`reference/parity/mapping.md`);
  (2) each entity's AI goal list matches the recovered list; (3) COTH/nodes/beckon/evolution/
  assimilation/root-spread rules reproduced and traceable; (4) 26.3-formatted assets with no
  placeholders; (5) parity matrix filled and smoke/behavior traces retained; (6) license caveat
  acknowledged. Phases P0-P6 and their gates are `REWRITE.md:27-66`.
- Concrete symbol/path surface: `horizon-native-mods/srp_core/src/lib.rs` (`SRP_DECLARED` at
  `:438` = 143 ids; `SRP_GOAL_TABLE` `:38`; `SRP_GOAL_PARAMS` `:167`;
  `SRP_RANGED_PROJECTILES` `:219`; `SRP_UNRECOVERED` `:197-215`; 13 goal structs `:1268-1500`;
  `EntityPart::register_goals` `:1533-1539`; `Hooks` `:1564+`), generated data under
  `srp_core/data/srp_core/{horizon/block,horizon/item,recipe,loot_table,advancement,staging}`,
  live assets under `srp_core/assets/srp_core/`, deployment via
  `native-mods.json:4-9` (libmod_srp_core.dylib, `d8d05688…b938ca`).

## 2. Exact current state

### Phase status (from `REWRITE.md:29-66`)
| phase | status | evidence |
|---|---|---|
| P0 reference freeze | DONE | jar hash + frozen spec/registry (`reference/README.md`) |
| P1 registry parity | PARTIAL | 143/143 entities, 386/386 blocks, 285/285 spec items (+13 `spawn_*`), 11/11 recipes, 5/5 reference loot, 5/5 advancements, 55 staged structures, 8 staged biomes, 432 sound events |
| P2 behavior parity | PARTIAL | 125/143 goal lists recovered; 18 typed exceptions; 13/13 intents wired (some shims) |
| P3 world systems | PARTIAL | legacy rules kept with exceptions + interval traces (`reference/parity/p3_rules.md`) |
| P4 assets/models | LANDED, local-only, unverified | 2684 live asset files; promotion `local-only` |
| P5 engine extensions | PARTIAL | attack_target/living_hurt/break_block_status/climb/mob-in-love + 13 projectile entity types; no biome/dimension/sound_event data kinds, boss bars, GUIs or custom projectile flight |
| P6 verification harness | PASS | `tools/verify_parity.py`, `tools/verify_smoke.sh` (`REWRITE.md:62-66`) |

### Tools and their outputs (all under `player-game/native/horizon-srp/`)
| tool | produces / currently produced |
|---|---|
| `horizon-native-mods/srp_core/tools/gen_content.py` | generated `data/srp_core/**` JSON from `/tmp/srp-ref/spec/*.json`; byte-deterministic (`gen_content.py:4`) |
| `tools/recover_attributes.py` | spec-only update of `reference/spec/entities.json`, `declared-rows.rs`, staged `staging/lang/en_us.reference.json` (`:6-13`) |
| `tools/asset_manifest.py` | `reference/parity/assets-manifest.json`, schema 3, **2828 rows**: blockstate 407, model 935, texture 667, sound 817, sound_event_registry 1, lang 1; 2826 `unverified` + 2 `repo-authored` (`:7`, manifest `summary`) |
| `tools/extract_assets.py` | `staging/assets-extracted/` + `extraction-report.json`: selected 1968, extracted 1743, shared-source 119, absent-no-source 106, ambiguous 0 (report `summary`) |
| `tools/convert_model_assets.py` | `staging/assets-converted/assets/srp_core/` + `conversion-report.json`: inputs 1802, converted 1896, derived variants 119, invalid 0, missing texture refs 8 (report `totals`) |
| `tools/promote_assets.py` | live `assets/srp_core/{blockstates,models,textures}` + `promotion-report.json`: promoted **1898** (405 blockstate / 906 model / 587 texture), local-only, unverified license (`:4-8`, report `totals`) |
| `horizon-native-mods/srp_core/tools/convert_assets.py` | sound inventory/promotion: `sound-inventory.json` (432 events; 811 unique ogg; 784 present in jar; 784 live, 0 staged), `audio-unreachable.json` (27 unreachable: 26 absent + 1 ambiguous), `audio-promotion-report.json` (promoted 784, missing 27); `--apply` extracted jar oggs (`:26-28`, `:523-551`) |
| `horizon-native-mods/srp_core/tools/gen_biome_sound_parity.py` | 8 staged biome JSONs under `staging/biome/` (`:23`, `:186-194`) |
| `horizon-native-mods/srp_core/tools/gen_projectile_types.py` | 13 projectile entity types (+13 throw items) referenced by `src/lib.rs:219-244` |
| `horizon-native-mods/srp_core/tools/validate_asset_samples.py`, `tools/verify_live_assets.py` | sample validation; live-asset unresolved report `promotion-unresolved.json` |
| `tools/verify_resourcepack.py` | `resourcepack-validation.json`: errors 0, known_unreachable 42 (34 sound refs from 33 paths + 8 texture refs), lang_ok true, 784 live ogg |
| `tools/verify_assets.sh` | orchestrates `asset_manifest --check`, `convert_assets --check`, `verify_resourcepack --check` (`:1-25`) |
| `tools/verify_parity.py` | 6 checks: `generated_data`, `source_literals`, `entity_declarations`, `staging_paths`, `installed_mods`, `host_dylib` (`:260-278`); PASS 6/6 per `REWRITE.md:64` |
| `tools/verify_smoke.sh` | dedicated server smoke; criterion `decl=143/143`, no panic/unknown/refusing (`REWRITE.md:63-65`) |

### Live counts (disk truth; `reference/parity/landing-gaps.json`, `REWRITE.md:33-55`)
- 143/143 entities declared; 131/143 with recovered attributes; 143/143 goal ids either in
  `SRP_GOAL_TABLE` or `SRP_UNRECOVERED`.
- 386 blocks, 298 items (285 spec + 13 `spawn_*`), 11 recipes, 52 loot tables (5 reference + 47
  entity), 5 advancements, 55 staged structures, 8 staged biomes.
- Live resources: 2684 files = 405 blockstates + 906 models + 587 PNG textures + 784 ogg + 2
  repo-authored (`lang/en_us.json`, `sounds.json`); 432 registered sound events
  (`reference/parity/LANDING.md`).
- Assets manifest BMT: satisfied 1898, missing 111 (`ASSETS-LICENSE.md`). `landing-gaps.json`
  totals 31: 18 `reference_exists_missing_assets` (2 blockstates + 16 item models) and 13
  `generated_extension` (`spawn_*` items, not reference gaps).

## 3. Ordered gap list (file-level, with evidence)

1. **Recover the 7 + 1 unrecovered AI cases.** `src/lib.rs:198-215` records 18 typed exceptions
   (10 projectile/no-goals, 7 mob/reference-only-needs-decomp, 1 ambiguous `tendril`); the
   invariant is asserted at `src/lib.rs:2360-2385`. Decompile the corresponding Java classes from
   `/tmp/srp-ref/SRParasites-1.10.9.jar`, extend `reference/spec/goal-table.rs` /
   `goal-taxonomy.json`, add entries to `src/lib.rs:38` and remove them from `SRP_UNRECOVERED`.
   No durable rule table exists in `reference/` for these (`p3_rules.md` §Evidence base).
2. **Custom projectile flight/hit/explosion/cloud behavior.** All ranged attacks launch
   `minecraft:snowball` stacks via `host.spawn_projectile_from_rotation` (`src/lib.rs:1215-1236`);
   no SRP-specific flight/hit logic exists. Engine has no first-class API
   (`reference/srp-ref-report.md` §6, `reference/spec/portability-matrix.json` field
   `attacks.projectile_classes` = `partial`).
3. **Finish shimmed intents.** `target` is read-only via `attack_target()` (`src/lib.rs:1142-1146`);
   `breed` is self-love state only (`src/lib.rs:1250-1266`, `:1730-1747`); `climb` uses
   `is_climbing/climb` with 0 goal-table rows and `dig` uses `break_block_status`
   (`src/lib.rs:1246-1249`, `:1468-1487`). Each needs an accepted API path or signed exception
   (`REWRITE.md:41-44`, `:57-60`).
4. **Replace unverified world-system numbers with reference rules or signed exceptions.**
   Phase thresholds `src/lib.rs:342-364`, node ring/timers `:844-960`, COTH pulse `:1695-1758`,
   spread `:942-987`, death reinforcement `:1985-2054` are marked EXCEPTION in
   `reference/parity/p3_rules.md`. Beckon Stage V (`beckon_sv`) is reference-only and never
   spawned (mapping.md:41-44; `src/lib.rs:200`).
5. **Close loader-path gaps:** biomes (8 staged, biome JSON not a loader data kind), structures
   (55 staged, NBT not converted), sounds (432 events registered; ogg now promoted live but
   `sound_event` is not a data kind), spawn rules (65 absent in `DASHBOARD.md`) and dimensions.
   Staging isolation is enforced by `tools/verify_parity.py:check_staging`.
6. **Fill content stubs.** `horizon-native-mods/srp_core/REWRITE-GAPS.md`: recipes have
   ingredients/kind/result unrecovered (11), loot pools unrecovered (5) and 161 config loot
   entries not emitted, advancement titles/descriptions/triggers unrecovered (5), structures need
   NBT conversion (55). Enabling these requires new recovered facts, not just file creation.
7. **Close remaining asset gaps.** 18 missing reference assets and 13 generated extensions
   (`reference/parity/landing-gaps.json`), 27 unreachable ogg (26 absent + 1 ambiguous,
   `audio-unreachable.json`), 8 unresolved promotion refs (`promotion-unresolved.json`), 8
   known-unreachable texture refs (`resourcepack-validation.json`), 8 missing model/texture
   joins (`conversion-report.json:missing_texture_refs`). No placeholders were fabricated.
8. **Language coverage:** 159 keys live vs 2486 reference keys (`DASHBOARD.md`); the staged union
   is `staging/lang/en_us.reference.json` from `tools/recover_attributes.py` and is not live.
9. **GUI/boss-bar surface:** custom screens/widgets are `engine-blocked` and per-entity boss bars
   are only approximated (`portability-matrix.json`, `srp-ref-report.md` §6-7); no mod-facing
   implementation path exists in `srp_core/src/lib.rs`.
10. **License clearance before distribution:** `reference/parity/ASSETS-LICENSE.md` evidence log
    is empty; 2826 rows `unverified`, scope `local-only`. Clearance evidence must be recorded per
    row before packaging; staging must be excluded from shipped artifacts.
11. **Reconcile stale status docs (no code change):** `reference/parity/DASHBOARD.md` and
    `counts.json` still say 0 live ogg / 20 converted asset files / 159 lang keys;
    `srp_core/ASSET-CONVERSION.md` still says "No file is copied or converted yet" and calls
    `tools/convert_assets.py` a skeleton; `REWRITE.md:16` cites an old dylib SHA
    (`402528…`) while `native-mods.json:5` and `LANDING.md` have `d8d056…`;
    `REWRITE.md:52` says 818 required ogg paths while `sound-inventory.json` has 811 unique
    ogg. Current disk truth is in §2.
12. **Verification harness portability:** `tools/verify_parity.py:22` hard-codes
    `/Users/guish/horizon-local/horizon-dd67b76/target/.../libhorizon_mod_host.dylib` for
    `host_dylib`; a clean checkout elsewhere cannot pass that check unchanged
    (`REWRITE.md:66` gate requires clean-checkout pass).

## 4. How to verify parity

Run from `player-game/native/horizon-srp/`:

```sh
python3 tools/verify_parity.py --json          # expect ok=true, failed=0, 6/6 checks
python3 tools/verify_resourcepack.py --check   # expect errors=0, known_unreachable=42 (documented)
bash tools/verify_assets.sh                    # expect ASSETS CHECK PASS
python3 tools/extract_assets.py --check       # deterministic report
python3 tools/convert_model_assets.py --check # deterministic, invalid=0
python3 tools/asset_manifest.py --check       # deterministic manifest
python3 tools/promote_assets.py --check       # byte-identical live promotion
python3 horizon-native-mods/srp_core/tools/convert_assets.py --check
```

Acceptance criteria (`REWRITE.md:31,37,44,50,55,60,66`; `tools/verify_parity.py`):
- generated JSON parses, ids unique, counts equal `reference/spec/*.json`;
- every `srp_core:` literal in `src/lib.rs` resolves to a generated id or `SRP_DECLARED`;
- `SRP_DECLARED` id list/order equals `reference/spec/declared-rows.rs` (143);
- staged JSON stays outside loader paths; staging/legacy present; 8 biomes and 55 structures
  staged; 432 sound events; live ogg set equals promoted `sound-inventory.json` set (784);
- installed mod hashes match `native-mods.json`; host dylib hash matches the fresh build;
- server smoke prints `decl=143/143`, 18 per-id unrecovered lines, phase traces, no
  panic/unknown/refusing (build/exit details belong to the other workstream);
- full 1:1 additionally needs the §3 gaps closed — current 6/6 parity PASS is a **harness**
  PASS, not behavioral parity.

## 5. Blockers

- **Version chasm:** authoritative SRP is Forge 1.12.2 / MC 1.12.2; target is Horizon 26.3 with
  incompatible registries, NBT, attributes, recipes (`srp-ref-report.md` §7.1). No modern SRP
  line exists.
- **Behavior in bytecode:** 2728 classes, no JSON registry/recipes/loot/advancements
  (`reference/registry/counts.tsv`, report §7.2). Durable `reference/` intentionally excludes
  decompiled classes and extracted assets (`reference/README.md:11`); re-deriving needs the
  volatile jar, which currently exists but is not durable.
- **Engine API limits:** AI goals are native-only, wasm has no `entity_part`; GUIs/widgets and
  mob-bound boss bars have no 1:1 mod-facing surface; custom projectile flight and biome/
  dimension/sound_event data kinds missing (`portability-matrix.json`, report §6-7).
- **Licensing:** Modrinth `LicenseRef-All-Rights-Reserved` conflicts with jar-bundled MIT notice;
  930 sounds credited to zapsplat.com; 1326 textures/models have no explicit redistribution
  grant (report §4). Converted assets are local-only, unverified; packaging is blocked until
  per-row `cleared` evidence exists in `ASSETS-LICENSE.md`.
- **Verification scope:** headless server smoke proves load/declare only; client rendering and
  in-game audio are unverified (`reference/parity/LANDING.md` §Limits).

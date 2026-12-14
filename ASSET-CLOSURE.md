# ASSET-CLOSURE.md — SRP 1.10.9 asset/data closure (2026-12-06, final)

Workstream: ASSET/DATA closure for `player-game/native/horizon-srp`. Reference is the
unmodified Modrinth jar `/tmp/srp-ref/SRParasites-1.10.9.jar`, sha256
`91051446401d0a7f346f53fc5f3f07658d4b8b36d22f19f4dfefae511a52f37b`.
Final rerun did start the smoke server and offscreen client after the asset workstream landed; see `FINAL-CLOSURE.md`.

## License note (retained)

Modrinth metadata is `LicenseRef-All-Rights-Reserved` while the jar bundles an MIT notice;
930 oggs are credited to zapsplat.com in `mcmod.info`. Every derived asset below is a
byte-faithful copy, a deterministic reference-data derivation, or a class-determined
vanilla-item reference for **local use only**, `license_status: unverified`,
`distribution_scope: local-only`. No art was invented; nothing is cleared for redistribution.

## 1. Final before/after counts

| Signal | Before this workstream | After | Evidence |
|---|---:|---:|---|
| required missing BMT rows | 68 (2 blockstate / 29 model / 37 texture) | **8 (0 / 0 / 8)** | `assets-manifest.json:summary.rows_missing_required_by_kind` |
| missing item models (`verify_live_assets.py`) | 29 | **0** | `missing_item_models`; 15 stale excluded, 13 derived to vanilla snowball |
| reference-stale lang ids excluded | 0 | **15** | `reference-stale-lang-ids.json`; 30 manifest rows marked non-required |
| unresolved texture refs | 8 | 8 | `promotion-unresolved.json` |
| missing ogg / known_unreachable | 27 / 46 | **26 / 41** | audio reports |
| live ogg / ogg refs present | 784 / 1371 | **785 / 1376** | `sound-inventory.json`, `resourcepack-validation.json` |
| live blockstates / models | 405 / 916 | **409 / 931 resourcepack models (933 live models)** | `resourcepack-validation.json`, `promotion-report.json`, `verify_live_assets.py` |
| declared blocks | 386 | **387** | `reference/spec/blocks.json`, `verify_parity.py` |
| client block states | 41244 | **41284** | offscreen client log after state-registration fix |
| structure cells written / refused | 11857 / 173 | **12030 / 0** | NBT palette audit + generator |
| derivations in source map | 0 | 2 shared-variant blockstates + 14 vanilla-ref models + 14 superseded texture refs + 3 exact deadblood rows | `asset-source-map.json` |

Older docs quote 2822 manifest rows; reports at the start of this workstream already had
2851–2852 rows because later data work added manifest rows. Current `rows=2842`. The
15 reference-stale ids remain declared as gameplay items (298 total) but no longer
require models/textures; 283 item ids are in the required render set, all with models.

## 2. Gap 1 — BMT rows: exhaustive verification and derivations

### Jar exhaustiveness (commands + results)

```
shasum -a 256 /tmp/srp-ref/SRParasites-1.10.9.jar
  -> 91051446401d0a7f346f53fc5f3f07658d4b8b36d22f19f4dfefae511a52f37b
unzip -l ...jar | tail -2                       -> 7639 files
unzip -Z1 ...jar | grep -ci '\.jar$'           -> 0   (no nested jars)
unzip -Z1 ...jar | awk -F/ '/^assets\//{print $2}' | sort -u
  -> minecraft, srparasites                     (no srp / alternate namespace)
python3 -c "n=zipfile.ZipFile(JAR).namelist(); print(len(n), len({x.lower() for x in n}))"
  -> 7639 7639                                 (no case-colliding names)
META-INF = 9 manifests/services, no asset entries.
```

Every missing BMT path was checked by exact path, case-insensitive path, basename,
alnum-normalized basename, and byte-search across all jar entries including class
constant pools. CFR corpus: 1094 `.java` files / 301860 lines; `BufferedImage`,
`ImageIO`, `createImage`, `Files.write`, `generateMipmap` = 0 hits.
`TextureStitchEvent` occurs in 7 classes; `SRPTextureStitch.java:17-19` and
`SRPRegisterModels.java:572-577` only stitch PNGs that already ship. No runtime asset
writer exists; Forge stitching cannot materialize a missing PNG.

### Derived assets and exact provenance

| Live asset | Derivation | Provenance |
|---|---|---|
| `blockstates/parasiterubble_boneslabdouble.json` | `{"variants":{"":{"model":"srp_core:block/slabbone_double"}}}` | `BlockSlabRubble.java:145` `EnumType.BONE`; jar `blockstates/parasiterubbleslabdouble.json:4,13-17`; model `models/block/slabbone_double.json`; id from `lang/en_us.lang:978`. |
| `blockstates/parasiterubble_boneslabhalf.json` | `{"variants":{"":{"model":"srp_core:block/slabbone_bottom"}}}` | same class:line; jar `blockstates/parasiterubbleslabhalf.json:4,16-17`; model `models/block/slabbone_bottom.json`; `lang/en_us.lang:977`. |
| `models/item/scan_report.json` | `{"parent":"minecraft:item/generated","textures":{"layer0":"minecraft:item/paper"}}` | `TileEntityRelayController.java:254` creates the report as `new ItemStack(Items.field_151121_aF)` (vanilla paper); `:255` renames it with `item.srparasites.scan_report.name`. Engine 26.3 ships `assets/minecraft/textures/item/paper.png` and `models/item/paper.json` (verified present). |

The two blockstates collapse to the vanilla default (empty) variant because the port
blocks declare `"properties": {}`; no half/variant state was invented. The scan-report
model is structural only: vanilla paper is the stack the reference actually used.
Its former local texture row was superseded by `minecraft:item/paper` and removed from
the manifest, so both a model and a texture gap closed with one class-determined ref.

## 3. Gap 1a — all 29 missing item models, classified

Source classes: `SRPItems.java` is the complete registration list; `SRPRegisterModels.java:443-481`
maps a registered item to `ModelResourceLocation(registryName, "inventory")`;
`ClientProxy.java:338-340` (`modelReg`) does the same for `ItemMobSpawner`.
Forge's default for such a model is parent `item/generated` with layer0
`srparasites:items/<registry name>`.

| item id | source | reference registration / class evidence | would-be parent + layer0 | texture exists? | after |
|---|---|---|---|---|---|
| spawn_biomass | port-only (0 jar bytes) | none; port item template `minecraft:snowball` | none in reference; vanilla snowball exists in engine | no jar texture; vanilla `minecraft:item/snowball` exists but is not reference-defined | derived (snowball) |
| spawn_bomb | port-only | none; template `minecraft:snowball` | same | same | derived (snowball) |
| spawn_cloudtoxic | port-only | none; template `minecraft:snowball` | same | same | derived (snowball) |
| spawn_gore | port-only | none; template `minecraft:snowball` | same | same | derived (snowball) |
| spawn_meteor | port-only | none; template `minecraft:snowball` | same | same | derived (snowball) |
| spawn_orbboom | port-only | none; template `minecraft:snowball` | same | same | derived (snowball) |
| spawn_orbscary | port-only | none; template `minecraft:snowball` | same | same | derived (snowball) |
| spawn_orbvoid | port-only | none; template `minecraft:snowball` | same | same | derived (snowball) |
| spawn_remain | port-only | none; template `minecraft:snowball` | same | same | derived (snowball) |
| spawn_scent | port-only | none; template `minecraft:snowball` | same | same | derived (snowball) |
| spawn_tendril | port-only | none; template `minecraft:snowball` | same | same | derived (snowball) |
| spawn_wave | port-only | none; template `minecraft:snowball` | same | same | derived (snowball) |
| spawn_waveshock | port-only | none; template `minecraft:snowball` | same | same | derived (snowball) |
| bow_core | reference lang-only, unregistered | 33 lang files only; real bow is `weapon_bow` (`SRPItems.java:597`, `SRPRegisterModels.java:343`) with jar `models/item/weapon_bow.json` | no registration; would-be `item/generated` + `srparasites:items/bow_core` | no jar PNG; engine vanilla `minecraft:item/bow` exists via port template but is not reference-defined | excluded (reference-stale) |
| bow_grip | reference lang-only | same as bow_core | same | same | excluded (reference-stale) |
| bow_lowerlimb | reference lang-only | same as bow_core | same | same | excluded (reference-stale) |
| bow_string | reference lang-only | same as bow_core | same | same | excluded (reference-stale) |
| bow_upperlimb | reference lang-only | same as bow_core | same | same | excluded (reference-stale) |
| scythe_back | reference lang-only | 33 lang files only; real scythe `weapon_scythe` (`SRPItems.java:585`, `SRPRegisterModels.java:335`) uses jar `weapon_scythe.json` / `weapon_scythe.png` | would-be `item/generated` or `item/handheld` + `srparasites:items/scythe_back` | no jar PNG; vanilla iron_hoe exists via port template, not reference | excluded (reference-stale) |
| scythe_blade | reference lang-only | same as scythe_back | same | same | excluded (reference-stale) |
| scythe_core | reference lang-only | same as scythe_back | same | same | excluded (reference-stale) |
| scythe_handle | reference lang-only | same as scythe_back | same | same | excluded (reference-stale) |
| scythe_head | reference lang-only | same as scythe_back | same | same | excluded (reference-stale) |
| ada_burrower_drop | reference lang + loot string, unregistered | `SRPConfigMobs.java:66,71` mentions it as a loot id; no `new Item` in `SRPItems.java` | would-be `item/generated` + `srparasites:items/ada_burrower_drop` | no jar PNG; vanilla iron_nugget via port template, not reference | excluded (reference-stale) |
| itemmobspawner_flam | reference lang-only, unregistered | no `new ItemMobSpawner("flam")` in `SRPItems.java:467-584`; registered eggs use `ItemMobSpawner.registerModels():571-572` → `ClientProxy.java:338-340` | would-be `item/generated` + `srparasites:items/itemmobspawner_flam` | no jar PNG; vanilla iron_nugget via port template, not reference | excluded (reference-stale) |
| itemmobspawner_worker | reference lang-only, unregistered | same as flam | same | same | excluded (reference-stale) |
| relay_report | reference lang-only, unregistered | 7 lang files only; no class/model registration | would-be `item/generated` + `srparasites:items/relay_report` | no jar PNG; vanilla iron_nugget via port template, not reference | excluded (reference-stale) |
| scan_report | reference lang + live class stack | `TileEntityRelayController.java:254-255` vanilla paper stack | `minecraft:item/generated` + `minecraft:item/paper` | **vanilla texture exists and is class-determined** | **derived** |
| vector_report | reference lang-only, unregistered | registered report is `vector_map` (`SRPItems.java:620`, `SRPRegisterModels.java:321`), a different id; no class for `vector_report` | would-be `item/generated` + `srparasites:items/vector_report` | no jar PNG; vanilla iron_nugget via port template, not reference | excluded (reference-stale) |

**Models derived: 1** (`scan_report`). **15 of the remaining 28 are reference-stale**
(stale lang keys, never registered) and were excluded from the required render set after
CFR verification; see the subsection below. The other 13 are port-only `spawn_*` items.

### CFR verification of the 15 "lang-only/unregistered" ids

Checked all 1094 CFR `.java` files: none of the 15 ids occurs as a registry name or
string literal in `SRPItems.java` or anywhere else (`ada_burrower_drop` occurs only as
a loot-config string in `SRPConfigMobs.java:66,71`, not an item). `ItemBase.java:26`
sets the registry name from the constructor argument; `SRPRegisterModels.java:443-481`
registers model locations only for registered items. The reference therefore **never
registers** these 15 ids: they are stale localization keys for items that do not exist
in SRP 1.10.9. Evidence is committed in
`reference/parity/reference-stale-lang-ids.json` (15 rows, per-id lang/code evidence).

Consequently `tools/asset_manifest.py` now marks their 30 model/texture rows
`source_provenance: reference-stale ...`, `blocker: null`,
`parity_gap_classification: reference_stale_lang_key`; `rows_missing_required` drops
30 and `rows_missing_required_bmt` becomes 34. `tools/verify_live_assets.py` excludes
the same ids from `required_item_models` (283 = 298 - 15). They remain declared as
gameplay items, so behavior/templates are untouched; only the impossible asset
expectation is removed. Reference-stale rows are still shown in the manifest with
`license_status: reference-stale` for auditability.

### Spawn eggs (13 port-only): engine capability check

Engine 26.3 has **no generic spawn-egg presentation**:
`assets/minecraft/textures/item/spawn_egg.png` and
`models/item/spawn_egg.json` do **not** exist; the 100+ vanilla eggs are per-entity
models such as `zombie_spawn_egg.json` → `minecraft:item/zombie_spawn_egg`. Searching
`horizon/` for `template_spawn_egg` = 0 matches. `item_bake.rs:118-125` has no tint
parameter; `item_model.rs:687-750` has tint sources `constant`, `custom_model_data`,
`dye`, `grass`, `firework`, `potion`, `team` and mod sources — **no spawn-egg source**.
A generic egg texture/tint model therefore cannot be derived without inventing colors.
However, these are snowball-template throw items, and the engine **does** ship
`assets/minecraft/textures/item/snowball.png` and
`models/item/snowball.json` (`parent: minecraft:item/generated`,
`layer0: minecraft:item/snowball`). Decision: use that existing engine sprite as a
structural, port-only presentation matching the items' behavior — no invented art and
no reference-name claim. All 13 models were generated with that exact parent/layer0;
each parses and the sprite resolves (client log has zero SRP missing-sprite warnings).
This replaces the earlier purple/black `builtin/missing` cubes with the vanilla
snowball icon in inventory/hand. If snowball had not existed, egg and ender_pearl were
the next verified engine options (both also present).

## 4. Gap 2 — all 37 missing textures, classified

| item/block | referenced texture | proof of jar absence | what the reference did | after |
|---|---|---|---|---|
| block parasitebush_frostg1..g4, frostgt1..gt3 (7) | `assets/srparasites/textures/blocks/parasitebush_frostg{1..4, t1..t3}.png` | 0 exact/case-insensitive/normalized jar entries; CFR 0 hits | jar `models/block/parasitebush_frostg*.json` uses parent `block/tinted_cross` with `cross: srparasites:blocks/<same>`; no atlas sprite registration; genuinely broken reference asset | unresolved (8 refs) |
| item itemmobspawner_venkrolsv | `assets/srparasites/textures/items/itemmobspawner_venkrolsv.png` | 0 jar entries; CFR 0 hits | jar `models/item/itemmobspawner_venkrolsv.json` parent `item/generated`, layer0 `SRParasites:items/itemmobspawner_venkrolsv`; entity textures `venkrolsv*.png` exist but are not item textures; no egg registered for `venkrolsv` | unresolved |
| 13 `spawn_*` items | was `textures/item/spawn_*.png` | 0 jar bytes for any `spawn_*` token | port-only throw items; structural presentation uses engine `minecraft:item/snowball` matching their snowball behavior template | **closed: 13 models derived, vanilla sprite verified** |
| bow_core / grip / lowerlimb / string / upperlimb (5) | `textures/item/<id>.png` | no PNG and no model; only 33 lang keys | unregistered lang-only ids; real bow uses `weapon_bow_standby.png`, a different id | missing; no vanilla remap (port template `minecraft:item/bow` not reference-defined) |
| scythe_back / blade / core / handle / head (5) | same | same | unregistered lang-only ids; real scythe uses `weapon_scythe.png` | missing; no vanilla remap (iron_hoe template not reference) |
| ada_burrower_drop, itemmobspawner_flam, itemmobspawner_worker, relay_report, vector_report (5) | same | only lang (+ one loot string for ada_burrower_drop) | unregistered in `SRPItems.java`; no texture or model; reference would not render them | excluded (reference-stale) |
| scan_report | was `textures/item/scan_report.png` | no jar PNG — but reference never needed one | `TileEntityRelayController.java:254-255` uses vanilla paper; remapped model layer0 to `minecraft:item/paper` | **closed via vanilla texture (engine file verified)** |

No other row points at a vanilla texture id. All four vanilla fallback PNGs implied by
port templates (`iron_nugget`, `bow`, `iron_hoe`, `snowball`) exist in the engine, but
using them would be an invented association, so they were not remapped. The 8 frost/
venkrolsv refs remain in `promotion-unresolved.json`; their user-visible consequence is
a missing sprite for those block/item models (purple/black missing texture) when those
specific variants are held or placed. The reference itself lacks those PNGs, so this is
not a port regression.

CFR tint/atlas check for these 8: `IBlockColor`, `IItemColor`, `BlockColors`,
`ItemColors`, `registerBlockColor`, `registerItemColor`, `getRenderColor` = 0 hits in
the whole corpus. `BlockParasiteBush.java` and `ItemMobSpawner.java` contain no
`tint`, `color`, `atlas` or `frost` logic. The only color handlers are entity-renderer
`getColorMultiplier` (e.g. `RenderEntityBodyModel.java:257`) and biome water colors,
which cannot generate item/block sprites. `TextureStitchEvent` registrations
(`SRPTextureStitch.java:17-19`, `SRPRegisterModels.java:572-577`) name only existing
arraytower/particle PNGs. There is no base texture being tinted; the 8 sprites are
genuinely missing from the reference, so no model derivation is possible.

## 5. Gap 3 & 4 — audio (unchanged from prior round)

930 jar oggs; 785 live; 811 unique refs. One new correction mapped
`srparasites:music/tying_veins` (jar `sounds.json:3302`) to the uniquely
alnum-normalized jar ogg `music/tyingveins.ogg` (sha `c818f858…`). With the four
pre-existing corrections now applied by `render_sounds_json()`, `sounds.json` remains
a deterministic jar derivation and 5 event refs resolve to byte-matched live oggs.
Remaining: 26 missing oggs + 6 stale `primitive/tozoon/*` refs, all proven absent from
every jar entry; 41 known_unreachable = 26 sound + 6 stale + 1 ambiguous case + 8 textures.
Audible playback remains unverified (offscreen has no audio assertion).

## 5a. Gap 5 — deadblood: real SRP block recovered into spec/data

Evidence: jar `assets/srparasites/blockstates/deadblood.json` (17 variants: pseudo-state
`fluid` plus `level=0..15`, each `forge:fluid`/`custom.fluid=deadblood`);
`SRPBlocks.java:819` `new BlockFluid("deadblood", SRPFluids.DEADBLOOD_FLUID, PARASITEBLOOD, true)`;
`BlockFluid.java:47-57` extends `BlockFluidClassic`, sets registry name from the
constructor argument and adds itself to `SRP_BLOCKS`;
`SRPRegisterModels.java:551-563` maps every state to `ModelResourceLocation(srparasites:deadblood, fluid)`;
`SRPFluids.java:11` names `srparasites:blocks/deadblood_still` and
`srparasites:blocks/deadblood_flowing` (both jar PNGs + `.mcmeta` ship).
There are no separate flowing/still block ids: one fluid block with a `level` property.
Item form is the separate `deadblood_fluid` bottle item (`SRPItems.java:395`), already
in the port's 298 items. The id was missing from the reconstructed
`reference/registry/block-ids.txt`; it has been added there and to
`reference/spec/blocks.json` (block_count 387) with class/jar provenance.

Recovery: `asset-source-map.json` gained three exact rows (blockstate + still/flowing
textures); `extract_assets.py` extracted the jar bytes; `convert_model_assets.py`
drops the Forge-only `fluid`/`custom` fields, maps the `forge:fluid` model to
`srp_core:block/deadblood` and derives a structural model parented at
`minecraft:block/water` with the exact jar still/flowing sprites
(`derived_rows_for_fluid_models`); `gen_content.py` declares the block with the
`minecraft:water` template and `item:false` (fluid blocks have no ItemBlock).
`verify_parity.py` reads the spec count dynamically, so 387/387 generated matches.

Structure cells: NBT palette audit of all 55 structures found 18 containing
`srparasites:deadblood` (162 `level=0` + 11 `level=1` = 173 cells). Before recovery
11857/12030 cells were written and 173 refused (ballbig 86, meteor 46,
meteor_fragment_large2 13, large1 4, small4 4, ball 3, beckon_3x4_1 3,
beckon_5x5_1 3, small6 2, and 11 single-cell structures). After regeneration
`build_structure_data.py` reports `55 structures, 12030 blocks`, `unresolved palette
states: 0`; all 12030 cells resolve, 0 refused. The deployed client now loads
41284 block states after registering the rotated slab/trunk variants (was 41244 before deadblood, 41260 before the palette fix) and logs no new refusal.

Remaining engine exception (not a port data gap): 5 block-entity NBT tags in 2
structures (`dh_village_blacksmith.nbt`: chest + 2 infested furnaces;
`meteor.nbt`: 2 dermoid cysts) carry `Items`, `Lock` and furnace time fields, but
all `Items` lists are empty. The host API exposes only read-only
`ServerHost::structure_template` and the generated structure source stores palette
strings + coordinates only; there is no mod-facing block-entity NBT payload path, so
placed chests/furnaces/cysts appear empty with default state. This is documented as
an engine limitation, not fabricated data.

## 6. Final verification

| Command | Exit | Key result |
|---|---:|---|
| `python3 tools/extract_assets.py --check` | 0 | `ok:true`; missing_required_selected=8; derivable_generated=14 |
| `python3 tools/asset_manifest.py --check` | 0 | `ok:true`; 2842 rows; `blocks_match:true`; `rows_missing_required_by_kind={texture:8}`; `extraction_consistent:true`; 15 stale ids excluded |
| `python3 tools/verify_resourcepack.py --check` | 0 | `ok:true`; 409 blockstates / 931 models / 649 png; 1417 refs, 1376 present; errors=0; known_unreachable=41 |
| `bash tools/verify_assets.sh` | 0 | `ASSETS CHECK PASS`; 811 refs, 785 live oggs, 26 missing |
| `python3 tools/verify_parity.py --json` | 0 | `ok:true`, checks=6, failed=0; blocks=387 (spec/disk match) |
| `python3 tools/verify_data_schema.py` | 0 | `ok:true`, errors empty; `palette_states_checked=123`, `palette_states_unregistered=0` (new static guard) |
| `python3 horizon-native-mods/srp_core/tools/convert_assets.py --check` | 0 | `CHECK PASS` |
| `python3 tools/convert_model_assets.py --check` | 0 | `CONVERT CHECK PASS`; 1991 outputs, 14 vanilla-ref models, 1 fluid model, 0 invalid |
| `python3 tools/promote_assets.py --check` | 0 | 1991 promoted; gaps_total=8 |
| `python3 tools/verify_live_assets.py` | 1 (expected: known gaps) | `ok:false`; missing_blockstates=0, required_item_models=283, reference_stale_excluded=15, missing_item_models=0, unresolved_refs=8 |

Offscreen client (final rerun, repo root, fresh throwaway world/dirs): exit 0,
`error:null`, 822 frames, 49 chunks, 881 meshed sections, 41284 block states / 2342
items / 67 biomes, 0 `warn|error|fail|refus|not loaded|panic` lines. One pre-existing
vanilla `assets/minecraft/models/block/upper_slab.json` missing-model note remains;
**zero SRP blockstate/item missing-model warnings** (the earlier port had 100).
The only SRP asset floor is the 8 jar-absent texture refs.

## 7. Changed files

`reference/parity/asset-source-map.json` (2 shared-variant rows, 14 vanilla-ref
models, 14 superseded texture rows, 5 sound corrections, summaries); `tools/extract_assets.py`
(shared-variant + derived/superseded classification); `tools/convert_model_assets.py`
(`derived_rows_for_shared_variants`, `derived_rows_for_vanilla_item_refs`);
`horizon-native-mods/srp_core/tools/convert_assets.py` (corrections applied in
`render_sounds_json`); `reference/parity/reference-stale-lang-ids.json` (15 CFR-verified
stale ids); `tools/asset_manifest.py` (non-required stale rows and stale-aware counts);
`tools/verify_live_assets.py` (required-model set excludes stale ids);
`reference/spec/blocks.json`, `reference/registry/block-ids.txt`,
`horizon-native-mods/srp_core/tools/gen_content.py` (deadblood block, item:false),
`horizon-native-mods/srp_core/src/srp_structures.rs` (55/12030, 0 unresolved palette strings, 0 unregistered states), 5 slab + 2 trunk block data `state_properties` and 7 live blockstate JSONs (bottom/rotated variants), regenerated `assets-manifest.json`, `tools/verify_data_schema.py` (new palette-state guard),
`reference/parity/counts.json`, `CONTENT-PARITY.md` and parity docs (387 blocks);
regenerated parity reports; live assets: 3 blockstates, 14 structural models, 1 fluid
model, 1 byte-copied ogg.

## Data-slice addendum (2026-12-07, reference-faithful revert)

The earlier table remains the verified baseline. The 7 frost-bush models and `itemmobspawner_venkrolsv.json`, the 8 `parasitebush` blockstate variants, and all 33 sound refs are restored from their deterministic converted staging copies / recorded events; their original texture/sound references are intact. The 8 missing PNGs and 26 missing oggs (plus 6 stale + 1 ambiguous sound refs) remain unresolved source assets and are listed in `data/srp_core/horizon/_missing_assets.json` and `reference/parity/audio-unreachable.json`. No asset was fabricated or remapped.

## Local asset import (2026-12-07, no fabrication)

`tools/import_reference_assets.py` resolves the 26 missing `.ogg` names and 8 missing PNGs from a real jar/mrpack/directory into a **user-local, unshipped** asset directory (`HORIZON_SRP_ASSET_DIR`, default `~/Library/Application Support/horizon/srp-local-assets` on macOS). Usage:

```sh
python3 tools/import_reference_assets.py --check --source /tmp/srp-ref/SRParasites-1.10.9.jar
python3 tools/import_reference_assets.py --source <jar|mrpack|dir> [--dest DIR]
```

`--check` only reports supply counts; import copies byte-for-byte, SHA-256 verifies each input and output, records every file in `import-manifest.json`, is idempotent, and refuses to overwrite any file not recorded as an import. It refuses any destination inside the repository/package output. No asset is generated, renamed to fake a match, or written into `horizon-native-mods/srp_core/assets`.

There is no repository build/runtime merge hook for an external asset overlay: staging is promoted by `tools/promote_assets.py` into the distributed `assets/srp_core/` tree, and `verify_parity.py` forbids staged/live ogg substitutions. Therefore imported files stay in the user-local directory and must be merged by the user into their own local installation only; do not commit or package them. Current sources supply 0/34, so no binary was imported.

Licensing: these are jar/third-party-derived binaries. `/tmp/srp-ref/license.txt` (jar `LICENSE.txt`) is an MIT notice for code with no copyright-holder line; Modrinth declares `LicenseRef-All-Rights-Reserved`, and `mcmod.info` credits zapsplat audio. `reference/parity/ASSETS-LICENSE.md` marks all jar-derived rows `unverified`, `distribution_scope: local-only`, with an empty evidence log. Imported assets therefore remain user-local/unshipped and must not be redistributed or packaged without explicit rights-holder clearance.

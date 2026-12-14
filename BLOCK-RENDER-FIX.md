# BLOCK-RENDER-FIX.md — blockstate/model load failures (2026-12-06)

## Baseline: exact failures (all from /tmp/srp-client-final.log:17-116)

100 blockstate definitions were refused; the engine logs each refusal at
`horizon/crates/horizon-client-render/src/models/catalog.rs:396-401` and leaves
that block without a model.

| Cause | Count | What the file actually contains |
| --- | ---: | --- |
| `missing model` | 70 | Forge-style `"inventory": [{}]` / nested `stage` variant with no `model` key. `horizon/crates/horizon-assets/src/blockstate.rs:170-192` requires `Variant.model`; the absent key aborts the whole file before binding. |
| `unknown multipart property` | 30 | Multipart `when` keys `north/east/south/west/up/down` on blocks declared with simple vanilla templates (`minecraft:glass`, `minecraft:stone`, etc.) that have no such state properties. `horizon/crates/horizon-assets/src/blockstate/bind.rs:53-74` binds eagerly and refuses the file. |
| `forge:obj` model | 1 | `model srp_core:block/relaycontroller: unknown loader forge:obj; only its elements are drawn` (log:131). `horizon/crates/horizon-assets/src/resolve.rs:358-369` knows `neoforge:obj` (model.rs:338-356), not Forge's loader id. |

The 70 `missing model` ids (blockstates under `assets/srp_core/blockstates/<id>.json`,
each referencing `srp_core:block/<id>` from its own `defaults.model` / first
variant; the 20 `*_slab_double` files reference the same `srp_core:block/<id>`
from their concrete variants; `thornshade` references `minecraft:block/cross`
with ten nested stage texture overrides):
biomeheart, biomepurifier, bruisewood_plank_slab_double, bruisewood_plank_stairs,
brusewood_trapdoor, canisteractive, colonyheart, colonyoutpost,
consumed_plank_slab_double, consumed_planks_stairs, consumed_trapdoor,
cooked_flesh_stairs, dead_head_plank_slab_double, deadhead_plank_stairs,
dispatchern, flesh_stairs, frost_weathered_stone_slab_double,
frost_weathered_stone_stairs, goth_plank_slab_double, goth_planks_stairs,
harleskinn_block_slab_double, harleskinn_stairs, infested_cobblestone_slab_double,
infested_dirt_slab_double, infested_planks_stairs,
infested_polished_stone_bricks_stairs, infested_sandstone_slab_double,
infested_sandstone_stairs, infested_stone_brick_slab_double,
infested_stone_bricks_stairs, infested_stone_slab_double, infested_stone_stairs,
infested_terracotta_slab_double, infestedrubble, infestedtrunk,
locs_block_slab_double, parasitefog, parasitemouth, parasiterubble_bonestairs,
parasiterubble_bricksstairs, parasiterubble_fleshstairs,
parasiterubble_fungusstairs, parasiterubble_metalstairs,
parasiterubble_obsidianstairs, parasiterubble_slabdouble,
parasiterubble_slabhalf, parasiterubble_stonedebrisstairs,
parasiterubble_stonestairs, parasiterubble_woodstairs,
parasiterubbledense_biomestairs, parasiterubbledense_colonystairs,
parasiterubbledense_wallstairs, parasitestain_dirtstairs,
parasitestain_feelerstairs, parasitestain_fleshstairs, parasitestain_mudstairs,
parasitestainslabdouble, parasitestructure, parasitetrunk_ballstairs,
parasitetrunk_plantstairs, parasitetrunk_treestairs,
parasitic_colony_core_slab_double,
parasitic_compressed_colony_stone_slab_double, poland_skin_slab_double,
polished_infested_stone_slab_double, reinforced_hivestone_slab_double,
residue_brick_slab_double, residue_stairs, sac_of_flesh_slab_double,
thornshade.

The 30 `unknown multipart property` ids (all reference connection models such as
`srp_core:block/<id>_post/_side/_noside`; the failure is in the `when` schema,
not the model ids):
ashen_glass_pane, bloody_glass_pane, bruisewood_plank_wall, consumed_plank_wall,
goth_plank_wall, harlequinn_glass_pane, infested_glass_pane, infested_plank_wall,
infested_sandstone_wall, infested_stone_brick_wall, infestedrubble_wall,
infestedstain_wall, moody_glass_pane, parasitecanister_bag_wall,
parasiteplank_deadhead_wall, parasiterubble_bricks_wall,
parasiterubble_flesh_wall, parasiterubble_metal_wall,
parasiterubble_weathb_wall, parasiterubble_weathbc_wall,
parasiterubble_weathfs_wall, parasiterubbledense_biome_wall,
parasiterubbledense_colony_wall, parasitestain_flesh_wall, parasitethin,
polished_infested_stone_wall, residue_wall, sepia_glass_pane,
shade_glass_pane, shrouded_glass_pane.

## Evidence before changing data

- Reference jar `assets/srparasites/blockstates/biomeheart.json` really has
  `variants.inventory = [{}]` and a `defaults.model`; the empty entry is a
  Forge 1.12 pseudo-state, not a vanilla block state. The same pattern accounts
  for 69 of the 70 missing-model files.
- Reference jar `assets/srparasites/blockstates/thornshade.json` has a nested
  `variants.stage` table with ten texture overrides but **no** stage models in
  the jar; `assets/srparasites/textures/blocks/<stage>.png` does ship for all
  ten. Deriving one `minecraft:block/cross` child model per stage is faithful to
  those reference textures, not invented data.
- Reference jar ships both
  `assets/srparasites/models/block/arraytowerlarge.obj` and
  `assets/srparasites/models/obj/arraytowerlarge.mtl` (material
  `m_e1bc4043-…`, matching the model JSON's texture slot). Horizon's
  `neoforge:obj` accepts exactly these inputs; only the loader id differed.
- The 30 connection properties come from the reference blockstate `when` keys.
  The vanilla templates in `horizon/.local/horizon-client/26.3/model-states.json`
  have no such properties (e.g. `minecraft:glass` and `minecraft:stone` have one
  empty state), so this is a declaration gap, not a loader bug. Adding duplicate
  properties would be refused at `mod_content.rs:1241-1248`; fences were left
  alone because their `minecraft:oak_fence` template already provides them.

## Fixes (all derived from the reference data)

- `tools/convert_model_assets.py:100-160`: `convert_blockstate` drops the
  Forge-only `inventory` variant, inherits `defaults.model` for empty variants,
  flattens nested `stage` tables to `stage=<name>` variants, and converts
  texture ids. `convert_model` maps `forge:obj` → `neoforge:obj`, rewrites the
  obj id, and points `mtl_override` at the shipped mtl.
- `tools/convert_model_assets.py:162-205`: `derived_rows_for_forge_resources`
  byte-copies the jar's obj and mtl, remaps the mtl `map_Kd` to the model's
  texture slot, and derives the ten thornshade stage models + textures.
- `horizon-native-mods/srp_core/tools/gen_content.py:206-300`:
  `state_properties_for` declares only blockstate properties that the vanilla
  template lacks, as booleans or enums read from the converted blockstate JSON.
  293 block declarations now expose the required states; 386 blocks still.
- Regenerated: staged converted assets, live assets, conversion/extraction/
  manifest/promotion/resourcepack reports.

One intermediate client run showed 39 self-inflicted `when.model` errors because
the default model was being injected into multipart parts; the converter was
corrected to apply defaults only to variants. Final run: 0 failures.

## Before / after (offscreen client, same invocation as PLAYABILITY.md:16)

| Signal | Before | After |
| --- | ---: | ---: |
| Blockstates not loaded | 100 (70 missing model, 30 unknown multipart) | 0 |
| `forge:obj` unknown-loader warning | 1 | 0 (`neoforge:obj` + extracted obj/mtl) |
| Client exit / smoke report error | 0 / null | 0 / null |
| Frames / chunks / meshed sections | 402 / 49 / 688 | 473 / 49 / 707 |
| Block states registered | 38449 | 41244 |
| Live blockstates / models / textures | 405 / 906 / 587 | 405 / 916 / 647 |

Final command (fresh throwaway dirs, no server):
`cd player-game/native/horizon-srp && DYLD_LIBRARY_PATH=$PWD HORIZON_HOME=/tmp/srp-render2-home ./horizon-client --resources /Users/guish/horizon-local/horizon/.local/horizon-client/26.3 --game-dir /tmp/srp-render2-gamedir --home /tmp/srp-render2-home --player-dir /tmp/srp-render2-gamedir --offscreen --width 320 --height 240 --world SRP-Final --name Steve --render-distance 2 --control --control-socket /tmp/srp-render2-ctl.sock --world-frames 400 --timeout-seconds 60 --smoke-report /tmp/srp-render2-client-report.json`
Log `/tmp/srp-render2-client.log`: no `not loaded`, `obj`, `warn` or `error`
line; report `/tmp/srp-render2-client-report.json` exit 0, `error:null`.

## Gates

| Command | Result |
| --- | --- |
| `python3 tools/convert_model_assets.py --check` | PASS, 1970 converted, 0 invalid |
| `python3 tools/promote_assets.py --check` | PASS, 1970 promoted, 8 unresolved refs |
| `python3 tools/extract_assets.py --check` | PASS, 2038 selected, 68 known gaps |
| `python3 tools/asset_manifest.py --check` | PASS, reconciliation errors 0 |
| `python3 tools/verify_resourcepack.py --check` | PASS, errors 0 |
| `bash tools/verify_assets.sh` | ASSETS CHECK PASS |
| `python3 tools/verify_parity.py --json` | ok=true, failed=0 |
| `python3 tools/verify_data_schema.py` | ok=true |
| `cd horizon-native-mods/srp_core && cargo build --offline --release` | EXIT=0, 4 pre-existing warnings |

## True remaining exceptions

- 8 unresolved texture refs / 8 conversion missing_texture_refs and 8
  `texture_missing` entries in `resourcepack-validation.json`; 68
  missing-required BMT rows (2 blockstate, 29 model, 37 texture) in
  `extraction-report.json` — unchanged, absent from the reference jar.
- 38 sound refs without a live ogg (28 documented jar-unreachable, 10 not
  shipped); 55 structures staged rather than loadable — unchanged.
- The extracted obj/mtl, stage textures and all promoted assets are jar-derived
  with license unverified: local-only, not cleared for redistribution.
- Rendering of a specific stage/obj in a visible window is not proven by an
  offscreen load; no blockstate is refused now, but visual fidelity of derived
  geometry remains a smoke/visual check.

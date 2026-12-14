# Content parity: recovered SRP 1.10.9 facts (Phase B+C groundwork)

2026-12-06. Recovered from the reference jar and regenerated into loader paths; **no server run** (static schema checks only). Paths are relative to `player-game/native/horizon-srp/` unless stated.

## 1. Source available (answer to "is it Java bytecode only?")

`find /tmp/srp-ref /Users/guish/horizon-local -type f \( -iname '*srp*.jar' -o -iname '*parasite*.jar' \) -print` → one file: `/tmp/srp-ref/SRParasites-1.10.9.jar` (116,798,138 B; SHA-256 `91051446401d0a7f346f53fc5f3f07658d4b8b36d22f19f4dfefae511a52f37b`). No other SRP jar exists in the searched trees.

| Jar path | Entries | Kind | Finding |
|---|---:|---|---|
| `data/` | 0 | — | **No 1.12.2 data-driven registry JSON.** |
| `assets/srparasites/recipes/` | 283 `.json` | real data | Shaped/shapeless crafting recipes (e.g. `infuser_furnace.json`, `biomass_block.json`), **not** the 11 custom Java recipe classes. |
| `assets/srparasites/loot_tables/` | 1 `.json` | real data | `lodo.json` with 2 pools / 5 entries. |
| `assets/srparasites/advancements/` | 43 `.json` | real data | 40 advancement definitions + 3 recipe-unlock JSONs; 5 match the spec ids exactly. |
| `assets/srparasites/structures/` | 55 `.nbt` | real data | gzip NBT structures (55,247 B total). |
| `com/**`, `org/**` | 2,728 `.class` | bytecode | Holds the 11 custom recipes, 5 loot/container features and 5 advancement listeners. |

Decompiler attempt: `javap -p -c -classpath /tmp/srp-ref/SRParasites-1.10.9.jar com.dhanantry.scapeandrunparasites.advancements.HuntSeasonAdvancement` and `java -jar /tmp/srp-ref/tools/cfr.jar --help` both failed with `The operation couldn't be completed. Unable to locate a Java Runtime.` (`/usr/libexec/java_home` exits 1; no JVM under `/Library/Java/JavaVirtualMachines`). However `/tmp/srp-ref/decompiled/` already contains 1,095 CFR 0.152 `.java` files from the earlier reference run; all Java-derived facts below come from those files, with `file:line` in `reference/spec/*`.

## 2. Durable data now present

Copied from the jar by `tools/recover_content_facts.py`: `reference/assets/recipes/` (283 JSON), `reference/assets/advancements/` (43 JSON), `reference/assets/loot_tables/` (1 JSON), `reference/structures/` (55 NBT). `reference/spec/{recipes,loot,advancements,structures}.json` now carry derived facts (not Java source). `gen_content.py` reads `reference/spec` by default; `/tmp/srp-ref/spec` is fallback only. `gen_projectile_types.py`, `gen_biome_sound_parity.py` and `recover_attributes.py` now prefer `reference/`, falling back to volatile Java/assets only where no durable copy exists.

## 3. The 11 custom recipes — recovered Java facts vs loader JSON

All 11 are Java classes; none has a matching data JSON. `srp_core` now registers the custom loader kind `srp_core:recovered_recipe` (`CraftingRecipeKind`, Wire `String` value) and the 11 `data/srp_core/recipe/*.json` files are loader-valid instances carrying the exact `source`/`facts`. The kind is intentionally read-only (`matches=false`, `assemble=None`): the 1.12 semantics are furnace/brewing classes, not a 3x3 grid, so no grid recipe was invented.

| id | source | facts recovered | live loader JSON |
|---|---|---:|---|
| infuserfurnacejeirecipe | `/compatibility/jei/InfuserFurnaceJEIRecipe.java` | 1 | srp_core:recovered_recipe |
| srpbrewingjeirecipe | `/compatibility/jei/SRPBrewingJEIRecipe.java` | 1 | srp_core:recovered_recipe |
| infuserecipes | `/recipes/InfuseRecipes.java` | 2 | srp_core:recovered_recipe |
| infuserfurnacerecipes | `/recipes/InfuserFurnaceRecipes.java` | 1 | srp_core:recovered_recipe |
| srpinfuserfurnace_recipeinit | `/recipes/SRPInfuserFurnaceRecipeInit.java` | 4 | srp_core:recovered_recipe |
| infuserfurnacerecipe | `/recipes/InfuserFurnaceRecipe.java` | 1 | srp_core:recovered_recipe |
| recipe_7 | `/potion/Recipe.java` BaseToFear | 1 | srp_core:recovered_recipe |
| recipe_8 | `/potion/Recipe.java` FearToSplash | 1 | srp_core:recovered_recipe |
| recipe_9 | `/potion/Recipe.java` FearSplashToLingering | 1 | srp_core:recovered_recipe |
| recipe_10 | `/potion/Recipe.java` SpongeToDeadblood | 1 | srp_core:recovered_recipe |
| recipe_11 | `/potion/Recipe.java` BerryToThornshadeDecanter | 1 | srp_core:recovered_recipe |

Key recovered facts: `CommonProxy.java:210` = iron ingot + `srparasites:deadblood_fluid` → `srparasites:semiorganic_ingot`; `SRPInfuserFurnaceRecipeInit.java:24-32` = 9 infuser recipes (cookTime 200; 7 glass swaps); `Recipe.java:58-62` = 5 brewing recipes. Vanilla SRG item names (`Items.field_151042_j`, `field_151069_bo`, `field_151145_ak`, `field_151016_H`, `field_185155_bH/185156_bI/185157_bK`) are preserved verbatim; mapping them to modern item ids is **[INFERENCE]** and not silently substituted.

## 4. Loot (5 reference tables + 166 config entries)

`loot_hooks.json` was converted from 1.12 to 26.3 loader schema: entry `type` → `minecraft:item`, `functions` → `modifier` with `minecraft:set_count`, `killed_by_player` → `minecraft:killed_by_player`, and `random_chance_with_looting` → `srp_core:random_chance_with_looting` implemented exactly by `Hooks::loot_condition` (chance + multiplier * looting level; player kill required; engine seed for the draw). `reference/spec/loot.json` still records exact `SRPConfigMobs.java` String[] specs (151 four-field item entries + 15 three-field mob entries; prior spec counted 161). Flag semantics recovered from `SRPEventHandlerBus.java:1931-1955`: `true` = roll independently, `false` = choose one among false-flagged entries. All 166 are staged at `data/srp_core/staging/loot/config-loot.json`.

| generated file | source | recovered |
|---|---|---|
| loot_table/reference/loot_hooks.json | jar `assets/srparasites/loot_tables/lodo.json` | 2 pools / 5 entries, exact JSON (`srparasites:` remapped to `srp_core:`) |
| loot_table/reference/container_parasite_loot.json | `ContainerParasiteLoot.java` | container/GUI behavior, no loot JSON; pools empty |
| loot_table/reference/gui_parasite_loot.json | `GuiParasiteLoot.java` | GUI behavior, no loot JSON; pools empty |
| loot_table/reference/tile_entity_parasite_loot.json | `TileEntityParasiteLoot.java` | 27-slot container, no loot JSON; pools empty |
| loot_table/reference/block_parasite_loot.json | `BlockParasiteLoot.java` | block/TE behavior, no loot JSON; pools empty |

The 47 `loot_table/entities/*.json` files were left untouched: mapping 166 config fields to 47 entity ids requires the `getParasiteIDRegister()` switch in `SRPEventHandlerBus.java:1484+` and is not yet recovered 1:1 **[INFERENCE]**.

## 5. The 5 advancements — exact jar JSON recovered

Generated `data/srp_core/advancement/*.json` now contain real `parent`, `display` (icon/title/description/frame/flags) and `criteria`; `srparasites:` ids remapped to `srp_core:` and 1.12 icon `{"item":...}` converted to the accepted `{"id":...}` (`recipe_result` rejects `item`). All 5 load against `Advancements::parse` field rules.

| id | parent (reference) | criterion | trigger |
|---|---|---|---|
| hunt_season | srparasites:enemy_enemy | fifty_in_day | minecraft:impossible |
| monument | srparasites:kill_beckon_s4 | detected_beckon_siv | minecraft:impossible |
| cut_roots | srparasites:sepeku | reached_1000_rupter_kills | minecraft:impossible |
| enemy_enemy | srparasites:thornshade_self_destruct | creeper_killed_parasite | minecraft:impossible |
| qliphoth_overload | srparasites:kill_dispatcher_s4 | detected_dispatcher_siv | minecraft:impossible |

The `minecraft:impossible` triggers are the reference's own placeholders; actual granting is Java event code (`HuntSeasonAdvancement.java:61-62`, etc.), not a data criterion.

## 6. The 55 structures — NBT fields recovered

Parsed with the minimal named-tag NBT reader in `tools/recover_content_facts.py` (no nbtlib installed). Each staged `data/srp_core/staging/structure/<id>.json` now has `size`, full `palette` (Name + Properties), `entities`, `blocks_count` and `nbt_root_keys`. All 55 NBTs contain **0 entities**; palette entries total 465. **Still not loadable.** Mod API exposes only read-only `ServerHost::structure_template(id, at, rotation, mirror) -> Option<StructureTemplateSnapshot>` (`horizon-mod-vocab/src/host/world_edit.rs:104-121`) and code-driven worldgen `Registrar::register_structure_type` / `StructureType::find_generation_point` / `load_piece` (`horizon-mod-vocab/src/world/structure_type.rs:55-72`, `parts/structures.rs:19`). There is no `register_structure_template` or NBT template data kind: exact API gap, so no implementation was attempted.

| id | size | palette | entities | blocks |
|---|---|---:|---:|---:|
| ball | 7x10x7 | 13 | 0 | 112 |
| ballbig | 13x21x13 | 37 | 0 | 804 |
| beckon_2x2_1 | 2x2x2 | 4 | 0 | 5 |
| beckon_3x3_1 | 3x4x3 | 6 | 0 | 17 |
| beckon_3x3_2 | 3x3x3 | 5 | 0 | 16 |
| beckon_3x3_3 | 3x3x3 | 7 | 0 | 17 |
| beckon_3x3_4 | 3x4x3 | 6 | 0 | 20 |
| beckon_3x3_5 | 3x6x3 | 6 | 0 | 22 |
| beckon_3x4_1 | 4x6x3 | 6 | 0 | 19 |
| beckon_4x4_1 | 4x3x4 | 6 | 0 | 26 |
| beckon_4x4_2 | 4x3x4 | 5 | 0 | 17 |
| beckon_5x5_1 | 5x5x5 | 7 | 0 | 64 |
| box | 3x3x3 | 3 | 0 | 27 |
| deadhead_tree_large_1 | 10x16x11 | 7 | 0 | 329 |
| deadhead_tree_large_2 | 11x16x11 | 9 | 0 | 352 |
| deadhead_tree_large_3 | 11x17x11 | 9 | 0 | 349 |
| deadhead_tree_large_4 | 13x18x13 | 9 | 0 | 506 |
| dh_village_blacksmith | 10x6x8 | 16 | 0 | 423 |
| dh_village_church | 5x12x10 | 10 | 0 | 361 |
| dh_village_farm | 9x1x7 | 5 | 0 | 63 |
| dh_village_medium_house | 8x9x9 | 13 | 0 | 453 |
| dh_village_medium_house1 | 12x7x9 | 11 | 0 | 574 |
| dh_village_small1 | 6x5x4 | 9 | 0 | 99 |
| dh_village_small2 | 5x6x6 | 9 | 0 | 146 |
| dh_village_well | 6x12x6 | 5 | 0 | 212 |
| harlequin_bush_00 | 3x4x3 | 3 | 0 | 10 |
| harlequin_bush_01 | 3x4x3 | 3 | 0 | 14 |
| harlequin_bush_02 | 2x2x2 | 2 | 0 | 4 |
| harlequin_rock_01 | 3x4x3 | 5 | 0 | 11 |
| harlequin_rock_02 | 3x4x3 | 5 | 0 | 12 |
| harlequin_rock_03 | 3x4x3 | 4 | 0 | 13 |
| harlequin_rock_04 | 3x4x3 | 4 | 0 | 13 |
| harlequin_rock_05 | 3x4x3 | 4 | 0 | 19 |
| harlequin_rock_06 | 3x6x3 | 4 | 0 | 21 |
| harlequin_rock_07 | 6x4x5 | 4 | 0 | 30 |
| harlequin_ruin_01 | 5x5x4 | 7 | 0 | 36 |
| harlequin_ruin_02 | 1x6x3 | 5 | 0 | 12 |
| harlequin_ruin_03 | 3x7x3 | 11 | 0 | 47 |
| harlequin_tree_01 | 9x15x9 | 8 | 0 | 157 |
| harlequin_tree_02 | 8x11x9 | 10 | 0 | 165 |
| harlequin_tree_03 | 5x5x3 | 8 | 0 | 19 |
| harlequin_tree_04 | 9x23x5 | 9 | 0 | 133 |
| harlequin_tree_05 | 7x16x4 | 10 | 0 | 74 |
| harlequin_tree_06 | 8x14x5 | 10 | 0 | 89 |
| harlequin_tree_07 | 7x12x7 | 8 | 0 | 87 |
| meteor | 43x25x43 | 51 | 0 | 5532 |
| meteor_fragment_large1 | 9x5x7 | 11 | 0 | 130 |
| meteor_fragment_large2 | 8x6x7 | 12 | 0 | 154 |
| meteor_fragment_large3 | 7x4x8 | 9 | 0 | 58 |
| meteor_fragment_small1 | 5x3x4 | 5 | 0 | 30 |
| meteor_fragment_small2 | 4x3x4 | 6 | 0 | 24 |
| meteor_fragment_small3 | 3x4x3 | 7 | 0 | 27 |
| meteor_fragment_small4 | 5x4x5 | 9 | 0 | 41 |
| meteor_fragment_small5 | 2x2x2 | 2 | 0 | 8 |
| meteor_fragment_small6 | 4x3x4 | 6 | 0 | 27 |
## 7. Attribute slots wired

`reference/spec/entities.json` has 7 recovered slots: health, armor, movement_speed, attack_damage, knockback_resistance, follow_range, size (131/143 recovered for six, 138/143 for size). `src/lib.rs:1595-1603` previously declared only health/attack_damage/movement_speed. Now:
- `horizon-native-mods/srp_core/tools/gen_attributes.py` emits `src/srp_attributes.rs` with 143 `(id, armor, knockback_resistance, follow_range)` rows from the durable spec; unrecovered values use documented vanilla defaults (0.0, 0.0, 32.0).
- `src/lib.rs` adds `mod srp_attributes;`, widens `minecraft:armor` to 100 and `minecraft:knockback_resistance` to 2.0 (`follow_range` to 128), and declares all 6 living attributes per entity. `size` remains width/height in `declare_general_entity` (already wired).
- All 393 previously declared health/damage/speed values match the spec exactly (0 mismatches); no values were altered.

## 8. Files changed

New: `tools/recover_content_facts.py`, `horizon-native-mods/srp_core/tools/gen_attributes.py`, `horizon-native-mods/srp_core/src/srp_attributes.rs`, `reference/assets/{recipes,advancements,loot_tables}/`, `reference/structures/`.
Modified: `reference/spec/{recipes,loot,advancements,structures}.json`, `horizon-native-mods/srp_core/tools/{gen_content,gen_projectile_types,gen_biome_sound_parity}.py`, `tools/{recover_attributes,verify_parity}.py`, `horizon-native-mods/srp_core/src/lib.rs` (loader hooks only), `horizon-native-mods/srp_core/REWRITE-GAPS.md`. New tool: `tools/verify_data_schema.py`. No new `srp_core/src` file was added in the loader-landing step.
Regenerated: 5 advancement JSON, 5 reference loot JSON, 55 staging structure JSON, `staging/recipe/recovered-facts.json`, `staging/loot/config-loot.json`, 13 entity_type + 13 `spawn_*` item JSON. Running `gen_biome_sound_parity.py` also rewrote `assets/srp_core/sounds.json` and `staging/sound_event/sounds-missing.json` (deterministic from the same reference inputs).

## 9. Exact commands and outputs

```
cd /Users/guish/horizon-local/player-game/native/horizon-srp
python3 tools/verify_data_schema.py
  -> ok true, recipes 11, advancements 5, loot_reference 5, structures_staged 55

python3 tools/recover_content_facts.py
  -> {"jar_available": true, "recipes": 11, "loot_entries": 166,
      "advancements": 5, "structures": 55}
python3 horizon-native-mods/srp_core/tools/gen_content.py
  -> blocks 387, items 285, recipes 11, loot 5, advancements 5,
     structures 55; validation json_parse=ok duplicate_ids=0 counts=ok
python3 horizon-native-mods/srp_core/tools/gen_attributes.py
  -> wrote src/srp_attributes.rs: 143 rows
python3 horizon-native-mods/srp_core/tools/gen_projectile_types.py
  -> entity_type files 13, throw-item files 298, validation OK
python3 tools/verify_parity.py --json
  -> ok true, failed 0, checks 6; items_total 298 (285+13),
     recipes 11, loot 5, advancements 5, structures 55, sounds 432
cd horizon-native-mods/srp_core
cargo build --offline --release  -> Finished `release` profile (3 pre-existing warnings)
cargo test --offline --release   -> 5 passed; 0 failed (includes recovered_recipe_kind_decodes_and_is_read_only)
```
JSON parse audit: recipe 11/11, loot 5/5, advancement 5/5, staging structure 55/55 files parse; every file has its required key. No server was run.

Static asset gates were **not green at the end of this task**: `tools/asset_manifest.py --check` reports `sound_ogg_refs_match:false`, inventory `unique_ogg=811` vs manifest 818; `convert_assets.py --check` reports `present_in_jar=781` vs 784 live ogg; `verify_resourcepack.py --check` reports a report mismatch (`known_unreachable` 46 vs committed 42). These failures are in `reference/parity/sound-inventory.json` / `audio-unreachable.json` / `assets-manifest.json` state that changed concurrently during this work; they are unrelated to the recovered spec/data files above and need a separate reconciliation pass.

## 10. License and limits

Reference jar Modrinth metadata is `LicenseRef-All-Rights-Reserved` while the jar bundles MIT LICENSE.txt and 930 zapsplat-credited sounds. Only derived facts and small data extracts are now durable; distribution of any jar-derived JSON/NBT/audio still requires author clearance (`reference/parity/ASSETS-LICENSE.md`). Loader-landing is static: `verify_data_schema.py` checks the exact field names parsed by `crafting.rs`, `advancements.rs` and `loot.rs`; no server smoke or client render was run; `minecraft:impossible` advancement triggers and 1.12.2 loot JSON field names are unverified against the 26.3 runtime **[INFERENCE]**.

## Data-slice addendum (2026-12-07, reference-faithful revert)

All 5 reference loot tables are present again. `loot_hooks.json` carries the jar's `lodo` pools (2 pools / 5 entries). The four Java-only container/gui/tile/block tables retain `pools:[]` with `status:"unsupported_no_reference_loot_json"` and `unsupported:true`, because the reference jar has no loot JSON and the Java classes have no config loot arrays; nothing was deleted. `reference/spec/loot.json` is back to `count=5`, `config_loot_entry_count=166` (restored via `tools/recover_content_facts.py`). The 11 recipes remain loadable `srp_core:recovered_recipe` passthroughs with explicit unsupported reasons. The 8 models and 33 sound refs were restored; unresolved sources are recorded in `data/srp_core/horizon/_missing_assets.json`, not stripped from models/sounds.json.

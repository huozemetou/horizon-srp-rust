# ASSET-FIX — asset measurement/generation repair (2026-12-06)

Scope: `player-game/native/horizon-srp/tools` plus regenerated reports under `reference/parity/`. No server run, no invented data; all values regenerated from disk + the reference jar.

## Root causes

1. `extract_assets.py --check` selected rows by the **mutable** manifest `blocker` field (`missing-required` or `staged only`). After assets were promoted live, those rows' blocker became `live present but license unverified`, so selection collapsed from 1968 to 111 — exactly the genuinely missing rows — and all 111 are absent from the jar. The jar was **not** missing: `/tmp/srp-ref/SRParasites-1.10.9.jar` exists (116798138 B, sha256 `91051446…37b`). The stored report was generated from an older manifest (2787 rows / 1968 BMT rows); current manifest has 2828 rows / 2009 BMT rows. Regeneration also exposed 34 staging-extracted files that were missing on disk.
2. `asset_manifest.py` hard-coded `sound_ogg_refs == 817` and `extraction_absent_count_106 == 106`. Live `sounds.json` now has 811 unique ogg refs (1417 total refs), matching `sound-inventory.json` `unique_ogg=811`. The stored manifest's 6 extra rows (`primitive/tozoon/{hurt1,hurt2,hurt3,idle1,idle2,idle3}.ogg`) are absent from live sounds.json, the jar, and the inventory: **stored report was stale; live pack is right**. Those same 6 stale refs made the stored resourcepack report say `known_unreachable=42` / `sound_oggs_present_live=1375`; disk truth is 36 / 1381.
3. `verify_parity.py` hard-coded an absolute `FRESH_HOST` path under `/Users/guish`; it now defaults to a repo-relative sibling tree with a `HORIZON_HOST_DYLIB` override. Resolved path and hash check are unchanged.

## Changes

- `tools/extract_assets.py`: select all BMT rows (`SELECT_KINDS`) independent of promotion status; fail with `MISSING REFERENCE INPUT: <jar>` instead of writing/validating a false-pass report when the jar is gone; added exact-provenance resolver `reference_model_texture` (see mapping table below).
- `tools/asset_manifest.py`: derive expected sound refs from `sound-inventory.json:totals.unique_ogg` (the normalized authority; live `sounds.json` was externally changed back to raw `srparasites:` refs); replace the hard-coded 106-absent invariant with data-derived absence accounting (`extraction_absent_accounted_for`).
- `tools/verify_parity.py`: repo-relative `FRESH_HOST` default + env override; added `import os`.
- `tools/verify_resourcepack.py`: removed stale `(33)` comment; no logic change.
- Regenerated `reference/parity/{extraction-report,assets-manifest,resourcepack-validation}.json` and restored missing `staging/assets-extracted/` files via `python3 tools/extract_assets.py`.

## Gate outputs — before → after (first repair pass)

| command | before | after |
|---|---|---|
| `python3 tools/extract_assets.py --check` | `MISMATCH…`; totals selected=111, extracted=0, absent=111 (`manifest_rows_total=2828`) | `ok:true`; 2009 selected / 1777 extracted / 119 shared / 113 absent, exit 0 |
| `python3 tools/asset_manifest.py --check` | `MISMATCH: manifest is not byte-identical to regenerated output` | `ok:true`, 2822 rows, 811 sound rows, exit 0 |
| `python3 tools/verify_resourcepack.py --check` | `MISMATCH`, 42/1375 vs regenerated 36/1381 | `ok:true`, 36 known_unreachable, exit 0 |
| `bash tools/verify_assets.sh` | `ASSETS CHECK FAIL`, exit 1 | `ASSETS CHECK PASS`, exit 0 |
| `python3 tools/verify_parity.py --json` | PASS 6/6 | PASS 6/6 |

## Remaining real gaps (before the exact-provenance mapping)

- 111 missing-required BMT rows = 2 blockstates + 29 item models + 80 textures; 1898 satisfied, 2684 rows live; `distribution_scope=local-only`, 2820/2822 rows `unverified`.
- 31 classified ids in `landing-gaps.json` = 18 reference gaps + 13 `spawn_*` extensions.
- 27 missing ogg; 8 unresolved texture refs; `verify_live_assets.py` honestly fails.
- Generators still read volatile `/tmp/srp-ref`; clean-checkout regeneration remains a real blocker.

The sections below record the second pass: 43 rows closed by exact jar-model provenance, and evidence that the rest are unrecoverable.
## Exact-provenance mapping — 43 rows closed

Jar: `/tmp/srp-ref/SRParasites-1.10.9.jar`, sha256 `91051446401d0a7f346f53fc5f3f07658d4b8b36d22f19f4dfefae511a52f37b`.
Each row was a missing `textures/item|block/<id>.png` requirement. The jar contains a model of the same id whose `textures` value names a different path that **does** exist in the jar. Bytes are copied verbatim from that jar entry to staging under the required id; no art is authored. Resolver: `extract_assets.py:reference_model_texture` (method `reference_model_texture`).

| required repo path | jar model (evidence) | model texture ref | exact jar entry extracted |
|---|---|---|---|
| `assets/srp_core/textures/item/adapted_icon.png` | `assets/srparasites/models/item/adapted_icon.json` | `srparasites:gui/potion_adapted` | `assets/srparasites/textures/gui/potion_adapted.png` |
| `assets/srp_core/textures/item/bloody_bone.png` | `assets/srparasites/models/item/bloody_bone.json` | `srparasites:items/hijacked_bone` | `assets/srparasites/textures/items/hijacked_bone.png` |
| `assets/srp_core/textures/item/bloody_iron_ingot.png` | `assets/srparasites/models/item/bloody_iron_ingot.json` | `srparasites:items/hijacked_iron_ingot` | `assets/srparasites/textures/items/hijacked_iron_ingot.png` |
| `assets/srp_core/textures/item/bloody_rod.png` | `assets/srparasites/models/item/bloody_rod.json` | `srparasites:items/hijacked_blaze_rod` | `assets/srparasites/textures/items/hijacked_blaze_rod.png` |
| `assets/srp_core/textures/item/colonycompass.png` | `assets/srparasites/models/item/colonycompass.json` | `SRParasites:items/compass_16` | `assets/srparasites/textures/items/compass_16.png` |
| `assets/srp_core/textures/item/cosmic_structural_failure_icon.png` | `assets/srparasites/models/item/cosmic_structural_failure_icon.json` | `srparasites:gui/potion_link` | `assets/srparasites/textures/gui/potion_link.png` |
| `assets/srp_core/textures/item/crude_icon.png` | `assets/srparasites/models/item/crude_icon.json` | `srparasites:gui/potion_crude` | `assets/srparasites/textures/gui/potion_crude.png` |
| `assets/srp_core/textures/item/dark_days_icon.png` | `assets/srparasites/models/item/dark_days_icon.json` | `srparasites:gui/abhorrence` | `assets/srparasites/textures/gui/abhorrence.png` |
| `assets/srp_core/textures/item/deadblood_fluid.png` | `assets/srparasites/models/item/deadblood_fluid.json` | `srparasites:items/deadblood_bottle` | `assets/srparasites/textures/items/deadblood_bottle.png` |
| `assets/srp_core/textures/item/discone.png` | `assets/srparasites/models/item/discone.json` | `SRParasites:items/disc1` | `assets/srparasites/textures/items/disc1.png` |
| `assets/srp_core/textures/item/discthree.png` | `assets/srparasites/models/item/discthree.json` | `SRParasites:items/disc3` | `assets/srparasites/textures/items/disc3.png` |
| `assets/srp_core/textures/item/disctwo.png` | `assets/srparasites/models/item/disctwo.json` | `SRParasites:items/disc2` | `assets/srparasites/textures/items/disc2.png` |
| `assets/srp_core/textures/item/ecstasy_icon.png` | `assets/srparasites/models/item/ecstasy_icon.json` | `srparasites:gui/brew_fear` | `assets/srparasites/textures/gui/brew_fear.png` |
| `assets/srp_core/textures/item/enemy_of_enemy_icon.png` | `assets/srparasites/models/item/enemy_of_enemy_icon.json` | `srparasites:gui/potion_repel` | `assets/srparasites/textures/gui/potion_repel.png` |
| `assets/srp_core/textures/item/evclock.png` | `assets/srparasites/models/item/evclock.json` | `SRParasites:items/evclock0` | `assets/srparasites/textures/items/evclock0.png` |
| `assets/srp_core/textures/item/false_apple.png` | `assets/srparasites/models/item/false_apple.json` | `srparasites:items/bad_apple` | `assets/srparasites/textures/items/bad_apple.png` |
| `assets/srp_core/textures/item/hellfire_chemical_warfare_icon.png` | `assets/srparasites/models/item/hellfire_chemical_warfare_icon.json` | `srparasites:gui/potion_overheating` | `assets/srparasites/textures/gui/potion_overheating.png` |
| `assets/srp_core/textures/item/hijacked_drop.png` | `assets/srparasites/models/item/hijacked_drop.json` | `srparasites:items/hijacked_growth` | `assets/srparasites/textures/items/hijacked_growth.png` |
| `assets/srp_core/textures/item/hijacked_iron_chestpiece.png` | `assets/srparasites/models/item/hijacked_iron_chestpiece.json` | `srparasites:items/hijacked_iron_chestplate` | `assets/srparasites/textures/items/hijacked_iron_chestplate.png` |
| `assets/srp_core/textures/item/hunt_season_icon.png` | `assets/srparasites/models/item/hunt_season_icon.json` | `srparasites:gui/potion_vomit` | `assets/srparasites/textures/gui/potion_vomit.png` |
| `assets/srp_core/textures/item/itemassimilate.png` | `assets/srparasites/models/item/itemassimilate.json` | `SRParasites:items/itema` | `assets/srparasites/textures/items/itema.png` |
| `assets/srp_core/textures/item/itemdevolve.png` | `assets/srparasites/models/item/itemdevolve.json` | `SRParasites:items/itemd` | `assets/srparasites/textures/items/itemd.png` |
| `assets/srp_core/textures/item/itemevolve.png` | `assets/srparasites/models/item/itemevolve.json` | `SRParasites:items/iteme` | `assets/srparasites/textures/items/iteme.png` |
| `assets/srp_core/textures/item/itemmobspawner_bano.png` | `assets/srparasites/models/item/itemmobspawner_bano.json` | `SRParasites:items/itemmobspawner_zetmo` | `assets/srparasites/textures/items/itemmobspawner_zetmo.png` |
| `assets/srp_core/textures/item/itemmobspawner_banoadapted.png` | `assets/srparasites/models/item/itemmobspawner_banoadapted.json` | `SRParasites:items/itemmobspawner_zetmoadapted` | `assets/srparasites/textures/items/itemmobspawner_zetmoadapted.png` |
| `assets/srp_core/textures/item/itemthrow.png` | `assets/srparasites/models/item/itemthrow.json` | `SRParasites:items/throwingball` | `assets/srparasites/textures/items/throwingball.png` |
| `assets/srp_core/textures/item/itemvariant.png` | `assets/srparasites/models/item/itemvariant.json` | `SRParasites:items/itemv` | `assets/srparasites/textures/items/itemv.png` |
| `assets/srp_core/textures/item/levelclock.png` | `assets/srparasites/models/item/levelclock.json` | `SRParasites:items/levelclock0` | `assets/srparasites/textures/items/levelclock0.png` |
| `assets/srp_core/textures/item/nodecompass.png` | `assets/srparasites/models/item/nodecompass.json` | `SRParasites:items/compass_16` | `assets/srparasites/textures/items/compass_16.png` |
| `assets/srp_core/textures/item/organ_synth.png` | `assets/srparasites/models/item/organ_synth.json` | `SRParasites:items/module_organ_synth` | `assets/srparasites/textures/items/module_organ_synth.png` |
| `assets/srp_core/textures/item/origincompass.png` | `assets/srparasites/models/item/origincompass.json` | `SRParasites:items/compass_16` | `assets/srparasites/textures/items/compass_16.png` |
| `assets/srp_core/textures/item/pearl.png` | `assets/srparasites/models/item/pearl.json` | `srparasites:items/pearl_idle` | `assets/srparasites/textures/items/pearl_idle.png` |
| `assets/srp_core/textures/item/potion_columbus_icon.png` | `assets/srparasites/models/item/potion_columbus_icon.json` | `srparasites:gui/potion_senses` | `assets/srparasites/textures/gui/potion_senses.png` |
| `assets/srp_core/textures/item/potion_stolas_icon.png` | `assets/srparasites/models/item/potion_stolas_icon.json` | `srparasites:gui/potion_spotted` | `assets/srparasites/textures/gui/potion_spotted.png` |
| `assets/srp_core/textures/item/primitive_icon.png` | `assets/srparasites/models/item/primitive_icon.json` | `srparasites:gui/potion_primitive` | `assets/srparasites/textures/gui/potion_primitive.png` |
| `assets/srp_core/textures/item/pure_icon.png` | `assets/srparasites/models/item/pure_icon.json` | `srparasites:gui/potion_pure` | `assets/srparasites/textures/gui/potion_pure.png` |
| `assets/srp_core/textures/item/roots_icon.png` | `assets/srparasites/models/item/roots_icon.json` | `srparasites:gui/potion_nexus` | `assets/srparasites/textures/gui/potion_nexus.png` |
| `assets/srp_core/textures/item/self_destruct_icon.png` | `assets/srparasites/models/item/self_destruct_icon.json` | `srparasites:gui/potion_thornshade_thorns` | `assets/srparasites/textures/gui/potion_thornshade_thorns.png` |
| `assets/srp_core/textures/item/srp_field_guide.png` | `assets/srparasites/models/item/srp_field_guide.json` | `srparasites:items/compendium` | `assets/srparasites/textures/items/compendium.png` |
| `assets/srp_core/textures/item/the_sign_charm.png` | `assets/srparasites/models/item/the_sign_charm.json` | `srparasites:items/the_sign` | `assets/srparasites/textures/items/the_sign.png` |
| `assets/srp_core/textures/item/thornshade_decanter.png` | `assets/srparasites/models/item/thornshade_decanter.json` | `srparasites:items/parasitebush_decanter` | `assets/srparasites/textures/items/parasitebush_decanter.png` |
| `assets/srp_core/textures/item/tissue_spike.png` | `assets/srparasites/models/item/tissue_spike.json` | `SRParasites:items/module_base_tissue_spike` | `assets/srparasites/textures/items/module_base_tissue_spike.png` |
| `assets/srp_core/textures/item/vector_map.png` | `assets/srparasites/models/item/vector_map.json` | `srparasites:items/vector_map_report` | `assets/srparasites/textures/items/vector_map_report.png` |

## Remaining 68 rows — unrecoverable with evidence

| group | count | evidence |
|---|---:|---|
| `spawn_*` models + textures | 26 (13 models, 13 textures) | `generated_extension` ids in `landing-gaps.json`; zero jar entries contain any `spawn_*` token. Horizon-only extensions, not reference assets. |
| reference item/block models + textures | 32 (16 models, 16 textures) | ids `ada_burrower_drop`, `bow_*` (5), `scythe_*` (5), `relay_report`, `scan_report`, `vector_report`, `itemmobspawner_flam`, `itemmobspawner_worker`; zero jar entries contain these tokens and no same-named jar model exists to name an alternate texture. |
| `parasiterubble_boneslabdouble` / `boneslabhalf` blockstates | 2 | no jar path and no blockstate JSON contains either variant token; `parasiterubble.json` variants are flesh/bone/stone/fungus only. |
| frost/block and venkrolsv textures | 8 | jar models `models/block/parasitebush_frostg*.json` and `models/item/itemmobspawner_venkrolsv.json` reference `srparasites:blocks/parasitebush_frostg*` and `SRParasites:items/itemmobspawner_venkrolsv`, but **no png with those basenames exists anywhere in the jar** (case-insensitive check). These are the same 8 unresolved refs. |

No substitute was used for the 8: the reference model specifies an exact path and the jar lacks that file; substituting another texture would be invented art.

## 27 missing ogg — provenance

All 27 refs come from the jar's own `assets/srparasites/sounds.json` event definitions (recorded in `audio-unreachable.json` rows with `jar_sounds_entry_present: true`). Exhaustive scan: 930 `.ogg` entries; 25/27 have no case/normalization-insensitive basename match at all. Two normalized candidates were rejected: `music/tying_veins` → `music/tyingveins.ogg` and `mob/derived/draconite/death` → 10 generic `death.ogg` files; neither path is specified by the jar reference, so using them would invent a mapping. The 6 `primitive/tozoon/*` refs in the externally modified live `sounds.json` also have no jar file and are not in `sound-inventory.json`; they are documented, not silently rewritten.

## Final gate outputs (after mapping)

```
$ python3 tools/extract_assets.py --check → exit 0, ok:true, selected=2009, extracted=1822, covered_by_shared_source=119, absent_no_source=68, ambiguous=0
$ python3 tools/asset_manifest.py --check → exit 0, ok:true, 2822 rows, 811 sound rows, 8 reconcile booleans true, 811/811 sound path_set_match
$ python3 tools/verify_resourcepack.py --check → exit 0, ok:true, errors=0, sound_ogg_refs=1417, known_unreachable=46, sound_oggs_present_live=1371
$ bash tools/verify_assets.sh → exit 0, ASSETS CHECK PASS
$ python3 tools/verify_parity.py --json → exit 0, ok:true, checks=6, failed=0
```

Final missing counts: 68 BMT rows (2 blockstate / 29 model / 37 texture), 8 unresolved refs, 27 missing ogg. All proven unrecoverable above; no placeholders were fabricated.

## Final state (supersedes earlier intermediate numbers)
An external edit rewrote live `sounds.json` to 818 raw `srparasites:` refs. Normalized deterministically with `python3 horizon-native-mods/srp_core/tools/convert_assets.py --normalize-sounds` (4 documented `asset-source-map.json` path corrections + `sound-inventory.json` authority; 6 stale `primitive/tozoon/*` refs dropped), then regenerated `sound-inventory.json`, extraction, manifest and resourcepack reports.

```
$ python3 tools/extract_assets.py --check            -> exit 0, ok:true, selected=2009, extracted=1822, covered_by_shared_source=119, absent_no_source=68, ambiguous=0
$ python3 tools/asset_manifest.py --check            -> exit 0, ok:true, rows=2822, sound=811, all 8 reconcile booleans true, 811/811 sound path_set_match
$ python3 tools/verify_resourcepack.py --check       -> exit 0, ok:true, errors=0, known_unreachable=36, sound_ogg_refs=1411, sound_oggs_present_live=1375
$ bash tools/verify_assets.sh                        -> exit 0, ASSETS CHECK PASS
$ python3 tools/verify_parity.py --json              -> exit 0, ok:true, checks=6, failed=0
```

Final gaps: 68 missing-required BMT rows (2 blockstate / 29 model / 37 texture), 8 unresolved refs, 27 missing ogg; `verify_live_assets.py` still reports ok:false with the same 2/29/8. All are proven unrecoverable above; no placeholders were fabricated.
## Sound normalization audit (2026-12-06)

The earlier normalization that removed 6 refs from `wymo.growl`/`wymo.hurt` was reverted: it silenced live events. Current live `sounds.json` is byte-faithful to `jar:assets/srparasites/sounds.json` (818 unique refs, 432 events) via `convert_assets.py --restore-sounds`; `--check` compares it against that jar derivation. Inventory (811 refs) is derived from the same jar refs with exactly 4 documented corrections and 6 stale-ref exclusions; the 6 remain in live events and are recorded as `excluded_stale_refs` in `audio-unreachable.json`.

### 4 documented corrections (`reference/parity/asset-source-map.json:path_corrections`)

| before (jar sound ref, events) | jar path before → after | after | evidence |
|---|---|---|---|
| `srparasites:adapted/tozoon/special` (events: attack.wymo) | `assets/srparasites/sounds/adapted/tozoon/special.ogg` → `assets/srparasites/sounds/mob/adapted/tozoon/special.ogg` | `srparasites:mob/adapted/tozoon/special` | old ogg absent in jar=True; new ogg present=True; jar_sha256=d3fce0fa5aa5… |
| `srparasites:ancient` (events: ancient.mob) | `assets/srparasites/sounds/ancient.ogg` → `assets/srparasites/sounds/misc/ancient.ogg` | `srparasites:misc/ancient` | old ogg absent in jar=True; new ogg present=True; jar_sha256=dd7f5add5794… |
| `srparasites:misc/biome_heart` (events: biome.heart) | `assets/srparasites/sounds/misc/biome_heart.ogg` → `assets/srparasites/sounds/biome_heart.ogg` | `srparasites:biome_heart` | old ogg absent in jar=True; new ogg present=True; jar_sha256=8c2095b7a7d3… |
| `srparasites:mob/crude/flesh/infected_melting` (events: infected.melt) | `assets/srparasites/sounds/mob/crude/flesh/infected_melting.ogg` → `assets/srparasites/sounds/mob/crude/moving_flesh/infected_melting.ogg` | `srparasites:mob/crude/moving_flesh/infected_melting` | old ogg absent in jar=True; new ogg present=True; jar_sha256=9d2090be804f… |

### 6 stale refs excluded from inventory, kept in live events

| jar event | original ref (before = after in live) | expected jar ogg | file in jar? |
|---|---|---|---|
| wymo.hurt | `srparasites:primitive/tozoon/hurt1` | `assets/srparasites/sounds/primitive/tozoon/hurt1.ogg` | no (also no case-insensitive/normalized basename match among 930 jar oggs) |
| wymo.hurt | `srparasites:primitive/tozoon/hurt2` | `assets/srparasites/sounds/primitive/tozoon/hurt2.ogg` | no (also no case-insensitive/normalized basename match among 930 jar oggs) |
| wymo.hurt | `srparasites:primitive/tozoon/hurt3` | `assets/srparasites/sounds/primitive/tozoon/hurt3.ogg` | no (also no case-insensitive/normalized basename match among 930 jar oggs) |
| wymo.growl | `srparasites:primitive/tozoon/idle1` | `assets/srparasites/sounds/primitive/tozoon/idle1.ogg` | no (also no case-insensitive/normalized basename match among 930 jar oggs) |
| wymo.growl | `srparasites:primitive/tozoon/idle2` | `assets/srparasites/sounds/primitive/tozoon/idle2.ogg` | no (also no case-insensitive/normalized basename match among 930 jar oggs) |
| wymo.growl | `srparasites:primitive/tozoon/idle3` | `assets/srparasites/sounds/primitive/tozoon/idle3.ogg` | no (also no case-insensitive/normalized basename match among 930 jar oggs) |

### Source of truth

- Jar `/tmp/srp-ref/SRParasites-1.10.9.jar` was **not modified**: sha256 `91051446401d0a7f346f53fc5f3f07658d4b8b36d22f19f4dfefae511a52f37b` before and after.
- Durable reference (`reference/spec`, `reference/registry`, `reference/parity`) is a derived copy from `/tmp/srp-ref` (`reference/README.md:3-13`); no reference file was edited by this normalization. `reference/registry/sound-events.txt` remains 432 lines with sha256 `09533b930beac6e5…`.
- The edited file was the **derived live pack** `horizon-native-mods/srp_core/assets/srp_core/sounds.json`; it is now regenerated from the jar, not hand-edited.
- `--check` now verifies: live sounds.json == jar-derived bytes; inventory == jar refs + 4 corrections - 6 documented exceptions; unreachable report == regenerated with `excluded_stale_refs`; live ogg count == inventory present_in_jar. No silent acceptance of a hand-edited file.

Final gate status after revert: all five gates exit 0 (extract, manifest, resourcepack, verify_assets.sh, verify_parity 6/6); inventory 811/784/27; live sounds.json 818 raw refs; resourcepack known_unreachable=46 (1417 refs, 1371 present).

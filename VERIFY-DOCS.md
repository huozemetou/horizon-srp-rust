# VERIFY-DOCS — factual spot-check (2026-12-06)
Read-only check of the three docs against the repo at `/Users/guish/horizon-local/player-game/native/horizon-srp`. No rebuild, no server start.
`python3 tools/verify_parity.py --json` from that directory exited 0 with `ok:true, checks:6, failed:0`; all six results `ok:true`; `counts_disk` = 5 adv / 8 biomes / 386 blocks / 143 declared / 285+13=298 items / 5 ref+47 entity=52 loot / 11 recipes / 432 sound events / 784 ogg / 1898 staged-converted / 55 structures.

| claim | evidence checked | verdict |
|---|---|---|
| BUILD-STATUS §2 warm `cargo build --release` PASS, 0.53 s, 4 warnings | warning anchors exist (lib.rs:18 AtomicBool, :24 Hand, :1181 smoke_options; SDK helpers.rs:46 unused Result); toolchain now rustc/cargo 1.99.1. Timing/exit not reproducible without rebuild. | UNVERIFIABLE |
| BUILD-STATUS rlib `libmod_srp_core.rlib` size 544248 mtime Dec 5 21:58:02 | `stat` on target/release and deps: both 544248 B, same mtime. | CONFIRMED |
| BUILD-STATUS dylib 11871656 B, sha `d8d05688…b938ca`, mtime 23:24:20 | `stat`+shasum match; `native-mods.json` row srp_core has identical sha. | CONFIRMED |
| BUILD-STATUS zombie_hard sha and host dylib size 169042712 | shasum `aae10aae…542575` matches manifest; `stat` host 169042712 B mtime 23:24:16. | CONFIRMED |
| BUILD-STATUS layout: patches-only Cargo.toml, no .cargo config, own [workspace] in srp_core | `cat` confirms patches only; `.cargo` absent; srp_core name/version/edition/dep path as quoted. | CONFIRMED |
| BUILD-STATUS verify_smoke.sh:27 build; static-rustc dylib path lines 108-114; README.md:29 -D warnings | exact lines present; helpers.rs:46 broadcasts unused Result. | CONFIRMED |
| BUILD-STATUS host loader identity/sha/symlink checks; HEAD `a8de75fa…` in host | `native_libraries.rs` lines 26-30,52,62,73,94; `git rev-parse` HEAD matches; `strings` finds HEAD 3x. | CONFIRMED |
| BUILD-STATUS latest.log lines 2,9,20,24,25; mtime 23:24:29; 7 gz logs zero srp_core; older smoke.log at 17:07 | verbatim lines and mtime confirmed; all 7 gz =0; root `smoke.log` 17:07:39 contains REWRITE-GAPS line. | CONFIRMED |
| RECON/PARITY-PLAN: `verify_parity.py` 6/6 PASS | ran documented command: ok:true, failed:0, 6 checks, all true; matches code at :266-271, categories :76-83, staging :163-218, install :221-239, host :242-257. | CONFIRMED |
| verify_parity header usage and `--help` | header :4 says `python3 tools/verify_parity.py [--json]`; `--help` exposes only -h/--json. | CONFIRMED |
| RECON jar 116,798,138 B, sha `91051446…37b`, /tmp/srp-ref still present | `ls`+shasum: 116798138 B and exact sha. | CONFIRMED |
| PARITY-PLAN: durable `reference/` top-level entries exactly 5 | `README.md, parity/, registry/, spec/, srp-ref-report.md` and nothing else. | CONFIRMED |
| RECON: reference/registry has 22 files, ids 143/386/285/432 | 22 entries; nonempty lines entity 143, block 386, item 285, biome 8, sound 432. | CONFIRMED |
| RECON counts.tsv 2728 classes / 700 entity / 930 ogg / 1326 textures / 55 NBT / 2486 lang; 20 lines | counts.tsv exact; biome_ids=7 vs biome-ids.txt=8 (noted in PARITY-PLAN:21). | CONFIRMED |
| PARITY-PLAN spec counts 143/386/285, taxonomy 125/734/44, recipes 11, loot 5+161, adv 5, structures 55 | JSON keys `entity_count/block_count/item_count/…` and taxonomy fields match. | CONFIRMED |
| RECON: spec named files include goal-taxonomy.json/.md/goal-table.rs/declared-rows.rs | all 12 named files exist (count claim checked separately). | CONFIRMED |
| RECON/PARITY-PLAN: 131/143 recovered attributes (6 slots), 138/143 size, 125/143 ai_goals, 18 typed exceptions 10/7/1 | entities.json registry_attributes: 131 recovered for 6 slots, 138 size, 125 ai_goals; lib.rs:197-216 has 18 records (10 ProjectileNoGoals, 4 MobNeedsDecomp + 3 ReferenceOnlyNeedsDecomp = 7, 1 Ambiguous); asserts :2360/:2385. | CONFIRMED |
| PARITY-PLAN:15 goal-table.rs 125 rows text-identical to lib.rs:38-166 | 125 row strings identical; both have 125. | CONFIRMED |
| PARITY-PLAN:48 393 recovered health/dmg/speed slots match SRP_DECLARED, 0 mismatches | parsed 143 declared tuples and all 393 recovered values: 0 mismatches. | CONFIRMED |
| RECON/PARITY-PLAN lib.rs anchors :438/:38/:167/:219/:1268-1500/:1533-1539/:1564/:1595-1603 | all lines hold the named symbols; :1599-1601 declares only max_health/attack_damage/movement_speed. | CONFIRMED |
| REWRITE.md cited ranges :7-8, :16, :18-25, :29-66 exist with quoted content | read directly: old sha at :16, 818-ogg claim at :36, 1864 staged at :52, P6 PASS at :62-66. | CONFIRMED |
| RECON: manifest schema3, 2828 rows (407/935/667/817/1/1), 2826 unverified + 2 repo-authored, 2684 rows_with_live | `assets-manifest.json` summary exact. | CONFIRMED |
| RECON/PARITY-PLAN: BMT satisfied 1898, missing 111 (2/29/80), gaps 31 = 18+13 | manifest summary + `landing-gaps.json` totals; appendix 18 and 13 id lists match rows exactly. | CONFIRMED |
| RECON: extraction stored 1968 selected / 1743 extracted / 119 shared / 106 absent / 0 ambiguous | `extraction-report.json` summary exact (see regeneration verdict below). | CONFIRMED |
| RECON: conversion 1802 in / 1896 converted / 119 variants / 0 invalid / 8 missing refs | `conversion-report.json` totals exact. | CONFIRMED |
| RECON: promotion 1898 (405 blockstate/906 model/587 texture), local-only | `promotion-report.json` totals exact. | CONFIRMED |
| RECON: sound inventory 432/811/784/784/0 and audio-unreachable 27 (26+1) | both JSON reports exact; `audio-promotion-report.json` promoted 784, missing 27. | CONFIRMED |
| RECON: resourcepack-validation.json stored errors 0, known_unreachable 42, lang_ok true | stored report exact (42 = 8 texture + 34 sound refs from 33 paths). | CONFIRMED |
| PARITY-PLAN: 2327 of 2486 lang keys absent, 159 live | live `lang/en_us.json` = 159 keys; counts.tsv lang_keys 2486. | CONFIRMED |
| PARITY-PLAN: DASHBOARD 75.5%, models weight 0.00; RECON item 11 stale docs | DASHBOARD.md:24,28 and :20/:22; ASSET-CONVERSION.md:16-17; REWRITE.md:16/:36 all stale as claimed. | CONFIRMED |
| PARITY-PLAN mapping/citation surfaces: mapping.md:5-19,25-55; asset_manifest.py:329-340,345-376,551-560,563-569,590-614; verify_resourcepack.py:219-249,254-275; verify_smoke.sh:151-165 | all cited line ranges contain the described logic. | CONFIRMED |
| PARITY-PLAN: promote/convert_assets/convert_model_assets --check PASS | reran: all three exit 0 (`CHECK PASS`/`CONVERT CHECK PASS`). | CONFIRMED |
| RECON: reference/spec `(11 files)` | directory has 12 files (the 11 listed + declared-rows.rs); count is off by one. | WRONG |
| RECON: reference/parity `(28 files)` | directory has 26 files; full listed set exists, no extra 2. | WRONG |
| RECON gap 12: `verify_parity.py:22` hard-codes host dylib path | hard-coded FRESH_HOST is at :20; :22 is blank. | WRONG |
| PARITY-PLAN:57,74 `33 unextractable ogg` | sound-inventory.json missing_in_jar=27, audio-unreachable.json unreachable_count=27 (26+1); LANDING.md:17 also says 33/26+7. | WRONG |
| PARITY-PLAN:95 `verify_live_assets.py` ok:true, zero unresolved | reran: `ok:false`, 8 unresolved refs, 2 missing blockstates, 29 missing item models. | WRONG |
| RECON:69 attributes `784 live ogg` to resourcepack-validation.json | that report has no 784 field (sound_oggs_present_live=1375, sound_ogg_refs=1417); 784 comes from sound-inventory.json. | WRONG |
| PARITY-PLAN §4 LANDING.md line citations (:11 manifest, :12 assets, :13 audio, :14 promotion/smoke, :29 limits) | LANDING.md actually: :8 resourcepack, :9 parity, :10 assets, :11 audio, :12 promotion, :13 smoke, :21 limits; :14 blank. | WRONG |
| RECON:148 / PARITY-PLAN:49,94 `verify_resourcepack.py --check` PASS | reran: MISMATCH, exit 1, regenerated known_unreachable=36 / sound_oggs_present_live=1381 vs stored 42/1375. | STALE |
| RECON:152 / PARITY-PLAN:93 `asset_manifest.py --check` PASS | reran: `MISMATCH: manifest is not byte-identical to regenerated output`, exit 1. | STALE |
| RECON:149 / PARITY-PLAN:96 `bash tools/verify_assets.sh` PASS | reran: `ASSETS CHECK FAIL: asset_manifest.py --check`, exit 1. | STALE |
| RECON:150 `extract_assets.py --check` deterministic; :62 "currently produced" 1968/1743/119/106 | reran: MISMATCH, exit 1; regenerated selected=111, extracted=0, absent=111 vs stored report. | STALE |
| RECON:15 no official 1.20.x/1.21.x SRP release | only repo assertion is REWRITE.md:7; no external source available to confirm. | UNVERIFIABLE |
| PARITY-PLAN:99 `verify_smoke.sh` PASS exit 0 / BUILD-STATUS "no server started by this check" | pre-existing latest.log shows decl=143/143 and Done, but script exit and process history cannot be rerun read-only. | UNVERIFIABLE |

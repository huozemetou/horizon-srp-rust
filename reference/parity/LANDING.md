# SRP mod landing (final rerun verified 2026-12-06; supersedes earlier doc syncs)

## Landed state (gate-proven)
- Native mod: `libmod_srp_core.dylib` sha256 `b78357a03e4d62dda3ff88eaab9105acdb45e6217c73e02a439f22af49a59bb7`, pinned in `native-mods.json`; `zombie_hard` sha `b21802f4af13…`. Evidence: `native-mods.json`, `verify_parity.py --json`, `/tmp/srp-smoke-closed.log`.
- Live smoke: the stale derived cache `smoke-game/.horizon-cache/mod-content` was deleted, then after the palette fix `bash tools/verify_smoke.sh /tmp/srp-smoke-palette.log` → `SMOKE PASS`, `decl=143/143`, `Done (8.732s)`, `content from 2 mod(s)`, `41284 block states / 2342 items / 67 biomes`, zero refusals/SRP WARN.
- Live data: entities 143/143; **387** blocks (deadblood recovered as the 387th); items 285 spec + 13 `spawn_*` extension; recipes 11, advancements 5 and loot tables 5 reference + 47 entity are **loadable**; attributes: 6 living slots + size wired for all 143; goals: 8/8 newly recovered lists applied, 13/13 intents wired. 55 staged structures = 12030/12030 NBT cells, 0 unresolved palette states; 283 required item models all present.
- Live assets: 2778 files = 409 blockstate + 931 resourcepack models (933 live) + 649 png texture + 785 ogg (+ `lang/en_us.json`, `sounds.json`). Evidence: `reference/parity/resourcepack-validation.json`, `assets-manifest.json`, `verify_live_assets.py`.
- Static gates: `verify_parity.py --json` 6/6 failed=0; `verify_data_schema.py` errors=[] and 0 unregistered palette states (new guard); `asset_manifest.py --check` 2842 rows, 8 reconcile booleans true; `verify_resourcepack.py --check` errors=0 known_unreachable=41; `verify_assets.sh` PASS; `extract_assets.py --check` rows=2842 missing_required=8 ambiguous=0; `convert_assets.py --check` 811/785/26; `promote_assets.py --check` 1991 promoted, gaps=8; `cargo test --offline --release` 13 passed/0 failed. Exact outputs: `/tmp/srp-final2-gates/g1..g8.out`.

## Remaining exceptions (exact, with evidence)

| exception | exact evidence | why it remains |
|---|---|---|
| 8 texture refs: 7 `parasitebush_frost*` + 1 `itemmobspawner_venkrolsv.png` | `tools/verify_live_assets.py` → `ok:false`, `unresolved_srp_core_refs:8`; `reference/parity/promotion-unresolved.json`; `ASSET-CLOSURE.md` §4 | Jar/CFR exhaustive search found no source; 0 missing blockstates, 0 missing item models, 283 required item models present. No invented art. |
| 26 missing ogg / 41 known_unreachable | `reference/parity/audio-unreachable.json`; `sound-inventory.json:totals` (811 unique / 785 present / 26 missing); `verify_resourcepack.py --check` (41 unreachable); `ASSET-CLOSURE.md` §5 | 26 jar events have no jar ogg; 6 stale `primitive/tozoon/*` refs remain; no silence substituted. Audible playback unverified. |
| 5 block-entity NBT tags in 2 structures (`dh_village_blacksmith`: chest + 2 infested furnaces; `meteor`: 2 dermoid cysts) | `ASSET-CLOSURE.md` §5a; `ENGINE-CLOSURE.md` | All `Items` lists are empty; host exposes only read-only `ServerHost::structure_template`, no mod-facing block-entity NBT payload path. |
| No mod-facing natural worldgen template registration | `host/world_edit.rs:104-121` read-only `structure_template`; `world/structure_type.rs:55-72` code-driven `StructureType` only | 55 definitions and 12030 cells exist; engine cannot register parsed NBT as a worldgen template from the mod. |
| Custom effect ids / item cooldowns missing | `ENGINE-CLOSURE.md` remaining gaps 3 & 5 | No effect data kind or mod-facing cooldown write; wither/poison/blindness/hunger are nearest vanilla analogues. |
| 10 non-living projectile exception records | `BEHAVIOR-PARITY.md`; `SRP_UNRECOVERED` | Typed projectile records with no living goal list; motion/fuse/detonation use recovered classes and real host APIs. |
| GUI visual fidelity / audible playback unverified | offscreen/headless tests only | No normal GUI eyeball or audio assertion. |
| ARR licensing / local-only | Modrinth `LicenseRef-All-Rights-Reserved` vs bundled MIT; 930 zapsplat-credited sounds; manifest `license_status:unverified`, `distribution_scope=local-only` | Derived facts allowed locally by owner request; no redistribution clearance. |
| Structure palette registration (closed) | Before: `/tmp/srp-console4.log` `698/804, 106 refused` from rotated `half=bottom`/`axis=y|z` states outside declared `state_properties`. After: `/tmp/srp-console5.log` `804/804 blocks written`, 0 refused; `verify_data_schema.py` reports 0 unregistered states. | Root cause fixed in block data + live blockstate variants; static generator still 12030/12030 cells. |

## Correct commands (final rerun)

```sh
cd player-game/native/horizon-srp
python3 tools/extract_assets.py --check
python3 tools/asset_manifest.py --check
python3 tools/verify_resourcepack.py --check
bash tools/verify_assets.sh
python3 tools/verify_parity.py --json
python3 tools/verify_data_schema.py
python3 horizon-native-mods/srp_core/tools/convert_assets.py --check
python3 tools/verify_live_assets.py
cd horizon-native-mods/srp_core && cargo test --offline --release
# smoke needs the stale derived cache cleared first; never touch saves/config:
# rm -rf smoke-game/.horizon-cache/mod-content
# cd ../.. && bash tools/verify_smoke.sh /tmp/srp-smoke-closed.log
```

Status note: client rendering is verified (fresh offscreen world, 41284 block states, zero SRP warnings/refusals); in-game audio and GUI fidelity are **not** claimed. Everything marked LANDED above is backed by the passing gates or real console/client logs in `FINAL-CLOSURE.md`.

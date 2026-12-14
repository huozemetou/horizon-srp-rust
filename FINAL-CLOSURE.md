# FINAL-CLOSURE.md — SRP closure and final verification (2026-12-06, palette fix)

## Scope
Reference: SRParasites 1.10.9 jar sha256 `91051446401d0a7f346f53fc5f3f07658d4b8b36d22f19f4dfefae511a52f37b`.
Project: `player-game/native/horizon-srp` on Horizon 26.3 / native `srp_core`.
All numbers below are from the final rerun after closing the structure-palette registration gap.

## Static matrix (exact outputs in `/tmp/srp-final3-gates/g1..g9.out`)
| Gate | Exit | Verified key result |
|---|---:|---|
| `python3 tools/extract_assets.py --check` | 0 | `ok:true`; rows=2842, selected=2029, missing_required_selected=8, staged_only=2021, extracted=1845, shared=121, absent_no_source=49, derivable_generated=14, ambiguous=0 |
| `python3 tools/asset_manifest.py --check` | 0 | `ok:true`; 387 blocks, 298 items, rows=2842, rows_missing_required=8 (all texture), 8 reconcile booleans true, sound count/path crosscheck true; manifest regenerated after adding blockstate variants |
| `python3 tools/verify_resourcepack.py --check` | 0 | `ok:true`; blockstates=409, models=931, textures=649, events=432, ogg_refs=1417, live_ogg=1376, errors=0, known_unreachable=41 |
| `bash tools/verify_assets.sh` | 0 | `ASSETS CHECK PASS`; staged_converted=1991; live_ogg=785, missing_in_jar=26, unique_ogg=811 |
| `python3 tools/verify_parity.py --json` | 0 | `ok:true`, checks=6, failed=0; blocks=387/387, entities=143, items=298, structures=55; srp_core sha `b78357a03e4d` |
| `python3 tools/verify_data_schema.py` | 0 | `ok:true`, errors=[]; recipes=11, advancements=5, loot_reference=5, structures=55, blocks=387, items=298, **palette_states_checked=123, palette_states_unregistered=0** (new check) |
| `python3 horizon-native-mods/srp_core/tools/convert_assets.py --check` | 0 | `CHECK PASS`; events=432, unique_ogg=811, present/live=785, missing_in_jar=26, staged_ogg=0 |
| `python3 tools/verify_live_assets.py` | 1 (expected) | `ok:false`; 0 missing blockstates, required_item_models=283, missing_item_models=0, unresolved_refs=8 |
| `cd horizon-native-mods/srp_core && cargo test --offline --release` | 0 | `test result: ok. 13 passed; 0 failed`; 0 doc-tests |

The 8 unresolved refs are 7 `parasitebush_frost*` textures + 1 `itemmobspawner_venkrolsv.png` (jar-absent, CFR-verified).

## Root cause and fix of the structure-palette gap
- The 106 `ballbig` refusals came from exactly 3 state strings in the runtime log: `srp_core:parasitestainslabhalf_sflesh[half=bottom,variant=sflesh]` (28 logged), `srp_core:parasitetrunk_tree[axis=y,variant=tree]` (52 logged), `srp_core:parasitetrunk_tree[axis=z,variant=tree]` (26 logged). The plugin's `note_block_fail` caps logging at 128 entries; the 106 placements are the full count.
- They are **not** deadblood or a level>1 normalization issue. The generator rotates NBT `half=top` to `bottom` and `axis=x` to `y`/`z`, but the block data declared only `half: [top]` and `axis: [x]`, so the host registry never registered the rotated states. The old generator check only rejected empty palette strings, so it reported 0 unresolved while runtime `block_state_id` refused them.
- A new static check in `tools/verify_data_schema.py` builds the legal state set from each block's `state_properties` (booleans take true/false) plus live blockstate variants and validates every `/setblock` string in `src/srp_structures.rs`. Before the fix it found 9 bad states across all structures (the 3 above plus 5 other `half=bottom` slabs and `parasitetrunk_deadhead[axis=y|z,variant=deadhead]`); after the fix `palette_states_unregistered=0`.
- Fix (data, not a fake substitution): expanded `state_properties` to `half: [top,bottom]` for `parasiterubbleslabhalf_stone` and `parasitestainslabhalf_{dirt,mud,sflesh,spore}`, and `axis: [x,y,z]` for `parasitetrunk_tree` / `parasitetrunk_deadhead`; added the matching live blockstate variants using the existing `_bottom` slab models and the existing trunk/deadhead-rare models (`axis=y` unrotated, `axis=z` `x=90`). Manifest regenerated. No new art or block ids were invented; block count stays 387.

## Smoke (fresh derived cache)
Only `smoke-game/.horizon-cache/mod-content` was deleted (the old cache was pre-deadblood and reported 41244); `bash tools/verify_smoke.sh /tmp/srp-smoke-palette.log` rebuilt cache `7aacc625432da8cc` with exit 0, `SMOKE PASS`, `deployed: srp_core=b78357a03e4d, zombie_hard=b21802f4af13`, `decl=143/143`, `Done (8.732s)`.
- `log:15` `content from 2 mod(s)`; `log:20` `resources loaded in 5.5s; 41284 block states, 2342 items, 67 biomes; 5 worker threads`. The new registered variants raise the count from 41260 to 41284.
- Full sha `b78357a03e4d62dda3ff88eaab9105acdb45e6217c73e02a439f22af49a59bb7` = disk `libmod_srp_core.dylib` = `native-mods.json:5`.
- Zero `refus|not one of|not loaded` lines, zero SRP WARN/ERROR; only the pre-existing vanilla `ambient_entity_effect` note.

## Runtime console commands (real output)
With an offscreen client joined to a throwaway offline server (`/tmp/srp-console5.log`, offline warning only from the /tmp config copy):
- `srp structures` -> 55 ids.
- `srp structure ballbig 0 10 0` -> **`804/804 blocks written`**, 0 refused; zero `block write skipped` lines.
- `srp projectile orbboom 0 20 0` -> `projectile orbboom spawned as #326 at [0.0, 20.0, 0.0]`.
- `srp status` -> `Phase 0 (Dormant) day=0 kp=0 ep=0 nodes=1 scent=0`.
Before the fix (same command, same loaded-column setup) it was `698/804 blocks written, 106 refused`; with no joined player, columns are unloaded and the command reports `0/804`.

## Offscreen client (fresh world, fresh throwaway dirs)
`/tmp/srp-palclient-report.json`: exit 0, `error:null`, 822 frames, 49 chunks, 881 meshed sections; `/tmp/srp-palclient.log:15` `content from 2 mod(s)`, log:37 `41284 block states / 2342 items / 67 biomes`; zero `warn|error|fail|refus|not loaded|panic` lines.

## Final facts
- 387 blocks (deadblood is the recovered 387th), 298 items, 143/143 entities; 55 structures / 12030 of 12030 NBT cells / 0 unresolved palette strings / 0 unregistered palette states; 283 required item models present; **41284** client block states / 2342 items.
- Structure placement now matches static data: `ballbig` 804/804, 0 refused. Projectile spawn confirmed.
- Remaining assets: exactly 8 texture refs (7 frost-bush + 1 venkrolsv, jar-absent), 26 missing ogg / 41 known_unreachable. License remains `unverified`, `local-only`.

## Honest remaining floor
- 5 block-entity NBT tags in 2 structures (empty `Items`; read-only host API).
- No mod-facing natural worldgen template registration; custom effect ids and item cooldowns not registered.
- GUI visual fidelity and audible playback unverified; ARR license is local-only; generators still read volatile `/tmp/srp-ref`.

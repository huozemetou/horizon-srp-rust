# Parity dashboard (verified state, 2026-12-06)

Statuses are gate-backed only: `loadable` = JSON in a loader path and accepted by `tools/verify_data_schema.py`; `live` = present on disk with a passing gate; `staged-not-loadable` = evidence exists but no loader path/API. No single weighted score is asserted; the stale 75.5% formula is retired because it counted staged ids as present and gave models weight 0.00.

| category | reference count | current | status | evidence / note |
|---|---:|---:|---|---|
| entities | 143 | 143 | live | `decl=143/143`; 6 living attribute slots + size wired for all 143; 131/143 values recovered, 12 documented vanilla defaults. |
| AI goals | 143 | 133 | applied | 125 earlier + 8 newly recovered goal lists wired; `SRP_UNRECOVERED` = 10 typed non-living projectile records. All 13 intents wired; target/breed/projectiles per `BEHAVIOR-PARITY.md`. |
| items | 285 spec | 298 disk | live | 285 non-spawn + 13 `spawn_*` extension items. |
| blocks | 387 | 387 | live | 387/387 generated. |
| biomes | 8 | 8 | staged-not-loadable | biome JSON is not a loader data kind. |
| dimensions | 0 | 0 | absent | no dimension data kind. |
| projectiles | 13 | 13 | live / behavior wired | 13 entity types + 13 throw items; explosion griefing, toxic clouds and custom flight use real host APIs (`ENGINE-CLOSURE.md`); 10 non-living projectile records remain typed exceptions. |
| GUIs | 0 | 0 | absent | no mod-facing custom screen/widget API. |
| spawns | 65 | 0 | absent | no spawn data parity. |
| recipes | 11 | 11 | **loadable** | `srp_core:recovered_recipe` custom kind registered in `src/lib.rs`; exact recovered facts, read-only (no invented grid semantics). |
| loot | 5 reference | 5 reference + 47 entity | **loadable** | `loot_hooks.json` converted to 26.3 schema; `srp_core:random_chance_with_looting` implemented by `Hooks::loot_condition`; 166 config entries staged. |
| advancements | 5 | 5 | **loadable** | exact jar JSON `parent`/`display`/`criteria`; icon `{"id":...}`; `minecraft:impossible` triggers are reference placeholders. |
| structures | 55 | 55 | staged-not-loadable | 12030/12030 NBT cells, 0 unresolved strings and 0 unregistered palette states (new static check); no natural-worldgen template-registration API. Console placement wrote 804/804 `ballbig` cells, 0 refused. |
| sounds | 432 events | 432 + 785 ogg | live / 26 missing | 811 unique ogg refs, 785 present/live; 26 missing with provenance; 41 known_unreachable. |
| lang | 2486 | 159 | partial | 159 live keys, 2327 absent, 1 staged conversion manifest. |
| assets | 1676 models + 1326 textures | 2778 live files | local-only | 409 blockstate + 931 resourcepack models (933 live) + 649 png + 785 ogg; 8 BMT rows missing (all texture); 8 unresolved refs; 283 required item models all present. |

Live smoke: stale derived cache `smoke-game/.horizon-cache/mod-content` was deleted first, then after the palette fix `bash tools/verify_smoke.sh /tmp/srp-smoke-palette.log` → **SMOKE PASS**, `decl=143/143`, `Done (8.732s)`, `content from 2 mod(s)`, `41284 block states / 2342 items / 67 biomes`, zero refusals. Deployed sha256 `b78357a03e4d62dda3ff88eaab9105acdb45e6217c73e02a439f22af49a59bb7` = disk = `native-mods.json`. See `FINAL-CLOSURE.md`.

Gate status (final rerun, exact outputs `/tmp/srp-final2-gates/g1..g8.out`): `verify_data_schema.py` ok true (recipes=11, advancements=5, loot=5, structures=55, blocks=387, items=298, palette_states_checked=123, palette_states_unregistered=0, errors=[]); `verify_parity.py --json` ok true 6/6, failed=0; `asset_manifest.py --check` ok true (2842 rows, 8 reconcile booleans true, count/path sound crosscheck true); `verify_resourcepack.py --check` ok true (409 blockstates / 931 models / 649 png, 1417 refs / 1376 live, errors=0, known_unreachable=41); `verify_assets.sh` PASS (785 live ogg, 26 missing); `extract_assets.py --check` ok true (rows=2842, selected=2029, missing_required=8, ambiguous=0); `convert_assets.py --check` PASS (811 refs / 785 present / 26 missing); `promote_assets.py --check` exit 0 (1991 promoted, gaps=8). `verify_live_assets.py` exits 1 as expected (`ok:false`: 0 missing blockstates, 283 required item models all present, 8 unresolved texture refs).

Sources: `ASSET-FIX.md`, `CONTENT-PARITY.md`, `BEHAVIOR-PARITY.md`, `SMOKE-READY.md`, `VERIFY-DOCS.md`, `counts.json`, `gap_by_category.json`, `verify_parity.py`, `verify_data_schema.py`.

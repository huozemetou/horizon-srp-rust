# CONTENT-REF-FIX.md — thrown entity refs and /srp summon (2026-12-06)

## Root cause

The package was rejected a second time by a different cross-reference:

```
Horizon: mod srp_core content not loaded: data/srp_core/horizon/entity_type/biomass.json:
  item "srp_core:biomass" is not one of this mod's items
```

(`/tmp/srp-smoke-assets.log:15`; same reject-and-continue path as before at
`horizon/crates/horizon-client/src/game/modding/mods/mod.rs:785-789`.)

All 13 files in `data/srp_core/horizon/entity_type/` are thrown types
(`template: minecraft:snowball`). The loader requires their `item` to be an
item **declared by this mod**: `horizon/crates/horizon-mod-package/src/content.rs:1388-1408`
says a thrown type "names the item that throws it", checks `ids.contains(item)`,
and also refuses one item used by two thrown types. The generator wrote
`srp_core:<entity_id>` but declared only `spawn_<entity>.json` items
(`horizon-native-mods/srp_core/tools/gen_projectile_types.py:71,75`), so all 13
refs pointed at nonexistent items.

## Contract evidence (not silenced)

- `horizon/crates/horizon-mod-package/src/content.rs:1352-1357`: a living type
  must have **no** `item` or `damage`; only thrown types carry one. The 13
  files are all `minecraft:snowball`, so `item` is the throwable item.
- `reference/registry/entity-ids.txt`: the 13 ids (biomass, bomb, …) are entity
  ids. `reference/registry/item-ids.txt` (285 ids) contains **none** of them, so
  declaring a new `biomass` item would invent SRP data.
- The mod already declares 13 matching throwable items,
  `item/spawn_<entity>.json`, each `minecraft:snowball`, created by the same
  generator. They are the only honest "item that throws it" in this package.
- `SRP_DECLARED` (`src/lib.rs:546`) is generated from the same 143 reference
  entity ids; every summoned type therefore has a registered `srp_core:` id.

Fix: each `entity_type/<id>.json` now says `srp_core:spawn_<id>`; the source
generator emits and validates that form. Item ids stay 1:1 with the derived
`spawn_*` declarations, and no throw-item is shared.

## /srp summon

Two bugs: `<type:word>` is a parsed argument in `event.command.arguments`, not
a literal path segment in `event.command.literals`
(`horizon/crates/horizon-mod-vocab/src/command/mod.rs:140-154`), so
`literals.get(2)` was always absent and the handler defaulted to the unregistered
`rupter_stand_in`; `summon_srp` then silently spawned its vanilla template.

- `horizon-native-mods/srp_core/src/lib.rs:2583`: read
  `event.command.argument("type")` as `CommandArgumentValue::String`.
- `src/lib.rs:1179` `resolve_summon_kind()`: bare reference ids and
  descriptive aliases (`rupter_stand_in`→`rupter`,
  `primitive_*`→`pri_*`, `adapted_*`→`ada_*`,
  `assimilated_human`→`sim_human`, …) are resolved only when the target is in
  `SRP_DECLARED`; reference lang names in
  `reference/registry/lang-entity-value-map.txt` justify each mapping.
  Unknown names get `unknown SRP type` feedback instead of a vanilla creeper.
- `src/lib.rs:2596`: the command now calls `host.summon` with the resolved
  `srp_core:` id and never falls back to a vanilla stand-in.

## New static check

`tools/verify_data_schema.py:77-154` now checks the loader's cross-references:

| Class | Checked | Result |
| --- | ---: | --- |
| entity_type → declared item (`item` must exist, one item per thrown type) | 13 | ok |
| entity_type templates against the loader's 7 allowed templates | 13 | ok |
| item templates are vanilla `minecraft:` ids | 298 | ok |
| block templates are vanilla `minecraft:` ids | 386 | ok |
| item `crafting_remainder` refs | 0 | no violations |
| block `wall_block` refs | 0 | no violations |
| duplicate block/item ids | 0 | ok |
| sound event refs (checked by `verify_resourcepack.py`) | 1417 | 0 unexpected broken refs |

Command: `python3 tools/verify_data_schema.py` → `"ok": true`,
`entity_type_item_refs=13`, `errors=[]`.

## Commands and results (no server started)

| Command | Result |
| --- | --- |
| `python3 horizon-native-mods/srp_core/tools/gen_projectile_types.py` | 13/13 entity types regenerated, `validation: OK` |
| `python3 tools/verify_data_schema.py` | exit 0, ok=true, 13/13 item refs resolve |
| `python3 tools/extract_assets.py --check` | exit 0, 2009 selected, 68 known gaps |
| `python3 tools/asset_manifest.py --check` | exit 0, 811/811 sound crosscheck |
| `python3 tools/verify_resourcepack.py --check` | exit 0, errors=0 |
| `bash tools/verify_assets.sh` | ASSETS CHECK PASS (includes `convert_assets.py --check`) |
| `python3 tools/verify_parity.py --json` | ok=true, failed=0 |
| `python3 horizon-native-mods/srp_core/tools/convert_assets.py --check` | CHECK PASS |
| `cd horizon-native-mods/srp_core && cargo build --offline --release` | EXIT=0, 4 pre-existing warnings, 3.55s |

## Residual cross-reference risks

- Sound: 38 of 1417 refs still have no live ogg (28 documented jar-unreachable,
  10 not shipped), plus 8 unresolved texture refs; all are explicitly known and
  do not reject the package.
- Advancement parents, loot table names and staged biome/structure refs are not
  validated by the mod-content loader's wholesale-reject path; they remain
  documented parity gaps, unchanged.
- `native-mods.json` still pins the previously installed `libmod_srp_core.dylib`.
  `tools/verify_smoke.sh:27-46` rebuilds and repackages the dylib with a fresh
  hash before the server run; no server was started here.
- Runtime confirmation (entity load and actual spawn) needs the separate smoke.

# SRP 1:1 parity matrix — schema & edit protocol

Baseline generated from the CURRENT port only at
`player-game/native/horizon-srp/horizon-native-mods/srp_core`. No repository files were changed.
This directory is shared by two workstreams; **edit only your own columns**.

## Files

| file | contents |
|---|---|
| `current_entities.csv` | one row per `SRP_DECLARED` entry (`src/lib.rs:193-248`) |
| `current_blocks.csv` | one row per `data/srp_core/horizon/block/*.json` |
| `current_items.csv` | one row per `data/srp_core/horizon/item/*.json` |
| `current_misc.csv` | loot tables, recipes, lang keys, commands, hooks |
| `counts.json` | per-category counts, `total_ids`, and source-path map |
| `parity.md` | the 15-section checklist that both workstreams update |

## CSV schemas

All CSVs are UTF-8, comma-delimited, RFC-4180 quoting, header on row 1.

- `current_entities.csv`: `id, template, hp, dmg, speed, width, height, source`
  - `id` = `srp_core:<declared path>`; `template` = vanilla entity template;
    `source` = `file:line` in `src/lib.rs`.
- `current_blocks.csv`: `id, template, properties_json, source`
  - `properties_json` = compact JSON object (sorted keys); `source` = repo-relative file path.
- `current_items.csv`: `id, template, rarity, source`
  - `rarity` is empty when the JSON declares none.
- `current_misc.csv`: `category, id, detail`; `category` is one of
  `loot_table`, `recipe`, `lang`, `command`, `hook`.
  - `loot_table` / `recipe`: `id` = path under `data/srp_core/` without `.json`;
    `detail` = compact JSON (`{"type":...,"pools":N}` for loot,
    `{"type":...,"result":...}` for recipes).
  - `lang`: `id` = full translation key; `detail` = `en_us.json` value.
  - `command`: `id` = literal command string; `detail` = `src/lib.rs:<line>`.
  - `hook`: `id` = `impl Hooks for Mod` method name; `detail` = `src/lib.rs:<line>`.
- `counts.json`: `entities`, `blocks`, `items`, `loot_tables`, `recipes`,
  `lang_keys`, `commands`, `hooks`, `total_ids`, `source`, `sources` (map of
  category to source glob/range). Counts describe the current port snapshot.

## parity.md schema

Sixteen `##` sections in this order: Entities, Items, Blocks, Biomes,
Dimensions, AI, Projectiles, GUIs, Spawns, Loot, Recipes, Advancements, Structures,
Sounds, Lang, Models. `Structures` was added in the reference round (55 `.nbt` ids). Each has this exact header and separator:

```
| id | reference source | current status (absent/template/partial/implemented) | owner workstream | notes |
|---|---|---|---|---|
```

Column ownership — do not edit another workstream's column:

| column | owner | rules |
|---|---|---|
| `id` | shared, stable | Never rename or delete a pre-filled row. Append new ids sorted within the section. Prefix content ids with `srp_core:`. Escape `|` as `\|` in any cell. |
| `reference source` | **Reference workstream only** | Leave blank until reference evidence is found. Fill with `path:line` (or `ref:<id>`) from the reference implementation. Currently blank everywhere by design. |
| `current status` | **Current-port workstream** | Describes the CURRENT port, not parity. One of the four values below. |
| `owner workstream` | Main / assigner | `unassigned` until assigned; then the owning workstream name. |
| `notes` | append-only, shared | Append text prefixed `CURRENT:` or `REFERENCE:`; never rewrite or delete another workstream's text. |

Status vocabulary:

- `absent` — no counterpart exists in the current port.
- `template` — current port uses a vanilla template or stub rather than a 1:1 replica.
- `partial` — some mechanics exist but are incomplete (code-only ids, missing data).
- `implemented` — current-port data/code for the id is present; parity still requires
  comparison with `reference source`.

Pre-filled ids carry a `notes` entry pointing at the current-port file/line; empty
sections (Biomes, Dimensions, Projectiles, GUIs, Advancements, Sounds, Models) have
no current ids yet — keep their header and add rows as ids are discovered. AI and
Spawns use code-only ids (`srp_core:goals/...`, `srp_core:spawn/...`) because no data
files exist for them.

## Conflict-free update procedure

1. Change only your owned column(s); one cell edit per row.
2. Never reorder rows, change headers, or regenerate `parity.md` over existing edits —
   the CSVs and `counts.json` are read-only snapshots of the baseline.
3. If both workstreams need the same new id, Reference adds the row with `id` +
   `reference source`; Current fills `current status` and `notes` afterwards.
4. To add a new id, insert a full 5-column row in sorted position within its section.
5. Parity is derived by comparing `reference source` to `current status`/`notes`;
   do not add a separate "parity" column.

## Reference round (added)

- `gap_by_category.json` / `gap_by_category.md`: reference count, current count, matched ids, missing/extra counts and coverage per category.
- `mapping.md`: naming differences and proposed current ↔ reference id equivalences (proposals only; neither side renamed).
- `parity.md`: `reference source` now uses `srp-ref/registry/<file>#<id>` (structures: `srp-ref/asset-files.txt#<asset path>`). Current rows with a proposed equivalence carry that source; reference-only rows use `srparasites:<id>` (or `srparasites:<category>/<id>` for classes/structures), status `absent`, blank `current status` evidence and `unassigned` owner. Reference workstream owns the `reference source` column; do not overwrite filled values without updating `mapping.md`.

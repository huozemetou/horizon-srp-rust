# Coverage by category

ID-presence view (regenerated 2026-12-05, Batch A). See JSON for notes.

| category | reference count | current count (disk) | matched ids | missing ids | extra ids | coverage % | status |
|---|---:|---:|---:|---:|---:|---:|---|
| entities | 143 | 143 | 143 | 0 | 0 | 100.0% | present |
| items | 285 | 298 | 285 | 0 | 13 | 100.0% | present |
| blocks | 387 | 387 | 387 | 0 | 0 | 100.0% | present |
| biomes | 8 | 8 | 8 | 0 | 0 | 100.0% | staged-not-loadable |
| sounds | 432 | 432 | 432 | 0 | 0 | 100.0% | registered-not-shipped |
| recipes | 11 | 11 | 0 | 11 | 11 | 0.0% | present |
| loot | 5 | 52 | 0 | 5 | 52 | 0.0% | present |
| advancements | 5 | 5 | 5 | 0 | 0 | 100.0% | present |
| structures | 55 | 55 | 55 | 0 | 0 | 100.0% | staged-not-loadable |

Notes:
- **entities**: ID presence: 143/143 declared in src/lib.rs match reference/spec/entities.json + declared-rows.rs. Behavior parity is PARTIAL (see REWRITE.md).
- **items**: ID presence: 285/285 spec non-spawn items generated + 13 spawn items = 298 total disk JSONs. Extra 13 are spawn_* items (not in spec item list).
- **blocks**: ID presence: 387/387 spec blocks generated.
- **biomes**: 8/8 staged JSONs under staging/biome/; biome JSON is not a loader data kind (staged-not-loadable).
- **sounds**: 432/432 sound events registered in assets/srp_core/sounds.json; 0 .ogg files shipped (staged-not-loadable / missing audio assets).
- **recipes**: Reference recipes have no stable string ids in spec (id=null; 11 recipe entries). 11 recipe JSONs generated on disk. No shared id space for name matching (structural 0% name-match, not missing data).
- **loot**: Reference loot has 5 spec tables (id=null) + 161 config loot entries. Disk has 5 reference + 47 entity = 52 total loot table JSONs. No shared id space for name matching (structural 0% name-match, not missing data).
- **advancements**: 5/5 present by normalized name (spec uses srparasites:* namespace; disk uses srp_core filenames without namespace).
- **structures**: 55/55 staged JSONs under staging/structure/; unsupported as live data (staged-not-loadable).

Sources: reference/spec/*.json, reference/registry/counts.tsv, horizon-native-mods/srp_core/src/lib.rs (SRP_DECLARED), generated/staged data on disk.

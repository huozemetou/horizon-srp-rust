# Proposed current ↔ reference id mapping

Reference: SRP 1.10.9 / Forge 1.12.2 (`/tmp/srp-ref`). Current: `srp_core` port. These are proposed equivalence ids for parity tracking, not renames applied to either side.

## Naming differences

| aspect | current port | reference (1.10.9) |
|---|---|---|
| namespace | `srp_core:<id>` | `srparasites:<id>` |
| entity naming | descriptive (`adapted_arachnid`) | abbreviated tier codes (`ada_arachnida`) |
| tier prefixes | `adapted_` / `primitive_` / `assimilated_` / `ancient_` | `ada_` / `pri_` / `sim_` / `anc_` |
| boss stages | `beckon_stage1..4`, `dispatcher_stage1..3` | `beckon_si..sv`, `dispatcher_si..siv` (ref has extra stage 5 / stage 4) |
| carriers | `<type>_carrier` | `carrier_<type>` |
| compound ids | `moving_flesh`, `dispatcher_tentacle` | `movingflesh`, `dispatcherten` |
| blocks | separated words (`infested_stone`) | concatenated families (`infestedrubble`, `infestedstain`) |
| weapons/armor | `living_*`, `sentient_*` | `weapon_*`, `weapon_*_sentient`, `armor_*` |
| mob drops | descriptive (`manducater_orb`) | mob-id based (`ada_manducater_drop`) |
| lang keys | `entity/item/block.srp_core.*.name` | `entity/item.srparasites.*.name`, `tile.srparasites.*.name` |
| recipes / loot | JSON data ids | Java class ids (no shared id space) |

## Proposed id equivalences

| current id | proposed reference id | reference source | match basis |
|---|---|---|---|
| srp_core:adapted_arachnid | srparasites:ada_arachnida | srp-ref/registry/entity-ids.txt#ada_arachnida | explicit family alias (proposed) |
| srp_core:adapted_bolster | srparasites:ada_bolster | srp-ref/registry/entity-ids.txt#ada_bolster | exact lang display-name match |
| srp_core:adapted_longarms | srparasites:ada_longarms | srp-ref/registry/entity-ids.txt#ada_longarms | exact lang display-name match |
| srp_core:adapted_manducater | srparasites:ada_manducater | srp-ref/registry/entity-ids.txt#ada_manducater | exact lang display-name match |
| srp_core:adapted_reeker | srparasites:ada_reeker | srp-ref/registry/entity-ids.txt#ada_reeker | exact lang display-name match |
| srp_core:adapted_summoner | srparasites:ada_summoner | srp-ref/registry/entity-ids.txt#ada_summoner | exact lang display-name match |
| srp_core:ancient_dreadnaut | srparasites:anc_dreadnaut | srp-ref/registry/entity-ids.txt#anc_dreadnaut | exact lang display-name match |
| srp_core:ancient_overlord | srparasites:anc_overlord | srp-ref/registry/entity-ids.txt#anc_overlord | exact lang display-name match |
| srp_core:assimilated_bear | srparasites:sim_bear | srp-ref/registry/entity-ids.txt#sim_bear | exact lang display-name match |
| srp_core:assimilated_cow | srparasites:sim_cow | srp-ref/registry/entity-ids.txt#sim_cow | exact lang display-name match |
| srp_core:assimilated_enderman | srparasites:sim_enderman | srp-ref/registry/entity-ids.txt#sim_enderman | exact lang display-name match |
| srp_core:assimilated_human | srparasites:sim_human | srp-ref/registry/entity-ids.txt#sim_human | exact lang display-name match |
| srp_core:assimilated_pig | srparasites:sim_pig | srp-ref/registry/entity-ids.txt#sim_pig | exact lang display-name match |
| srp_core:assimilated_sheep | srparasites:sim_sheep | srp-ref/registry/entity-ids.txt#sim_sheep | exact lang display-name match |
| srp_core:assimilated_villager | srparasites:sim_villager | srp-ref/registry/entity-ids.txt#sim_villager | exact lang display-name match |
| srp_core:assimilated_wolf | srparasites:sim_wolf | srp-ref/registry/entity-ids.txt#sim_wolf | exact lang display-name match |
| srp_core:beckon_stage1 | srparasites:beckon_si | srp-ref/registry/entity-ids.txt#beckon_si | exact lang display-name match |
| srp_core:beckon_stage2 | srparasites:beckon_sii | srp-ref/registry/entity-ids.txt#beckon_sii | exact lang display-name match |
| srp_core:beckon_stage3 | srparasites:beckon_siii | srp-ref/registry/entity-ids.txt#beckon_siii | exact lang display-name match |
| srp_core:beckon_stage4 | srparasites:beckon_siv | srp-ref/registry/entity-ids.txt#beckon_siv | exact lang display-name match |
| srp_core:bolster_husk | srparasites:ada_bolster_drop | srp-ref/registry/item-ids.txt#ada_bolster_drop | exact lang display-name match |
| srp_core:dispatcher_membrane | srparasites:dispatcher_drop | srp-ref/registry/item-ids.txt#dispatcher_drop | exact lang display-name match |
| srp_core:dispatcher_stage1 | srparasites:dispatcher_si | srp-ref/registry/entity-ids.txt#dispatcher_si | exact lang display-name match |
| srp_core:dispatcher_stage2 | srparasites:dispatcher_sii | srp-ref/registry/entity-ids.txt#dispatcher_sii | exact lang display-name match |
| srp_core:dispatcher_stage3 | srparasites:dispatcher_siii | srp-ref/registry/entity-ids.txt#dispatcher_siii | exact lang display-name match |
| srp_core:dispatcher_tentacle | srparasites:dispatcherten | srp-ref/registry/entity-ids.txt#dispatcherten | exact lang display-name match |
| srp_core:feral_predator | srparasites:fer_wolf | srp-ref/registry/entity-ids.txt#fer_wolf | explicit family alias (proposed) |
| srp_core:flying_carrier | srparasites:carrier_flying | srp-ref/registry/entity-ids.txt#carrier_flying | exact lang display-name match |
| srp_core:heavy_carrier | srparasites:carrier_heavy | srp-ref/registry/entity-ids.txt#carrier_heavy | exact lang display-name match |
| srp_core:infected_flesh | srparasites:assimilated_flesh | srp-ref/registry/item-ids.txt#assimilated_flesh | exact lang display-name match |
| srp_core:infested_cobblestone | srparasites:infested_cobblestone | srp-ref/registry/block-ids.txt#infested_cobblestone | exact lang display-name match |
| srp_core:infested_dirt | srparasites:infestedstain | srp-ref/registry/block-ids.txt#infestedstain | exact lang display-name match |
| srp_core:infested_leaves | srparasites:infested_leaves | srp-ref/registry/block-ids.txt#infested_leaves | exact lang display-name match |
| srp_core:infested_log | srparasites:infestedtrunk | srp-ref/registry/block-ids.txt#infestedtrunk | exact lang display-name match |
| srp_core:infested_sand | srparasites:infestedsand | srp-ref/registry/block-ids.txt#infestedsand | exact lang display-name match |
| srp_core:infested_stone | srparasites:infestedrubble | srp-ref/registry/block-ids.txt#infestedrubble | exact lang display-name match |
| srp_core:living_axe | srparasites:weapon_axe | srp-ref/registry/item-ids.txt#weapon_axe | exact lang display-name match |
| srp_core:living_boots | srparasites:armor_boots | srp-ref/registry/item-ids.txt#armor_boots | exact lang display-name match |
| srp_core:living_bow | srparasites:weapon_bow | srp-ref/registry/item-ids.txt#weapon_bow | exact lang display-name match |
| srp_core:living_chest | srparasites:armor_chest | srp-ref/registry/item-ids.txt#armor_chest | exact lang display-name match |
| srp_core:living_core | srparasites:living_core | srp-ref/registry/item-ids.txt#living_core | exact lang display-name match |
| srp_core:living_helm | srparasites:armor_helm | srp-ref/registry/item-ids.txt#armor_helm | exact lang display-name match |
| srp_core:living_legs | srparasites:armor_pants | srp-ref/registry/item-ids.txt#armor_pants | explicit family alias (proposed) |
| srp_core:living_sword | srparasites:weapon_sword | srp-ref/registry/item-ids.txt#weapon_sword | exact lang display-name match |
| srp_core:manducater_orb | srparasites:ada_manducater_drop | srp-ref/registry/item-ids.txt#ada_manducater_drop | exact lang display-name match |
| srp_core:moving_flesh | srparasites:movingflesh | srp-ref/registry/entity-ids.txt#movingflesh | exact lang display-name match |
| srp_core:primitive_arachnid | srparasites:pri_arachnida | srp-ref/registry/entity-ids.txt#pri_arachnida | explicit family alias (proposed) |
| srp_core:primitive_bolster | srparasites:pri_bolster | srp-ref/registry/entity-ids.txt#pri_bolster | exact lang display-name match |
| srp_core:primitive_devourer | srparasites:pri_devourer | srp-ref/registry/entity-ids.txt#pri_devourer | exact lang display-name match |
| srp_core:primitive_longarms | srparasites:pri_longarms | srp-ref/registry/entity-ids.txt#pri_longarms | exact lang display-name match |
| srp_core:primitive_manducater | srparasites:pri_manducater | srp-ref/registry/entity-ids.txt#pri_manducater | exact lang display-name match |
| srp_core:primitive_reeker | srparasites:pri_reeker | srp-ref/registry/entity-ids.txt#pri_reeker | exact lang display-name match |
| srp_core:primitive_summoner | srparasites:pri_summoner | srp-ref/registry/entity-ids.txt#pri_summoner | exact lang display-name match |
| srp_core:primitive_vermin | srparasites:pri_vermin | srp-ref/registry/entity-ids.txt#pri_vermin | exact lang display-name match |
| srp_core:rupter_stand_in | srparasites:rupter | srp-ref/registry/entity-ids.txt#rupter | exact lang display-name match |
| srp_core:rupter_viscera | srparasites:lurecomponent1 | srp-ref/registry/item-ids.txt#lurecomponent1 | exact lang display-name match |
| srp_core:sentient_axe | srparasites:weapon_axe_sentient | srp-ref/registry/item-ids.txt#weapon_axe_sentient | explicit family alias (proposed) |
| srp_core:sentient_bow | srparasites:weapon_bow_sentient | srp-ref/registry/item-ids.txt#weapon_bow_sentient | explicit family alias (proposed) |
| srp_core:sentient_greatsword | srparasites:weapon_sword_sentient | srp-ref/registry/item-ids.txt#weapon_sword_sentient | exact lang display-name match |
| srp_core:summoner_core | srparasites:ada_summoner_drop | srp-ref/registry/item-ids.txt#ada_summoner_drop | exact lang display-name match |

Unmatched ids on both sides are listed as rows in `parity.md` with `current status = absent` for reference-only ids and a blank reference column for unmapped current ids. See `gap_by_category.md` for totals.

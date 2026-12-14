# srp_core — Scape and Run: Parasites behavior core (Horizon dd67b76)

**Status: behavior-core expansion, not a full SRP port.**

## Implemented
- Evolution phases 0–8 driven by overworld day + evolution points (EP) + kill bonus; EP/scent persisted to state file.
- EP/scent gains/losses: parasite reinforcements/player deaths raise EP+scent; parasite kills reduce EP; scent decays over time.
- 143 declared SRP entity types (registry ids from SRP 1.10.9 / MC 1.12.2 reference, template-cloned) across primitive/adapted/feral/simulated/ancient/nexus/carrier tiers; registry parity only, no behavior parity claim.
- EntityPart goals: SrpLurkGoal (LOOK) + SrpPounceGoal (JUMP+LOOK) attached to all declared SRP entities via register_goals.
- Assimilation of vanilla hostile mobs on spawn (phase-scaled chance, stat/tag/name edits).
- Death spread/reinforcement, player-death conversion, EP/scent feedback; high-phase mob kills can pressure infection.
- Damage adaptation lite by damage type (memory-bounded).
- Block infection spread around parasite deaths / periodic nests (srp_core + vanilla blocks).
- COTH pulse: nodes emit terrain infection + parasite spawns + proximity entity infection via level.entities_in + entity_kind.
- Periodic horde/beacon/infestation pressure events, beckon stage 1-4 and dispatcher stage 1-3 summons.
- Node placement tracked in-memory and persisted; parasitic block break reaction spawns vermin/rupter/worker by phase.
- entity_join_level hook: fresh parasite spawns give small EP/scent; rare broadcast.
- Player join SRP status broadcast.
- Commands: /srp status|phase|nodes|setphase <n>|setkp <n>|ep <n>|summon <type>|wave|scent <n>|help|purge
- Content data: 55 blocks, 57 items, 47 entity loot tables (content data, not the registry count), 19 recipes, lang (en_us).
- Registry smoke: decl=143/143; all 143 vanilla template fallbacks exist in the engine; null reference attributes use documented MC 1.12.2 defaults (see src/lib.rs).

## Implemented behaviors
- Lurk hide/reveal: goal queues Lurk after stillness on srp_core:/sculk ground; drain checks player_sees_entity and calls player_hide_entity; stop always queues Reveal so a failed hide cannot stick.
- Pounce telegraph: goal queues Pounce; drain calls entity_set_animation(Hand::Main, 1, 8), entity_set_swinging(Hand::Main, true) and level_add_particle with the registered minecraft:smoke key.
- Node pulse particles + node position persistence: phase>=2 armor-stand nodes get one dust/smoke burst per COTH pulse; successful summons push into NODE_POS (deduped, cap 64) and persist through the normal save_state path.
- Block-property escalation is intentionally skipped: no palette block exposes lit (evolution_node has light: 8), so no invalid property write is attempted.
- Queue architecture: cap 32 VecDeque; duplicate same-kind/same-entity pushes are dropped; a full queue evicts the oldest signal of that kind first (else the oldest overall), so Lurk/Reveal/Pounce cannot starve each other.
- Deploy path: build_native_mod.py rebuilds the dylib and native-mods.json from a prebuilt SDK; the prebuilt rebuild is currently blocked by -D warnings on the unused Result in SDK helpers.rs:46. This landing used a direct artifact rebuild against horizon-dd67b76, plus a matching host dylib and launcher.

## Not yet 1:1
- SRP-original models/animations/AI goals, full COTH/node/beckon network, scent system, dimensions.
- Full block/item registry parity with SRP (hundreds of entries), custom GUIs, armor/weapon/tool sets.
- Per-body-part adaptation, full assimilation tree, evolution cooldown/regression rules as original SRP.
- Data-pack/engine extensions required for true custom block/item type registration beyond Horizon content templates.

## Verify
Dedicated smoke: 2 mods loaded, Done (...)!, SRP phase broadcast, no refusing/panic.

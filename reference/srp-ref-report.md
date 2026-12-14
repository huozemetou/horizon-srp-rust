# SRP 1:1 rewrite reference dossier
Generated 2026-12-05. All extracted artifacts live under /tmp/srp-ref/.

## 1. Authoritative reference chosen
Primary artifact: /tmp/srp-ref/SRParasites-1.10.9.jar
- Mod: Scape and Run: Parasites (modid srparasites), author Dhanantry.
- Mod version: 1.10.9 (mcmod.info: "version": "1.10.9").
- Minecraft version: 1.12.2, Forge (class constants contain 1.12.2; pack.mcmeta pack_format 3; Modrinth/CurseForge list only 1.12.2).
- Size 116,798,138 bytes; 7,639 zip entries; SHA-256 91051446401d0a7f346f53fc5f3f07658d4b8b36d22f19f4dfefae511a52f37b.
- Source: https://cdn.modrinth.com/data/MJX7HTHx/versions/GqXT1zbV/SRParasites-1.10.9.jar
- CurseForge mirror of the same release: https://www.curseforge.com/minecraft/mc-mods/scape-and-run-parasites/files/8787918

There is NO official 1.20.x or 1.21.x SRP release. Modrinth project MJX7HTHx lists 21 versions, all Forge 1.12.2, newest 1.10.9 (updated 2026-09-01). CurseForge landing page reports the same last-update date. A Modrinth facet search for 1.20.1 "parasites" returns only unrelated projects (survival-with-parasites, srp-origins, srpsystem, epca-ride-addon, a-project-gone-bad, humanoid-rupter). Therefore the requested "latest 1.20.x/1.21.x line" does not exist; the only defensible 1:1 target is Forge 1.12.2 / SRP 1.10.9. Claiming parity against a modern MC line would be parity with a third-party port, not with SRP.

## 2. Local machine search (read-only)
Methods: mdfind -name scape|srp|parasite; mdfind "Scape and Run"; find over ~/Downloads, ~/Documents, ~/Kiri, ~/fabric, ~/mc-account-hub, /Users/guish/horizon-local, ~/.minecraft, ~/Library/Application Support/minecraft, excluding system SDK paths where possible.
- "scape": 0 personal hits.
- "srp": 73 Spotlight hits, overwhelmingly noise (macOS AppleSRP framework, OpenSSL SRP demos, Rust build artifacts named libmod_srp_core*, test files). Personal hits: RESEARCH-parasite-mods.md (4.6 KB), srp-verify14.md, .forge-work/srp-notes/*, player-game/native/horizon-srp/** (partial port), Horizon-Translator notes in Obsidian Vault.
- "parasite": 227 non-build hits; all are partial-port source/data/docs, no jar.
- Archive scan: 263 jar/zip/mrpack found in user areas. Only two modpacks: zombie-apocalypse.mrpack (26,957,639 B, MC 1.20.1, 106 mods) and techmagic.mrpack (25,577,624 B, MC 1.19.2, 159 mods); neither indexes SRP. .forge-work/jars contains 1.20.1 Forge jars (physics-mod, lostcities, guardvillagers, SpartanWeaponry, etc.) but no SRP jar.
- Downloads contains 4 files (a .dmg and 3 media/temp entries), no mod archives.
- Full raw hit list: /tmp/srp-ref/local-hits.txt; archive list: /tmp/srp-ref/archives.txt.
Conclusion: no local SRP jar/zip/source/texture set existed; the reference jar was obtained from Modrinth.

## 3. Network sources and yields
- https://api.modrinth.com/v2/search?query=Scape%20and%20Run%20Parasites&limit=10 -> 24 hits; official project slug scapeandrunparasites, id MJX7HTHx, 1,952,497 downloads, versions [1.12.2] only (saved network/modrinth-search.json).
- https://api.modrinth.com/v2/project/MJX7HTHx -> title, license {"id":"LicenseRef-All-Rights-Reserved"}, source_url null, updated 2026-09-01T20:57:45Z (network/project.json).
- https://api.modrinth.com/v2/project/MJX7HTHx/version -> 21 versions, all game_versions [1.12.2], loaders [forge]; latest 1.10.9, 116,798,138 B (network/versions.json).
- https://www.curseforge.com/minecraft/mc-mods/scape-and-run-parasites and /files/all -> HTTP 403 Cloudflare challenge from curl; search-engine index confirms project, author Dhanantry, 22.1M downloads, last update Sep 1 2026, and file 8787918 = SRP v 1.10.9. License page exists at https://www.curseforge.com/minecraft/mc-mods/scape-and-run-parasites/license but its body was not retrievable (403).
- https://api.github.com/search/repositories?q=scape+and+run+parasites&per_page=15 -> 26 repos; addons/fixes only (SRPMixins MIT, Parasites-Addon-OverLast, SRP-weapon, issue tracker, modpacks). No official source tree (network/github-repos.json).
- FAQ wiki referenced by CurseForge: https://scape-and-run-parasites.fandom.com/wiki/Frequently_Asked_Questions (prose only, not machine-readable; not used as registry authority).
- https://r.jina.ai/<curseforge URLs> timed out after 40 s each; no content.

## 4. License / reuse verdict
- Jar contains LICENSE.txt with full MIT License text, but no copyright-holder line. Also LICENSE_MixinExtras = MIT, Copyright (c) 2022-present LlamaLad7.
- Modrinth metadata explicitly labels the project LicenseRef-All-Rights-Reserved; CurseForge license page exists but was inaccessible. No official public source tree found.
- Verdict: code is plausibly MIT-licensed by the bundled notice (preserve notice if reusing), but platform metadata conflicts (All Rights Reserved), so get author confirmation before shipping derived code. Do not reuse assets blindly: mcmod.info credits sound effects from zapsplat.com (third-party license, 930 .ogg files), and the 1,326 texture/model files have no explicit redistribution grant. Safe use: IDs, counts, registry structure and behavioral facts as reference; unsafe without permission: copying textures/models/sounds or verbatim source. Decompilation of a Forge jar is technically feasible (Java 8 bytecode) but does not itself grant reuse rights.

## 5. Extracted registry surface (counts)
Namespace srparasites; no data/ folder (1.12.2). Files under /tmp/srp-ref/:
- registry/entity-ids.txt: 143 entity IDs from en_us.lang (141 also literal in bytecode)
- registry/block-ids.txt: 386 block IDs (259 literal in bytecode); registry/item-ids.txt: 285 item IDs (250 literal)
- registry/biome-ids.txt: 8 tokens found in constant pool (biomeparasite_harlequin, biomeparasite_shrouded, world_biome_01..04, biomeheart, world_biome) + 4 concrete biome classes (Boils, Demen, Harlequin, Shrouded)
- registry/sound-events.txt: 432 sounds.json events; assets/sounds-ogg-files.txt: 930 .ogg
- registry/advancement-lang-keys.txt: 4 advancement IDs (cosmic_structural_failure, hellfire_chemical_warfare, sepeku, thornshade_self_destruct); classes/advancement-classes.txt: 5 classes
- classes/recipe-classes.txt: 14; classes/loot-classes.txt: 11; no JSON recipes/loot tables in jar (all code-driven)
- registry/config-file-paths.txt: srparasites/SRParasites.cfg, SRParasitesMobs.cfg, SRParasitesSystems.cfg, SRParasitesWorld.cfg, config/srparasites/SRParasitesMobs.cfg; no *.json config in jar; only mcmod.info + mixins.srparasites.json
- lang-all-keys.txt: 2,486 keys across 33 language files (lang/*.lang full copies)
- assets/blockstates-files.txt: 298; assets/models-item-files.txt: 667; assets/models-block-files.txt: 711; assets/textures-files.txt: 1,326; assets/structures-files.txt: 55 NBT
- classes/all-classes.txt: 2,728 classes; classes/entity-classes.txt: 700; full constant-pool strings in classes/all-constant-strings.txt (6,923 registry-like strings in classes/registry-like-strings.txt)
- registry/counts.tsv: machine-readable counts; jar-index.txt: full 7,639-entry manifest
Caveat: 1.12.2 has no data-driven registry JSON. IDs are reconstructed from localization keys, model/blockstate names and bytecode string constants; they are a registry surface, not a guaranteed registration-order/decompiled registry dump.

## 6. Horizon target-engine feasibility (engine = Minecraft Java 26.3, Rust rewrite, horizon-dd67b76)
Sources: docs/README.md, docs/modding/src/how-to/content-mods.md, docs/modding/src/concepts/parts/entity-parts-and-mob-goals.md, docs/modding/src/how-to/content-mods/entity-keyframe-animations.md, docs/modding/src/how-to/client/screens.md, docs/modding/src/concepts/native-route/1-choosing.md, crates/horizon-mod-vocab/src/{entity/goals.rs,host/boss_bars.rs,hooks/boss_bar.rs}, crates/horizon-mod-api/src/parts/menus.rs.
- Custom blocks/items: SUPPORTED (data-driven in data/<namespace>/horizon/{block,item,...}; code via BlocksEvent/ItemsEvent; namespaces can be declared to own srparasites IDs). Behavior needs hooks/parts/native mixins.
- Java jar as external assets: SUPPORTED for assets/data only via cargo horizon-mod use-jar; explicitly does NOT run Java behavior.
- Models: SUPPORTED for modern JSON block/item models; 1.12.2 pack_format-3 models need conversion.
- Animations: PARTIAL/SUPPORTED via NeoForge-format keyframe animation JSON and RenderAssets::animation + KeyframeAnimation baking, native and wasm; SRP's code-driven 1.12.2 rotations must be re-authored.
- AI goals: PARTIAL and NATIVE-ONLY. GoalRegistrar/EntityPart attach custom goals at Mob construction with vanilla priorities/flags, but docs state r.entity_part is absent from wasm builds; java goal classes cannot be reused.
- Projectiles: PARTIAL. Data-driven entity types can copy minecraft:snowball with own item and damage; host.spawn_projectile_from_rotation exists. No first-class API for arbitrary projectile flight/hit logic.
- Boss bars: SUPPORTED for custom boss events (ServerHost::create_boss_bar; name/value/max/colour/overlay/flags/viewers/remove); mob/raid boss bars are not custom events, so SRP's per-entity bars need approximation.
- GUIs: PARTIAL/impossible for 1:1. Menu types are data-driven slot containers; MenuPart handles slot rules; client API only opens/closes vanilla screens and reads sign editor. No custom screen/widget drawing surface for mods; requires native route (mixin/bridge) and even then not a 1:1 Java GUI.
- Recipes/loot/advancements/config: PARTIAL. Modern JSON recipes/loot/tags/advancement progress and Forge-style config classes exist in engine, but SRP 1.12.2 defines these in bytecode (25 Java classes + runtime config .cfg), so each must be re-derived.
- Overall: data/ID parity achievable; behavioral 1:1 parity is not achievable through wasm alone. Native route ([[native.mixin]], loops, bridges, modules) covers some gaps but is pinned to the 26.3 build and cannot consume Java bytecode.

## 7. Five biggest blockers for 1:1
1. Version chasm: authoritative SRP targets Forge 1.12.2 (1.10.9); Horizon targets MC 26.3 with different registries, NBT/data formats, attribute/component/recipe systems. No 1.20.x/1.21.x SRP exists to target.
2. Behavior lives in bytecode, not data: 2,728 classes including 700 entity, 14 recipe, 11 loot, 5 advancement, 37 config classes; no JSON registry/recipes/loot/advancements. 1:1 requires decompiling and manually reimplementing each behavior; a data-only port can never be 1:1.
3. AI goals are native-only and closed-set relative to Java: r.entity_part/GoalRegistrar absent from wasm; 143 SRP entities with custom Java goal classes cannot be ported 1:1 to wasm, and native route still needs hand translation.
4. GUI/boss-bar/world-feature surfaces: custom screens/widgets are not exposed to mods (only menu slots and vanilla screen open/close); SRP's bestiary/phase/config GUIs and custom rendering need native mixins/bridges; mob-bound boss bars differ from custom boss events.
5. Asset/behavior conversion and rights: 1,326 textures, 667+711 models, 930 third-party-licensed sounds use 1.12.2 pack_format 3 and code-driven animation; must convert to modern/NeoForge formats, and redistribution rights are ambiguous (MIT notice in jar vs ARR metadata vs zapsplat sounds).

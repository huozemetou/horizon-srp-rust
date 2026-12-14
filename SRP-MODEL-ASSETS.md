# SRP 1.10.9 entity model/texture asset inventory

## 1. Reference jar

Jar: `/tmp/srp-ref/SRParasites-1.10.9.jar`; sha256 `91051446401d0a7f346f53fc5f3f07658d4b8b36d22f19f4dfefae511a52f37b` (verified).

- `assets/*/models/entity/**`: **0 files**. No 1.12.2 Forge JSON entity geometry, no entity `.obj`/`.mtl`.
- All 1378 model JSON are `assets/srparasites/models/block/` (720) and `.../models/item/` (668); 14 PNG are `textures/models`.
- OBJ/MTL: exactly 2 pairs, neither entity: `assets/srparasites/models/block/arraytowerlarge.obj` + `.mtl` (Blockbench 5.0.7), `assets/srparasites/models/obj/arraytowerlarge.obj` + `.mtl` (Blockbench 4.12.5, `map_Kd srparasites:textures/models/arraytowertexture.png`).
- `assets/srparasites/textures/entity/**`: **273 PNG** — `monster/` 255, `projectile/` 14, `layer/` 3 (`cosmichasking.png`, `messnow.png`, `vestasnow.png`), `painting/` 1; plus 5 directory entries.
- No `.animation.json`, `.jem`, `.jpm`, or other animation assets (0). All geometry/animation is **code-defined** in 159 `client/model/entity/` classes (`classes/all-classes.txt`) and 157 `client/renderer/entity/` classes, e.g. `ModelLodo`/`ModelMudo` extend `ModelSRP extends ModelBase`; cuboids are `ModelRenderer.func_78790_a(...)`, pivots `func_78793_a(...)`, animation `func_78087_a(...)`.

### buglin (entity id `srparasites:buglin`, Java `EntityLodo`)

- Model: `com/dhanantry/scapeandrunparasites/client/model/entity/inborn/ModelLodo.java` — `textureWidth=64`, `textureHeight=16`, 27 cuboids, 28 `ModelRenderer` fields.
- Sample decompiled geometry: `this.bodyMiddle = new ModelRenderer(this, 16, 3); this.bodyMiddle.func_78793_a(0.0f, 0.0f, 2.5f); this.bodyMiddle.func_78790_a(-3.0f, -3.0f, -1.5f, 6, 4, 3, 0.0f);` (UV offset 16,3; pivot 0,0,2.5; box -3,-3,-1.5 size 6x4x3).
- Texture: `assets/srparasites/textures/entity/monster/lodo.png` (64x16, 1025 B). `RenderLodo.java:16-17` binds `srparasites:textures/entity/monster/lodo.png`; skin 120 selects `.../slodo.png`, which is **absent** from the jar.
- Bestiary: `assets/srparasites/bestiary/buglin.json` (tier INBORN, render_scale 1.0).

### rupter (`srparasites:rupter`, Java `EntityMudo`)

- Model: `com/dhanantry/scapeandrunparasites/client/model/entity/inborn/ModelMudo.java` — `textureWidth=64`, `textureHeight=50`, 113 cuboids; `func_78087_a(...)` at line 649 is the code-defined animation.
- Sample decompiled geometry: `ModelRenderer(this, 31, 2)` / `func_78793_a(0,-2.6,-0.7)` / `func_78790_a(-0.5,-0.5,-0.5,1,1,1,0)` repeated for `dec*` bones, plus `mainbody`, four leg joints and `hair_*` chains.
- Textures in `assets/srparasites/textures/entity/monster/`: `mudo.png` (64x50, 2359 B), `mudob.png` 2994 B, `mudov.png` 3515 B, `mudo_classic.png`, `mudo_fluffy.png`, `mudo_golden.png`, `mudo_snowy.png`, `mudo_striped.png`, `mudo_weird.png` (all 64x50); `RenderMudo.java:16-24` binds these 9.
- Bestiary: `assets/srparasites/bestiary/rupter.json` (tier INBORN, render_scale 0.5).

## 2. Port / live assets

- `player-game/native/horizon-srp/horizon-native-mods/srp_core/assets/srp_core/` has `models/{item,block,obj}`, `textures/{item,gui,block}`, `sounds/` — **0** `models/entity/*` and **0** `textures/entity/*`. Only lodo/mudo-named files are item spawn eggs (`textures/item/itemmobspawner_lodo.png`, `..._mudo.png`).
- Staging copies under `srp_core/data/srp_core/staging/assets-{converted,extracted}/assets/srp_core/` have the same shape, 0 entity model/texture files.
- Reported live port dir `.forge-work/port-mods/srp-core/assets/srp_core/` likewise has 0 entity assets; smoke cache `smoke-game/.horizon-cache/mod-content/505f08cddb394e67/` holds only `worldgen/blocks`.
- Client live tree `horizon/.local/horizon-client/26.3/assets/minecraft/textures/entity/` is vanilla-only; no `optifine/cem/` or `emf/cem/` folders. `entity-models.json` exists at the client root.

## 3. What the engine needs to load them

- Existing CEM path: `horizon-dd67b76/crates/horizon-optifine/src/cem/files.rs` reads `assets/minecraft/{emf,optifine}/cem/<name>.jem` (flat or `<name>/<name>.jem`) only; `model.rs` schema is `{"texture":"textures/entity/<x>.png","textureSize":[w,h],"models":[{"part":"<layer>","attach":false,"scale":1,"boxes":[{"coordinates":[x,y,z,w,h,d],"textureOffset":[u,v]}],"submodels":[{"translate":[...],"rotate":[...],"boxes":[...]}]}]}`; `invertAxis`, `mirrorTexture`, `attachments` also parsed. Box UV uses `textureOffset`/`textureSize`; per-part textures and `sprites` are not drawn.
- Texture must live under `assets/minecraft/textures/` (`cem/files.rs:atlas_name`) — `srp_core:textures/entity/...` / `srparasites:textures/entity/...` would be rejected as outside the atlas. `textureSize` must match the PNG (buglin `[64,16]`, rupter `[64,50]`).
- Animation is code-defined in SRP (no JSON animation). Horizon CEM animations are `animations` expression strings in `.jem` or `cem_animation.txt` (`mobs/cem_anim.rs`), writing part slots `tx ty tz rx ry rz sx sy sz visible visible_boxes`. A static `.jem` with no animations is valid and useful for correct silhouette/texture before animating.
- CEM only reshapes known vanilla layers: `CemModels::load(root, types)` + `vanilla_layers(types)`; `horizon/.local/horizon-client/26.3/mob-data.json` contains no `buglin`, `rupter`, `lodo` or `mudo`. Both mod `data/srp_core/horizon/entity_type/{buglin,rupter}.json` use `"template":"minecraft:zombie"`, so they currently draw `zombie#main`. A fix needs CEM keyed to that layer with per-entity texture selection, or engine/mod support for custom entity species/layers.
- Other loader: `mobs.rs:4886` `EntityModelDocument` reads client-root `entity-models.json` keys with `pose`/`polygons`/`normals`/`children`; `submit_custom_geometry` is level geometry, not living-entity rendering.

## 4. Relation to the 8 missing textures

`reference/parity/promotion-unresolved.json`: 7 `parasitebush_frostg1..g4/frostgt1..gt3.png` + `itemmobspawner_venkrolsv.png` (block/item). The jar has only the referencing model JSON, no source PNGs. None are entity textures, so the 273 entity PNGs do not close that gap.

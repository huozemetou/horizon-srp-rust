# Custom entity models for content mods — engine plan

Decision: add one optional `model` (plus optional `texture`) to `data/<ns>/horizon/entity_type/*.json`.
Geometry, animation and (usually) the texture come from an OptiFine/EMF `.jem` shipped in the mod's own
assets. That reuses the CEM parser, bake, animation and texture override already wired into every mob draw —
no new model format, no new renderer, and a type without `model` keeps its template's look.

## 1. Why srp_core:buglin draws a zombie today

- Allowlist: `horizon-mod-package/src/content.rs:716-725` (`ENTITY_TEMPLATES`), refused at `:1346-1352`
  (`template {:?} is not one of {ENTITY_TEMPLATES:?}`).
- Schema: `horizon-mod-package/src/content/entity_type.rs:9-41` is `deny_unknown_fields` and holds only
  `template`, `shadow_radius`, `shadow_strength`, `item`, `damage`, `attributes`,
  `passenger_attachments`, `sounds`. No model/texture/geometry/scale/animations.
- Row written into the mod overlay: `horizon-client/src/mod_content.rs:1006-1035` (`entity_types_json`) via
  `horizon-client/src/mod_content/entity_sounds.rs:5-49`, which copies the template row and adds only
  attributes, attachments, shadows and sounds.
- Client visual = the template's species: `horizon-client/src/mobs.rs:448-466` (`def` from `template`),
  model key `:465`, texture `:544`; `MobType` struct `:210-259` (`model` 249, `layers` 252, `texture` 253).
- Draw picks the key in `horizon-client/src/mobs/render.rs:216-235` (`body()`); `S::Zombie` arm `:450-453`,
  default arm `:547-550`.
- Geometry only from the client-root `entity-models.json`: `mobs.rs:4886-4918`; that file is produced by the
  Java exporter for vanilla only, and mod types reuse the template's entries.
- CEM is the only pack-supplied geometry: `horizon-optifine/src/cem/files.rs:15-38` scans only
  `assets/minecraft/{emf,optifine}/cem`; `atlas_name` `:80-83` only `assets/minecraft/textures/`. Layers are
  keyed in `horizon-client/src/mobs/cem.rs:190-199` (`vanilla_layers`) and `:385-414` (`layer_key(s)`),
  consumed at `render.rs:1897-1903` (`cem_key`), `:2094-2106` (custom body replaces the model) and
  `:1948-1957`, called at `:2106` (`cem_texture`).
- Mod textures are already atlased: `horizon-client-render/src/hud.rs:578-598` (walked folders), the
  non-minecraft walk at `:1129-1146`, sprite naming `{ns}:entity/...` at `:1232-1241` — so
  `<ns>:entity/monster/lodo` is a valid sprite today.

## 2. Minimal change (8 edits)

1. `content/entity_type.rs:11-41`: add `#[serde(default)] pub model: Option<String>` and
   `#[serde(default)] pub texture: Option<String>`; no other field is needed (see §3 for scale/animation).
2. `content.rs` living branch (after `:1353`): require `namespaced_id`; require the jem
   `assets/{ns}/optifine/cem/{path}.jem` (or `emf/cem`, or `<path>/<stem>.jem`) to be in `self.files`
   (`:843`); require `assets/{ns}/textures/{path}.png` for `texture`; refuse both on a thrown type
   (branch `:1381-1390`) with a file-named error.
3. `mod_content/entity_sounds.rs:36-47`: write `model`/`texture` into the generated row when set.
4. `mobs.rs:465-489`: take `let declared = t["model"].as_str()`; keep the template `model_key` for the
   fallback `model` and the layer prefixes, then (after the layer loop) insert
   `layers[format!("{declared}#main")] = model.clone()`; at `:544` use the row's `texture` when present.
5. `mobs.rs:249-253`: add `pub model_key: Option<String>`, set it in the literal at `:499`, and add
   `model_key: None` to every constructing literal (19: `render.rs:3110`, `cem_anim.rs:1073`,
   `camel.rs:651`, `rabbit.rs:485`, `villager.rs:1523`, `perspective.rs:188`, `remote_mob_data.rs:558`,
   `names.rs:1219`, `zombie_villagers.rs:422`, `explosion.rs:2591`, `lightning.rs:1250`, the other
   in-crate tests and 3 examples).
6. `render.rs:226-236`: after the avatar branch, `if let Some(key) = &m.kind.model_key { return
   (Cow::Owned(key.clone()), m.kind.texture.as_str().into()) }`. One place; every draw
   (`render`, `render_skinned`, hooks, GUI previews) funnels through it.
7. `cem/files.rs:15-38`: also walk `assets/<ns>/{emf,optifine}/cem` for every `root.namespaces("assets")`,
   naming those `<ns>:<model>` (minecraft keeps its bare name). `:80-83`: split `assets/<ns>/` and delegate to
   `horizon-optifine/src/random_textures.rs:265-272` (`atlas_name`), which already yields `{ns}:entity/x`.
8. `mobs/cem.rs:67-90`: after load, warn for every type whose `model_key` got no `CemLayer` (typo or missing
   file); document the fields in `docs/modding/src/how-to/content-mods.md:604` (living-type section).

Untouched: atlas packing (`hud.rs` already packs `<ns>:entity/*`), `MobTypes::load_for_server`, layer/emissive
paths, and `entity-models.json`.

## 3. Animation and scale

- The template's `Anim` still runs (`render.rs:2151` `anim::setup`; dispatch `anim.rs:882`). Unknown bone names
  are no-ops (`Poses::get` returns a dummy, `anim.rs:214-222`), so a custom tree cannot panic. Because the CEM
  tree is cloned from the template's, bones parented to `head`/`body`/`right_arm`/`left_arm`/legs inherit its
  idle/walk swing; the jem's own `animations` then run over `cem#<n>` bones, with `limb_swing`, `limb_speed`,
  `age`, `is_child` available (`cem_anim.rs:43-56`).
- Scale needs no field: `minecraft:scale` is already an attribute of every template row (e.g. `minecraft:zombie`)
  and `entity_type.attributes` may set it; it is applied at `render.rs:1117` (`model_scale`).

## 4. Tests that prove it

- `horizon-mod-package` (`content.rs:2517-2560`, `entity_type.rs:126-155`): `model`/`texture` accepted with the
  asset files present; refused when the jem is missing, the id is malformed, or the type is a snowball.
- `horizon-optifine` (`cem/files.rs:85-131`): namespaced jem discovery and namespaced `atlas_name`.
- `horizon-client-lib` (`mobs/cem.rs:860-1400`): a `.jem` under `assets/<ns>/optifine/cem` shapes
  `<ns>:golem#main` and its texture resolves to `<ns>:entity/...`; `mobs.rs:6789`-style fixture: a row with
  `model`/`texture` produces `MobType.model_key`, `MobType.texture` and the `<ns>:...#main` layer; a
  `render.rs` test asserting `body()` returns the override.
- `mod_content/entity_sounds_tests.rs`: row passthrough.
- Per-crate, seconds: `cargo test -p horizon-mod-package entity_type`, `-p horizon-optifine cem`,
  `-p horizon-client-lib mobs` (the `mod_content` cases are `#[ignore = "daily"]`, needing prepared resources).

## 5. Shipping and risks

- Engine = `libhorizon_mod_host.dylib` (`crates/horizon-mod-host/Cargo.toml` depends on `horizon-client`).
  `player-game/native/horizon-srp/tools/verify_smoke.sh:27` rebuilds the mods; `:30-34` rebuilds the dylib only
  when the tree's HEAD sha is absent from it — commit (or delete the dylib) before running the gate, or it
  smokes the old engine. The 169 MB dylib build takes minutes; the `horizon-client` stub only calls
  `horizon_mod_host::main`, so no relink is needed. The smoke is `--dedicated --nogui`: it proves load and
  no-panic, not pixels.
- Risks: (a) a jem `part` naming no part of the template is dropped with a warning (`cem.rs:651`), so the
  mod's 157 code models must be exported with groups hung on the template's bones; (b) one model per type, not
  per age — `body()` will not pick an `_baby` key; (c) namespaced keys mean one mod cannot reshape a vanilla or
  another mod's type (intended); (d) `texture` must be an atlas sprite and huge mod texture sets grow the shared
  atlas with no per-mod budget; (e) writing the `.jem` exports is project work (SRP-MODEL-ASSETS.md §1/§3).

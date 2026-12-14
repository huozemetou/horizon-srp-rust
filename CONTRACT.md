# Custom Entity Model Contract (SRP / Horizon)

This documents the JSON and asset contract for mod-declared living entity types
that ship a custom CEM model. A type without `model` keeps its template's look.

## Entity type JSON (`data/<ns>/horizon/entity_type/<name>.json`)

Living types only (template is one of: `minecraft:cat`, `minecraft:parrot`,
`minecraft:villager`, `minecraft:wandering_trader`, `minecraft:wolf`,
`minecraft:zombie`). Thrown types may carry `model`/`texture` but they are
ignored (no mob model render).

```json
{
  "template": "minecraft:zombie",
  "model": "srp_core:monster/lodo",
  "texture": "srp_core:entity/monster/lodo",
  "attributes": { "minecraft:scale": 1.0 }
}
```

- `model` (optional, string): namespaced id of the CEM model, `<ns>:<path>`
  (e.g. `srp_core:monster/lodo`). Resolves to a `.jem` shipped by the mod.
  When set, the engine uses this model instead of the template's vanilla body.
- `texture` (optional, string): namespaced resource id of the body texture,
  `<ns>:<path>` (e.g. `srp_core:entity/monster/lodo`). When set, the entity
  body draws with this texture (atlas name `<ns>:<path>`).

Both fields are optional. Omit both for the normal template look. On thrown
types, `model`/`texture` are ignored so content still loads.

## Asset locations (inside the mod package)

For `model = "<ns>:<path>"` (stem = last segment of `<path>`), the `.jem`
must exist at one of:
- `assets/<ns>/optifine/cem/<path>.jem`
- `assets/<ns>/emf/cem/<path>.jem`
- `assets/<ns>/optifine/cem/<path>/<stem>.jem`
- `assets/<ns>/emf/cem/<path>/<stem>.jem`

For `texture = "<ns>:<path>"`, the PNG must exist at:
- `assets/<ns>/textures/<path>.png`

The `.jem`'s own `texture` field (if present) is a resource path string
accepted by the engine, e.g.:
- `assets/srp_core/textures/entity/monster/lodo.png`
  (resolved to atlas name `srp_core:entity/monster/lodo`)
- vanilla form `assets/minecraft/textures/entity/...png` also accepted.

The referenced texture file must exist in the resolved resources. Mod entity
textures under `assets/<ns>/textures/entity/**` are packed into the atlas.

## Part naming / animation

- The entity renders with the **template's animation and pose logic** (e.g.
  `minecraft:zombie` uses the zombie/humanoid animator). Custom bones that
  match template bone names inherit the template's animation.
- Unknown bone names are no-ops (never panic); the entity still renders in a
  static pose.
- Valid humanoid (zombie-template) part names follow OptiFine CEM humanoid
  naming: `head`, `headwear` (hat), `body`, `right_arm`, `left_arm`,
  `right_leg`, `left_leg`. Use the template's vanilla part names for the
  chosen template; unknown parts are dropped.
- The `.jem` may define its own `animations` (CEM animation expressions) over
  `cem#<n>` bones; `limb_swing`, `limb_speed`, `age`, `is_child` are
  available.
- Scale is controlled by the entity attribute `minecraft:scale` (set via
  `attributes`), not by a model field.

## Validation / fallback

- Content load fails with a precise error (file name + missing path/id) when:
  - `model` is not a namespaced id, or its `.jem` is missing from the mod.
  - `texture` is not a namespaced id, or its PNG is missing from the mod.
  - `model`/`texture` is malformed/missing on a living type (thrown types ignore them).
- At runtime, if a declared custom model/texture cannot be resolved, the engine
  warns once with the exact entity id and falls back to the template model
  (never crash, never drop the whole mod).

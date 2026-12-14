# P4 asset conversion inventory (1.12.2 → Horizon 26.3)

Source: SRP 1.10.9 jar extraction at `/tmp/srp-ref`; counts are line counts of the
per-type manifests under `/tmp/srp-ref/assets/`, cross-checked against `asset-files.txt`.

| asset type | reference files (1.12.2) | reference manifest | required conversion for 26.3 |
|---|---:|---|---|
| blockstates | 298 | `blockstates-files.txt` | Rewrite 1.12.2 block ids to 26.3 ids; repair `variants`/`multipart` model paths and rotation keys; drop legacy fields; validate every referenced model id exists. |
| models/item | 667 | `models-item-files.txt` | Move `textures/items/` references to `textures/item/`; rename flattened item ids; rewrite parent model ids; keep `elements`/UVs (same conventions) and check atlas coverage. |
| models/block | 711 | `models-block-files.txt` | Move `textures/blocks/` to `textures/block/`; rename flattened block ids; rewrite parent model ids; convert 1.12 model aliases to modern names; add atlas sprite sources for custom textures. |
| textures (+ `.png.mcmeta`) | 1326 | `textures-files.txt` | Move `textures/blocks/`→`textures/block/` and `textures/items/`→`textures/item/`; rename flattened texture names in model/blockstate JSON; convert legacy animation keys (`frametime`→`frame`) and retain `animation`/`texture`/`gui` metadata; verify PNG signatures, do not re-encode valid PNGs. |
| sounds (`.ogg`) | 930 | `sounds-ogg-files.txt` | Keep Ogg Vorbis payloads at `assets/<ns>/sounds/<path>.ogg` (Horizon reads them as-is); lowercase/resolve relative ids used by `assets/srp_core/sounds.json`; **do not ship**: license unresolved, see `staging/sound_event/sounds-missing.json` (818 required, 51 absent even in the reference jar). |

Cross-cutting: `pack.mcmeta` must declare a Horizon-compatible format (26.3 / 97.1) instead of
1.12.2 format 3; all JSON/`.mcmeta` files need BOM/comment/trailing-comma cleanup; id renames
must be applied consistently across blockstates, models and texture references. No file is copied
or converted yet — `tools/convert_assets.py` is a planning skeleton and refuses `--apply`.

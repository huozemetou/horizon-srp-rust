# ASSET-PATH-FIX.md — plain resource paths for srp_core (2026-12-06)

## Rule enforced by the engine

`horizon/crates/horizon-mod-package/src/content.rs:35-57`:

> Checks a content path: `assets/` or `data/`, then `/`-separated parts of
> `[a-z0-9_.-]`, none of them `.` or `..` (vanilla's resource-location
> characters, so the path means the same on every OS).

```rust
pub fn check_path(name: &str) -> Result<(), String> {
    let bad = || format!("{name:?} is not a plain assets/ or data/ path");
    let mut parts = name.split('/');
    if !matches!(parts.next(), Some("assets" | "data")) { return Err(bad()); }
    let mut count = 0;
    for part in parts {
        count += 1;
        let chars_ok = part.bytes().all(|b| b.is_ascii_lowercase()
            || b.is_ascii_digit() || b"_.-".contains(&b));
        if part.is_empty() || part == "." || part == ".." || !chars_ok { return Err(bad()); }
    }
    if count < 2 { return Err(bad()); }
    Ok(())
}
```

Once during `content.rs:950-965` for every file in the package, and again for
file names produced at `content.rs:868,889`. A single failure returns `Err`, and
`horizon/crates/horizon-client/src/game/modding/mods/mod.rs:785-789` logs
`mod srp_core content not loaded: {e}` and `continue`s — dropping the whole
package. Log evidence: `/tmp/srp-smoke-final.log:15` rejected
`assets/srp_core/sounds/elviaDeath.ogg`.

Other boundaries, unchanged by this fix: file size `MAX_FILE = 16 MiB` and
package limits `MAX_FILES = 65,536`, `MAX_TOTAL = 512 MiB` (`content.rs:22-24`);
executable extensions and magic headers are refused by
`horizon/crates/horizon-mod-package/src/manifest.rs:1262-1315`. `check_path`
itself sets no name-length limit, and no path in this package is near those limits.

## Counts before / after

| Check (validator rule applied to every deployed path / JSON path string) | Before | After |
| --- | ---: | ---: |
| Non-plain files under `horizon-native-mods/srp_core/{assets,data}/**` | 14 | 0 |
| Non-plain `assets/…` strings in deployed JSON + derived parity JSON | 154 (4 files) | 0 |
| Uppercase sound-event refs in `assets/srp_core/sounds.json` | 14 (of 1417) | 0 (of 1417) |
| `reference/parity/asset-source-map.json` offending entries | 0 (992 rows, 4 path_corrections) | 0 (unchanged) |

The 154 strings were: `staging/sound_event/sounds-missing.json` 28,
`assets-manifest.json` 56, `audio-promotion-report.json` 14,
`sound-inventory.json` 56. Event ids accounted for another 42 references
(14 in `sounds.json`, 28 in `sounds-missing.json`).

## Renamed files (all under `horizon-native-mods/srp_core/assets/srp_core/sounds/`)

| Old | New |
| --- | --- |
| `elviaDeath.ogg` | `elviadeath.ogg` |
| `elviaHurt1.ogg` | `elviahurt1.ogg` |
| `elviaHurt2.ogg` | `elviahurt2.ogg` |
| `elviaHurt3.ogg` | `elviahurt3.ogg` |
| `elviaLiving1.ogg` | `elvialiving1.ogg` |
| `elviaLiving2.ogg` | `elvialiving2.ogg` |
| `elviaLiving3.ogg` | `elvialiving3.ogg` |
| `lenciaDeath.ogg` | `lenciadeath.ogg` |
| `lenciaHurt1.ogg` | `lenciahurt1.ogg` |
| `lenciaHurt2.ogg` | `lenciahurt2.ogg` |
| `lenciaHurt3.ogg` | `lenciahurt3.ogg` |
| `lenciaLiving1.ogg` | `lencialiving1.ogg` |
| `lenciaLiving2.ogg` | `lencialiving2.ogg` |
| `lenciaLiving3.ogg` | `lencialiving3.ogg` |

Byte content is unchanged: all 14 oggs were re-checked against the reference jar
by `convert_assets.py --check` (sha256 comparison, 784/784 live oggs match).
No model, texture, lang, data or blockstate path was non-plain, so none was renamed.

## References and generators updated

- `assets/srp_core/sounds.json`: 14 sound refs `srparasites:elviaDeath` →
  `srparasites:elviadeath`, etc. Event keys, `id`, subtitle, weight/pitch and
  event-to-audio semantics are unchanged.
- `data/srp_core/staging/sound_event/sounds-missing.json`: 14 `path`,
  `resource_id`, `reference_path` triples rewritten to the plain form;
  presence flags recomputed from the real jar sound list (767/51 → 781/37;
  these 14 jar entries are genuinely present, previously missed by case).
- `horizon-native-mods/srp_core/tools/convert_assets.py`:
  `plain_sound_name()` at :186 lowercases only the path part of a sound id;
  `render_sounds_json()` at :570 applies it on `--restore-sounds`; inventory
  generation and `--check` normalize the same way (so regeneration reproduces
  plain names from the jar, not from stale live case).
- `horizon-native-mods/srp_core/tools/gen_biome_sound_parity.py:219-249`:
  staging paths and resource ids are emitted plain, with case-insensitive jar
  presence matching so source evidence is not lost.
- `tools/asset_manifest.py:231,264-270`: case-insensitive jar provenance lookup
  so a plain live path still records the jar sha/bytes.
- Derived reports regenerated: `sound-inventory.json`,
  `audio-promotion-report.json`, `audio-unreachable.json`,
  `assets-manifest.json`, `resourcepack-validation.json`.
- `reference/parity/asset-source-map.json` audited: no offending path; left
  untouched. Source-of-truth files under `reference/` (jar-mirroring) were not
  renamed; the mapping happens at generation time.

## Commands and results (no Minecraft server started)

All commands run from `player-game/native/horizon-srp`.

| Command | Result |
| --- | --- |
| `python3 horizon-native-mods/srp_core/tools/convert_assets.py --restore-sounds` | `events=432, unique_refs=818`; refs now plain |
| `python3 horizon-native-mods/srp_core/tools/convert_assets.py --apply --check` | `CHECK PASS`; promoted 784, missing 27, unique_ogg 811, staged 0 |
| `python3 tools/asset_manifest.py` (regenerate) | `reconcile` all true; 2822 rows, 811 sound rows |
| `python3 tools/verify_resourcepack.py` (regenerate) | `errors=0`; 432 events, 1417 refs, 46 known unreachable |
| `python3 tools/extract_assets.py --check` | exit 0; 2009 selected, 68 missing-required, coverage 96.62% |
| `python3 tools/asset_manifest.py --check` | exit 0; crosscheck 811/811, `path_set_match=true` |
| `python3 tools/verify_resourcepack.py --check` | exit 0; `errors=0` |
| `bash tools/verify_assets.sh` | `ASSETS CHECK PASS` (includes `convert_assets.py --check`) |
| `python3 tools/verify_parity.py --json` | `"ok": true`, `failed=0`; 784 live ogg, 432 sound events |
| `python3 tools/verify_data_schema.py` | `"ok": true`; 11 recipes, 5 advancements, 5 loot, 55 structures |

Counts that intentionally did not move: 432 events, 811 unique oggs, 784 live
oggs, 2822 manifest rows, 405 blockstates, 906 models, 587 textures, 1417 sound
refs, 46 known-unreachable checks (38 sound + 8 texture). Case-insensitive macOS
filesystems made the old uppercase names resolve locally; after the fix the
*stored bytes of the path* are plain, which is what the engine validates.

## Residual violations / risks

1. No deployed file or JSON path string violates the rule now. Historical audit
   docs (`PLAYABILITY.md`, `BUILD-STATUS.md`, `SMOKE-READY.md`) still quote the
   old rejected path as evidence; they are snapshots, not loaded resources.
2. `gen_biome_sound_parity.py` still reads volatile `/tmp/srp-ref/.../asset-files.txt`,
   which is currently absent; its full run remains blocked independently of the
   case fix (PLAYABILITY.md hard blocker 5). The case-mapping code is in place,
   and `convert_assets.py --restore-sounds/--apply` reproduces the plain names
   from the jar today.
3. Pre-existing, unchanged parity gaps remain: 68 missing BMT assets, 8 unresolved
   texture refs, 27 sounds with no jar ogg, 55 structures staged rather than
   loadable. None causes wholesale package rejection.
4. GUI/client load is not proven in this turn: the server was deliberately not
   started; smoke is a separate step. Static gates above are all green.

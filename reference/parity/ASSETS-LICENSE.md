# SRP assets license / provenance policy

This file governs `reference/parity/assets-manifest.json` (generated deterministically by `python3 tools/asset_manifest.py`). The manifest is an **inventory + provenance record**.

## Status (from manifest, 2026-12-05 closure + local promotion)

- Reference jar available: `/tmp/srp-ref/SRParasites-1.10.9.jar` (local, not redistributed).
- Manifest rows: **2828** (blockstate 407, model 935, texture 667, sound 817, sound_event_registry 1, lang 1). `distribution_scope: "local-only"` (owner-requested live promotion for local use).
- License status: **repo-authored 2**, **unverified 2826** (all jar-derived rows remain unverified).
- BMT (block/model/texture): satisfied **1898**, missing **111** (blockstate 2 / model 29 / texture 80). Live rows 2684; staged_converted 1898; staged_extracted 1802.
- Extraction (reference jar): selected 1968, extracted **1743**, covered_by_shared_source **119**, absent_no_source **106**, ambiguous 0, derivable_generated 0.
- Promotion (`reference/parity/promotion-report.json`): promoted **1898** files (blockstate 405, model 906, texture 587), derived 0. Live assets now include promoted blockstates/models/textures + 2 repo-authored (lang/sounds.json). No audio promoted.

## Scope / current reality

- Jar-derived files **are present in repo staging** and **promoted to live `assets/srp_core/`** for blockstates/models/textures (owner-requested, local-only). This is not redistribution clearance.
- Live mod assets: promoted blockstates/models/textures + `assets/srp_core/lang/en_us.json` + `assets/srp_core/sounds.json` (repo-authored). No ogg shipped.
- Unresolved srp_core refs remain (see `reference/parity/promotion-unresolved.json`); no textures/models were fabricated.

## Repo staging is not distribution

Staging is evidence/working data. Packaging/release rules must exclude staging unless a row is `cleared`:
- Exclude paths/globs: `horizon-native-mods/srp_core/data/srp_core/staging/**`.
- Live promotion is `local-only` by owner request; `unverified` jar-derived binaries **must not** be redistributed/packaged without clearance.
- Do not copy/move/link any `unverified` or `not-redistributable` jar-derived binary into a shipped artifact.

## License statuses

| status | meaning | operational effect |
|---|---|---|
| `repo-authored` | Authored in this repo. | Safe to keep/live/package. |
| `unverified` | Provenance may be known but redistribution/derivative rights not cleared. Default for jar-derived assets. | Local-only use may exist by owner request; **must not** be redistributed/packaged. |
| `cleared` | Explicit permission/license recorded with evidence. | May be packaged for evidenced scope. |
| `not-redistributable` | Evidence shows redistribution not allowed. | Must not be packaged; remove from live/ship artifacts if required. |

## Evidence required to flip to `cleared`

A row may flip to `cleared` only with recorded evidence: (1) license text/URL covering the asset(s) and permitting redistribution/derivative use, OR (2) written permission from rights holder, OR (3) verifiable public-domain/CC-equivalent provenance. Third-party audio needs source license/attribution/redistribution terms. Ambiguous ARR+bundled MIT component is not sufficient for art/audio.

## Workflow

1. Identify row in `reference/parity/assets-manifest.json`.
2. Record dated evidence below.
3. Update `tools/asset_manifest.py` / reviewed override so row emits `license_status: cleared` only with evidence.
4. Re-run `python3 tools/asset_manifest.py && python3 tools/asset_manifest.py --check && python3 tools/verify_assets.sh`.
5. Only after `cleared` may binaries be packaged/redistributed.

## Evidence log

_None. No entries cleared._

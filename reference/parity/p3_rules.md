# P3 world-system rule parity (Batch E)

Evidence base: `horizon-native-mods/srp_core/src/lib.rs`, `reference/srp-ref-report.md`, `reference/parity/mapping.md`, `reference/spec/portability-matrix.json` (no recovered numeric SRP system-rule tables in durable ref; jar/decomp not copied).

## Rule diffs

| System | Rule | Reference value | Current value (before) | Verdict | Action/Evidence |
|---|---|---|---|---|---|
| Evolution phases | Phase progression | Not recovered in durable ref (SRP has phase system; no numeric table in spec) | `phase_from_points` thresholds 0/100/400/900/1800/3300/5600/8800/13200 + day_base=(day/12).clamp(0,6)+kill bonus (`src/lib.rs:342-364`) | EXCEPTION (unverified) | No reference numbers to diff; kept. Added deterministic trace `SRP: phase_transition ...` in `announce_phase` (`src/lib.rs:~760`). |
| COTH pulse | Pulse timing/spawn/infect | Not recovered in durable ref | phase>=2 every 3600t @offset 1200; spawns per-node pressure mob, infects terrain, converts nearby non-srp mobs to sim_human, adds evo/scent (`src/lib.rs:1695-1758`) | EXCEPTION (unverified) | Kept logic; added deterministic trace `SRP: coth_pulse phase=... nodes=... infected=... tick=...`. |
| Nodes | Node placement / rooting | Not recovered in durable ref | armor-stand markers, golden-angle ring r=24+18*i, y=80, target=(phase+1).min(8), retry failed summons (`src/lib.rs:815-853`) | EXCEPTION (unverified) | Kept; added `SRP: node_root phase=... new=... total=...`. |
| Node pressure/scent | Periodic spawns near players | Not recovered in durable ref | pressure every 3600t (phase>=2), scent swarm every 7200t (phase>=3), beckon event every 24000t (phase>=6) (`src/lib.rs:855-940`) | EXCEPTION (unverified) | Kept schedule; added `SRP: node_pressure` / `SRP: node_scent` / `SRP: beckon_spawn` traces. |
| Beckon stage mapping | Stage selection at high phase | Ref declares beckon_si..siv (+sv reference-only unrecovered). Mapping: stage1-4 <-> si..siv (`reference/parity/mapping.md:41-44`, registry entity-ids has beckon_si..sv; `src/lib.rs:498-499,118,200`) | phase>=8 spawned `beckon_siii` (stage 3), never `beckon_siv`; node/COTH default also capped at si | MISMATCH (fixed, evidence-backed) | Added `beckon_stage_for_phase`: 6->si,7->sii,8+->siv (highest declared recovered stage). Applied to beckon event + COTH/node pressure defaults. Test: `beckon_stage_mapping_covers_declared_stages`. Stage V left as explicit exception (unrecovered). |
| Assimilation | Nearby non-srp conversion | Not recovered (no rule table) | COTH pulse converts eligible non-player/non-srp mobs by profile chance to `srp_core:sim_human` only (`src/lib.rs:1736-1748`) | EXCEPTION (unverified/approx) | No reference mapping from each vanilla mob to assimilated variant; kept conservative sim_human fallback, recorded. |
| Root-spread / infestation | Block infection spread | Not recovered (no rule table) | `infect_block_near` random local replacement skipping srp_core blocks; periodic spread every 2400t phase>=2 + death spread (`src/lib.rs:942-987,1809-1827,2018-2024`) | EXCEPTION (unverified) | Kept; added deterministic `SRP: spread_pulse phase=... targets=... tick=...`. |
| Death reinforcement | Kill-side effects | Not recovered | parasite kill: -evo loss by phase; chance spawns sim_human and drops loot, spreads infection (`src/lib.rs:1985-2054`) | EXCEPTION (unverified) | No ref numbers; left behavior, no speculative change. |

## Traces added (cheap, interval-gated)
- `SRP: phase_transition phase=... name=... day=... kp=... ep=...`
- `SRP: node_root phase=... new=... total=...`
- `SRP: node_pressure phase=... kind=... tick=...`
- `SRP: node_scent phase=... tick=...`
- `SRP: beckon_spawn phase=... stage=... tick=...`
- `SRP: coth_pulse phase=... nodes=... infected=... tick=...`
- `SRP: spread_pulse phase=... targets=... tick=...`

## Exceptions (not guessed)
- Numeric SRP reference rules for phase thresholds, point gains/losses, node/coth timers, assimilation chances, spread radius/pattern not present in durable reference copy.
- Beckon Stage V (`beckon_sv`) exists in reference but is marked unrecovered/reference-only in code; not spawned.
- Assimilation target variant mapping (per vanilla mob -> specific assimilated form) not recovered; sim_human fallback retained.

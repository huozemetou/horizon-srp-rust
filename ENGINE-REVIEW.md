# ENGINE-REVIEW.md — final read-only spot check (2026-12-06)

Follow-up to the two prior passes. No cargo/gates run in this pass (runtime lock owned by another worker). dispositions: 10 FIXED, 2 STILL-OPEN (documented engine/data gaps only).

| Prior finding | Status | Code location | Verified evidence |
|---|---|---|---|
| 1 OrbBoom 10-tick pulse | FIXED | lib.rs:1662, 1922-1935; test 3507 | 10-tick pulse, damage + poison(100,0) |
| 2 OrbScary cooldown pulses | FIXED | lib.rs:1937-1940 | 10-tick hunger(100,0) analogue; item cooldown API absent (documented) |
| 3 OrbVoid pull + 10 damage within 25 | FIXED | lib.rs:1667, 1926-1927, 1942-1965; test 3516 | VOID_DAMAGE_RADIUS=25.0 is a dedicated scan radius, separate from p.blast (2.0); distance<25 applies 10 damage; pull/zero-velocity inside 4 |
| 4 x5 owner damage on all paths | FIXED | lib.rs:1673-1680, 453-455, 1923, 1798; test 3508 | orb_damage_value used by spawn, pulse and detonation |
| 5 Command orb fuses/damage | FIXED | lib.rs:401-403, 427, 451-455; tests 3509-3510 | Fuses 7/8; 2.0 is blast radius only |
| 6 Scent values per CFR | FIXED | CFR EntityParasiticScent.java:127; lib.rs:1664-1665, 1674, 1996-2007; tests 3511-3515 | Blindness duration=age, amplifier 3, stage 300, life 600 |
| 7 Dimension instead of overworld | FIXED | lib.rs:1673-1682, 1719-1773, 1778-1840, 1850-1856; tests 3526-3527 | dimension_or_fallback warns with entity id; correct dimension used when available |
| 8 Silent writes / missing report_result | FIXED | lib.rs:1669-1688, 446, 448, 1709, 1804, 1852, 2126, 2648; tests 3528-3529 | set_base_damage, all set_velocity and add_particle calls use report_bool; report_result exists and wraps both explode calls; failures eprintln SRP WARN |
| 9 /srp structures lists all ids | FIXED | lib.rs:3167-3168 | 55 ids joined |
| 10 deadblood palette slots | STILL-OPEN (documented) | lib.rs:1057-1073; generator 64-66 | 80 unresolved states refused and logged, no substitution |
| 11 Block-entity NBT | STILL-OPEN (documented) | horizon-native-mods/srp_core/tools/build_structure_data.py:70-84 | Chest NBT still not transcribed |
| 12 Doc/gate/weak-test discrepancies | FIXED | ENGINE-CLOSURE.md:21-22, 55, 130; lib.rs:3378-3382, 3504-3529 | Tautology removed; new orb/scent/dimension/report tests; literals=51 in doc |

Last-pass new issues rechecked: 25-block reach FIXED (1926/1961); scent one-host selection, no re-apply and despawn-on-host-death FIXED (host_id field 347, initialized 463/1789/2122, gate 1689-1690, selection 1996-2008, despawn 2009-2013; tests 3521-3525). The host id is internal state rather than the CFR entity NBT tag, but once-only semantics and host-death despawn are real.

Placeholder scan: lib.rs (3564 lines), srp_structures.rs (563), srp_attributes.rs (147) contain 0 hits for TODO/FIXME/todo!/unimplemented!/panic!/unreachable!/placeholder/stub/no-op.

Remaining STILL-OPEN items are only the two documented data/engine gaps (deadblood, block-entity NBT), unchanged by these fixes; no newly introduced placeholder or silent write in the four spot-checked fixes.

# Stock API migration (2026-12-16)

The mod now builds on the stock Horizon mod API. This is what changed and why.

## Why

PR [horizon-rust/horizon#23723](https://github.com/horizon-rust/horizon/pull/23723) added
`read_block_state`, `place_block`, `entity_dimension_id` and `living_hurt` to the host API.
It was closed on 2026-12-15: stock Horizon already covers those calls.

## Replacements

All shims are in `horizon-native-mods/srp_core/src/srp_stock_compat.rs`; the call sites are
unchanged.

| Former call | Stock composition |
| --- | --- |
| `host.read_block_state(dim, pos)` | `host.level(dim)?`, `level.in_place(host)`, `level.block_state(host, pos)` |
| `host.place_block(dim, pos, state)` | `level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS)` |
| `host.living_hurt(living, amount, type, source)` | `living.entity().hurt(host, type, amount, source, source)` |
| `host.place_structure_template(dim, snapshot)` | `host.edit_blocks(dim, &BlockEdit { .. })` built from the snapshot's blocks |
| `host.break_block_status(pos)` | `entity.level(host).destroy_block(host, pos, true, None, false)` |
| `host.block_state_destroy_speed(state)` | `host.block_states().destroy_speed(state)` |
| `host.block_state_light_emission(state)` | `host.block_states().light_emission(state)` |
| `cx.attack_target()` | `cx.mob().target(cx.host())` |
| `cx.is_climbing()` | `host.living(mob.entity())?.is_climbing(host)` |
| `living.has_effect(host, key)` | `living.potion_affected(host, key)` |
| `player.inventory_slot(host, slot)` | `player.inventory_slots(host)` lookup |
| `level.add_particle(host, options, state, at, velocity)` | `level.send_particles(host, options, state, at, velocity, 0.0, 0)` |
| `entity.dimension_id(host)` | `entity.level(host)?.dimension_id()` |
| `host.mob_age(mob)` | `host.living(mob.entity())?.baby(host)` (adult/baby only) |

## What stock cannot express

- **Mob in-love state.** There is no read or write. The breed goal still validates an adult
  pair, but cannot start vanilla breeding. The in-love writes were removed.
- **Forcing the climbing flag** (`GoalContext::climb`). The engine already climbs on
  climbable blocks, so the calls were dropped.
- **Exact mob age.** Only `LivingEntity.isBaby` is exposed.

These need a `mod API: ...` issue upstream if a use case depends on them.

## Verification

- `cargo check` against a clean worktree of official `horizon-rust/horizon` `origin/main`
  (`6b8cc6ea38`): 0 errors.
- `cargo test --offline --release` on the local dev tree: 89 passed, 0 failed.
- Dedicated server smoke on the local dev tree: see [FINAL-GATES.md](FINAL-GATES.md) history
  and the `smoke-*.log` files in the repo root.

# Horizon SRP (Rust rewrite)

Rust-native rewrite of the Scape and Run: Parasites (SRP) mod for the Horizon native mod runtime.

## Layout

- `horizon-native-mods/srp_core/` — canonical mod crate (`mod-srp-core`)
- `horizon-native-mods/srp_core/src/lib.rs` — core runtime/hooks/goals/state
- `horizon-native-mods/srp_core/src/srp_*.rs` — data tables / helpers
- `reference/` — recovered reference specs/data used for parity work
- `tools/` — generators / verification scripts
- `*.md` — build/parity/audit notes

## Build (check)

```bash
cd horizon-native-mods/srp_core
cargo check
```

## Notes

- This is a local/experimental native rewrite targeting Horizon's mod API/runtime.
- Some systems are still partial (see audit/parity docs in this repo).

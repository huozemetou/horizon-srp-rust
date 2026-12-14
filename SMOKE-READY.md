# SMOKE-READY — live SRP port verification (prepared, NOT run)

No server was started. Written while `srp-behavior` is still editing `srp_core`; do not run until that work is committed.

## Exact command
```bash
cd /Users/guish/horizon-local/player-game/native/horizon-srp
bash tools/verify_smoke.sh /tmp/srp-smoke-ready.log
```

## What the script does
- `cargo build --release` in `horizon-native-mods/srp_core` (line 27).
- Rebuilds host dylib if the engine HEAD string is absent (lines 28-33), copies it to `libhorizon_mod_host.dylib` (34).
- Static-rustc rebuild of BOTH mods from current `src/lib.rs` + entry template into `libmod_srp_core.dylib` / `libmod_zombie_hard.dylib`; rewrites `native-mods.json` with fresh sha256 + build identity (lines 89-116). Original manifest is restored on ERR via trap (18-21).
- Moves `data/srp_core/staging/ASSET-CONVERSION.md` to `srp_core/ASSET-CONVERSION.md` if present (23-26).
- Rebuilds the native `horizon-client` launcher only if its holder markers are absent (118-143).
- Starts: `./horizon-client --resources .../horizon-client/26.3 --game-dir smoke-game --dedicated --nogui --allowMissingMods >LOG 2>&1 &` (148).

## Expected pass markers
- stdout: `deployed: srp_core=<sha12>, zombie_hard=<sha12>`
- stdout: `decl=143/143 (source assertion; headless smoke has no player join)`
- log: `Done (` (last line echoed), then `SMOKE PASS: /tmp/srp-smoke-ready.log`
- log behavior evidence (prior run 23:24:28): `[SRP] Evolution Phase ... decl=143/143`, `[SRP] Parasite nodes have rooted (N nodes, phase 0)`

## Failure markers
- `decl mismatch: <n>/143` (source assertion, lines 156-157).
- `forbidden smoke line found in $LOG` from `panic|unknown entity|refusing native startup|no type of loaded mod` (case-insensitive, 159-162).
- No `Done (` in log (grep fails under `set -e`).
- Missing `decl=143/143` after the 120-iteration wait (150-153); timeout ≈120 s, exit 1.
- Native build/rustc/launcher errors (nonzero exit under `set -euo pipefail`).

## Prerequisites / duration
- Wait for `srp-behavior`: `src/lib.rs` mtime Dec 6 00:37:49 is NEWER than deployed `libmod_srp_core.dylib` (Dec 5 23:24:20, sha `d8d05688…b938ca`); the script rebuild is mandatory, so the manifest sha will change.
- Requires rustc/cargo 1.99.1, engine tree `../../../horizon-dd67b76` at HEAD `a8de75fa…`, resources at `horizon/.local/horizon-client/26.3`, `smoke-game/` with `eula=true` and `--allowMissingMods`.
- Java is NOT on PATH, but the launcher is a native Rust binary (`horizon-client`, no java/JVM strings); the prior successful run used the same setup. Binds port 25565 locally.
- Server startup took ~6 s in the prior log (`Done (5.347s)`); readiness loop caps at 120 s plus uncapped build time — allow several minutes.
- Read-only checks remain green; this script is NOT read-only (rebuilds + deploys artifacts).

## RESULT — executed 2026-12-06, FAILED (no retry: deterministic)
Full command: `cd /Users/guish/horizon-local/player-game/native/horizon-srp && bash tools/verify_smoke.sh /tmp/srp-smoke-final.log` → EXIT=1.
Cargo stage passed (`Finished release profile ... in 0.28s`) with warnings: SDK `helpers.rs:46` unused Result; `src/lib.rs:18` AtomicBool, `:26` Hand, `:229` dead-code variants, `:1389` unused `smoke_options` (4 mod warnings).
Verbatim build failure:
```
error[E0583]: file not found for module `srp_attributes`
  --> /Users/guish/horizon-local/player-game/native/horizon-srp/._build/srp_core/mod.rs:21:1
   |
21 | mod srp_attributes;
   | ^^^^^^^^^^^^^^^^^^^
   = help: to create the module `srp_attributes`, create file ".../._build/srp_core/srp_attributes.rs" or ".../._build/srp_core/srp_attributes/mod.rs"
error: aborting due to 1 previous error; 2 warnings emitted
... returned non-zero exit status 1.
```
Diagnosis: caused by the new behavior edits, not environmental. `src/lib.rs:21` now declares `mod srp_attributes;` and `src/srp_attributes.rs` exists, but `verify_smoke.sh:103-109` merges only `src/lib.rs` into `._build/srp_core/mod.rs` and never copies sibling modules, so static-rustc cannot resolve it. Cargo itself compiles the crate; only the smoke harness's single-file assumption fails.
Deployed `libmod_srp_core.dylib` unchanged (sha `d8d056882faf…`, mtime Dec 5 23:24:20); `native-mods.json` restored by ERR trap. Server never launched, so `/tmp/srp-smoke-final.log` is stale (Dec 5 21:50) and contains NO markers from this run: no `[SRP] Evolution Phase ... decl=143/143`, no `Parasite nodes have rooted`, no `Done (` from this run. No new runtime errors/warnings can be assessed yet. BUILD-STATUS's known rejected sound path remains the only prior-run content warning.
Fix needed before rerun: copy `src/*.rs` siblings into `._build/srp_core/` (or declare the module inline) in the static-rustc path; then rerun the exact command above once.

## RESULT — final PASS 2026-12-06 00:43 (supersedes the FAILED result above)
Harness fixes: `. _build/srp_core/` now mirrors all `srp_core/src/**/*.rs` (so `mod srp_attributes;` resolves); extern selection prefers `.dylib`/`.rlib` over `.rmeta` (a lexicographically earlier rmeta had caused 36 MIR/rlib errors). No `srp_core` source was edited.
Command: `cd /Users/guish/horizon-local/player-game/native/horizon-srp && bash tools/verify_smoke.sh /tmp/srp-smoke-final.log`
Exact stdout tail:
```
deployed: srp_core=37841ac3436f, zombie_hard=b21802f4af13
decl=143/143 (source assertion; headless smoke has no player join)
[00:43:03] [Server thread/INFO]: Done (4.853s)! For help, type "help"
SMOKE PASS: /tmp/srp-smoke-final.log
```
Deployed sha256 `37841ac3436f4869a458965b931278ba55a4b18bf2f26f0a416a5b35300db675` (pinned in `native-mods.json`, identity `a8de75fa… srp_core 0.1.0 1.99.1`).
Fresh log: `/tmp/srp-smoke-final.log`, mtime `Dec 6 00:43:04 2026`, 44 lines. Markers present: `SRP: intents wired=13/13 target_wired=true exceptions=0`, `SRP: unrecovered_goal ×10` + `total=10 projectile=10`, `SRP: phase_transition phase=0`, `[SRP] Evolution Phase §c0§r ... decl=143/143`, `SRP: node_root`, `[SRP] Parasite nodes have rooted (1 nodes, phase 0)`.
Warnings/errors: 0 `error` lines in harness output; no panic/unknown/refusing lines. Build warnings: known SDK `helpers.rs:46` unused Result; `AtomicBool`, `Hand`, dead-code variants, `smoke_options` (4 mod warnings). Runtime warnings only the known rejected `elviaDeath.ogg` non-plain path and vanilla `ambient_entity_effect` particle notice — no new runtime errors.

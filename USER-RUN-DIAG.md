# USER-RUN DIAG (read-only investigation, 2026-12-06)

## What ran
- No horizon/minecraft/java process was alive at check time: `ps -axo pid,lstart,command | grep -iE 'horizon|minecraft|srp|java'` empty.
- `~/.zsh_history` lines 619-823: repeated `/Users/guish/horizon-local/僰...\ Horizon.command ; exit;` (mojibake of `启动 Horizon.command`); history mtime Dec 6 11:29:46 matches the log's last save.
- `/Users/guish/horizon-local/启动 Horizon.command` = `cd /Users/guish/horizon-local/player-game/native/horizon-srp`, `DYLD_LIBRARY_PATH=$DIR`, `HORIZON_HOME=/Users/guish/horizon-local/player-home`, `exec $DIR/horizon-client --resources /Users/guish/horizon-local/horizon/.local/horizon-client/26.3 --game-dir /Users/guish/horizon-local/player-game --name Steve`.
- The other `.command` files (in `native/horizon-srp/` and `native/zombie_hard/`) cd into `native/zombie_hard`, whose `native-mods.json` lists only `libmod_zombie_hard.dylib`; they are NOT the run that produced SRP log lines.
- User session: `/Users/guish/horizon-local/player-home/logs/latest.log` 11:20:26 -> 11:29:42 (352 lines); world starts at 11:20:48 and 11:22:32.
- Later, unrelated headless smoke run: `.../native/horizon-srp/smoke-game/logs/latest.log` 12:59:30-12:59:40; SRP dylibs were rebuilt 12:59:29, AFTER the user's session.

## Mod load state
- `latest.log:15`: `Horizon: content from 2 mod(s) in /Users/guish/horizon-local/player-game/.horizon-cache/mod-content/081642a39cd301d7`.
- That cache's `horizon-enabled-mods.json` = `{"srp_core":"both","zombie_hard":"server"}`; `player-game/horizon-mods.txt` = `mod.srp_core:true`, `mod.zombie_hard:true`.
- `latest.log:47`: `41244 block states, 2342 items, 67 biomes` (final headless build later reports 41284). srp_core WAS loaded in the user's run.
- `latest.log:63-66`: `SRP Evolution Phase 0 (Dormant) — day 0 ... [kp=0 decl=143/143 gtd=0 ead=0]`; `Parasite nodes have rooted (1 nodes, phase 0)`; `A survivor joined ... ep=0`.
- `/Users/guish/horizon-local/player-game/srp_core_state.txt` mtime 11:27:25: `kill_points=0 nodes=1 evo_points=0 scent=0 node=24,80,0`.
- No SRP block-write or parasite-spawn lines in the user's log. The 12:46 headless gz log shows why: `System chat: That position is not loaded`, `structure srp_core:ballbig at [0, 64, 0] rot=0: 0/804 blocks written, 804 refused`, `projectile spawn refused by the host`.
- `native/horizon-srp/_src/mod.rs:821` shows the only phase-0 node is an `Invisible:1b, Marker:1b` armor stand (no visible model).

## World / instance state
- Newest world: `/Users/guish/horizon-local/player-game/saves/新的世界 (2)/level.dat`, mtime Dec 6 11:29:44. NBT: `LevelName=新的世界`, `DataVersion=5023`, `Version.Name=26.3`, `GameType=0` (SURVIVAL), `Time=8554` ticks (day 0, ~14:33 in-game), `initialized=1`; two player UUIDs saved at 11:29:42/44.
- Older worlds: `saves/新的世界` level.dat 11:21:00 (`Time=19042`, GameType 0) and `saves/新的世界 (1)` Dec 5 16:25:53 (GameType 1). Headless world: `smoke-game/world/level.dat` 12:59:40.
- `新的世界 (2)` was created 11:22:32 (`datapacks.json`, `session.lock`) AFTER SRP content loaded at 11:20 — the world does not predate the mod install. Current dylib rebuild (12:59) is newer than this play session.
- Overworld has 4 `.mca` region files (`r.-1.-1`, `r.-1.0`, `r.0.-1`, `r.0.0`) and 4 entity files, mtimes 11:26-11:29:42: play stayed around spawn; `options.txt` has `renderDistance:6`, `simulationDistance:5`.

## Most likely reason for "no content"
- `_src/mod.rs:344-348`: phase = max(day/12, points-phase, kill-bonus); with kp=0, ep=0, day=0 the phase stays 0.
- `_src/mod.rs:806`: `node_tick` returns immediately when phase < 2; `_src/mod.rs:1510-1517`: nest building and spawns happen only at phase >= 2. At phase 0 the only SRP object is the invisible node marker at (24,80,0).
- Content was registered but nothing generates until day >= 12 or 100 evolution points (kills); structures only appear via commands and fail when columns are unloaded.

## Canonical launch (fixed 2026-12-06)
- Use repo-root `启动 SRP.command` (canonical). It preflights srp_core+dylibs/resources, prints active mod ids+sha256s and cache hash, runs the verified SRP command, then prints latest log path + `content from 2 mod(s)` check.
- Canonical command (same as launcher): `cd player-game/native/horizon-srp && DYLD_LIBRARY_PATH=$PWD HORIZON_HOME=/Users/guish/horizon-local/player-home ./horizon-client --resources /Users/guish/horizon-local/horizon/.local/horizon-client/26.3 --game-dir /Users/guish/horizon-local/player-game --name Steve`
- Root `启动 Horizon.command` now delegates to `启动 SRP.command`. The misleading `player-game/native/horizon-srp/启动 Horizon + zombie_hard.command` was renamed to `启动 zombie_hard ONLY (不是SRP).command` (it launches zombie_hard-only). Real zombie_hard launcher remains at `player-game/native/zombie_hard/启动 Horizon + zombie_hard.command` (unchanged).
- Troubleshooting: "empty world" before phase 2 is expected (phase gating, day 0/ep=0 => no structures/spawns; only invisible node marker). Confirm load via log line `content from 2 mod(s)` and `[SRP] A survivor joined`.

## Runtime fix 2026-12-06 (empty-world report)
- Launcher failure (zombie_hard 0.1.0 (Both) ... found (Server)) was a bad hand-packaged dylib pair; rebuilt through tools/verify_smoke.sh (mod_side -> Side::Server for zombie_hard).
- SIGSEGV in GeneralTypesRegistrar::declare_general_entity came from extending the vendored GeneralEntityCategory enum (ABI mismatch with prebuilt libmod_api). Reverted to Misc only; categories are not used for spawning.
- Natural spawns now come from the mod tick spawner (SRP: phase_spawn ...), not the engine biome modifier: mod entity types are not admitted via gtd (gtd=0) before data-pack biome modifiers run. Biome modifier removed.
- Verified client run: content from 2 mod(s), world opens, phase_spawn phase=0 id=srp_core:buglin count=3 tick=200 and count=4 tick=400 (~10s/20s). No commands needed.
- Smoke: tools/verify_smoke.sh PASS, Done (10.293s), sha 4a12e56940ad.

# SRP 本地实际测试报告（2026-12-14）

## 结论

- **PASS（非交互本地 smoke）**：检测到 srp_core dylib 相对源码陈旧，已按项目正常路径重建；本地 dedicated headless smoke 启动成功，srp_core hook/banner 出现，`decl=143/143`，无 forbidden/crash 线。
- **未完整验证**：`/srp status` 等需要玩家进入游戏的交互命令未验证（headless `--nogui` 无玩家）；GUI 交互式实际游玩未验证。

## 运行了什么命令

1. 状态检查（只读）：
   - 检查 `libmod_srp_core.dylib` / `libmod_zombie_hard.dylib` / `native-mods.json` / 源码 mtime+sha256+git 状态。
   - 检查 `tools/verify_smoke.sh`、`SMOKE-READY.md`、`BUILD-STATUS.md`、`smoke-game/`、资源与引擎树。
   - 环境检查：`git -C /Users/guish/horizon-local/horizon-dd67b76 rev-parse HEAD`（`a8de75faf2323bd710a15b47317664f7d1190a57`）；`lsof -nP -iTCP:25565 -sTCP:LISTEN`（无占用）。

2. 清理陈旧锁（最小必要）：
   - 删除陈旧 `smoke-game/world/session.lock`（运行前存在；无 horizon-client 进程/无端口占用）。

3. 实际重建 + 本地 smoke（项目现成脚本）：
   - `cd /Users/guish/horizon-local/player-game/native/horizon-srp && bash tools/verify_smoke.sh /tmp/srp-smoke-20261214.log`

   脚本实际行为（按脚本内容）：对 srp_core/zombie_hard 执行 `cargo build --release`（mod deps）并用 static-rustc 将 `src/**/*.rs` 合并到 `._build/<mod>/mod.rs` 编译部署 `libmod_*.dylib`，更新 `native-mods.json`，必要时重建 host/launcher，然后启动：
   - `./horizon-client --resources "$REPO/horizon/.local/horizon-client/26.3" --game-dir "$ROOT/smoke-game" --dedicated --nogui --allowMissingMods >"$LOG" 2>&1`

## 陈旧判定 / 重建证据

- 重建前（陈旧）：
  - `libmod_srp_core.dylib` mtime = `2026-12-14 16:53:19`，sha256 = `24a92bd3e258c6d06b37300f7fe0954d1fe4b813019323df6833568af5001d7f`（与当时 `native-mods.json` 一致）。
  - `horizon-native-mods/srp_core/src/lib.rs` mtime = `2026-12-14 18:00:07`（晚于已部署 dylib；本地未提交源码改动，`git status` 无 staged，最近提交为 `2d34e92 feat: initial Rust rewrite of Horizon SRP mod`）。
- 重建后：
  - `libmod_srp_core.dylib` mtime = `2026-12-14 22:03:59`，size = `13862208`，sha256 = `08507860654667987e7fe45a671d5189355ace14f626cf8323ab3126b7a06d29`。
  - `native-mods.json` 已更新为同一 sha/identity：`a8de75faf2323bd710a15b47317664f7d1190a57 srp_core 0.1.0 1.99.1`（磁盘 dylib 与 manifest 匹配）。
  - `zombie_hard` 也被脚本重建（mtime 变化），但 sha 不变且与 manifest 匹配：`a0e4b35271389152...`。
  - 源码声明数检查：`horizon-native-mods/srp_core/src/lib.rs` 中 `SRP_DECLARED` = `143`。

## 关键运行证据（日志路径 + 关键行）

- 主日志（本次保存）：`/Users/guish/horizon-local/player-game/native/horizon-srp/smoke-actual-20261214.log`
- 原始脚本输出日志：`/tmp/srp-smoke-20261214.log`（同内容拷贝）

关键行：

- `smoke-actual-20261214.log:288`
  - `[22:04:09] [Server thread/INFO]: Done (7.746s)! For help, type "help"`
- `smoke-actual-20261214.log:293`
  - `[22:04:09] [Server thread/INFO]: §4[SRP]§r Evolution Phase §c0§r (Dormant) — day 4. Parasites grow stronger. §7[kp=234 decl=143/143 gtd=0 ead=0]`

补充证据：

- 日志中有 `258` 行 `Horizon: custom model entity srp_core:*` 注册输出（srp_core mod 已加载并完成实体声明/注册）。
- 对日志做 forbidden 扫描（`panic|unknown entity|refusing native startup|no type of loaded mod|content not loaded`，忽略大小写）：**0 命中**。
- 运行后无残留存活 `horizon-client` 进程（仅观察到已 defunct 子进程记录）。

## 未验证项 / 阻塞项

- 未验证 `/srp status` 等游戏内命令输出：本次为 dedicated `--nogui` headless smoke，无玩家连接，无法执行玩家命令。
- 未验证 GUI/真实客户端交互、寄生体实际行为流（扩散/攻击/方块交互等）——需要人工进游戏验证。
- 执行说明：`verify_smoke.sh` 本身已启动并产生日志证据，但包裹它的 eval 单元在 30s cell timeout 时被中断，脚本最终的 `SMOKE PASS` 回显/收尾未由该包装器捕获到；我已按脚本同等验收条件手工核对日志（Done + decl=143/143 + 无 forbidden 行）。
- 运行前存在陈旧 `smoke-game/world/session.lock`，已移除后重试 smoke（属于 smoke 目录陈旧锁，不是用户数据内容）。

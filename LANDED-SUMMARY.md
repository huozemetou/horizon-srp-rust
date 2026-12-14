# SRP 1:1 全量落地 — 最终总结（2026-12-06，最终复核后）

## 用户诉求
“SR 皮模组 1:1 全量落地” = 以 Scape and Run: Parasites 1.10.9（Forge 1.12.2，jar sha256 `91051446401d0a7f346f53fc5f3f07658d4b8b36d22f19f4dfefae511a52f37b`）为唯一参考，在 Horizon 26.3 上以原生 Rust mod `srp_core` 复刻全部可恢复事实；1:1 的定义是“恢复的事实全部落地 + 无法落地的部分有可追溯例外”，不伪造数据。

## 已落地且已验证
- ID/数据：143/143 实体（顺序匹配 `declared-rows.rs`）、387 blocks（deadblood 为恢复的第 387 个 block）、298 items（285 spec + 13 `spawn_*` 扩展）、11 loadable recipes、5 参考 loot + 47 实体 loot = 52、5 loadable advancements、432 sound events、8 staged biomes、55 staged structures（12030/12030 NBT cells，0 unresolved）。
- 资产：live 2778 文件（409 blockstate / 933 model / 649 png / 785 ogg）；1991 转换提升；manifest 2842 行；283 个必需 item model 全在（15 个 reference-stale lang id 排除）；缺 8 个纹理引用。
- 属性/行为：6 个 living 属性 + size 覆盖全部 143 实体；8/8 新恢复 goal list 接入 `SRP_GOAL_TABLE`，13/13 intents wired；`SRP_UNRECOVERED` 18→10（均为非生物 projectile）。
- 部署（最终复核）：`libmod_srp_core.dylib` sha256 `b78357a03e4d62dda3ff88eaab9105acdb45e6217c73e02a439f22af49a59bb7`，与 `native-mods.json`、磁盘、`/tmp/srp-smoke-closed.log` 三方一致；identity `a8de75faf2323bd710a15b47317664f7d1190a57 srp_core 0.1.0 1.99.1`。
- Smoke（最终 2026-12-06，palette fix 后）：只删除旧的派生 `smoke-game/.horizon-cache/mod-content`，再跑 `bash tools/verify_smoke.sh /tmp/srp-smoke-palette.log`：EXIT 0、`SMOKE PASS`、`decl=143/143`、`Done (8.732s)`、`content from 2 mod(s)`、**41284 block states** / 2342 items / 67 biomes、零 refusal/SRP WARN（新增 24 个已注册 variant state）。

## 最终运行时复核
- Smoke 日志 `/tmp/srp-smoke-closed.log:15,20`；零 `refus|not one of|not loaded`，仅 vanilla `ambient_entity_effect` 提示。
- 服务端 stdin 控制台（真实输出 `/tmp/srp-console5.log`）：`srp structures` → 55 ids；`srp structure ballbig 0 10 0` → **804/804 blocks written，0 refused、0 skipped**；`srp projectile orbboom 0 20 0` → `projectile orbboom spawned as #326 at [0.0, 20.0, 0.0]`；`srp status` → Phase 0。修复前同一命令为 698/804、106 refused；无玩家加入时列未加载得到 0/804。
- offscreen 客户端 fresh world：EXIT 0，report `error:null`、822 frames、49 chunks、881 meshed sections；`/tmp/srp-palclient.log` `content from 2 mod(s)`、41284 block states / 2342 items / 67 biomes；0 warn/error/refusal。op 2 的 `structure/projectile` 在单人 chat 返回 `Incorrect argument for command`，以服务端控制台输出为准。

## 10 门禁矩阵（全部证据可复核）
| # | 命令 | 结果 |
|---|---|---|
| 1 | `python3 tools/extract_assets.py --check` | ok true；2842 rows，missing_required_selected=8，derivable_generated=14，ambiguous=0 |
| 2 | `python3 tools/asset_manifest.py --check` | ok true；387 blocks / 298 items / 2842 rows，missing=8（全 texture），8 reconcile true |
| 3 | `python3 tools/verify_resourcepack.py --check` | ok true；409 blockstates / 931 models / 649 png，errors=0，known_unreachable=41 |
| 4 | `bash tools/verify_assets.sh` | ASSETS CHECK PASS；live_ogg=785，missing_in_jar=26，staged_converted=1991 |
| 5 | `python3 tools/verify_parity.py --json` | ok true，checks=6，failed=0；blocks=387/387 |
| 6 | `python3 tools/verify_data_schema.py` | ok true；errors=[]；recipes=11，advancements=5，loot_reference=5，structures=55；palette_states_checked=123，palette_states_unregistered=0 |
| 7 | `python3 horizon-native-mods/srp_core/tools/convert_assets.py --check` | CHECK PASS；811 unique / 785 present / 26 missing ogg |
| 8 | `python3 tools/verify_live_assets.py` | exit 1（预期）；ok:false；0 missing blockstates，283 required item models 全在，8 unresolved texture refs |
| 9 | `cd horizon-native-mods/srp_core && cargo test --offline --release` | 13 passed / 0 failed |
| 10 | sha 一致性 | disk = `native-mods.json` = smoke = `b78357a03e4d…219c02` |

精确输出：`/tmp/srp-final3-gates/g1..g9.out`。

## 证据链接
- [FINAL-GATES.md](FINAL-GATES.md) — 门禁逐条；[FINAL-CLOSURE.md](FINAL-CLOSURE.md) — 最终闭环矩阵与例外。
- [reference/parity/LANDING.md](reference/parity/LANDING.md)、[reference/parity/DASHBOARD.md](reference/parity/DASHBOARD.md)、[reference/parity/counts.json](reference/parity/counts.json) — 落地状态与计数权威。
- [BEHAVIOR-PARITY.md](BEHAVIOR-PARITY.md)、[CONTENT-PARITY.md](CONTENT-PARITY.md)、[ASSET-CLOSURE.md](ASSET-CLOSURE.md)、[ENGINE-CLOSURE.md](ENGINE-CLOSURE.md)。

## 仍然存在的精确例外（不是 blocker，但不可宣称无缺口）
- 8 个 unresolved 纹理（7 frost-bush + 1 venkrolsv，jar/CFR 全库无源）；26 个 jar ogg 无对应 ogg；`known_unreachable=41`。
- 5 个 block-entity NBT tags 在 2 个结构中（Items 为空；host API 只读）；无 mod-facing 自然 worldgen 模板注册；自定义 effect id / 物品冷却未登记。
- 10 条 projectile 例外 + GUI/音频实测未完成；ARR 许可 `LicenseRef-All-Rights-Reserved`，`unverified` / `local-only`。
- 运行时：旋转后的 slab/trunk 状态已补进 `state_properties` 与 live blockstate，ballbig 804/804、0 refused；生成器仍读 volatile `/tmp/srp-ref`。

## 如何复核（无需服务器）
```sh
cd /Users/guish/horizon-local/player-game/native/horizon-srp
python3 tools/extract_assets.py --check
python3 tools/asset_manifest.py --check
python3 tools/verify_resourcepack.py --check
bash tools/verify_assets.sh
python3 tools/verify_parity.py --json
python3 tools/verify_data_schema.py
python3 horizon-native-mods/srp_core/tools/convert_assets.py --check
python3 tools/verify_live_assets.py
cd horizon-native-mods/srp_core && cargo test --offline --release
# 重跑 smoke 前只需删派生缓存（不要动 saves/config）：
# rm -rf smoke-game/.horizon-cache/mod-content
# bash tools/verify_smoke.sh /tmp/srp-smoke-palette.log
```

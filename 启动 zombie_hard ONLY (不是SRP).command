#!/bin/zsh
# 双击启动 Horizon + zombie_hard（离线单人，只有 zombie_hard，不含 SRP）。关闭窗口即退出游戏。
# 注意：这是 zombie_hard-only 启动器。要玩 SRP 请用仓库根目录的“启动 SRP.command”。
DIR="/Users/guish/horizon-local/player-game/native/zombie_hard"
cd "$DIR" || exit 1
export DYLD_LIBRARY_PATH="$DIR"
export HORIZON_HOME=/Users/guish/horizon-local/player-home
exec ./horizon-client \
  --resources "/Users/guish/horizon-local/horizon/.local/horizon-client/26.3" \
  --game-dir "/Users/guish/horizon-local/player-game" \
  --name Steve

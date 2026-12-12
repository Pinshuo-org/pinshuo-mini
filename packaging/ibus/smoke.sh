#!/bin/bash
# 装好的 IBus 引擎能不能真的起来:在一次性的 D-Bus 会话里起 ibus-daemon,再按组件文件里的方式(--ibus)起引擎,
# 它必须一直运行(被 timeout 终止,退出码 124),且没有报"布局不一致"。引擎是手写 libibus FFI,启动时核对 IBusEngine 的大小,
# 发行版的 ibus 版本不同于 1.5.35 时这里会暴露出来。在容器里运行(包装好之后,引擎和 ibus 都已装好)。
#
#   packaging/ibus/smoke.sh /path/to/ibus-engine-pinshuo-mini
set -euo pipefail
engine=${1:?usage: $0 ENGINE}
export HOME=$(mktemp -d) XDG_RUNTIME_DIR=$(mktemp -d)
chmod 700 "$XDG_RUNTIME_DIR"
export PINSHUO_MINI_GATEWAY=unix:$XDG_RUNTIME_DIR/gw.sock
[ -s /etc/machine-id ] || dbus-uuidgen --ensure
ibus version || true
ENGINE=$engine LOG=$HOME/engine.log dbus-run-session -- bash -c '
    ibus-daemon --replace --panel disable --xim=false >"$HOME/daemon.log" 2>&1 &
    sleep 3
    rc=0; timeout 5 "$ENGINE" --ibus >"$LOG" 2>&1 || rc=$?
    echo "engine exit code: $rc (124 = still running when stopped)"
    echo "--- engine log"; cat "$LOG"; echo "--- daemon log"; tail -5 "$HOME/daemon.log"
    [ "$rc" = 124 ]
' && echo "PASS engine starts under ibus-daemon" || { echo "FAIL engine did not stay running"; exit 1; }

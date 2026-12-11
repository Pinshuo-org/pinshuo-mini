#!/usr/bin/env bash
# IBus 前端的测试:在容器里构建和运行。
# 用法: frontends/ibus/tests/run-in-container.sh [unit|e2e|all]
#   unit   cargo test --lib(纯逻辑和 FFI 布局核对)
#   e2e    构建引擎和假 Gateway,用真实的 ibus-daemon 和引擎进程跑 tests/e2e/scenarios.py
#   all    默认,两者都跑
# 依赖先用联网的一步 cargo fetch 下到卷里;之后的构建和测试都 --offline --locked,容器 --network=none。
# 环境变量 PINSHUO_TEST_PREFIX(默认 pinshuo-mini-ibus):镜像、容器和缓存卷的名字前缀。
# 退出码:全部通过 0;测试失败非零;构建或容器失败返回对应的非零码。
set -euo pipefail
FRONTEND=$(cd "$(dirname "$0")/.." && pwd)
ROOT=$(cd "$FRONTEND/../.." && pwd)
PREFIX=${PINSHUO_TEST_PREFIX:-pinshuo-mini-ibus}
IMAGE=$PREFIX-test
MODE=${1:-all}
case "$MODE" in unit | e2e | all) ;; *)
    echo "usage: run-in-container.sh [unit|e2e|all]" >&2
    exit 2
    ;;
esac
# 源码目录只读挂进容器;cargo 的下载缓存和构建产物放在卷里,宿主的 target 目录不被污染。
VOLUMES=(-v "$PREFIX-cargo:/cargo" -v "$PREFIX-target:/target" -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/target)

echo "[image] podman build $IMAGE"
timeout 1500 podman build --network=host -t "$IMAGE" -f "$FRONTEND/Containerfile" "$FRONTEND" </dev/null

echo "[fetch] cargo fetch(联网,依赖缓存到卷)"
timeout 1800 podman run --rm --network=host --name "$PREFIX-fetch" --security-opt label=disable \
    -v "$ROOT:/src:ro" "${VOLUMES[@]}" -w /src "$IMAGE" cargo fetch --locked </dev/null

run() { # run <容器里执行的 bash 命令>
    timeout 1800 podman run --rm --network=none --security-opt label=disable \
        -v "$ROOT:/src:ro" "${VOLUMES[@]}" -w /src "$IMAGE" bash -c "$1" </dev/null
}

if [ "$MODE" = unit ] || [ "$MODE" = all ]; then
    echo "[unit] cargo test --offline --locked -p pinshuo-ibus --lib"
    run 'cargo test --offline --locked -p pinshuo-ibus --lib'
fi

if [ "$MODE" = e2e ] || [ "$MODE" = all ]; then
    echo "[e2e] 构建引擎和假 Gateway,然后跑场景"
    run '
set -euo pipefail
cargo build --offline --locked -p pinshuo-ibus --bins --examples
ENGINE=/target/debug/ibus-engine-pinshuo-mini
GATEWAY=/target/debug/examples/ibus-fake-gateway
mkdir -p /work/home /work/run /usr/share/ibus/component
chmod 700 /work/run
# 组件文件:模板里的引擎路径换成刚构建的,图标用 ibus 主题里的通用图标。
sed -e "s|@PINSHUO_ENGINE_EXEC@|$ENGINE|" -e "s|@PINSHUO_ICON@|input-keyboard|" \
    /src/frontends/ibus/src/pinshuo-mini.xml.in >/usr/share/ibus/component/pinshuo-mini.xml
dbus-uuidgen --ensure
export HOME=/work/home XDG_CONFIG_HOME=/work/home/.config XDG_RUNTIME_DIR=/work/run
export PINSHUO_MINI_GATEWAY=unix:/work/gw.sock
dbus-run-session -- bash -c "
    ibus-daemon --replace --panel disable --xim=false >/work/daemon.log 2>&1 &
    python3 -I /src/frontends/ibus/tests/e2e/scenarios.py $GATEWAY /work/gw.sock /work/daemon.log
"'
fi
echo "[done] $MODE 通过"

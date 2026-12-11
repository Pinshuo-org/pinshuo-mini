#!/usr/bin/env bash
# Windows TSF 前端的测试和交叉编译:在容器里构建和运行,宿主只需要 podman。
# 用法: frontends/tsf/tests/run-in-container.sh [lock|unit|cross|installer|all]
#   lock       联网生成或更新 frontends/tsf/Cargo.lock(只有这一步以读写方式挂源码)
#   unit       cargo test --workspace:Linux 上的逻辑和 TCP 回环级测试(容器 --network=none)
#   cross      cargo xwin 交叉编译 x86_64-pc-windows-msvc:DLL、代理、桌面测试程序,并把 Windows 测试程序(--no-run)也编出来;
#              第一次要联网下载 Windows SDK 和 CRT 到卷里。产物在容器里的 /target,同时复制到 frontends/tsf/dist/x86_64/
#   installer  在 cross 的产物上用 makensis 构建 NSIS 安装器,放进 frontends/tsf/dist/
#   all        默认:unit、cross、installer
# 环境变量 PINSHUO_TEST_PREFIX(默认 pinshuo-mini-tsf):镜像、容器和缓存卷的名字前缀。
# 环境变量 PINSHUO_MINI_VERSION:安装器的版本号(发布时取自标签);不设则取 Cargo.toml 里的版本。
# 注意:这里只有"编得过"和"Linux 上的逻辑测试通过"。DLL 真正被 Windows 的 TSF 加载、管道安全设置、桌面端到端测试,
# 只能在真实的 Windows 上跑(scripts/desktop-test.ps1),本脚本不做,也不能证明它们。
# 退出码:全部通过 0;测试失败非零;构建或容器失败返回对应的非零码。
set -euo pipefail
FRONTEND=$(cd "$(dirname "$0")/.." && pwd)
ROOT=$(cd "$FRONTEND/../.." && pwd)
PREFIX=${PINSHUO_TEST_PREFIX:-pinshuo-mini-tsf}
IMAGE=$PREFIX-test
MODE=${1:-all}
case "$MODE" in lock | unit | cross | installer | all) ;; *)
    echo "usage: run-in-container.sh [lock|unit|cross|installer|all]" >&2
    exit 2
    ;;
esac
TARGET=x86_64-pc-windows-msvc
# 依赖缓存、构建产物、Windows SDK 都放在卷里,宿主的 target 目录不被污染。
VOLUMES=(-v "$PREFIX-cargo:/cargo" -v "$PREFIX-target:/target" -v "$PREFIX-xwin:/xwin" -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/target -e XWIN_CACHE_DIR=/xwin)
WORKDIR=/src/frontends/tsf

echo "[image] podman build $IMAGE"
timeout 2400 podman build --network=host -t "$IMAGE" -f "$FRONTEND/Containerfile" "$FRONTEND" </dev/null

run() { # run <网络> <挂载选项> <容器里执行的 bash 命令>
    timeout 3600 podman run --rm --network="$1" --security-opt label=disable \
        -v "$ROOT:/src:$2" "${VOLUMES[@]}" -w "$WORKDIR" "$IMAGE" bash -c "$3" </dev/null
}

if [ "$MODE" = lock ]; then
    echo "[lock] cargo fetch(联网,读写挂载,更新 Cargo.lock)"
    run host rw 'cargo fetch'
    exit 0
fi

echo "[fetch] cargo fetch --locked(联网,依赖缓存到卷)"
run host ro 'cargo fetch --locked'

if [ "$MODE" = unit ] || [ "$MODE" = all ]; then
    echo "[unit] cargo test --offline --locked --workspace"
    run none ro 'cargo test --offline --locked --workspace'
fi

if [ "$MODE" = cross ] || [ "$MODE" = installer ] || [ "$MODE" = all ]; then
    echo "[cross] cargo xwin build --release --target $TARGET(第一次联网下载 Windows SDK)"
    run host ro "
set -euo pipefail
cargo xwin build --release --offline --locked --target $TARGET -p pinshuo-mini-tsf-dll -p pinshuo-mini-tsf-proxy -p pinshuo-mini-tsf-desktop-test
# Windows 上才能跑的测试:只编译,不运行。
cargo xwin test --release --offline --locked --target $TARGET --no-run -p pinshuo-mini-tsf-proxy
ls -l /target/$TARGET/release/pinshuo_mini_tsf.dll /target/$TARGET/release/pinshuo-mini-proxy.exe /target/$TARGET/release/desktop-test.exe /target/$TARGET/release/fake-gateway.exe
"
    # 把产物从卷里取出来:容器里 /src 是只读的,所以另开一个容器把 /target 里的四个文件打成 tar 流到宿主。
    OUT="$FRONTEND/dist/x86_64"
    rm -rf "$OUT" && mkdir -p "$OUT"
    timeout 600 podman run --rm --network=none --security-opt label=disable "${VOLUMES[@]}" -w "/target/$TARGET/release" "$IMAGE" \
        tar c pinshuo_mini_tsf.dll pinshuo-mini-proxy.exe desktop-test.exe fake-gateway.exe </dev/null | tar x -C "$OUT"
    ls -l "$OUT"
fi

if [ "$MODE" = installer ] || [ "$MODE" = all ]; then
    echo "[installer] makensis"
    timeout 600 podman run --rm --network=none --security-opt label=disable -e PINSHUO_MINI_VERSION="${PINSHUO_MINI_VERSION:-}" -v "$ROOT:/src:ro" -v "$FRONTEND/dist:/dist:rw" -w "$WORKDIR" "$IMAGE" \
        bash -c 'set -euo pipefail; scripts/build-installer.sh x86_64 --dist /dist/x86_64 --out /dist' </dev/null
    ls -l "$FRONTEND/dist"
fi
echo "[done]"

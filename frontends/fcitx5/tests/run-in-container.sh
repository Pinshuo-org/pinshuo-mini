#!/bin/bash
# 在容器里构建和测试拼说mini 的 fcitx5 前端(Rust cdylib 核心 + 最薄的 C++ 壳)。宿主只需要 podman。
#
# 用法:frontends/fcitx5/tests/run-in-container.sh [目标]
#   rust     核心的 Rust 测试(cargo test -p pinshuo-fcitx5-core,含经 C ABI 对着假 Gateway 的 tests/abi.rs)
#   load     插件在进程内 fcitx5 里加载:unix、tcp、配置文件、默认 socket、地址缺失、地址无效、Gateway 不在
#   pinyin   拼音输入的壳集成场景(tests/pinyin-harness.cpp):按键进核心、预编辑和候选窗画对、上屏、生命周期、Gateway 断开和重连;每个场景一个进程
#   shell    壳回调表的直接测试(tests/shell-harness.cpp):定时器精度、回主线程、任务所有权;需要核心带 test-hooks 特性
#   all      默认:rust + load + pinyin + shell
#   package  构建 RPM,检查内容和依赖,装进干净的系统,用测试程序加载装好的文件,再卸载(tests/package-check.sh);
#            检查通过后把 RPM 复制到 frontends/fcitx5/dist/(PINSHUO_FCITX5_DIST 可改目录)
#
# 环境变量:
#   PINSHUO_FCITX5_IMAGE        镜像名(默认 pinshuo-mini-fcitx5-test)
#   PINSHUO_FCITX5_PREFIX       镜像之外所有容器和卷的名字前缀(默认 pinshuo-mini-fcitx5)
#   PINSHUO_MINI_VERSION        RPM 的版本 x.y.z(发布时取自标签);不设则用 CMakeLists.txt 里的占位版本
#   PINSHUO_FCITX5_DIST         package 导出 RPM 的目录(默认 frontends/fcitx5/dist)
# 两个阶段:先联网的一步 cargo fetch(依赖缓存在卷 <前缀>-cargo 里);之后构建和测试都 --network=none、CARGO_NET_OFFLINE=true、--locked
# (测试只走 unix socket 和回环地址)。源码只读挂载到 /src,构建产物在卷 <前缀>-work 的 /work 里,不落到宿主。
# 退出码:0 通过,1 有失败(load/pinyin/shell 跑完全部场景再汇总),2 用法错误。
set -euo pipefail

FRONTEND=$(cd "$(dirname "$0")/.." && pwd)
ROOT=$(cd "$FRONTEND/../.." && pwd)
IMAGE=${PINSHUO_FCITX5_IMAGE:-pinshuo-mini-fcitx5-test}
PREFIX=${PINSHUO_FCITX5_PREFIX:-pinshuo-mini-fcitx5}
WORK_VOLUME=$PREFIX-work
CARGO_VOLUME=$PREFIX-cargo

# 场景名,与对应测试程序里的 kScenarios 一致。
LOAD_MODES="unix tcp file default missing invalid down"
PINYIN_SCENARIOS="composing space paging backspace-escape modifiers unhandled click focus-out app-reset destroy switch-im two-contexts gateway-down gateway-restart log main-thread"
SHELL_SCENARIOS="timer-fires timer-cancel poster-thread poster-many poster-ic-gone poster-detached"

usage() { sed -n '2,/^set -euo/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; }

build_image() {
    echo "[image] podman build $IMAGE"
    timeout 1800 podman build --network=host -t "$IMAGE" -f "$FRONTEND/Containerfile" "$FRONTEND" </dev/null
}

# run_in_container <名字后缀> <联网? yes|no> <命令>
run_in_container() {
    local name=$PREFIX-$1-$$ network=(--network=none) offline=true timeout_s=900
    # 联网的一步(cargo fetch)不能带 CARGO_NET_OFFLINE=true,否则空缓存(例如 CI 的干净环境)下载不了依赖。
    [ "$2" = yes ] && network=(--network=host) && offline=false
    # timeout 只杀 podman 客户端,容器还在跑:出口都清掉自己这一个容器。
    trap "podman rm -f '$name' >/dev/null 2>&1 || true" RETURN
    timeout "$timeout_s" podman run --rm --name "$name" "${network[@]}" --security-opt label=disable \
        -v "$ROOT:/src:ro" -v "$WORK_VOLUME:/work" -v "$CARGO_VOLUME:/work/cargo" -e CARGO_HOME=/work/cargo -e CARGO_NET_OFFLINE=$offline -e PINSHUO_MINI_VERSION="${PINSHUO_MINI_VERSION:-}" \
        -w /src "$IMAGE" bash -c "$3" </dev/null
}

fetch_deps() { # 联网的一步:依赖下到卷里
    echo "[fetch] cargo fetch --locked(联网,依赖缓存到卷)"
    run_in_container fetch yes 'cargo fetch --locked'
}

build_tests() { # Debug,带测试和测试钩子。
    echo "[build] cmake + cargo(无网络)"
    run_in_container build no 'set -euo pipefail
cmake -S /src/frontends/fcitx5 -B /work/build -G Ninja -DCMAKE_BUILD_TYPE=Debug -DPINSHUO_BUILD_TESTS=ON
cmake --build /work/build --parallel'
}

# scenario_loop <标签> <程序> <场景...>:一个场景一个进程,失败不立刻停,最后汇总。
scenario_loop() {
    local label=$1 program=$2
    shift 2
    cat <<LOOP
failed=0
for scenario in $*; do
    echo "== $label \$scenario"
    if ! timeout 120 /work/build/$program "\$scenario" /work/build; then
        echo "$label: scenario \$scenario FAILED" >&2
        failed=\$((failed + 1))
    fi
done
if [ "\$failed" -gt 0 ]; then
    echo "$label: \$failed scenario(s) failed" >&2
    exit 1
fi
echo "$label: all scenarios passed"
LOOP
}

run_load() { run_in_container load no "$(scenario_loop load load-harness $LOAD_MODES)"; }
run_pinyin() { run_in_container pinyin no "$(scenario_loop pinyin pinyin-harness $PINYIN_SCENARIOS)"; }
run_shell() { run_in_container shell no "$(scenario_loop shell shell-harness $SHELL_SCENARIOS)"; }
run_rust() {
    echo "[rust] cargo test --locked -p pinshuo-fcitx5-core -p pinshuo-fcitx5-fake-gateway"
    run_in_container rust no 'CARGO_TARGET_DIR=/work/cargo-target cargo test --locked -p pinshuo-fcitx5-core -p pinshuo-fcitx5-fake-gateway'
}
run_package() {
    # 构建阶段:Release,不带测试钩子,装到 /usr 的布局;检查阶段:装包、跑测试程序。
    run_in_container pkg-build no '/src/frontends/fcitx5/tests/package-check.sh build'
    run_in_container pkg-check no '/src/frontends/fcitx5/tests/package-check.sh check'
    # 检查通过的 RPM 从卷里取出来:源码是只读挂载,所以另开一个容器把 RPM 打成 tar 流到宿主。
    local out=${PINSHUO_FCITX5_DIST:-$FRONTEND/dist}
    echo "[export] RPM -> $out"
    rm -rf "$out" && mkdir -p "$out"
    timeout 300 podman run --rm --network=none --security-opt label=disable -v "$WORK_VOLUME:/work:ro" "$IMAGE" \
        bash -c 'cd /work/build-pkg && tar c pinshuo-mini-fcitx5-*.rpm' </dev/null | tar x -C "$out"
    ls -l "$out"
}

case ${1:-all} in
rust) build_image; fetch_deps; run_rust ;;
load) build_image; fetch_deps; build_tests; run_load ;;
pinyin) build_image; fetch_deps; build_tests; run_pinyin ;;
shell) build_image; fetch_deps; build_tests; run_shell ;;
all)
    build_image; fetch_deps; build_tests
    status=0
    run_rust || status=1
    run_load || status=1
    run_pinyin || status=1
    run_shell || status=1
    exit "$status"
    ;;
package) build_image; fetch_deps; run_package ;;
-h | --help) usage; exit 0 ;;
*) usage >&2; exit 2 ;;
esac

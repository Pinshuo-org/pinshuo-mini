#!/usr/bin/env bash
# 在 Fedora 45 容器里测试青简后端(青简要 Rust 1.100;宿主机只要 podman 和联网取青简源码)。
#
# 用法(在任意目录运行):
#   backends/qingjian/tests/run-in-container.sh [test|shell]
#
#   test   取青简源码(按 QINGJIAN_REF,已在就不联网),再 cargo test --locked(默认)
#   shell  进到工具链容器里的 shell
#
# FEDORA_CACHE=off 关闭内网软件源缓存(默认 auto,连得上才用)。
# 工具链镜像由 backends/qingjian/Containerfile 的 toolchain 阶段构建。仓库以读写挂载:
# fetch-qingjian.sh 要把源码检出到 backends/qingjian-src(已忽略,不提交)。
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repo=$(cd "$here/../../.." && pwd)
image=${PINSHUO_QINGJIAN_TOOLCHAIN_IMAGE:-pinshuo-mini-qingjian-toolchain:local}
mode=${1:-test}

podman build --build-arg "FEDORA_CACHE=${FEDORA_CACHE:-auto}" --target toolchain -t "$image" -f "$repo/backends/qingjian/Containerfile" "$repo" >&2

run() {
  podman run --rm \
    -v "$repo":/src:Z \
    -v pinshuo-mini-qingjian-cargo:/usr/local/cargo-home \
    -v pinshuo-mini-qingjian-target:/target \
    -e CARGO_HOME=/usr/local/cargo-home \
    -e CARGO_TARGET_DIR=/target \
    "$@"
}

case "$mode" in
  test)  run -w /src "$image" sh -c 'git config --global --add safe.directory "*" && backends/qingjian/scripts/fetch-qingjian.sh && cd backends/qingjian && cargo test --locked' ;;
  shell) run -it -w /src "$image" bash ;;
  *) echo "未知模式 $mode(test 或 shell)" >&2; exit 2 ;;
esac

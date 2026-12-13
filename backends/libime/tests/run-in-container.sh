#!/usr/bin/env bash
# 在 Fedora 45 容器里测试 libime 后端(要 libime-devel、libime-data、fcitx5-devel;宿主机只要 podman)。
#
# 用法(在任意目录运行):
#   backends/libime/tests/run-in-container.sh [test|shell]
#
#   test   cargo test --locked -- --nocapture,并检查输出里没有"跳过":宿主机上没有 libime 时测试会跳过并通过,
#          在这里跳过就是没验证,必须失败(默认)
#   shell  进到工具链容器里的 shell
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repo=$(cd "$here/../../.." && pwd)
image=${PINSHUO_LIBIME_TOOLCHAIN_IMAGE:-pinshuo-mini-libime-toolchain:local}
mode=${1:-test}

podman build --build-arg "FEDORA_CACHE=${FEDORA_CACHE:-auto}" --target toolchain -t "$image" -f "$repo/backends/libime/Containerfile" "$repo" >&2

run() {
  podman run --rm \
    -v "$repo":/src:ro,Z \
    -v pinshuo-mini-libime-cargo:/usr/local/cargo-home \
    -v pinshuo-mini-libime-target:/target \
    -e CARGO_HOME=/usr/local/cargo-home \
    -e CARGO_TARGET_DIR=/target \
    "$@"
}

case "$mode" in
  test)
    out=$(run -w /src/backends/libime "$image" cargo test --locked -- --nocapture 2>&1) || { printf '%s\n' "$out"; exit 1; }
    printf '%s\n' "$out"
    if printf '%s\n' "$out" | grep -q '跳过'; then echo "libime 测试被跳过(没有 libime 开发包或数据),不算通过" >&2; exit 1; fi
    ;;
  shell) run -it -w /src/backends/libime "$image" bash ;;
  *) echo "未知模式 $mode(test 或 shell)" >&2; exit 2 ;;
esac

#!/usr/bin/env bash
# Tests the Qingjian backend in a Fedora 45 container (Qingjian needs Rust 1.100; the host needs only podman and network access to fetch the Qingjian source).
#
# Usage (run from any directory):
#   backends/qingjian/tests/run-in-container.sh [test|shell]
#
#   test   fetch the Qingjian source (per QINGJIAN_REF; no network if already present), then cargo test --locked (default)
#   shell  open a shell inside the toolchain container
#
# FEDORA_CACHE=off turns off the intranet package cache (default auto: used only when reachable).
# The toolchain image is built by the toolchain stage of backends/qingjian/Containerfile. The repository is mounted read-write:
# fetch-qingjian.sh checks the source out into backends/qingjian-src (ignored, not committed).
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
  *) echo "unknown mode $mode (test or shell)" >&2; exit 2 ;;
esac

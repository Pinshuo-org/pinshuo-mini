#!/usr/bin/env bash
# Builds and tests the Wanxiang backend in a Fedora 45 container (the host needs only podman, not librime-devel or Rust).
#
# Usage (run from any directory):
#   backends/wanxiang/tests/run-in-container.sh [test|build|shell]
#
#   test   cargo test -p pinshuo-backend-wanxiang:unit, gRPC contract, real librime integration (default)
#   build  cargo build --release and check that the binary starts
#   shell  open a shell inside the toolchain container
#
# The toolchain image pinshuo-mini-wanxiang-toolchain:local is built by the toolchain stage of backends/wanxiang/Containerfile;
# the cargo registry and build output live in named volumes, so a second run only recompiles what changed.
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repo=$(cd "$here/../../.." && pwd)
image=${PINSHUO_WANXIANG_TOOLCHAIN_IMAGE:-pinshuo-mini-wanxiang-toolchain:local}
mode=${1:-test}

podman build --target toolchain -t "$image" -f "$repo/backends/wanxiang/Containerfile" "$repo" >&2

run() {
  podman run --rm \
    -v "$repo":/src:ro,Z \
    -v pinshuo-mini-wanxiang-cargo:/usr/local/cargo-home \
    -v pinshuo-mini-wanxiang-target:/target \
    -e CARGO_HOME=/usr/local/cargo-home \
    -e CARGO_TARGET_DIR=/target \
    -w /src "$@"
}

case "$mode" in
  test)  run "$image" cargo test -p pinshuo-backend-wanxiang --locked ;;
  build) run "$image" sh -c 'cargo build --release --locked -p pinshuo-backend-wanxiang && /target/release/pinshuo-backend-wanxiang --help >/dev/null && echo "binary starts"' ;;
  shell) podman run --rm -it -v "$repo":/src:Z -v pinshuo-mini-wanxiang-cargo:/usr/local/cargo-home -v pinshuo-mini-wanxiang-target:/target -e CARGO_HOME=/usr/local/cargo-home -e CARGO_TARGET_DIR=/target -w /src "$image" bash ;;
  *) echo "unknown mode $mode (test, build or shell)" >&2; exit 2 ;;
esac

#!/usr/bin/env bash
# Tests the libime backend in a Fedora 45 container (needs libime-devel, libime-data and fcitx5-devel; the host needs only podman).
#
# Usage (run from any directory):
#   backends/libime/tests/run-in-container.sh [test|shell]
#
#   test   cargo test --locked -- --nocapture,and checks that the output has no "skipped:" line: on a host without libime the tests skip and pass,
#          skipping here means nothing was verified, so it must fail (the default)
#   shell  open a shell inside the toolchain container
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
    if printf '%s\n' "$out" | grep -q 'skipped:'; then echo "libime tests were skipped (no libime development package or data); not counted as a pass" >&2; exit 1; fi
    ;;
  shell) run -it -w /src/backends/libime "$image" bash ;;
  *) echo "unknown mode $mode (test or shell)" >&2; exit 2 ;;
esac

#!/usr/bin/env bash
# Runs the Wanxiang backend in a container with real Wanxiang data and checks typing over gRPC. The results must be checked by a person; this is not part of the automatic gate.
#
# Usage:
#   backends/wanxiang/tests/smoke-real-wanxiang.sh <Wanxiang data directory>
#
# <Wanxiang data directory> is a copy of a Wanxiang scheme (containing wanxiang.schema.yaml, lua/, wanxiang-lts-zh-hans.gram, etc.).
# It is mounted as the writable user directory inside the container: deployment output (build/) and user dictionaries are written into it, so use a dedicated copy, not a directory in use.
# The first run deploys the Wanxiang scheme, which can take from ten seconds to a few minutes.
set -euo pipefail

data=${1:?usage: smoke-real-wanxiang.sh <Wanxiang data directory>}
[ -f "$data/wanxiang.schema.yaml" ] || { echo "$data has no wanxiang.schema.yaml" >&2; exit 2; }

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repo=$(cd "$here/../../.." && pwd)
backend_image=${PINSHUO_WANXIANG_IMAGE:-pinshuo-backend-wanxiang:local}
toolchain_image=${PINSHUO_WANXIANG_TOOLCHAIN_IMAGE:-pinshuo-mini-wanxiang-toolchain:local}
name=pinshuo-mini-wanxiang-smoke-$$
run_dir=$(mktemp -d)

cleanup() {
  podman logs "$name" 2>&1 | tail -20 >&2 || true
  podman rm -f "$name" >/dev/null 2>&1 || true
  rm -rf "$run_dir"
}
trap cleanup EXIT

podman build -f "$repo/backends/wanxiang/Containerfile" -t "$backend_image" "$repo" >&2
podman build --target toolchain -t "$toolchain_image" -f "$repo/backends/wanxiang/Containerfile" "$repo" >&2

podman run -d --name "$name" --init \
  --userns keep-id:uid=1000,gid=1000 --security-opt label=disable \
  -v "$run_dir":/run/pinshuo \
  -v "$data":/var/lib/pinshuo/wanxiang \
  "$backend_image" >/dev/null

podman run --rm --security-opt label=disable \
  -v "$repo":/src:ro \
  -v "$run_dir":/run/pinshuo \
  -v pinshuo-mini-wanxiang-cargo:/usr/local/cargo-home \
  -v pinshuo-mini-wanxiang-target:/target \
  -e CARGO_HOME=/usr/local/cargo-home -e CARGO_TARGET_DIR=/target \
  -e PINSHUO_WANXIANG_SOCKET=/run/pinshuo/wanxiang.sock \
  -w /src "$toolchain_image" \
  cargo test -p pinshuo-backend-wanxiang --locked --test smoke_live -- --ignored --nocapture

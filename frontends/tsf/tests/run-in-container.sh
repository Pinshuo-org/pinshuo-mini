#!/usr/bin/env bash
# Tests and cross-compilation for the Windows TSF frontend: built and run in a container; the host only needs podman.
# Usage: frontends/tsf/tests/run-in-container.sh [lock|unit|cross|installer|all]
#   lock       generate or update frontends/tsf/Cargo.lock over the network (the only mode that mounts the source read-write)
#   unit       cargo test --workspace: logic and TCP loopback tests on Linux (container --network=none)
#   cross      cargo xwin cross-compiles x86_64-pc-windows-msvc: the DLL, proxy and desktop test program, and also builds the Windows test binaries (--no-run);
#              the first run downloads the Windows SDK and CRT into the volume. Artifacts are in /target in the container and are also copied to frontends/tsf/dist/x86_64/
#   installer  builds the NSIS installer with makensis from the cross artifacts, into frontends/tsf/dist/
#   all        default: unit, cross, installer
# Environment variable PINSHUO_TEST_PREFIX (default pinshuo-mini-tsf): name prefix for the image, containers and cache volumes.
# Environment variable PINSHUO_MINI_VERSION: installer version (taken from the tag on release); if unset, the version in Cargo.toml is used.
# Note: this only shows that it builds and that the Linux logic tests pass. The DLL actually being loaded by Windows TSF, the pipe security settings and the desktop end-to-end test
# can only run on real Windows (scripts/desktop-test.ps1); this script does not do them and cannot prove them.
# Exit codes: 0 if everything passes; non-zero for test failures; build or container failures return the matching non-zero code.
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
# Dependency cache, build output and the Windows SDK live in volumes, so the host's target directory is not polluted.
VOLUMES=(-v "$PREFIX-cargo:/cargo" -v "$PREFIX-target:/target" -v "$PREFIX-xwin:/xwin" -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/target -e XWIN_CACHE_DIR=/xwin)
WORKDIR=/src/frontends/tsf

echo "[image] podman build $IMAGE"
timeout 2400 podman build --network=host -t "$IMAGE" -f "$FRONTEND/Containerfile" "$FRONTEND" </dev/null

run() { # run <network> <mount option> <bash command to run in the container>
    timeout 3600 podman run --rm --network="$1" --security-opt label=disable \
        -v "$ROOT:/src:$2" "${VOLUMES[@]}" -w "$WORKDIR" "$IMAGE" bash -c "$3" </dev/null
}

if [ "$MODE" = lock ]; then
    echo "[lock] cargo fetch (network, read-write mount, updates Cargo.lock)"
    run host rw 'cargo fetch'
    exit 0
fi

echo "[fetch] cargo fetch --locked (network, dependency cache goes to the volume)"
run host ro 'cargo fetch --locked'

if [ "$MODE" = unit ] || [ "$MODE" = all ]; then
    echo "[unit] cargo test --offline --locked --workspace"
    run none ro 'cargo test --offline --locked --workspace'
fi

if [ "$MODE" = cross ] || [ "$MODE" = installer ] || [ "$MODE" = all ]; then
    echo "[cross] cargo xwin build --release --target $TARGET (first run downloads the Windows SDK)"
    run host ro "
set -euo pipefail
cargo xwin build --release --offline --locked --target $TARGET -p pinshuo-mini-tsf-dll -p pinshuo-mini-tsf-proxy -p pinshuo-mini-tsf-desktop-test
# Tests that only run on Windows: compile only, do not run.
cargo xwin test --release --offline --locked --target $TARGET --no-run -p pinshuo-mini-tsf-proxy
ls -l /target/$TARGET/release/pinshuo_mini_tsf.dll /target/$TARGET/release/pinshuo-mini-proxy.exe /target/$TARGET/release/desktop-test.exe /target/$TARGET/release/fake-gateway.exe
"
    # Copy the artifacts out of the volume: /src is read-only in the container, so a second container streams the four files in /target to the host as a tar.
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

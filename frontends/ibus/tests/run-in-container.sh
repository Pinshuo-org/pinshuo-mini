#!/usr/bin/env bash
# IBus frontend tests: built and run in a container.
# 用法: frontends/ibus/tests/run-in-container.sh [unit|e2e|all]
#   unit   cargo test --lib (pure logic and FFI layout checks)
#   e2e    build the engine and fake Gateway, then run tests/e2e/scenarios.py with a real ibus-daemon and engine process
#   all    default, runs both
# Dependencies are first downloaded into a volume by a networked cargo fetch step; afterwards builds and tests all use --offline --locked, with the container on --network=none.
# Environment variable PINSHUO_TEST_PREFIX (default pinshuo-mini-ibus): name prefix for the image, containers and cache volumes.
# Exit codes: all passed 0; test failure non-zero; build or container failure returns the matching non-zero code.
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
# The source directory is mounted read-only into the container; cargo's download cache and build outputs live in the volume, so the host's target directory is not touched.
VOLUMES=(-v "$PREFIX-cargo:/cargo" -v "$PREFIX-target:/target" -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/target)

echo "[image] podman build $IMAGE"
timeout 1500 podman build --network=host -t "$IMAGE" -f "$FRONTEND/Containerfile" "$FRONTEND" </dev/null

echo "[fetch] cargo fetch (networked; dependencies cached to the volume)"
timeout 1800 podman run --rm --network=host --name "$PREFIX-fetch" --security-opt label=disable \
    -v "$ROOT:/src:ro" "${VOLUMES[@]}" -w /src "$IMAGE" cargo fetch --locked </dev/null

run() { # run <bash command to execute in the container>
    timeout 1800 podman run --rm --network=none --security-opt label=disable \
        -v "$ROOT:/src:ro" "${VOLUMES[@]}" -w /src "$IMAGE" bash -c "$1" </dev/null
}

if [ "$MODE" = unit ] || [ "$MODE" = all ]; then
    echo "[unit] cargo test --offline --locked -p pinshuo-ibus --lib"
    run 'cargo test --offline --locked -p pinshuo-ibus --lib'
fi

if [ "$MODE" = e2e ] || [ "$MODE" = all ]; then
    echo "[e2e] build the engine and fake Gateway, then run the scenarios"
    run '
set -euo pipefail
cargo build --offline --locked -p pinshuo-ibus --bins --examples
ENGINE=/target/debug/ibus-engine-pinshuo-mini
GATEWAY=/target/debug/examples/ibus-fake-gateway
mkdir -p /work/home /work/run /usr/share/ibus/component
chmod 700 /work/run
# Component file: the engine path in the template is replaced with the one just built; the icon is a generic one from the ibus theme.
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
echo "[done] $MODE passed"

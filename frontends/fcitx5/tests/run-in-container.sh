#!/bin/bash
# Builds and tests the Pinshuo mini fcitx5 frontend in a container (Rust cdylib core + the thinnest C++ shell). The host only needs podman.
#
# Usage: frontends/fcitx5/tests/run-in-container.sh [target]
#   rust     the core's Rust tests (cargo test -p pinshuo-fcitx5-core, including tests/abi.rs, which goes through the C ABI against the fake Gateway)
#   load     the plugin loads in the in-process fcitx5: unix, tcp, config file, default socket, missing address, invalid address, Gateway not running
#   pinyin   shell integration scenarios for pinyin input (tests/pinyin-harness.cpp): keys reach the core, preedit and candidate window drawn correctly, commit, lifecycle, Gateway disconnect and reconnect; one process per scenario
#   shell    direct tests of the shell callback table (tests/shell-harness.cpp): timer precision, return to the main thread, task ownership; the core needs the test-hooks feature
#   all      default: rust + load + pinyin + shell
#   package  builds the RPM, checks contents and dependencies, installs it into a clean system, loads the installed files with the test programs, then uninstalls (tests/package-check.sh);
#            after the checks pass, copies the RPM to frontends/fcitx5/dist/ (PINSHUO_FCITX5_DIST can change the directory)
#
# Environment variables:
#   PINSHUO_FCITX5_IMAGE        image name (default pinshuo-mini-fcitx5-test)
#   PINSHUO_FCITX5_PREFIX       name prefix for all containers and volumes other than the image (default pinshuo-mini-fcitx5)
#   PINSHUO_MINI_VERSION        RPM version x.y.z (taken from the tag at release); if unset, the placeholder version in CMakeLists.txt is used
#   PINSHUO_FCITX5_DIST         directory where package exports the RPM (default frontends/fcitx5/dist)
# two phases: first a networked cargo fetch step (dependencies cached in the volume <prefix>-cargo); afterwards build and test both use --network=none, CARGO_NET_OFFLINE=true, --locked
# (tests only use unix sockets and loopback addresses). The source is mounted read-only at /src; build output is in /work of the volume <prefix>-work, not on the host.
# Exit codes: 0 passed; 1 a failure (load/pinyin/shell run all scenarios and then summarize); 2 usage error.
set -euo pipefail

FRONTEND=$(cd "$(dirname "$0")/.." && pwd)
ROOT=$(cd "$FRONTEND/../.." && pwd)
IMAGE=${PINSHUO_FCITX5_IMAGE:-pinshuo-mini-fcitx5-test}
PREFIX=${PINSHUO_FCITX5_PREFIX:-pinshuo-mini-fcitx5}
WORK_VOLUME=$PREFIX-work
CARGO_VOLUME=$PREFIX-cargo

# Scenario names, matching kScenarios in the corresponding test program.
LOAD_MODES="unix tcp file default missing invalid down"
PINYIN_SCENARIOS="composing space paging backspace-escape modifiers unhandled click focus-out app-reset destroy switch-im two-contexts gateway-down gateway-restart log main-thread"
SHELL_SCENARIOS="timer-fires timer-cancel poster-thread poster-many poster-ic-gone poster-detached"

usage() { sed -n '2,/^set -euo/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; }

build_image() {
    echo "[image] podman build $IMAGE"
    timeout 1800 podman build --network=host -t "$IMAGE" -f "$FRONTEND/Containerfile" "$FRONTEND" </dev/null
}

# run_in_container <name suffix> <networked? yes|no> <command>
run_in_container() {
    local name=$PREFIX-$1-$$ network=(--network=none) offline=true timeout_s=900
    # The networked step (cargo fetch) must not set CARGO_NET_OFFLINE=true, or an empty cache (for example a clean CI environment) cannot download dependencies.
    [ "$2" = yes ] && network=(--network=host) && offline=false
    # timeout only kills the podman client; the container keeps running, so every exit path removes that one container.
    trap "podman rm -f '$name' >/dev/null 2>&1 || true" RETURN
    timeout "$timeout_s" podman run --rm --name "$name" "${network[@]}" --security-opt label=disable \
        -v "$ROOT:/src:ro" -v "$WORK_VOLUME:/work" -v "$CARGO_VOLUME:/work/cargo" -e CARGO_HOME=/work/cargo -e CARGO_NET_OFFLINE=$offline -e PINSHUO_MINI_VERSION="${PINSHUO_MINI_VERSION:-}" \
        -w /src "$IMAGE" bash -c "$3" </dev/null
}

fetch_deps() { # networked step: download dependencies into the volume
    echo "[fetch] cargo fetch --locked (networked, dependencies cached to the volume)"
    run_in_container fetch yes 'cargo fetch --locked'
}

build_tests() { # Debug, with tests and test hooks.
    echo "[build] cmake + cargo (no network)"
    run_in_container build no 'set -euo pipefail
cmake -S /src/frontends/fcitx5 -B /work/build -G Ninja -DCMAKE_BUILD_TYPE=Debug -DPINSHUO_BUILD_TESTS=ON
cmake --build /work/build --parallel'
}

# scenario_loop <label> <program> <scenarios...>: one process per scenario; a failure does not stop it immediately, and it summarizes at the end.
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
    # Build phase: Release, no test hooks, laid out to install under /usr; check phase: install the package and run the test programs.
    run_in_container pkg-build no '/src/frontends/fcitx5/tests/package-check.sh build'
    run_in_container pkg-check no '/src/frontends/fcitx5/tests/package-check.sh check'
    # The RPM that passes the checks is taken out of the volume: the source is mounted read-only, so another container streams the RPM to the host as a tar.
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

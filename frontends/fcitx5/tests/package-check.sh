#!/bin/bash
# Builds and checks the RPM package; runs in the container of tests/run-in-container.sh package (source at /src, build output in the volume /work).
#
#   package-check.sh build   Release, no test hooks, install prefix /usr, builds with cpack -G RPM
#                            the environment variable PINSHUO_MINI_VERSION (x.y.z), when non-empty, is used as the package version; otherwise the placeholder version in CMakeLists.txt is used
#   package-check.sh check   checks the package contents and dependencies, installs it into the system, loads the installed files with the test programs, runs rpm -V, uninstalls, and confirms nothing is left behind
#
# Checks:
#   - the file list is exactly the core library, plugin library, two confs and icon (the package does not own system directories)
#   - no gRPC, protobuf or abseil among the dependencies (they are statically linked into the Rust core)
#   - the core library in the package exports pinshuo_mini_new and does not export pinshuo_test_* (test hooks are not in the installed package); soname and NODELETE are correct
#   - after installing: the core library path loaded by load-harness is under /usr/ (not the copy in the build tree), and pinyin input is run once (pinyin-harness composing)
#   - rpm -V shows no differences; after rpm -e, none of the package's files remain
set -euo pipefail

BUILD=/work/build-pkg
LIBDIR=/usr/lib64/fcitx5
PHASE=${1:-}
failures=0
pass() { echo "PASS $1"; }
fail() { echo "FAIL $1"; failures=$((failures + 1)); }
check() { if eval "$2"; then pass "$1"; else fail "$1"; fi; }

case $PHASE in
build)
    # includes the test programs (fake Gateway, load-harness, pinyin-harness), but not shell-harness or the test hooks.
    cmake -S /src/frontends/fcitx5 -B "$BUILD" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr \
        -DPINSHUO_BUILD_TESTS=ON -DPINSHUO_TEST_HOOKS=OFF -DPINSHUO_RELEASE_VERSION="${PINSHUO_MINI_VERSION:-}"
    cmake --build "$BUILD" --parallel
    rm -f "$BUILD"/*.rpm
    (cd "$BUILD" && cpack -G RPM)
    ls -l "$BUILD"/*.rpm
    ;;
check)
    rpm_file=$(ls "$BUILD"/pinshuo-mini-fcitx5-*.rpm 2>/dev/null | head -n1)
    [ -n "$rpm_file" ] || { echo "FAIL no rpm in $BUILD (run the build phase first)"; exit 1; }
    echo "package: $rpm_file"
    rpm -qip "$rpm_file" | sed -n '1,12p'
    if [ -n "${PINSHUO_MINI_VERSION:-}" ]; then
        # an RPM version cannot contain '-' (CPack turns it into '_'): the placeholder version 0.0.0-dev used by untagged builds becomes 0.0.0_dev.
        check "the package version is $PINSHUO_MINI_VERSION" '[ "$(rpm -qp --qf "%{VERSION}" "$rpm_file")" = "${PINSHUO_MINI_VERSION//-/_}" ]'
    fi

    # ---- Contents ----
    listing=$(rpm -qlp "$rpm_file" | sort)
    expected=$(printf '%s\n' \
        /usr/lib64/fcitx5/libpinshuo-mini.so \
        /usr/lib64/fcitx5/libpinshuo_mini_fcitx5_core.so \
        /usr/share/fcitx5/addon/pinshuo-mini.conf \
        /usr/share/fcitx5/inputmethod/pinshuo-mini.conf \
        /usr/share/icons/hicolor/scalable/apps/pinshuo-mini.svg | sort)
    echo "$listing"
    check "the file list is exactly the core, the addon, two confs and the icon" '[ "$listing" = "$expected" ]'

    # ---- Dependencies ----
    requires=$(rpm -qRp "$rpm_file")
    echo "$requires" | sed 's/^/  requires: /'
    check "no gRPC, protobuf or abseil dependency" '! grep -Eiq "grpc|protobuf|absl|abseil" <<<"$requires"'
    check "the package requires the fcitx5 libraries it links against" 'grep -q "libFcitx5Core" <<<"$requires"'

    # ---- Core library symbols and link properties (checked from the extracted package, not the build tree) ----
    work=$(mktemp -d)
    rpm2cpio "$rpm_file" >"$work/package.cpio"
    (cd "$work" && cpio -idm --quiet <package.cpio)
    core="$work$LIBDIR/libpinshuo_mini_fcitx5_core.so"
    exports=$(nm -D --defined-only "$core" | awk '{print $3}')
    check "the shipped core exports pinshuo_mini_new" 'grep -qx pinshuo_mini_new <<<"$exports"'
    check "the shipped core exports pinshuo_ic_key" 'grep -qx pinshuo_ic_key <<<"$exports"'
    check "the shipped core exports no test hook (pinshuo_test_*)" '! grep -q "^pinshuo_test_" <<<"$exports"'
    dynamic=$(readelf -d "$core")
    check "the core's soname is libpinshuo_mini_fcitx5_core.so" 'grep -q "SONAME.*libpinshuo_mini_fcitx5_core.so" <<<"$dynamic"'
    check "the core is marked NODELETE (never unloaded while fcitx5 runs)" 'grep -q "NODELETE" <<<"$dynamic"'
    check "the addon finds the core next to itself (RUNPATH \$ORIGIN)" 'grep -q "\$ORIGIN" <<<"$(readelf -d "$work$LIBDIR/libpinshuo-mini.so")"'
    rm -rf "$work"

    # ---- Install into the system (no --nodeps: dependencies must really be satisfiable) ----
    check "nothing of the package is installed before the test" '! rpm -q pinshuo-mini-fcitx5 >/dev/null 2>&1 && [ ! -e $LIBDIR/libpinshuo-mini.so ]'
    # The package is unsigned (local build): only the signature check is turned off here; dependencies and file conflicts are still checked as usual.
    rpm -i --nosignature "$rpm_file"
    check "rpm -i installed the package" 'rpm -q pinshuo-mini-fcitx5 >/dev/null'
    check "the installed files exist" '[ -f $LIBDIR/libpinshuo-mini.so ] && [ -f $LIBDIR/libpinshuo_mini_fcitx5_core.so ] && [ -f /usr/share/fcitx5/addon/pinshuo-mini.conf ] && [ -f /usr/share/fcitx5/inputmethod/pinshuo-mini.conf ]'
    check "the installed addon conf names the library without a path" 'grep -q "^Library=libpinshuo-mini$" /usr/share/fcitx5/addon/pinshuo-mini.conf'
    check "rpm -V finds no difference" '[ -z "$(rpm -V pinshuo-mini-fcitx5)" ]'

    # ---- Run the test programs against the installed files: address, load, pinyin input ----
    # load-harness and pinyin-harness do not link the core library, so the core library in the process is the one fcitx5 loads from /usr/lib64/fcitx5.
    for mode in unix file; do
        echo "== installed load $mode"
        timeout 120 "$BUILD/load-harness" "$mode" "$BUILD" --installed && pass "installed load $mode" || fail "installed load $mode"
    done
    for scenario in composing space gateway-restart; do
        echo "== installed pinyin $scenario"
        timeout 120 "$BUILD/pinyin-harness" "$scenario" "$BUILD" --installed && pass "installed pinyin $scenario" || fail "installed pinyin $scenario"
    done

    # ---- Uninstall ----
    rpm -e pinshuo-mini-fcitx5
    check "rpm -e removed the package" '! rpm -q pinshuo-mini-fcitx5 >/dev/null 2>&1'
    check "no file of the package is left" '[ ! -e $LIBDIR/libpinshuo-mini.so ] && [ ! -e $LIBDIR/libpinshuo_mini_fcitx5_core.so ] && [ ! -e /usr/share/fcitx5/addon/pinshuo-mini.conf ] && [ ! -e /usr/share/fcitx5/inputmethod/pinshuo-mini.conf ] && [ ! -e /usr/share/icons/hicolor/scalable/apps/pinshuo-mini.svg ]'
    check "the system directories of fcitx5 are still there" '[ -d /usr/share/fcitx5/addon ] && [ -d $LIBDIR ]'

    if [ "$failures" -gt 0 ]; then
        echo "package: $failures check(s) failed"
        exit 1
    fi
    echo "package: all checks passed"
    ;;
*)
    echo "usage: package-check.sh build|check" >&2
    exit 2
    ;;
esac

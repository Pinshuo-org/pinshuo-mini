#!/bin/bash
# RPM 包的构建和检查,在 tests/run-in-container.sh package 的容器里跑(源码在 /src,构建产物在卷 /work)。
#
#   package-check.sh build   Release、不带测试钩子、安装前缀 /usr,构建并 cpack -G RPM
#                            环境变量 PINSHUO_MINI_VERSION(x.y.z)非空时作为包版本,否则用 CMakeLists.txt 里的占位版本
#   package-check.sh check   检查包的内容和依赖,装进系统,用测试程序加载装好的文件,rpm -V,卸载,确认什么都没留下
#
# 检查项:
#   - 文件清单恰好是核心库、插件库、两个 conf、图标(包不拥有系统目录)
#   - 依赖里没有 gRPC、protobuf、abseil(它们静态链在 Rust 核心里)
#   - 装进包的核心库导出 pinshuo_mini_new,不导出 pinshuo_test_*(测试钩子没进安装包);soname 和 NODELETE 正确
#   - 装好后:load-harness 加载的核心库路径在 /usr/ 之下(不是构建树里的那份),拼音输入跑一遍(pinyin-harness composing)
#   - rpm -V 无差异;rpm -e 之后包里的文件都不在了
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
    # 带测试程序(假 Gateway、load-harness、pinyin-harness),不带 shell-harness 和测试钩子。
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
        # RPM 的版本里不能有 '-'(CPack 改成 '_'):不带标签的构建用的占位版本 0.0.0-dev 会变成 0.0.0_dev。
        check "the package version is $PINSHUO_MINI_VERSION" '[ "$(rpm -qp --qf "%{VERSION}" "$rpm_file")" = "${PINSHUO_MINI_VERSION//-/_}" ]'
    fi

    # ---- 内容 ----
    listing=$(rpm -qlp "$rpm_file" | sort)
    expected=$(printf '%s\n' \
        /usr/lib64/fcitx5/libpinshuo-mini.so \
        /usr/lib64/fcitx5/libpinshuo_mini_fcitx5_core.so \
        /usr/share/fcitx5/addon/pinshuo-mini.conf \
        /usr/share/fcitx5/inputmethod/pinshuo-mini.conf \
        /usr/share/icons/hicolor/scalable/apps/pinshuo-mini.svg | sort)
    echo "$listing"
    check "the file list is exactly the core, the addon, two confs and the icon" '[ "$listing" = "$expected" ]'

    # ---- 依赖 ----
    requires=$(rpm -qRp "$rpm_file")
    echo "$requires" | sed 's/^/  requires: /'
    check "no gRPC, protobuf or abseil dependency" '! grep -Eiq "grpc|protobuf|absl|abseil" <<<"$requires"'
    check "the package requires the fcitx5 libraries it links against" 'grep -q "libFcitx5Core" <<<"$requires"'

    # ---- 核心库的符号和链接属性(从包里解出来看,不看构建树) ----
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

    # ---- 装进系统(不带 --nodeps:依赖要真能满足) ----
    check "nothing of the package is installed before the test" '! rpm -q pinshuo-mini-fcitx5 >/dev/null 2>&1 && [ ! -e $LIBDIR/libpinshuo-mini.so ]'
    # 包没有签名(本地构建):这里只关掉签名检查,依赖和文件冲突照常检查。
    rpm -i --nosignature "$rpm_file"
    check "rpm -i installed the package" 'rpm -q pinshuo-mini-fcitx5 >/dev/null'
    check "the installed files exist" '[ -f $LIBDIR/libpinshuo-mini.so ] && [ -f $LIBDIR/libpinshuo_mini_fcitx5_core.so ] && [ -f /usr/share/fcitx5/addon/pinshuo-mini.conf ] && [ -f /usr/share/fcitx5/inputmethod/pinshuo-mini.conf ]'
    check "the installed addon conf names the library without a path" 'grep -q "^Library=libpinshuo-mini$" /usr/share/fcitx5/addon/pinshuo-mini.conf'
    check "rpm -V finds no difference" '[ -z "$(rpm -V pinshuo-mini-fcitx5)" ]'

    # ---- 用装好的文件跑测试程序:地址、加载、拼音输入 ----
    # load-harness 和 pinyin-harness 不链接核心库,所以进程里的核心库是 fcitx5 从 /usr/lib64/fcitx5 加载的那一份。
    for mode in unix file; do
        echo "== installed load $mode"
        timeout 120 "$BUILD/load-harness" "$mode" "$BUILD" --installed && pass "installed load $mode" || fail "installed load $mode"
    done
    for scenario in composing space gateway-restart; do
        echo "== installed pinyin $scenario"
        timeout 120 "$BUILD/pinyin-harness" "$scenario" "$BUILD" --installed && pass "installed pinyin $scenario" || fail "installed pinyin $scenario"
    done

    # ---- 卸载 ----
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

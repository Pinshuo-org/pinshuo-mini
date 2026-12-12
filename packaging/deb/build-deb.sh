#!/bin/bash
# 在 Debian 13 容器里构建 deb,并装、卸一遍。宿主只需要 podman;容器要联网(rustup、cargo 依赖)。
#
#   packaging/deb/build-deb.sh [--version X.Y.Z] [--revision N] [--arch amd64]
#
# 版本默认取自最近的标签 vX.Y.Z,没有标签时是 0.1.0。产物:packaging/dist/deb/*.deb。
# 为什么在 Debian 13 上构建:fcitx5 要 5.1.9 以上(Ubuntu 24.04 只有 5.1.7,编不过),Debian 13 是 5.1.12;
# 它的 glibc(2.41)也决定了 deb 装得上 Debian 13 及以后、Ubuntu 25.04 及以后。
# 同一个脚本在 CI 里跑(.github/workflows/release.yml 的 fcitx5-deb)。
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
version=""
revision=1
while [ $# -gt 0 ]; do
    case $1 in
        --version) version=${2:?}; shift 2 ;;
        --revision) revision=${2:?}; shift 2 ;;
        *) echo "usage: $0 [--version X.Y.Z] [--revision N]" >&2; exit 2 ;;
    esac
done
[ -n "$version" ] || version=$(git -C "$root" describe --tags --match 'v[0-9]*' --abbrev=0 2>/dev/null | sed 's/^v//' || true)
version=${version:-0.1.0}

dist=$root/packaging/dist
rm -rf "$dist/deb"
mkdir -p "$dist/deb"
"$root/packaging/make-source.sh" --version "$version" --outdir "$dist" >/dev/null

podman run --rm --network=host --security-opt label=disable \
    -v "$dist:/dist" -v "$root/packaging/deb/debian:/debian:ro" \
    -e VERSION="$version" -e REVISION="$revision" -e DEBIAN_FRONTEND=noninteractive \
    docker.io/library/debian:trixie bash -euc '
        apt-get update -qq
        apt-get install -y -qq --no-install-recommends build-essential debhelper cmake ninja-build pkg-config libfcitx5core-dev \
            fakeroot ca-certificates curl fcitx5 >/dev/null
        # 稳定版 Rust:发行版自带的太旧(tonic 0.14 的依赖要新编译器)。
        # 下载偶尔超时:重试几次,失败时留下原因。
        for try in 1 2 3 4; do
            curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable >/tmp/rustup.log 2>&1 && break
            tail -5 /tmp/rustup.log; [ "$try" = 4 ] && { echo "FAIL rustup install"; exit 1; }
            sleep 5
        done
        . /root/.cargo/env
        # dpkg-buildpackage 和 debhelper 的子进程不一定带着 HOME:把 rustup 和 cargo 的位置写死。
        export RUSTUP_HOME=/root/.rustup CARGO_HOME=/root/.cargo
        rustc --version

        mkdir /build && cd /build
        tar -xzf /dist/pinshuo-mini-$VERSION.tar.gz
        cd pinshuo-mini-$VERSION
        cp -r /debian debian
        # changelog 的第一行换成这次的版本;日期取现在。
        sed -i "1s/.*/pinshuo-mini-fcitx5 ($VERSION-$REVISION) unstable; urgency=medium/; \$s/^ -- .*/ -- Pinshuo-org <noreply@pinshuo.hagicode.com>  $(date -R)/" debian/changelog
        dpkg-buildpackage -b -uc -us >/tmp/build.log 2>&1 || { tail -60 /tmp/build.log; exit 1; }
        grep -E "dpkg-shlibdeps|warning" /tmp/build.log | head -10 || true
        cd ..
        ls -l *.deb
        cp pinshuo-mini-fcitx5_*.deb /dist/deb/

        deb=$(ls /build/pinshuo-mini-fcitx5_*.deb)
        dpkg-deb -I "$deb" | sed -n "1,20p"
        echo "--- files"; dpkg-deb -c "$deb"
        triplet=$(dpkg-architecture -qDEB_HOST_MULTIARCH)
        want=$(printf "%s\n" /usr/lib/$triplet/fcitx5/libpinshuo-mini.so /usr/lib/$triplet/fcitx5/libpinshuo_mini_fcitx5_core.so \
            /usr/share/fcitx5/addon/pinshuo-mini.conf /usr/share/fcitx5/inputmethod/pinshuo-mini.conf \
            /usr/share/icons/hicolor/scalable/apps/pinshuo-mini.svg /usr/share/doc/pinshuo-mini-fcitx5/copyright | sort)
        have=$(dpkg-deb -c "$deb" | awk "{print \$6}" | sed "s|^\./|/|" | grep -v "/$" | grep -v "/usr/share/doc/pinshuo-mini-fcitx5/changelog" | sort)
        [ "$want" = "$have" ] && echo "PASS file list" || { echo "FAIL file list differs"; diff <(echo "$want") <(echo "$have"); exit 1; }
        dpkg-deb -f "$deb" Depends | grep -Eiq "grpc|protobuf|absl" && { echo "FAIL unexpected dependency"; exit 1; }
        echo "PASS depends: $(dpkg-deb -f "$deb" Depends)"

        apt-get install -y -qq "$deb" >/dev/null
        nm -D --defined-only /usr/lib/$triplet/fcitx5/libpinshuo_mini_fcitx5_core.so | grep -q " pinshuo_mini_new" && echo "PASS core exports pinshuo_mini_new"
        ! nm -D --defined-only /usr/lib/$triplet/fcitx5/libpinshuo_mini_fcitx5_core.so | grep -q " pinshuo_test_" && echo "PASS no test hooks shipped"
        ldd /usr/lib/$triplet/fcitx5/libpinshuo-mini.so | grep -q "not found" && { echo "FAIL unresolved library"; ldd /usr/lib/$triplet/fcitx5/libpinshuo-mini.so; exit 1; }
        echo "PASS libraries resolve"
        apt-get remove -y -qq pinshuo-mini-fcitx5 >/dev/null
        [ ! -e /usr/lib/$triplet/fcitx5/libpinshuo-mini.so ] && echo "PASS removed cleanly"
    '
ls -l "$dist/deb"

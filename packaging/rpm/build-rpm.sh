#!/bin/bash
# 在 Fedora 45 容器里按 spec 构建 RPM(和 COPR 一样:rpm 构建这一步没有网络)。宿主只需要 podman。
#
#   packaging/rpm/build-rpm.sh [--version X.Y.Z] [--release N]
#
# 版本默认取自最近的标签 vX.Y.Z,没有标签时是 0.1.0。源码包和 vendor 包由 packaging/make-source.sh 在宿主上生成(要联网)。
# 产物:packaging/dist/rpm/*.rpm、*.src.rpm。构建完检查文件清单,装进干净容器、卸载。
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
version=""
release=1
while [ $# -gt 0 ]; do
    case $1 in
        --version) version=${2:?}; shift 2 ;;
        --release) release=${2:?}; shift 2 ;;
        *) echo "usage: $0 [--version X.Y.Z] [--release N]" >&2; exit 2 ;;
    esac
done
[ -n "$version" ] || version=$(git -C "$root" describe --tags --match 'v[0-9]*' --abbrev=0 2>/dev/null | sed 's/^v//' || true)
version=${version:-0.1.0}

dist=$root/packaging/dist
mkdir -p "$dist/rpm"
"$root/packaging/make-source.sh" --version "$version" --outdir "$dist"

image=${PINSHUO_FCITX5_IMAGE:-pinshuo-mini-fcitx5-test}
podman image exists "$image" || podman build --network=host -t "$image" -f "$root/frontends/fcitx5/Containerfile" "$root/frontends/fcitx5"

# --network=none:和 COPR 的 rpm 构建一样,没有网络也要能构建。
podman run --rm --network=none --security-opt label=disable \
    -v "$dist:/dist" -v "$root/packaging/rpm:/spec:ro" \
    -e VERSION="$version" -e RELEASE="$release" "$image" bash -euc '
        mkdir -p /root/rpmbuild/SOURCES
        cp /dist/pinshuo-mini-$VERSION.tar.gz /dist/pinshuo-mini-$VERSION-vendor.tar.xz /root/rpmbuild/SOURCES/
        rpmbuild -ba /spec/pinshuo-mini-fcitx5.spec --define "pkgversion $VERSION" --define "pkgrelease $RELEASE" >/tmp/rpmbuild.log 2>&1 \
            || { tail -60 /tmp/rpmbuild.log; exit 1; }
        cp /root/rpmbuild/RPMS/*/*.rpm /root/rpmbuild/SRPMS/*.rpm /dist/rpm/
        rpm=$(ls /root/rpmbuild/RPMS/*/pinshuo-mini-fcitx5-$VERSION-*.rpm)
        [ "$(wc -l <<<"$rpm")" = 1 ] || { echo "FAIL expected exactly one main rpm: $rpm"; exit 1; }

        want=$(printf "%s\n" /usr/lib64/fcitx5/libpinshuo-mini.so /usr/lib64/fcitx5/libpinshuo_mini_fcitx5_core.so \
            /usr/share/fcitx5/addon/pinshuo-mini.conf /usr/share/fcitx5/inputmethod/pinshuo-mini.conf \
            /usr/share/icons/hicolor/scalable/apps/pinshuo-mini.svg /usr/share/licenses/pinshuo-mini-fcitx5/LICENSE \
            /usr/share/licenses/pinshuo-mini-fcitx5/NOTICE | sort)
        # Fedora 自动加的 build-id 链接和许可证目录本身不算多余。
        have=$(rpm -qlp "$rpm" | grep -vE "^/usr/lib/\.build-id|^/usr/share/licenses/pinshuo-mini-fcitx5$" | sort)
        [ "$want" = "$have" ] || { echo "FAIL file list differs:"; diff <(echo "$want") <(echo "$have"); exit 1; }
        echo "PASS file list"
        rpm -qRp "$rpm" | grep -Eiq "grpc|protobuf|absl" && { echo "FAIL unexpected runtime dependency"; exit 1; }
        echo "PASS no gRPC/protobuf runtime dependency"

        # 装进系统(不带 --nodeps)、核对、卸载。
        rpm -i --nosignature "$rpm"
        [ -z "$(rpm -V pinshuo-mini-fcitx5)" ] && echo "PASS rpm -V clean"
        nm -D --defined-only /usr/lib64/fcitx5/libpinshuo_mini_fcitx5_core.so | grep -q " pinshuo_mini_new" && echo "PASS core exports pinshuo_mini_new"
        ! nm -D --defined-only /usr/lib64/fcitx5/libpinshuo_mini_fcitx5_core.so | grep -q " pinshuo_test_" && echo "PASS no test hooks shipped"
        rpm -e pinshuo-mini-fcitx5
        [ ! -e /usr/lib64/fcitx5/libpinshuo-mini.so ] && echo "PASS removed cleanly"
    '
ls -l "$dist/rpm"

#!/bin/bash
# Build the RPMs (fcitx5 and IBus packages) from the spec in a Fedora 45 container (like COPR, this rpm build step has no network). The host only needs podman.
#
#   packaging/rpm/build-rpm.sh [--version X.Y.Z] [--release N]
#
# The version defaults to the nearest tag vX.Y.Z, or 0.1.0 when there is no tag. The source package and vendor package are generated on the host by packaging/make-source.sh (requires the network).
# Output: packaging/dist/rpm/*.rpm, *.src.rpm. After the build, check the file list, install into a clean container, then remove.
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

base=${PINSHUO_FCITX5_IMAGE:-pinshuo-mini-fcitx5-test}
image=${PINSHUO_RPM_IMAGE:-pinshuo-mini-rpm-test}
podman image exists "$base" || podman build --network=host -t "$base" -f "$root/frontends/fcitx5/Containerfile" "$root/frontends/fcitx5"
podman image exists "$image" || podman build --network=host --build-arg "BASE=localhost/$base" -t "$image" -f "$root/packaging/rpm/Containerfile" "$root/packaging/rpm"

# --network=none: like COPR's rpm build, it must build without network access.
podman run --rm --network=none --security-opt label=disable \
    -v "$dist:/dist" -v "$root/packaging/rpm:/spec:ro" -v "$root/packaging/ibus:/ibus:ro" \
    -e VERSION="$version" -e RELEASE="$release" "$image" bash -euc '
        mkdir -p /root/rpmbuild/SOURCES
        cp /dist/pinshuo-mini-$VERSION.tar.gz /dist/pinshuo-mini-$VERSION-vendor.tar.xz /root/rpmbuild/SOURCES/
        rpmbuild -ba /spec/pinshuo-mini.spec --define "pkgversion $VERSION" --define "pkgrelease $RELEASE" >/tmp/rpmbuild.log 2>&1 \
            || { tail -60 /tmp/rpmbuild.log; exit 1; }
        cp /root/rpmbuild/RPMS/*/*.rpm /root/rpmbuild/SRPMS/*.rpm /dist/rpm/
        # The main package pinshuo-mini has no files and should not be generated; debuginfo/debugsource do not count.
        [ "$(ls /root/rpmbuild/RPMS/*/ | grep -E "^pinshuo-mini-[0-9]" | wc -l)" = 0 ] || { echo "FAIL the empty main package was built"; exit 1; }
        fcitx5=$(ls /root/rpmbuild/RPMS/*/pinshuo-mini-fcitx5-$VERSION-*.rpm)
        ibus=$(ls /root/rpmbuild/RPMS/*/pinshuo-mini-ibus-$VERSION-*.rpm)
        [ "$(wc -l <<<"$fcitx5")" = 1 ] && [ "$(wc -l <<<"$ibus")" = 1 ] || { echo "FAIL expected one rpm per frontend: $fcitx5 / $ibus"; exit 1; }

        # The build-id links and the license directory that Fedora adds automatically do not count as extra.
        check_files() {  # <rpm> <package> <expected files...>
            local rpm=$1 pkg=$2; shift 2
            local want have
            want=$(printf "%s\n" "$@" /usr/share/licenses/$pkg/LICENSE /usr/share/licenses/$pkg/NOTICE | sort)
            have=$(rpm -qlp "$rpm" | grep -vE "^/usr/lib/\.build-id|^/usr/share/licenses/$pkg\$" | sort)
            [ "$want" = "$have" ] || { echo "FAIL $pkg file list differs:"; diff <(echo "$want") <(echo "$have"); exit 1; }
            echo "PASS $pkg file list"
            rpm -qRp "$rpm" | grep -Eiq "grpc|protobuf|absl" && { echo "FAIL $pkg unexpected runtime dependency"; exit 1; }
            echo "PASS $pkg no gRPC/protobuf runtime dependency"
        }
        check_files "$fcitx5" pinshuo-mini-fcitx5 /usr/lib64/fcitx5/libpinshuo-mini.so /usr/lib64/fcitx5/libpinshuo_mini_fcitx5_core.so \
            /usr/share/fcitx5/addon/pinshuo-mini.conf /usr/share/fcitx5/inputmethod/pinshuo-mini.conf \
            /usr/share/icons/hicolor/scalable/apps/pinshuo-mini.svg
        check_files "$ibus" pinshuo-mini-ibus /usr/libexec/ibus-engine-pinshuo-mini /usr/share/ibus/component/pinshuo-mini.xml \
            /usr/share/icons/hicolor/scalable/apps/ibus-pinshuo-mini.svg
        rpm -qRp "$ibus" | grep -q "^ibus" && echo "PASS pinshuo-mini-ibus requires ibus"

        # Install both packages into the system together (without --nodeps): installing them at the same time must not conflict.
        rpm -i --nosignature "$fcitx5" "$ibus"
        [ -z "$(rpm -V pinshuo-mini-fcitx5 pinshuo-mini-ibus)" ] && echo "PASS rpm -V clean"
        nm -D --defined-only /usr/lib64/fcitx5/libpinshuo_mini_fcitx5_core.so | grep -q " pinshuo_mini_new" && echo "PASS core exports pinshuo_mini_new"
        ! nm -D --defined-only /usr/lib64/fcitx5/libpinshuo_mini_fcitx5_core.so | grep -q " pinshuo_test_" && echo "PASS no test hooks shipped"
        # IBus: the component file points to the installed engine, the engine is executable, and all the libraries it depends on can be found.
        grep -q "<exec>/usr/libexec/ibus-engine-pinshuo-mini --ibus</exec>" /usr/share/ibus/component/pinshuo-mini.xml && echo "PASS component exec path"
        grep -q "<icon>ibus-pinshuo-mini</icon>" /usr/share/ibus/component/pinshuo-mini.xml && echo "PASS component icon"
        ! ldd /usr/libexec/ibus-engine-pinshuo-mini | grep -q "not found" && echo "PASS engine libraries resolve"
        ! nm -D --defined-only /usr/libexec/ibus-engine-pinshuo-mini | grep -q "pinshuo_test_" && echo "PASS engine has no test hooks"
        /ibus/smoke.sh /usr/libexec/ibus-engine-pinshuo-mini
        rpm -e pinshuo-mini-ibus && [ ! -e /usr/libexec/ibus-engine-pinshuo-mini ] && [ -e /usr/lib64/fcitx5/libpinshuo-mini.so ] && echo "PASS removing ibus leaves fcitx5"
        rpm -e pinshuo-mini-fcitx5
        [ ! -e /usr/lib64/fcitx5/libpinshuo-mini.so ] && echo "PASS removed cleanly"
    '
ls -l "$dist/rpm"

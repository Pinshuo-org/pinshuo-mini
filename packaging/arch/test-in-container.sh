#!/bin/bash
# Build the PKGBUILD in an Arch Linux container, then install and remove it. The host only needs podman.
#
#   packaging/arch/test-in-container.sh [release|git|ibus|ibus-git]
#
# release: uses a locally generated source package in place of the GitHub tag archive (also works before the tag exists); the version comes from pkgver in the PKGBUILD.
# git:     creates a temporary git repository from the current working tree content (one commit) in place of a remote clone, to test PKGBUILD-git's pkgver() and the build.
# ibus, ibus-git: same as above, for the IBus frontend's PKGBUILD-ibus and PKGBUILD-ibus-git (the IBus package also checks whether ibus-daemon can launch the engine).
# The build uses the network (cargo fetch in prepare).
set -euo pipefail
mode=${1:-release}
frontend=fcitx5; [[ $mode == ibus* ]] && frontend=ibus
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
# The builder user in the container maps to a subordinate uid on the host, so a plain rm cannot delete its files: clean up with podman unshare; a cleanup failure does not affect the exit code.
trap 'podman unshare rm -rf "$work" 2>/dev/null || rm -rf "$work" 2>/dev/null || true' EXIT

case $mode in
release|ibus)
    pkgbuild=PKGBUILD; [ "$mode" = ibus ] && pkgbuild=PKGBUILD-ibus
    ver=$(sed -n 's/^pkgver=//p' "$root/packaging/arch/$pkgbuild")
    "$root/packaging/make-source.sh" --version "$ver" --outdir "$work/out" >/dev/null
    mkdir "$work/build"
    cp "$work/out/pinshuo-mini-$ver.tar.gz" "$work/build/pinshuo-mini-$frontend-$ver.tar.gz"
    # Only replace source with the local file; everything else stays the same.
    sed -E 's|^source=.*|source=("$pkgname-$pkgver.tar.gz")|' "$root/packaging/arch/$pkgbuild" >"$work/build/PKGBUILD"
    pkg=pinshuo-mini-$frontend
    ;;
git|ibus-git)
    pkgbuild=PKGBUILD-git; [ "$mode" = ibus-git ] && pkgbuild=PKGBUILD-ibus-git
    mkdir "$work/build"
    git clone -q --no-hardlinks "$root" "$work/build/origin-repo" 2>/dev/null
    # Copy the working tree (including uncommitted changes) over the temporary clone and commit once more, so the test uses the current content.
    (cd "$root" && git ls-files -z --cached --others --exclude-standard | while IFS= read -r -d '' f; do [ -e "$f" ] && printf '%s\0' "$f"; done | tar --null -T - -cf -) | tar -xf - -C "$work/build/origin-repo"
    (cd "$work/build/origin-repo" && git add -A && git -c user.name=t -c user.email=t@t commit -q -m snapshot --allow-empty)
    sed -E 's|^source=.*|source=("pinshuo-mini::git+file:///build/origin-repo")|' "$root/packaging/arch/$pkgbuild" >"$work/build/PKGBUILD"
    pkg=pinshuo-mini-$frontend-git
    ;;
*) echo "usage: $0 [release|git|ibus|ibus-git]" >&2; exit 2 ;;
esac

podman run --rm --network=host --security-opt label=disable -v "$work/build:/build" -v "$root/packaging/ibus:/ibus:ro" -e PKG="$pkg" -e FRONTEND="$frontend" docker.io/library/archlinux:latest bash -euc '
    # When the mirror is slow, downloads time out: turn off the timeout and retry a few times.
    ok=0
    for try in 1 2 3; do
        if pacman -Syu --noconfirm --needed --disable-download-timeout base-devel fcitx5 ibus cargo cmake ninja pkgconf git namcap dbus >/tmp/pacman.log 2>&1; then ok=1; break; fi
        tail -5 /tmp/pacman.log
    done
    [ "$ok" = 1 ] || { echo "FAIL pacman install"; exit 1; }
    useradd -m builder
    chown -R builder /build
    # Ownership check for the temporary git repository
    git config --system --add safe.directory "*"
    cd /build
    su builder -c "git config --global --add safe.directory \"*\"; makepkg -f --noconfirm --nocheck" >/tmp/makepkg.log 2>&1 || { tail -60 /tmp/makepkg.log; exit 1; }
    pkgfile=$(ls /build/$PKG-*.pkg.tar.zst | grep -v -- "-debug-")
    echo "built: $pkgfile"
    pacman -Qip "$pkgfile" | grep -E "^(Name|Version|Depends On|Provides|Conflicts With)"
    echo "--- files"; pacman -Qlp "$pkgfile"
    echo "--- namcap"; namcap "$pkgfile" || true
    pacman -U --noconfirm "$pkgfile" >/dev/null
    if [ "$FRONTEND" = fcitx5 ]; then
    [ -f /usr/lib/fcitx5/libpinshuo-mini.so ] && [ -f /usr/lib/fcitx5/libpinshuo_mini_fcitx5_core.so ] && [ -f /usr/share/fcitx5/addon/pinshuo-mini.conf ] && echo "PASS files installed"
    ! nm -D --defined-only /usr/lib/fcitx5/libpinshuo_mini_fcitx5_core.so | grep -q " pinshuo_test_" && echo "PASS no test hooks shipped"
    nm -D --defined-only /usr/lib/fcitx5/libpinshuo_mini_fcitx5_core.so | grep -q " pinshuo_mini_new" && echo "PASS core exports pinshuo_mini_new"
    pacman -R --noconfirm "$PKG" >/dev/null
    [ ! -e /usr/lib/fcitx5/libpinshuo-mini.so ] && echo "PASS removed cleanly"
    else
    eng=/usr/lib/ibus-pinshuo-mini/ibus-engine-pinshuo-mini
    [ -x $eng ] && [ -f /usr/share/ibus/component/pinshuo-mini.xml ] && [ -f /usr/share/icons/hicolor/scalable/apps/ibus-pinshuo-mini.svg ] && echo "PASS files installed"
    grep -q "<exec>$eng --ibus</exec>" /usr/share/ibus/component/pinshuo-mini.xml && echo "PASS component exec path"
    ! ldd $eng | grep -q "not found" && echo "PASS engine libraries resolve"
    ! nm -D --defined-only $eng | grep -q "pinshuo_test_" && echo "PASS engine has no test hooks"
    /ibus/smoke.sh $eng
    pacman -R --noconfirm "$PKG" >/dev/null
    [ ! -e $eng ] && [ ! -e /usr/share/ibus/component/pinshuo-mini.xml ] && echo "PASS removed cleanly"
    fi
'

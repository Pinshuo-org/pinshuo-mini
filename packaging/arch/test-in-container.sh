#!/bin/bash
# 在 Arch Linux 容器里构建 PKGBUILD 并装、卸一遍。宿主只需要 podman。
#
#   packaging/arch/test-in-container.sh [release|git]
#
# release:用本地生成的源码包代替 GitHub 的标签压缩包(标签还没有时也能试);版本取 PKGBUILD 里的 pkgver。
# git:     用工作区当前内容建一个临时 git 仓库(提交一次),代替远端克隆,试 PKGBUILD-git 的 pkgver() 和构建。
# 构建时联网(prepare 里 cargo fetch)。
set -euo pipefail
mode=${1:-release}
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'chmod -R u+w "$work" 2>/dev/null; rm -rf "$work"' EXIT

case $mode in
release)
    ver=$(sed -n 's/^pkgver=//p' "$root/packaging/arch/PKGBUILD")
    "$root/packaging/make-source.sh" --version "$ver" --outdir "$work/out" >/dev/null
    mkdir "$work/build"
    cp "$work/out/pinshuo-mini-$ver.tar.gz" "$work/build/pinshuo-mini-fcitx5-$ver.tar.gz"
    # 只把 source 换成本地文件;其余原样。
    sed -E 's|^source=.*|source=("$pkgname-$pkgver.tar.gz")|' "$root/packaging/arch/PKGBUILD" >"$work/build/PKGBUILD"
    pkg=pinshuo-mini-fcitx5
    ;;
git)
    mkdir "$work/build"
    git clone -q --no-hardlinks "$root" "$work/build/origin-repo" 2>/dev/null
    # 把工作区(含没提交的改动)盖到临时克隆上再提交一次,保证试的是当前内容。
    (cd "$root" && git ls-files -z --cached --others --exclude-standard | while IFS= read -r -d '' f; do [ -e "$f" ] && printf '%s\0' "$f"; done | tar --null -T - -cf -) | tar -xf - -C "$work/build/origin-repo"
    (cd "$work/build/origin-repo" && git add -A && git -c user.name=t -c user.email=t@t commit -q -m snapshot --allow-empty)
    sed -E 's|^source=.*|source=("pinshuo-mini::git+file:///build/origin-repo")|' "$root/packaging/arch/PKGBUILD-git" >"$work/build/PKGBUILD"
    pkg=pinshuo-mini-fcitx5-git
    ;;
*) echo "usage: $0 [release|git]" >&2; exit 2 ;;
esac

podman run --rm --network=host --security-opt label=disable -v "$work/build:/build" -e PKG="$pkg" docker.io/library/archlinux:latest bash -euc '
    # 镜像慢时下载会超时:关掉超时并重试几次。
    ok=0
    for try in 1 2 3; do
        if pacman -Syu --noconfirm --needed --disable-download-timeout base-devel fcitx5 cargo cmake ninja pkgconf git namcap >/tmp/pacman.log 2>&1; then ok=1; break; fi
        tail -5 /tmp/pacman.log
    done
    [ "$ok" = 1 ] || { echo "FAIL pacman install"; exit 1; }
    useradd -m builder
    chown -R builder /build
    # 临时 git 仓库的所有者检查
    git config --system --add safe.directory "*"
    cd /build
    su builder -c "git config --global --add safe.directory \"*\"; makepkg -f --noconfirm --nocheck" >/tmp/makepkg.log 2>&1 || { tail -60 /tmp/makepkg.log; exit 1; }
    pkgfile=$(ls /build/$PKG-*.pkg.tar.zst | grep -v -- "-debug-")
    echo "built: $pkgfile"
    pacman -Qip "$pkgfile" | grep -E "^(Name|Version|Depends On|Provides|Conflicts With)"
    echo "--- files"; pacman -Qlp "$pkgfile"
    echo "--- namcap"; namcap "$pkgfile" || true
    pacman -U --noconfirm "$pkgfile" >/dev/null
    [ -f /usr/lib/fcitx5/libpinshuo-mini.so ] && [ -f /usr/lib/fcitx5/libpinshuo_mini_fcitx5_core.so ] && [ -f /usr/share/fcitx5/addon/pinshuo-mini.conf ] && echo "PASS files installed"
    ! nm -D --defined-only /usr/lib/fcitx5/libpinshuo_mini_fcitx5_core.so | grep -q " pinshuo_test_" && echo "PASS no test hooks shipped"
    nm -D --defined-only /usr/lib/fcitx5/libpinshuo_mini_fcitx5_core.so | grep -q " pinshuo_mini_new" && echo "PASS core exports pinshuo_mini_new"
    pacman -R --noconfirm "$PKG" >/dev/null
    [ ! -e /usr/lib/fcitx5/libpinshuo-mini.so ] && echo "PASS removed cleanly"
'

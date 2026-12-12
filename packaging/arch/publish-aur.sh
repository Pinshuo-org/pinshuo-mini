#!/bin/bash
# 把 PKGBUILD 的新版本推到 AUR 包 pinshuo-mini-fcitx5 或 pinshuo-mini-ibus(release.yml 的 aur 任务调用)。
#
#   packaging/arch/publish-aur.sh [--package fcitx5|ibus] --version X.Y.Z [--ssh-key FILE] [--tarball FILE] [--push]
#
#   --package NAME    fcitx5(默认)或 ibus:对应 PKGBUILD / PKGBUILD-ibus 和 AUR 包 pinshuo-mini-<NAME>
#   --version X.Y.Z   发布的版本(对应标签 vX.Y.Z,GitHub 上必须已有)
#   --ssh-key FILE    AUR 账号的 SSH 私钥(只有 --push 时需要)
#   --tarball FILE    用这个文件算校验和,不从 GitHub 下载(本地试用)
#   --push            真的推到 AUR;不带它只在 packaging/dist/aur/ 里生成 PKGBUILD 和 .SRCINFO,什么都不推
# .SRCINFO 用 Arch 容器里的 makepkg --printsrcinfo 生成。需要 podman、curl、git;推送还需要 ssh。
# 没有改动(PKGBUILD 和 .SRCINFO 与 AUR 上一样)时不提交。
set -euo pipefail

package=fcitx5; version=""; key=""; tarball=""; push=0
while [ $# -gt 0 ]; do
    case $1 in
        --package) package=${2:?}; shift 2 ;;
        --version) version=${2:?}; shift 2 ;;
        --ssh-key) key=${2:?}; shift 2 ;;
        --tarball) tarball=${2:?}; shift 2 ;;
        --push) push=1; shift ;;
        *) echo "usage: $0 [--package fcitx5|ibus] --version X.Y.Z [--ssh-key FILE] [--tarball FILE] [--push]" >&2; exit 2 ;;
    esac
done
case $package in fcitx5) pkgbuild=PKGBUILD ;; ibus) pkgbuild=PKGBUILD-ibus ;; *) echo "error: --package must be fcitx5 or ibus" >&2; exit 2 ;; esac
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "error: --version must be X.Y.Z" >&2; exit 2; }
[ "$push" = 0 ] || [ -n "$key" ] || { echo "error: --push needs --ssh-key" >&2; exit 2; }

root=$(cd "$(dirname "$0")/../.." && pwd)
pkg=pinshuo-mini-$package
out=$root/packaging/dist/aur/$package
# 上一次容器里 chown 过的文件在宿主上是子 uid,普通 rm 删不掉。
rm -rf "$out" 2>/dev/null || podman unshare rm -rf "$out"
mkdir -p "$out"

if [ -z "$tarball" ]; then
    curl -fsSL -o "$out/src.tar.gz" "https://github.com/Pinshuo-org/pinshuo-mini/archive/refs/tags/v$version.tar.gz"
    tarball=$out/src.tar.gz
fi
sum=$(sha256sum "$tarball" | awk '{print $1}')

# 版本、发布号和校验和写进 PKGBUILD 的副本;仓库里的 PKGBUILD 不动。
sed -E "s/^pkgver=.*/pkgver=$version/; s/^pkgrel=.*/pkgrel=1/; s/^sha256sums=.*/sha256sums=('$sum')/" "$root/packaging/arch/$pkgbuild" >"$out/PKGBUILD"
grep -q "^sha256sums=('$sum')" "$out/PKGBUILD" || { echo "error: could not write the checksum" >&2; exit 1; }

podman run --rm --network=none --security-opt label=disable -v "$out:/pkg" docker.io/library/archlinux:latest bash -euc '
    useradd -m builder
    chown -R builder /pkg
    cd /pkg
    su builder -c "makepkg --printsrcinfo" >/pkg/.SRCINFO
'
echo "--- .SRCINFO"; cat "$out/.SRCINFO"
[ "$push" = 1 ] || { echo "dry run: nothing pushed (files in $out)"; exit 0; }

export GIT_SSH_COMMAND="ssh -i $key -o IdentitiesOnly=yes -o StrictHostKeyChecking=accept-new"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git clone "ssh://aur@aur.archlinux.org/$pkg.git" "$work/aur"
cp "$out/PKGBUILD" "$out/.SRCINFO" "$work/aur/"
cd "$work/aur"
git add PKGBUILD .SRCINFO
if git diff --cached --quiet; then echo "AUR is already up to date"; exit 0; fi
git -c user.name="Pinshuo release" -c user.email="noreply@pinshuo.hagicode.com" commit -q -m "Update to $version"
git push origin HEAD:master

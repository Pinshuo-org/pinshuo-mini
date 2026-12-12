#!/bin/bash
# 生成发行版打包用的源码包(COPR、DEB 用;AUR 直接用 GitHub 的标签压缩包,不需要这个脚本)。
#
#   packaging/make-source.sh --version X.Y.Z [--outdir DIR]
#
# 产物(都在 DIR 里,默认 packaging/dist):
#   pinshuo-mini-X.Y.Z.tar.gz          源码:git 已跟踪的文件加未被忽略的新文件(取工作区内容,所以没提交的改动也在,方便本地试打包)
#   pinshuo-mini-X.Y.Z-vendor.tar.xz   `cargo vendor --locked` 的结果(顶层目录 vendor/),打包环境没有网络时靠它构建
#
# 版本号只写进文件名和目录名;Cargo.toml 和 CMake 里的 0.1.0 是占位,不改。
# 需要联网(下载 crate)。依赖版本由 Cargo.lock 决定。
set -euo pipefail

version=""
outdir=""
while [ $# -gt 0 ]; do
    case $1 in
        --version) version=${2:?}; shift 2 ;;
        --outdir) outdir=${2:?}; shift 2 ;;
        *) echo "usage: $0 --version X.Y.Z [--outdir DIR]" >&2; exit 2 ;;
    esac
done
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "error: --version must be X.Y.Z, got '$version'" >&2; exit 2; }

root=$(cd "$(dirname "$0")/.." && pwd)
outdir=${outdir:-$root/packaging/dist}
mkdir -p "$outdir"
outdir=$(cd "$outdir" && pwd)
name=pinshuo-mini-$version

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cd "$root"
# 删掉的文件还在索引里:过滤掉工作区里不存在的。
git ls-files -z --cached --others --exclude-standard \
    | while IFS= read -r -d '' f; do [ -e "$f" ] && printf '%s\0' "$f"; done \
    | tar --null -T - --transform "s,^,$name/," --owner=0 --group=0 --numeric-owner --sort=name --mtime=@0 -czf "$outdir/$name.tar.gz"

tar -xzf "$outdir/$name.tar.gz" -C "$work"
(cd "$work/$name" && cargo vendor --locked --quiet vendor >/dev/null)
tar -C "$work/$name" --owner=0 --group=0 --numeric-owner --sort=name --mtime=@0 -cJf "$outdir/$name-vendor.tar.xz" vendor

ls -l "$outdir/$name.tar.gz" "$outdir/$name-vendor.tar.xz"

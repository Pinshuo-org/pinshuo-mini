#!/usr/bin/env bash
# 构建 Windows 安装器(NSIS),在 Linux 上跑,不需要 Windows。
#   scripts/build-installer.sh [x86_64|aarch64|i686] [--dist <目录>] [--version <x.y.z>] [--out <目录>]
# 先 scripts/build.sh <架构> 备好 dist/<架构>/(--dist 可以指到别处)。
# 版本:--version,否则环境变量 PINSHUO_MINI_VERSION,否则 GITHUB_REF_NAME 是 v* 标签时用它,否则 Cargo.toml 里的版本。
# 输出 <目录>/pinshuo-mini-windows-<架构>-setup.exe(默认目录 frontends/tsf/)。
# 签名:设了 PINSHUO_MINI_SIGN_CMD 就签载荷里自己的 PE 文件(DLL、代理)、卸载器和安装器,见 scripts/sign.sh;
# 发行构建加 PINSHUO_MINI_REQUIRE_SIGN=1,没签名就失败。
# 需要 makensis(Debian/Ubuntu: apt install nsis;MAKENSIS 可指定路径)。
set -euo pipefail
cd "$(dirname "$0")/.."
arch=x86_64; dist=""; version="${PINSHUO_MINI_VERSION:-}"; out="."
while [ $# -gt 0 ]; do
  case "$1" in
    --dist) dist=$2; shift 2 ;;
    --version) version=$2; shift 2 ;;
    --out) out=$2; shift 2 ;;
    x86_64|aarch64|i686) arch=$1; shift ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
if [ -z "$version" ] && [[ "${GITHUB_REF_NAME:-}" == v* ]]; then version=${GITHUB_REF_NAME#v}; fi
[ -n "$version" ] || version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)
# VIProductVersion 要 x.y.z.w 四段数字:取开头的数字段,不足补 0;后缀(-rc1、-dev)只进显示版本。
nums=$(printf '%s' "$version" | grep -oE '^[0-9]+(\.[0-9]+){0,3}' || true)
[ -n "$nums" ] || { echo "version '$version' does not start with a number" >&2; exit 2; }
version4=$nums; while [ "$(printf '%s' "$version4" | tr -cd . | wc -c)" -lt 3 ]; do version4="$version4.0"; done

src=${dist:-dist/$arch}
for f in pinshuo_mini_tsf.dll pinshuo-mini-proxy.exe; do [ -f "$src/$f" ] || { echo "$src/$f missing: run scripts/build.sh $arch first" >&2; exit 1; }; done
makensis=${MAKENSIS:-makensis}
command -v "$makensis" >/dev/null || { echo "makensis not found (apt install nsis, or set MAKENSIS)" >&2; exit 1; }

stage=$(mktemp -d); trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/payload"
# 载荷:DLL、代理、LICENSE、NOTICE。测试程序(desktop-test.exe、fake-gateway.exe)和脚本不放进去。
cp "$src/pinshuo_mini_tsf.dll" "$src/pinshuo-mini-proxy.exe" "$stage/payload/"
cp ../../LICENSE ../../NOTICE "$stage/payload/"

sign=$(pwd)/scripts/sign.sh
for f in pinshuo_mini_tsf.dll pinshuo-mini-proxy.exe; do
  "$sign" "$stage/payload/$f"
done

mkdir -p "$out"
dest="$(cd "$out" && pwd)/pinshuo-mini-windows-$arch-setup.exe"
rm -f "$dest"
"$makensis" -V2 -INPUTCHARSET UTF8 -DSRC="$stage/payload" -DOUT="$dest" -DVERSION="$version" -DVERSION4="$version4" -DARCH="$arch" -DSIGN="$sign" installer/pinshuo-mini.nsi
ls -l "$dest"

#!/usr/bin/env bash
# Builds the Windows installer (NSIS). Runs on Linux; no Windows needed.
#   scripts/build-installer.sh [x86_64|aarch64|i686] [--dist <dir>] [--version <x.y.z>] [--out <dir>]
# Run scripts/build.sh <arch> first to prepare dist/<arch>/ (--dist can point elsewhere).
# Version: --version, else the PINSHUO_MINI_VERSION environment variable, else GITHUB_REF_NAME when it is a v* tag, else the version in Cargo.toml.
# Output: <dir>/pinshuo-mini-windows-<arch>-setup.exe (default dir frontends/tsf/).
# Signing: if PINSHUO_MINI_SIGN_CMD is set, signs the PE files in the payload (DLL, proxy), the uninstaller and the installer; see scripts/sign.sh.
# Release builds add PINSHUO_MINI_REQUIRE_SIGN=1 so an unsigned build fails.
# Requires makensis (Debian/Ubuntu: apt install nsis; MAKENSIS can point to a path).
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
# VIProductVersion needs four numeric parts x.y.z.w: take the leading numeric parts and pad with 0; suffixes (-rc1, -dev) only go into the displayed version.
nums=$(printf '%s' "$version" | grep -oE '^[0-9]+(\.[0-9]+){0,3}' || true)
[ -n "$nums" ] || { echo "version '$version' does not start with a number" >&2; exit 2; }
version4=$nums; while [ "$(printf '%s' "$version4" | tr -cd . | wc -c)" -lt 3 ]; do version4="$version4.0"; done

src=${dist:-dist/$arch}
for f in pinshuo_mini_tsf.dll pinshuo-mini-proxy.exe; do [ -f "$src/$f" ] || { echo "$src/$f missing: run scripts/build.sh $arch first" >&2; exit 1; }; done
makensis=${MAKENSIS:-makensis}
command -v "$makensis" >/dev/null || { echo "makensis not found (apt install nsis, or set MAKENSIS)" >&2; exit 1; }

stage=$(mktemp -d); trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/payload"
# Payload: DLL, proxy, LICENSE, NOTICE. Test programs (desktop-test.exe, fake-gateway.exe) and scripts are not included.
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

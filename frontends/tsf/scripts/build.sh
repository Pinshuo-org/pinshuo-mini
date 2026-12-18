#!/usr/bin/env bash
# Cross-builds the Windows frontend (DLL, proxy, test programs) on Linux; artifacts go into dist/<arch>/.
#   scripts/build.sh                 x86_64
#   scripts/build.sh i686 aarch64    choose architectures (x86_64, i686, aarch64)
# Requires cargo-xwin and the matching Rust target (rustup target add x86_64-pc-windows-msvc, etc.); no Windows, Visual Studio or vcpkg needed.
# Only x86_64 has been run in the container (tests/run-in-container.sh cross); i686 and aarch64 have not been built.
set -euo pipefail
cd "$(dirname "$0")/.."
export XWIN_ARCH=x86,x86_64,aarch64   # 32-bit and ARM64 also need these SDK libraries downloaded
archs=("$@")
[ ${#archs[@]} -gt 0 ] || archs=(x86_64)
for arch in "${archs[@]}"; do
  target="${arch}-pc-windows-msvc"
  cargo xwin build --release --target "$target" --locked \
    -p pinshuo-mini-tsf-dll -p pinshuo-mini-tsf-proxy -p pinshuo-mini-tsf-desktop-test
  out="dist/$arch"
  rm -rf "$out" && mkdir -p "$out"
  src="${CARGO_TARGET_DIR:-target}/$target/release"
  for f in pinshuo_mini_tsf.dll pinshuo-mini-proxy.exe desktop-test.exe fake-gateway.exe; do
    cp "$src/$f" "$out/"
  done
  echo "== $out"; ls -l "$out" | tail -n +2
done

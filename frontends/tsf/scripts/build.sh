#!/usr/bin/env bash
# 在 Linux 上交叉构建 Windows 前端(DLL、代理、测试程序),产物放进 dist/<架构>/。
#   scripts/build.sh                 x86_64
#   scripts/build.sh i686 aarch64    指定架构(x86_64、i686、aarch64)
# 需要 cargo-xwin 和对应的 Rust 目标(rustup target add x86_64-pc-windows-msvc 等);不需要 Windows、Visual Studio、vcpkg。
# 只有 x86_64 在容器里(tests/run-in-container.sh cross)跑过;i686、aarch64 没有构建过。
set -euo pipefail
cd "$(dirname "$0")/.."
export XWIN_ARCH=x86,x86_64,aarch64   # 32 位和 ARM64 要多下这些 SDK 库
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

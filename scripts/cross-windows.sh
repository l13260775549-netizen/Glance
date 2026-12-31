#!/bin/bash
# Optional macOS cross-build. Prerequisites: rustup target add x86_64-pc-windows-gnu,
# Python 3 and Zig 0.14.1. Native Windows builds do not require Zig or Python.
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/env.sh
target=x86_64-pc-windows-gnu
if [[ -z "${ZIG_BINARY:-}" ]]; then
  ZIG_BINARY="$(command -v zig || echo "$PWD/work/tools/zig/ziglang/zig")"
fi
export ZIG_BINARY
[[ -x "$ZIG_BINARY" ]] || { echo 'Set ZIG_BINARY to the absolute path of zig 0.14.1' >&2; exit 1; }
export ZIG_GLOBAL_CACHE_DIR="$PWD/work/zigcache" ZIG_LOCAL_CACHE_DIR="$PWD/work/ziglocal"
# A ZIP download or a browser upload can lose the executable bits. Prepare
# runnable compiler wrappers in the ignored build directory, not in the source.
mkdir -p work/zig-bin
for helper in scripts/zig/x86_64-w64-mingw32-*; do
  install -m 755 "$helper" "work/zig-bin/${helper##*/}"
done
export PATH="$PWD/work/zig-bin:$PATH"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc
export AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
export ISLAND_WINDRES=llvm
cargo build --locked --target "$target" --release
cargo test --locked --target "$target" --release --no-run
out="${1:-outputs}"
mkdir -p "$out"
cp "$CARGO_TARGET_DIR/$target/release/glance.exe" "$out/Glance.exe"
python3 scripts/bundle-windows.py "$out"

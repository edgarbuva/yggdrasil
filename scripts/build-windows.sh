#!/usr/bin/env bash
# Run in WSL with MinGW-w64 and the Rust x86_64-pc-windows-gnu target.
set -euo pipefail
cd "$(dirname "$0")/.."
target=x86_64-pc-windows-gnu
export GPUI_SHADERS_DIR="$PWD/target/$target/gpui-shaders"
mkdir -p "$GPUI_SHADERS_DIR"
source_dir=$(cargo metadata --locked --filter-platform "$target" --format-version 1 |
    python3 -c 'import json, pathlib, sys
renderer, = (p for p in json.load(sys.stdin)["packages"] if p["name"] == "gpui_renderer_d3d11")
print(pathlib.Path(renderer["manifest_path"]).parent / "src")')
cp "$source_dir/shaders.hlsl" "$GPUI_SHADERS_DIR/"
x86_64-w64-mingw32-gcc scripts/compile-shaders.c -ld3dcompiler_47 -o "$GPUI_SHADERS_DIR/compile-shaders.exe"
(cd "$GPUI_SHADERS_DIR" && ./compile-shaders.exe)
cargo build --locked --target "$target" "$@"

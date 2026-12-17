#!/usr/bin/env bash
# Run in WSL with MinGW-w64 and the Rust x86_64-pc-windows-gnu target.
set -euo pipefail
cd "$(dirname "$0")/.."
target=x86_64-pc-windows-gnu
# Cargo uses the development profile by default.
args=()
for arg in "$@"; do
    if [[ "$arg" != --debug ]]; then
        args+=("$arg")
    fi
done

export PATH="$PATH:$HOME/.local/opt/mingw-w64/usr/bin"
cc="${CC_x86_64_pc_windows_gnu:-}"
if [[ -z "$cc" ]]; then
    cc=$(command -v x86_64-w64-mingw32-gcc-posix || command -v x86_64-w64-mingw32-gcc || true)
fi
if ! command -v "$cc" >/dev/null; then
    echo "Falta MinGW-w64. Ejecuta: sudo apt install gcc-mingw-w64-x86-64-posix binutils-mingw-w64-x86-64" >&2
    exit 1
fi
# windres invokes the generic GCC name even on POSIX-only installations.
if ! command -v x86_64-w64-mingw32-gcc >/dev/null; then
    shim=$(mktemp -d)
    trap 'rm -f "$shim/x86_64-w64-mingw32-gcc"; rmdir "$shim"' EXIT
    ln -s "$(realpath "$(command -v "$cc")")" "$shim/x86_64-w64-mingw32-gcc"
    export PATH="$shim:$PATH"
fi
export CC_x86_64_pc_windows_gnu="$cc"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="${CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER:-$cc}"

export GPUI_SHADERS_DIR="$PWD/target/$target/gpui-shaders"
mkdir -p "$GPUI_SHADERS_DIR"
paths=$(cargo metadata --locked --filter-platform "$target" --format-version 1 |
    python3 -c 'import json, pathlib, sys
packages = {p["name"]: pathlib.Path(p["manifest_path"]).parent for p in json.load(sys.stdin)["packages"]}
print(packages["gpui_renderer_d3d11"] / "src")
print(packages["webview2-com-sys"] / "x64" / "WebView2Loader.dll")')
source_dir=${paths%%$'\n'*}
loader=${paths#*$'\n'}
cp "$source_dir/shaders.hlsl" "$GPUI_SHADERS_DIR/"
"$cc" scripts/compile-shaders.c -ld3dcompiler_47 -o "$GPUI_SHADERS_DIR/compile-shaders.exe"
(cd "$GPUI_SHADERS_DIR" && ./compile-shaders.exe)
cargo build --locked --target "$target" "${args[@]}"
# The GNU target links the WebView2 loader dynamically. MSVC uses the static loader.
profile=debug
for arg in "${args[@]}"; do
    if [[ "$arg" == --release ]]; then profile=release; fi
done
cp "$loader" "${CARGO_TARGET_DIR:-target}/$target/$profile/WebView2Loader.dll"

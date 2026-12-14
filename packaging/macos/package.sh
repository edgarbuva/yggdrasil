#!/usr/bin/env bash
# Crea el .dmg en dist/, válido para Apple Silicon e Intel.
set -euo pipefail
cd "$(dirname "$0")/../.."
version=${VERSION:-$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)}
targets=(aarch64-apple-darwin x86_64-apple-darwin)
rustup target add "${targets[@]}"
for target in "${targets[@]}"; do
    cargo build --locked --release --target "$target"
done

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/dmg/Yggdrasil.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" dist
lipo -create -output "$app/Contents/MacOS/yggdrasil" \
    "target/${targets[0]}/release/yggdrasil" "target/${targets[1]}/release/yggdrasil"
cp LICENSE-GPUI "$app/Contents/Resources/"
# macOS solo admite números en la versión del paquete.
sed "s/@VERSION@/${version%%-*}/" packaging/macos/Info.plist > "$app/Contents/Info.plist"

icons="$work/icon.iconset"
mkdir "$icons"
for side in 16 32 128 256 512; do
    sips -z $side $side assets/brand/icon.png --out "$icons/icon_${side}x${side}.png" >/dev/null
    sips -z $((side * 2)) $((side * 2)) assets/brand/icon.png \
        --out "$icons/icon_${side}x${side}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/icon.icns"

# Firma local, sin cuenta de desarrollador: Apple Silicon no ejecuta programas sin firmar.
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ln -s /Applications "$work/dmg/Applications"
hdiutil create -volname Yggdrasil -srcfolder "$work/dmg" -ov -format UDZO \
    "dist/yggdrasil-$version-macos-universal.dmg"

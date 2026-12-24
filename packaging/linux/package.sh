#!/usr/bin/env bash
# Crea el .deb y el .tar.gz en dist/.
set -euo pipefail
cd "$(dirname "$0")/../.."
version=${VERSION:-$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)}
cargo build --locked --release

name="yggdrasil-$version-linux-x64"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p dist

# Los dos paquetes comparten el mismo árbol, que se puede extraer tal cual en ~/.local o /usr.
tree="$work/$name"
install -Dm755 target/release/yggdrasil "$tree/bin/yggdrasil"
install -Dm644 packaging/linux/yggdrasil.desktop "$tree/share/applications/yggdrasil.desktop"
install -Dm644 assets/brand/icon-256.png "$tree/share/icons/hicolor/256x256/apps/yggdrasil.png"
for file in LICENSE NOTICE licenses/*.txt; do
    install -Dm644 "$file" "$tree/share/doc/yggdrasil/$file"
done
strip "$tree/bin/yggdrasil"
tar -C "$work" --owner=0 --group=0 -czf "dist/$name.tar.gz" "$name"

deb="$work/deb"
mkdir -p "$deb/DEBIAN"
cp -r "$tree" "$deb/usr"
# En Debian, «~» ordena las versiones previas antes que la definitiva.
cat > "$deb/DEBIAN/control" <<CONTROL
Package: yggdrasil
Version: ${version/-/\~}
Architecture: amd64
Maintainer: Drasil <https://github.com/edgarbuva/yggdrasil>
Section: editors
Priority: optional
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: libc6 (>= 2.39), libgcc-s1, libfontconfig1, libfreetype6, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libvulkan1, libglib2.0-bin, xdg-utils
Homepage: https://github.com/edgarbuva/yggdrasil
Description: Editor de notas Markdown nativo y local
 Editor de escritorio por bloques para carpetas con archivos Markdown.
CONTROL
dpkg-deb --build --root-owner-group "$deb" "dist/$name.deb"

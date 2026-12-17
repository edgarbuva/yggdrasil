#!/bin/sh
# Empaqueta el plugin en dist/<id>-<versión>.tar.gz y escribe su suma SHA-256,
# lista para el catálogo. Este ejemplo es Python, así que un paquete sirve para los
# tres sistemas; un plugin compilado haría uno por sistema.
set -eu
cd "$(dirname "$0")"
id=$(python3 -c 'import json; print(json.load(open("plugin.json"))["id"])')
version=$(python3 -c 'import json; print(json.load(open("plugin.json"))["version"])')
mkdir -p dist
file="dist/$id-$version.tar.gz"
tar -czf "$file" plugin.json main.py run.cmd README.md
if command -v sha256sum >/dev/null; then
    sha256sum "$file"
else
    shasum -a 256 "$file"
fi

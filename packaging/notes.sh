#!/usr/bin/env bash
# Escribe el apartado de una versión de CHANGELOG.md. Falla si no existe o está vacío.
set -euo pipefail
cd "$(dirname "$0")/.."
notes=$(awk -v title="## [$1]" '
    /^## / { found = index($0, title) == 1; next }
    found' CHANGELOG.md)
if [[ -z "${notes//[[:space:]]/}" ]]; then
    echo "Falta el apartado «## [$1]» en CHANGELOG.md." >&2
    exit 1
fi
printf '%s\n' "$notes"

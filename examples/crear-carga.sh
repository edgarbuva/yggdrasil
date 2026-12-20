#!/usr/bin/env bash
# Crea en boveda-pruebas/Carga 1 000 tareas y 50 proyectos para probar la memoria con muchas notas.
# Para quitarlos: rm -rf boveda-pruebas/Carga
set -euo pipefail
dir="$(cd "$(dirname "$0")" && pwd)/boveda-pruebas/Carga"
mkdir -p "$dir/T" "$dir/P"
estados=(pendiente "en curso" hecho)
for p in $(seq 1 50); do
    printf -- '---\nestado: %s\n---\nProyecto de carga %d.\n' "${estados[p % 3]}" "$p" > "$dir/P/P$p.md"
done
for t in $(seq 1 1000); do
    printf -- '---\nestado: %s\nproyecto: "[[P%d]]"\nfecha: 2026-12-%02d\n---\nTarea de carga %d.\n' \
        "${estados[t % 3]}" $(( t % 50 + 1 )) $(( t % 28 + 1 )) "$t" > "$dir/T/T$t.md"
done
echo "Creadas 1000 tareas y 50 proyectos en $dir"

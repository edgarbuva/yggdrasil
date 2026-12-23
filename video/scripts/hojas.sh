#!/bin/bash
# Hojas de contacto: hojas.sh [-v] [paso] [desde…]. Con -v, la versión vertical. Sin argumentos, todo el vídeo cada 8 fotogramas.
cd "$(dirname "$0")/.." && mkdir -p out/hojas
comp=Hoja; pre=h; [ "$1" = "-v" ] && { comp=HojaVertical; pre=v; shift; }
paso=${1:-8}; shift; ini=("$@"); [ ${#ini[@]} -eq 0 ] && ini=(0 160 320 480 640 800 960 1120 1280 1440 1600 1640)
npx remotion bundle src/index.ts --out-dir=out/paquete --log=error
printf '%s\n' "${ini[@]}" | xargs -P 3 -I{} npx remotion still out/paquete $comp out/hojas/$pre{}.png --props="{\"desde\":{},\"paso\":$paso}" --frame=0 --log=error

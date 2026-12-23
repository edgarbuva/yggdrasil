#!/bin/bash
# Hojas de contacto del vídeo de presentación: hojas-showcase.sh inicio:paso… (sin argumentos, una por escena). Quedan en out/stills.
cd "$(dirname "$0")/.." && mkdir -p out/stills
npx remotion bundle src/index.ts --out-dir=out/bundle --log=error || exit 1
[ $# -eq 0 ] && set -- 0:12 240:9 900:21 1320:18 1680:21 2100:11 2310:15 2610:12 2850:12 3090:14 3360:15 3660:15
printf '%s\n' "$@" | xargs -P 4 -I{} bash -c 'q={}; j=out/stills/${q%:*}.json; echo "{\"from\":${q%:*},\"step\":${q#*:}}" > $j; timeout 110 npx remotion still out/bundle ShowcaseSheet out/stills/s${q%:*}.png --props=$j --log=error'

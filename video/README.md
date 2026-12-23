# Vídeo de Drasil (30 s)

Remotion, 60 fps, en horizontal (1920 × 1080) y en vertical (1080 × 1920): las mismas escenas, recolocadas con `useAlto()`. Los textos y colores están en `src/config.ts`; los tiempos, en `src/tiempos.mjs`, que también usa el sonido.

```bash
npm install
npm run studio   # verlo y moverse por él
npm run sonido   # rehacer la música y los efectos (se hace solo antes de ver o renderizar)
npm run render   # horizontal: out/drasil-30s.mp4
npm run render:vertical   # vertical: out/drasil-30s-vertical.mp4
```

`bash scripts/hojas.sh` (`-v` para la vertical) deja en `out/hojas` un fotograma de cada 8 para revisar el movimiento.

## Vídeo de presentación (66,5 s)

En horizontal, con música propia. El guion está en [guion-showcase.md](guion-showcase.md) y el código en `src/showcase`: textos, colores y tiempos en `config.ts`, y un archivo por grupo de escenas (`features.tsx` es el bloque de funciones).

```bash
npm run musica:showcase   # public/showcase.wav
npm run render:showcase   # la música y out/drasil-showcase.mp4
```

`bash scripts/hojas-showcase.sh` deja en `out/stills` una hoja de contacto por escena (`900:5` da 20 fotogramas desde el 900, uno de cada 5). El grano del fondo, `public/grain.png`, sale de `node scripts/grain.mjs`.

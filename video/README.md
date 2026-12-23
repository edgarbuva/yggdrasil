# Vídeo de Drasil (20 s)

Remotion, 60 fps, en horizontal (1920 × 1080) y en vertical (1080 × 1920): las mismas escenas, recolocadas con `useAlto()`. Los textos, colores y tiempos están en `src/config.ts`.

```bash
npm install
npm run studio   # verlo y moverse por él
npm run sonido   # rehacer la música y los efectos (se hace solo antes de ver o renderizar)
npm run render   # horizontal: out/drasil-20s.mp4
npm run render:vertical   # vertical: out/drasil-20s-vertical.mp4
```

`bash scripts/hojas.sh` (`-v` para la vertical) deja en `out/hojas` un fotograma de cada 8 para revisar el movimiento.

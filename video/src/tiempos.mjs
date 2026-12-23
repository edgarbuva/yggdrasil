// Tiempos del vídeo, compartidos por la imagen y el sonido (60 fotogramas por segundo).
// Las animaciones están escritas en fotogramas «base»; cada tramo [desde, hasta, extra] reparte
// `extra` fotogramas más entre esos dos momentos, para poder leer sin frenar entradas ni salidas.
// Desde el choque (base 30 de `union`) hay un pulso cada 30 fotogramas: los cortes caen a compás.
/** @type {Record<string, {base: number, tramos: [number, number, number][]}>} */
export const ESCENA = {
  gancho: {base: 120, tramos: [[84, 86, 30]]},
  nube: {base: 120, tramos: [[42, 43, 18], [88, 90, 42]]},
  aMano: {base: 120, tramos: [[90, 92, 60]]},
  union: {base: 90, tramos: [[47, 48, 14], [77, 78, 16]]},
  bloques: {base: 120, tramos: [[66, 68, 30], [80, 98, 15], [103, 104, 45]]},
  bases: {base: 120, tramos: [[54, 55, 30], [60, 86, 14], [97, 98, 46]]},
  tableros: {base: 120, tramos: [[8, 88, 50], [104, 106, 40]]},
  ia: {base: 120, tramos: [[84, 87, 40], [104, 106, 50]]},
  deSerie: {base: 90, tramos: [[60, 62, 30]]},
  cierre: {base: 180, tramos: [[100, 110, 30]]},
};
/** @type {Record<string, [number, number]>} */
export const ESCENAS = {};
let fin = 0;
for (const [n, {base, tramos}] of Object.entries(ESCENA)) ESCENAS[n] = [fin, (fin += base + tramos.reduce((s, t) => s + t[2], 0))];
export const TOTAL = fin;

const recto = (tramos, r) => {
  let b = r;
  for (const [a, z, extra] of tramos) {
    if (b <= a) break;
    const largo = z - a + extra;
    b = b - a < largo ? a + ((b - a) * (z - a)) / largo : b - extra;
    if (b < z) break;
  }
  return b;
};
/** Del fotograma real de la escena al fotograma base, suavizado para que nada frene en seco. */
export const aBase = (n, r) => {
  let s = 0;
  for (let j = -6; j <= 6; j++) s += recto(ESCENA[n].tramos, r + j);
  return s / 13;
};
/** Al revés: de escena y fotograma base al fotograma del vídeo entero. */
export const aReal = (n, b) => {
  const [ini, f] = ESCENAS[n];
  let r = 0;
  while (r < f - ini && aBase(n, r) < b) r++;
  return ini + r;
};

// Textos, colores y tiempos en un solo sitio: una corrección es cambiar una línea.
export const FPS = 60;
export const ESCENAS = {
  gancho: [0, 120], nube: [120, 240], aMano: [240, 360], union: [360, 450], bloques: [450, 570],
  bases: [570, 690], tableros: [690, 810], ia: [810, 930], deSerie: [930, 1020], cierre: [1020, 1200],
} as const;
export const TOTAL = 1200;
export const C = {
  noche: '#161817', texto: '#e8ebe9', tinta: '#1d211f', suave: '#535b56', linea: '#dcdfdd', lado: '#f2f4f2',
  ambar: '#e5a33d', sobreAmbar: '#231703', ambarTexto: '#875000', bosque: '#2f5d4a', verde: '#1d7a55', brote: '#2fae83',
};
export const T = {
  gancho: 'Tus notas te hacen elegir.', izquierda: 'Cómodas', derecha: 'Tuyas',
  nube: 'Cómodas, pero en la nube de otro.', aviso: 'Sin conexión', avisoDetalle: 'No se puede abrir la nota',
  aMano: 'Tuyas, pero todo a mano.',
  union: '¿Y si no eliges?',
  bloques: 'Por bloques. En archivos tuyos.',
  bases: 'Organiza proyectos enteros.',
  tableros: 'Piensa en tableros.',
  ia: 'Una IA con permisos y marcha atrás.',
  deSerie: 'Y todo esto, sin instalar nada más.',
  bondades: ['Tus archivos, en tu disco', 'Proyectos, tableros y diario en un sitio', 'IA con permisos y marcha atrás', 'App nativa, rápida y ligera'],
  boton: 'Descárgala para Windows, macOS y Linux', enlace: 'github.com/edgarbuva/yggdrasil',
};
/** En vertical, dónde parte cada titular: la palabra que empieza la segunda línea. */
export const PARTE: Record<string, number> = {
  [T.gancho]: 2, [T.nube]: 2, [T.aMano]: 2, [T.bloques]: 2, [T.bases]: 1, [T.ia]: 4, [T.deSerie]: 3,
};

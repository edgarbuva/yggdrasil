// Vídeo de 66,5 s (guion-showcase.md): textos, colores y tiempos en un solo sitio.
export const S = {
  bg: '#080b0a', text: '#f3f6f4', sprout: '#2fae83', mint: '#8ff0cb', amber: '#e5a33d',
  // Tema claro de la app (src/theme.rs).
  canvas: '#ffffff', side: '#f2f4f2', ink: '#1d211f', muted: '#535b56', faint: '#646c67', line: 'rgba(29,33,31,.1)', lineStrong: 'rgba(29,33,31,.24)',
  onAmber: '#231703', amberSoft: 'rgba(229,163,61,.22)',
};
/** Comienzo y duración de cada escena, en fotogramas del vídeo entero. */
export const SCENES = {scattered: [0, 240], brand: [240, 180], sheet: [420, 480], kanban: [900, 420], board: [1320, 360], agent: [1680, 420], features: [2100, 1290], files: [3390, 300], closing: [3690, 300]} as const;
export const LENGTH = 3990;
/** Escena 3: fotogramas desde su comienzo, a 60 por segundo. */
export const SHEET = {
  opening: 6, whip: 88, strip: 98, cursor: 146, click: 190, open: 194, typing: 258, cover: 302, body: 308, check: 392, settle: 330, saved: 356, total: 480,
};
/** Bloque de funciones: comienzo de cada vista desde el de la escena. Caen en pulso (30 fotogramas). */
export const VIEWS = {blocks: 0, data: 210, links: 510, layout: 750, more: 990, ram: 1110, end: 1290};
export const COPY = {
  blocks: 'Por bloques o en Markdown puro', data: 'Tablas, gráficas, diagramas y LaTeX', links: 'Tus hojas y tu SQL, conectados', layout: 'Vista simple o avanzada', more: 'Y mucho más',
  // Medida de docs/pendiente.md, «RAM de la 1.9.0»: una rama abierta.
  ram: 32, ramNote: 'Con una rama de 54 hojas abierta. Drasil 1.9.0 en Windows, memoria privada.',
  scattered: '¿Dónde apuntaste lo del viaje?', meet: 'Te presentamos', pill: 'Hojas, proyectos y tableros, en tu disco',
  kanban: 'Tus hojas, en marcha', board: 'Piensa a lo grande', agent: 'Tu IA ayuda. Tú mandas.', files: 'Todo, en archivos tuyos',
  platforms: 'Para Windows, macOS y Linux', url: 'github.com/edgarbuva/yggdrasil',
  opening: 'Todo empieza con una hoja', saved: 'Y se guarda en tu disco',
  title: 'Viaje a Islandia', intro: 'Diez días por la carretera de circunvalación, sin prisa.', heading: 'Antes de salir',
  tasks: ['Reservar el coche con tracción total', 'Descargar los mapas sin conexión', 'Comprar gas para el hornillo', 'Avisar al banco'],
  sheets: [
    ['Ruta por el sur', 'De Vík a Höfn en tres días', '2 h'], ['Seguro de viaje', 'Comparar coberturas para la nieve', '5 h'],
    ['Reservar el coche', 'Recogida en Keflavík a las 9', 'ayer'], ['Billetes de avión', 'Salida el 4 de marzo', 'ayer'],
    ['Ideas', 'Regalos, lecturas y sitios', '3 d'], ['Huerto', 'Sembrar los tomates en febrero', '4 d'],
    ['Pan de centeno', 'Masa madre, 24 horas', '6 d'], ['Pendientes', 'Lo que queda de este mes', '8 d'],
  ] as [string, string, string][],
};

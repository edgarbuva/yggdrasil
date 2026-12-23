# Pendiente

Revisado el 2026-12-23, en la rama `1.9.0`. Lo hecho se cuenta en el [CHANGELOG](../CHANGELOG.md).

La 1.9.0 se hizo de noche y sin nadie delante. Todo pasa las pruebas automáticas, pero **no se ha abierto la app**: lo que pedía controlar el ordenador se saltó y está en «Probar por la mañana». Las decisiones que se tomaron sin preguntar están en «Decisiones de la 1.9.0», con las otras opciones, por si quieres cambiar alguna.

## Probar por la mañana

### Antes que nada

- [ ] **Entrar en Claude Code.** En este equipo su sesión ha caducado («OAuth session expired»). Abre una terminal, escribe `claude` y entra. Sin eso, «Preguntar a la rama» solo dirá que falta iniciar sesión.
- [ ] **RAM.** No se ha medido nada de la 1.9.0. Medir en release: reposo, una rama abierta, varias incrustaciones, una Base con portadas y «Hojas de todas las ramas».

### Funciones grandes

- [ ] **Grabar audio.** No se ha grabado nada de verdad. Ver el permiso del micrófono la primera vez (y qué pasa si se niega), el enlace en el cursor, el botón «Parar», que el `.m4a` se oiga y que al salir de la app a media grabación el archivo quede bien. En Windows y Linux el código compila por separado, pero no se ha ejecutado.
- [ ] **Preguntar a la rama.** Con la sesión iniciada: una pregunta, un resumen, quitar hojas de la lista, cerrar a media respuesta y guardar la respuesta. Se probó con un programa simulado, nunca con una respuesta real.
- [ ] **Subrayados de un PDF.** El lector acertó con un PDF creado y anotado con PDFKit, lo que usa Vista Previa. Falta el recorrido en la app y PDF de Acrobat, Zotero, Edge y alguno antiguo.
- [ ] **Importar** exportaciones reales de Notion, Bear, Evernote y Obsidian; el aviso de por dónde va y parar a medias. Se probó con archivos hechos para la prueba.
- [ ] **Ecuaciones en Word.** El archivo es XML válido y se abre con `textutil`, pero aquí no hay Word: comprobar que se ven bien, se editan y salen con su número.
- [ ] **Enlaces a archivos**: ⌘ + clic en un PDF, un audio y un `.command` (este solo debe enseñarse en su carpeta).

### Mejoras

- [ ] **Bases**: los paneles Columnas, Condiciones y Vistas; arrastrar y ordenar tarjetas; portadas; vista semanal; el «+» de una columna y de un día.
- [ ] **Tipos**: un campo obligatorio en rojo y «Renombrar un tipo».
- [ ] **Tableros**: arrastrar una hoja del explorador y dónde cae; el contenido de las tarjetas; ir a la par con Obsidian abierto; abrir desde el navegador en Linux.
- [ ] **Captura rápida**: grabar otro atajo. El código de Windows compila, sin ejecutar.
- [ ] **Hojas de todas las ramas**: la lista y el cambio de rama al abrir una.
- [ ] **PDF**: mirar uno con notas al pie largas.
- [ ] **Incrustaciones** con imágenes y tablas, y de la misma hoja.
- [ ] **Deshacer la última fusión**.
- [ ] **Teclado**: flechas en los menús de rama, propiedades, comentarios, bloque y tabla; F6 en las propiedades; Mayús+F10.

### De versiones anteriores

- [ ] Crear la rama de memoria, activar «Resumen de cada sesión» y ver una sesión real de Claude Code entrar y recuperarse.
- [ ] Arreglos y piezas sueltas de la 1.6.0 (paneles translúcidos, desplazamiento a la par, diario, plantillas, marcadores, modo foco, esquema) y su RAM, también en notas al pie y etiquetas.
- [ ] Diapositivas y bloqueo con contraseña.
- [ ] Referencias de bloque: copiar referencia, ⌘ + clic, vista previa, incrustar y editar el original.
- [ ] Bases: escribir en el YAML, editar una celda de una nota abierta sin guardar, «Nueva Base» y si una nota creada por fuera entra sola en la tabla.
- [ ] Teclado en el menú de varias notas y en el de división; órdenes de plantillas.
- [ ] Consultas vivas: insertar con «/», abrir una nota, notas que entran o salen, varias en una nota larga, y RAM.
- [ ] Tipos: crear, rellenar campos, nota de un tipo, Base del tipo, borrar, y RAM.
- [ ] Kanban entre columnas y meses del calendario.
- [ ] JSON Canvas: abrir un `.canvas` de Obsidian y abrir en Obsidian uno exportado.
- [ ] Tarjetas de tablero: añadir, abrir, invitado por red local.
- [ ] Captura rápida en Windows.
- [ ] Vista avanzada: menús de estado y de «Nueva» con el ratón, y la pista «N de N tareas».

## Decisiones de la 1.9.0

Lo elegido, qué más se podía hacer y por qué. Todo se puede cambiar.

### Versión

- **Rama y versión 1.9.0.** La 1.8.0 ya tenía su apartado en el CHANGELOG. Otra opción: meterlo en la 1.8.0, que sigue sin publicar.

### Fallos

- **`#persona` sola en su línea es una etiqueta**, y también `#a #b`. `#Título largo`, `##x` y `#2026` siguen siendo títulos, para no romper hojas escritas así. Otra opción: exigir siempre el espacio tras `#`, como Obsidian.
- **Las incrustaciones se exportan como cita**, con el nombre de la hoja en negrita y hasta tres niveles. Otras: texto sin marcar, o solo un enlace.
- **Deshacer una fusión** se pide desde la paleta y se guarda 90 días aparte del historial de la IA. Otras: un aviso con botón, que se pierde, o mezclarlo con el historial de la IA. La copia de la Papelera se queda.
- **F6 se detiene en las propiedades** y **Mayús+F10** abre el menú de donde esté el cursor. Otra opción: un atajo distinto por menú.

### Bases

- **Restar fechas da días.** Obsidian da milisegundos, que no dicen nada al leerlos: una fórmula suya con fechas puede dar otro número.
- Una cuenta entre tipos que no casan queda **vacía** en vez de dar error.
- Los resúmenes cuentan las filas visibles tras `limit`.
- **El orden de las tarjetas va en el `.base`** (`cardOrder`), no en una propiedad de cada hoja: así ordenar no cambia las hojas. A cambio, al renombrar una hoja por fuera su tarjeta va al final.
- Los botones cambian solo los filtros de la vista, no los de toda la Base. La semana usa una clave propia, `span: week`. Una lista YAML en una línea se reescribe entera al tocarla.
- El «+» crea la hoja sin abrirla, para poder crear varias seguidas.

### Tipos

- `texto obligatorio` (también `required` o `!`). **La app avisa y no bloquea; la IA sí falla** si crea una hoja sin él. Otra opción: impedir guardar.
- Renombrar un tipo pide cerrar sus pestañas, para no pisar lo que haya sin guardar.

### Tableros

- **Ir a la par con `.canvas` se activa a mano** en cada tablero. Otra opción: siempre, pero escribiría archivos que nadie pidió. Funciona mientras está abierto; si cambian los dos a la vez gana el más nuevo y el otro va a la papelera. Un tablero así no se abre con versiones anteriores a la 1.9.0.
- El contenido de las hojas se ve en tarjetas de 110 puntos de alto o más, no se guarda en el tablero y **no se manda a los invitados**.
- Las citas al crear una hoja desde la selección son de seis líneas como mucho.

### Captura y vista avanzada

- **Cualquier tecla con Ctrl, ⌘ o Win, o una de función.** Si otro programa ya usa el atajo, se queda el anterior. Otra opción: una lista cerrada.
- **«Hojas de todas las ramas» enseña solo ruta y fecha** de las demás, sin estados ni etiquetas. Leerlas todas gastaría mucha RAM.

### PDF

- **Notas al pie** en la página que las cita por primera vez, al 82 % de tamaño y hasta media página; lo que no cabe sigue en la siguiente. Otra opción: todas al final, como antes.

### Importar

- Todo entra en una **carpeta nueva «Importado de X»**. Otras: en la raíz, donde podría mezclarse, o en una rama nueva.
- Los enlaces entre notas pasan a `[[…]]` para que salgan en el mapa. Las tablas de Notion se vuelven Base y CSV.
- De Notion se pide «Markdown & CSV»; su exportación en HTML no se lee. El texto cifrado de Evernote y la papelera de Bear se cuentan en el informe y no se importan. Callouts, Dataview, Templater y `==resaltado==` se quedan como texto.
- Por MCP solo se aceptan exportaciones reconocidas, no una carpeta cualquiera, y no se deshace con `undo_change`: se borra la carpeta.

### Grabar audio

- **Lo que trae cada sistema, sin bibliotecas nuevas**: `.m4a` en macOS y `.wav` en Windows y Linux (unos 115 MB por hora). Un cierre brusco puede dejar ilegible el `.m4a`; el `.wav` no. Otras: `.wav` en todos, más seguro y diez veces más grande, o la biblioteca `cpal`.
- Una grabación a la vez, sin pausa y sin reproductor en la hoja: se oye con el del sistema.

### Preguntar a la rama

- **Con Claude Code**, porque es el único proveedor que la app ya conecta: no hay claves que guardar. Otras: una clave de API de Anthropic o de otro, o un modelo local.
- **La rama necesita el permiso «Leer»**, aunque quien pregunte seas tú. Otra opción: que baste con confirmar cada envío.
- Las hojas se eligen en el equipo por sus palabras: hasta 12 para una pregunta y un trozo de hasta 200 para un resumen, con 120 kB como tope. Si una hoja lo dice con otras palabras, no la encuentra. Otra opción: buscar por significado, que pide un modelo más en el equipo.
- Claude va sin herramientas, sin MCP y sin guardar la sesión. Las respuestas no pueden traer imágenes ni HTML, que podrían llamar a una dirección de fuera.
- Cada pregunta empieza de cero, sin conversación.

### Subrayados de un PDF

- **Una hoja por PDF**, con cada cita enlazada a su página y con nombre propio. Otra opción: una hoja por subrayado, que llena la rama.
- La hoja va junto al PDF, o en la raíz si está en `adjuntos`. Al repetirlo se añade solo lo nuevo, al final.
- **El enlace abre el PDF con el programa del sistema y dice la página**, porque no hay una forma común de abrir por una página. Otras: abrirlo en el navegador, que sí salta (menos Safari), o un visor propio.
- El lector es propio, unas mil quinientas líneas: no había ninguna biblioteca de lectura en el proyecto y añadir una pedía descargarla sin consultarte. Otra opción: `lopdf`. No lee PDF protegidos ni reconoce texto en páginas escaneadas.

### Ecuaciones

- **En Word van como ecuación solo si se puede decir todo**; con colores, cajas de color o rayas en una tabla va la imagen de siempre. Otra opción: aproximar, y que falte algo sin avisar.
- **En HTML se sigue viendo el dibujo** y el MathML va escondido para los lectores de pantalla. Otra opción: enseñar el MathML, que cada navegador pinta distinto.

## Límites conocidos

- [ ] La lista de comandos del resumen de sesión toma por acción algunas consultas, como `git ls-files` (`acts` en `src/mcp/sessions.rs`).
- [ ] «Conectar» busca Claude Code en las carpetas habituales. Si está en otra, no lo encuentra desde el Finder (`search_path` en `src/ask.rs`).

## Publicar

- [ ] La 1.8.0 y la 1.9.0 ([publicar.md](publicar.md)): la última etiqueta es `v1.7.2`.

## Funciones grandes sin empezar

- [ ] **Notas y carpetas cifradas**, fuera del índice y de la IA. El MCP no las lista ni las lee.

Fuera del alcance, porque necesitan servidor o cuenta: sincronización en la nube, coedición con cuentas y publicación web.

## Reglas para cada función

- Lo que se deja de usar se suelta: vistas y tareas caen con su dueño, las cachés tienen tope y se vacían en `trim::release`, y tras cerrar algo se llama a `trim_soon`. Solo se pinta lo que está en pantalla.
- Presupuesto de RAM: 25 MB en el selector, 35 MB con una rama abierta, 10 MB más por nota, y al cerrar volver al reposo (±5 MB). Se mide en release, esperando 3 s tras cerrar. En macOS la huella medida ya ronda los 42–44 MB en reposo.
- MCP: mismos permisos que la app, escribir se puede deshacer, nunca pisa, respeta las exclusiones, respuestas cortas y paginadas, y prueba en `src/mcp/tests.rs`.
- Además: `src/features.rs`, `CHANGELOG.md`, `docs/guia.md` y Configuración si tiene ajuste.

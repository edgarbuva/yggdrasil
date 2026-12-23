# Pendiente

Revisado el 2026-12-23, con la 1.9.0 publicada y la 1.9.1 sin publicar. Lo hecho se cuenta en el [CHANGELOG](../CHANGELOG.md).

La 1.9.0 se publicó tras recorrerla en la app en Windows, en release y con datos de prueba. Lo que salió sin probar está en «Falta probar»: casi todo necesita una cuenta, otro sistema u otro programa. Las decisiones que se tomaron sin preguntar están en «Decisiones de la 1.9.0», con las otras opciones, por si quieres cambiar alguna.

## Falta probar

- [ ] **Entrar en Claude Code.** En este equipo su sesión ha caducado. Abre una terminal, escribe `claude` y entra. Sin eso, «Preguntar a la rama» solo dice que falta iniciar sesión.
- [ ] **Preguntar a la rama** con la sesión iniciada: una pregunta, un resumen, cerrar a media respuesta y guardarla. En Windows están vistos la elección de hojas, la vista previa y el error sin sesión.
- [ ] **Grabar audio en macOS y Linux**: el permiso del micrófono (y qué pasa si se niega), que el `.m4a` se oiga y salir de la app a media grabación. En Windows graba un `.wav` correcto.
- [ ] **Oír audios en la hoja (1.9.1) en macOS y Linux**: la salida de sonido es distinta en cada sistema (`src/player.rs`). En Windows se oye, se pausa y se salta. Tampoco se ha probado con un `.m4a` grabado por la app en macOS.
- [ ] **Permiso del micrófono (1.9.1)**: el aviso con el micrófono bloqueado en Windows y en Linux.
- [ ] **Subrayados** de PDF de Acrobat, Zotero, Edge y alguno antiguo. Se probó con PDF hechos para la prueba.
- [ ] **Importar** exportaciones reales de Notion, Bear, Evernote y Obsidian, y parar a medias.
- [ ] **Ecuaciones en Word**: verlas y editarlas en Word. En LibreOffice se ven bien.
- [ ] **Tableros**: ir a la par con Obsidian abierto, abrir en Obsidian uno exportado, abrir desde el navegador en Linux y un invitado por red local.
- [ ] **Enlaces a archivos** en macOS y Linux. En Windows, un `.cmd` solo se enseña en su carpeta.
- [ ] **Buscar Claude Code con el PATH de la terminal** en macOS y Linux: tiene prueba automática, pero no se ha abierto la app ahí.
- [ ] **Bases y plantillas, lo que no se llegó a pulsar**: el «+» de una columna y de un día, los meses del calendario, editar una celda de una hoja abierta sin guardar, borrar un tipo y una plantilla, y los menús de varias hojas y de división.
- [ ] **Vista avanzada**: menús de estado y de «Nueva» con el ratón, el cambio de rama al abrir una hoja de otra, y los paneles translúcidos.

## Decisiones de la 1.9.1

- **El kanban de una hoja es una tabla con `<!-- kanban -->` encima.** En Obsidian, en GitHub y al exportar se lee como una tabla. Otra opción: un bloque de código propio, que fuera de Drasil no se entendería. Una columna con tarjetas no se quita de un clic.
- **La vista avanzada empieza por carpetas**, plegadas y con las hojas sueltas detrás; el botón de la lista vuelve a la fecha. Al buscar sale una lista seguida. Las Bases salen entre las hojas.
- **Drasil pide el micrófono con su propio aviso** la primera vez, porque Windows y Linux no preguntan a las apps de escritorio.
- **Eliminar una vista de una Base pide confirmación** y no toca las hojas. La última no se puede quitar.
- **El reproductor no lee Opus**: esos audios se abren con el del sistema. Suena uno a la vez y se para al cerrar la hoja.
- **Las capturas del manual son PNG de la app en claro**, unos 50 KB en total; solo se abren las del capítulo que se lee.

## RAM de la 1.9.0

Medida en Windows, en release, vista avanzada y una rama de 54 hojas: memoria privada, tres ciclos de abrir y cerrar, 4 s después de cerrar.

| Caso | Abierto | Tras cerrar |
| --- | --- | --- |
| Selector | 30 MB | |
| Una rama abierta | 32 MB | |
| Hoja con incrustaciones y fórmulas | 37–38 MB | 34–38 MB |
| Una Base | 34 MB | 34 MB |
| Hojas de todas las ramas (2 ramas) | 34 MB | 34 MB |

- [ ] El selector pasa en 5 MB del presupuesto (25 MB). Lo demás cumple, aunque al cerrar una hoja con fórmulas a veces tarda en bajar.
- [ ] Falta medir una Base con muchas portadas y muchas ramas grandes a la vez.

## Decisiones de la 1.9.0

Lo elegido, qué más se podía hacer y por qué. Todo se puede cambiar.

### Versión

- **Rama y versión 1.9.0.** La 1.8.0 ya tenía su apartado en el CHANGELOG y se publicó el 2026-12-23.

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

## Publicar

Nada pendiente: la última etiqueta es `v1.9.0`, publicada el 2026-12-23. Los pasos para la siguiente están en [publicar.md](publicar.md).

## Funciones grandes sin empezar

- [ ] **Notas y carpetas cifradas**, fuera del índice y de la IA. El MCP no las lista ni las lee.

Fuera del alcance, porque necesitan servidor o cuenta: sincronización en la nube, coedición con cuentas y publicación web.

## Reglas para cada función

- Lo que se deja de usar se suelta: vistas y tareas caen con su dueño, las cachés tienen tope y se vacían en `trim::release`, y tras cerrar algo se llama a `trim_soon`. Solo se pinta lo que está en pantalla.
- Presupuesto de RAM: 25 MB en el selector, 35 MB con una rama abierta, 10 MB más por nota, y al cerrar volver al reposo (±5 MB). Se mide en release, esperando 3 s tras cerrar. En macOS la huella medida ya ronda los 42–44 MB en reposo.
- MCP: mismos permisos que la app, escribir se puede deshacer, nunca pisa, respeta las exclusiones, respuestas cortas y paginadas, y prueba en `src/mcp/tests.rs`.
- Además: `src/features.rs`, `CHANGELOG.md`, `docs/guia.md` y Configuración si tiene ajuste.

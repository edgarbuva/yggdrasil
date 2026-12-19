# Continuar la 1.6.0

Rama `version-1.6.0`, creada desde `develop` (empezó como `version-1.5.1`). Este archivo dice qué está hecho, qué falta y en qué orden seguir. Se actualiza en cada commit de la rama.

La rama empezó con tres arreglos y suma el plan para cubrir lo que Yggdrasil tiene a medias o no tiene frente a otros editores de notas (Obsidian, Logseq, Capacities, Tana, Notion, Heptabase, Bear, Notesnook, Reflect…). Todo es **local**: nada necesita un servidor ni una cuenta. `Cargo.toml` ya dice 1.6.0 y el CHANGELOG tiene `## [1.6.0] - sin publicar`; al publicar, cambia «sin publicar» por la fecha. Las funciones nuevas llevan `since: "1.6.0"` en `src/features.rs`.

Recordatorio del proyecto: cada función que el usuario vea entra en `src/features.rs` y en `CHANGELOG.md`. Si tiene un ajuste, va también en Configuración (`src/settings.rs`). Cuando toque notas o bóvedas, el servidor MCP (`src/mcp/`) gana la herramienta equivalente. Ver [`CLAUDE.md`](../CLAUDE.md).

El trabajo va **de lo más fácil a lo más difícil de integrar**. Lo fácil sale antes y prepara piezas que lo difícil reutiliza: las plantillas sirven a las notas diarias y a los tipos, las etiquetas y propiedades sirven a Bases y a las consultas.

## Memoria y rendimiento: reglas para cada función

Hoy la app arranca con unos 16–25 MB, sube a unos 30 MB al abrir una bóveda y baja a 19–25 MB al calmarse. Cada función nueva tiene que respetar ese nivel: **lo que se deja de usar se suelta**. Una función no está terminada hasta cumplir estas reglas.

### Presupuesto

| Momento | Tope |
| --- | --- |
| Arranque, en el selector de bóvedas | 25 MB |
| Bóveda abierta, en reposo | 35 MB |
| Cada nota abierta más | 10 MB |
| Tras cerrar lo abierto y esperar unos segundos | Volver al nivel de bóveda en reposo (±5 MB) |

**Cómo medirlo:** compilación release, Administrador de tareas (columna Memoria) o el Monitor de actividad. Abrir la función, usarla, cerrarla, esperar 3 s y anotar las tres cifras en la tabla de estado de la función. Una función que no vuelve al nivel de partida tiene una fuga: no se da por terminada.

### Crear solo lo que se ve y destruir lo que se cierra

- Los paneles, vistas y diálogos se crean al abrirse y se destruyen al cerrarse: `Option<Entity<…>>` que pasa a `None`, nunca un panel oculto que sigue vivo.
- Las suscripciones de algo efímero se guardan en su dueño (`Subscription`) para que caigan con él. `.detach()` solo para lo que vive tanto como la ventana.
- Las tareas en segundo plano se guardan como `Task` en su dueño: al soltarlo se cancelan. Nada de trabajos huérfanos que siguen leyendo archivos de una nota cerrada.
- Los temporizadores y sondeos se pausan con la ventana en segundo plano y se paran al cerrar lo que los usa.

### Pintar solo lo que está en pantalla

- Listas y documentos largos: dibujar solo lo cercano a la vista, como ya hace el editor (`near` en `src/input/markdown.rs`). Para listas uniformes (etiquetas, marcadores, resultados), `uniform_list`.
- Nada caro dentro de `render`: lo que se calcula a partir del texto se guarda por huella (hash) y se reutiliza, como `sketch::cached` y `diagram::cached`.
- Escenas que no cambian mientras se leen (dibujos, diagramas, gráficos, miniaturas) se pintan una vez en una imagen con `drawing::still`. Nunca se teselan miles de trazos en cada cuadro.
- Las imágenes se cargan al tamaño en que se ven, no al original (`pictures.rs`), y solo las que están cerca de la vista.

### Cachés con tope y con salida

- Toda caché tiene un tope (número de entradas o bytes) y expulsa lo que lleva más tiempo sin usarse.
- Toda caché nueva se registra en `trim::release` (`src/trim.rs`) con su `forget`, para vaciarse al cerrar notas, al cambiar de bóveda y al pasar a otro programa.
- Las imágenes que salen de una caché se sueltan de la gráfica con `window.drop_image`. Si no, se quedan en el atlas de la GPU.
- Lo que se puede volver a leer del disco no se guarda en memoria «por si acaso».

### Datos grandes en disco, no en memoria

- Lo que abarca toda la bóveda (etiquetas, propiedades, menciones, enlaces sugeridos, consultas, Bases) se pregunta al índice SQLite de la memoria (`src/memory/`). No se lee la bóveda entera en cada apertura.
- Resultados paginados: se pide lo que cabe en pantalla y se pide más al desplazarse.
- El audio se graba directo a archivo, sin acumular el sonido en memoria. Los PDFs se leen por páginas.
- El texto compartido entre vistas se comparte (`SharedString`, `Arc<str>`, `Rc`), sin copiar notas enteras.

### Lo más caro, con cuidado

- Una vista web (visor web, PDF, tableros) cuesta decenas de MB. Se crea al abrir su pestaña y se destruye al cerrarla, nunca se queda oculta. Si hay varias pestañas así, solo la visible mantiene su vista web viva.
- El trabajo pesado (leer, indexar, rasterizar, cifrar) va al `background_executor` y devuelve solo el resultado.
- Tras cerrar algo, `trim_soon` (en `src/workspace/editing.rs`) devuelve al sistema la memoria libre. Cada función que cierre cosas lo llama.

## El servidor MCP en cada función

Hoy el MCP (`src/mcp/`) ofrece: `list_vaults`, `create_vault`, `list_notes`, `read_note`, `read_notes`, `search_notes`, `create_note`, `create_folder`, `edit_note`, `replace_note`, `move_note`, `delete_note`, `add_image`, `add_table`, `add_column`, `set_look`, `link_notes`, `related_notes`, `add_comment`, `list_comments`, `read_schema`, `edit_schema`, `create_canvas`, `read_canvas` y `undo_change`. Cada función de este plan dice en su línea **MCP** qué herramienta gana o cambia y cómo responde. Las que no tienen sentido para una IA lo dicen también, con el motivo.

Reglas para toda herramienta nueva:

- **Mismos permisos.** Las que leen respetan los permisos de lectura de la conexión. Las que escriben piden permiso de escritura y quedan en Configuración › Historial, deshacibles con `undo_change`.
- **Nunca pisan.** Crear algo que ya existe devuelve un error claro con la ruta, como hoy `create_note` y `create_canvas`.
- **Respetan las exclusiones de la memoria.** Lo excluido de Memorias, y en el futuro lo cifrado, no se lee ni aparece en resultados.
- **Respuestas cortas y paginadas.** Devuelven lo justo para decidir (rutas, títulos, recuentos) con `limit` y `cursor`. El texto entero solo con `read_note`. Así el servidor tampoco carga más memoria de la necesaria.
- **Formato abierto.** Lo que escriban queda en el Markdown o en un archivo legible a mano, igual que si lo hiciera la persona desde la app.
- **Pruebas.** Cada herramienta lleva su prueba en `src/mcp/tests.rs`, con casos de error y de rutas no ASCII.

## Estado

| Nivel | Qué | Estado |
| --- | --- | --- |
| 0 | Arreglos que abren la rama | Hecho, falta probar en la app |
| 1 | Muy fácil: piezas sueltas sobre lo que ya hay | Hecho, falta probar en la app y medir la RAM |
| 2 | Fácil: tocan el editor o la barra lateral | Hecho, sin probar en la app salvo las notas al pie |
| 3 | Medio: necesitan el índice o guardar estado nuevo | Hecho (8 de 8), probado en la app y con la RAM medida |
| 4 | Difícil: formatos, motores y vistas nuevas | En marcha: 3 de 11. Fórmulas hechas y probadas (Word editable, aparcado); referencias de bloque hechas, sin probar en la app; Bases (tabla) hechas, probadas y medidas; pendientes del 4 al 11 |
| 5 | Muy difícil: código por sistema o mucho producto | Pendiente |
| — | Fuera del alcance: necesitan nube o servidor | No se hace |

## Nivel 0: arreglos que abren la rama

- [x] Al dividir la ventana, los paneles ya no se ven blanquecinos con las ventanas translúcidas (`src/workspace/controls.rs`).
- [x] Markdown puro y vista previa se desplazan a la par (`Tab::sync_scroll` en `src/workspace/panes.rs`).
- [x] Liberar memoria al cerrar notas, la vista previa o una bóveda, y al pasar a otro programa (`src/trim.rs`).
- [ ] Probarlo en la app y medir la RAM según el presupuesto de arriba.

## Nivel 1: muy fácil

Órdenes y paneles pequeños que reutilizan lo que ya existe.

**Hecho** (sin probar aún en la app): `src/journal.rs` (diario, notas únicas y plantillas, compartido con el MCP), `src/bookmarks.rs` (marcadores en la carpeta de datos), `src/workspace/kit.rs` (órdenes, modo foco, esquema y marcadores en la interfaz) y `src/mcp/kit.rs` (herramientas). Atajos: Ctrl/⌘ + Mayús + D, M, O y B. Ajustes en Configuración › Escritura › Diario y plantillas. Notas de memoria: el esquema guarda los títulos de la última nota por su texto y solo se calcula con el panel abierto; los marcadores se leen una vez por bóveda; elegir nota al azar lee solo nombres, en segundo plano.

1. **Nota aleatoria.** Orden de la paleta que abre una nota cualquiera de la bóveda.
   - **MCP:** `random_note { vault, folder?, tag? }` devuelve la ruta y el título de una nota al azar, para que la IA proponga repasar algo olvidado. Solo lee.
2. **Nota única.** Crea una nota titulada con la marca de tiempo (`AAAAMMDDHHmm`) en la carpeta elegida en Configuración › Escritura.
   - **MCP:** `create_note` acepta `unique: true` sin `path`: la app pone el nombre con la marca de tiempo y la carpeta del ajuste, y devuelve la ruta creada. Útil para que la IA apunte ideas sueltas sin inventar títulos.
3. **Plantillas de nota.** Una carpeta de plantillas (ajuste en Escritura). «Nueva nota desde plantilla» en la paleta y en el menú de carpeta. Variables `{{fecha}}`, `{{hora}}` y `{{titulo}}`.
   - **MCP:** `list_templates { vault }` lista nombre y ruta de cada plantilla. `create_note` acepta `template: "Reunión"`: rellena las variables igual que la app y, si además se pasa `content`, lo añade al final. La IA crea notas con la estructura de la persona en lugar de inventar una.
4. **Notas diarias.** «Nota de hoy» con un atajo: abre o crea `Diario/AAAA-MM-DD.md` con la plantilla elegida. Carpeta y formato en Escritura.
   - **MCP:** `daily_note { vault, date?, append? }`. Sin `append`, devuelve la ruta y el texto de la nota de ese día (hoy si no se da fecha), creándola con su plantilla si falta. Con `append`, añade el texto al final (o bajo un título dado en `under`) y devuelve la ruta. Es la forma natural de que la IA lleve un diario de lo hablado.
5. **Modo foco.** Oculta la barra lateral y las pestañas y deja el renglón activo centrado, como una máquina de escribir. Se sale con Esc o con el mismo atajo.
   - **MCP:** no aplica. Es una forma de mirar la ventana, no un dato de la bóveda.
6. **Esquema de la nota.** Panel con los títulos de la nota abierta, sangrados por nivel. Al pulsar uno, la nota baja hasta él, y se marca el título que se está viendo. *Memoria:* se calcula de los bloques ya leídos, sin otra lectura.
   - **MCP:** `read_outline { vault, path }` devuelve los títulos con su nivel y línea. `read_note` acepta `section: "Título"` para leer solo esa sección. La IA navega notas largas sin pedir el texto entero, lo que ahorra contexto y memoria.
7. **Marcadores.** Guardar notas, títulos y búsquedas en un panel de la barra lateral, guardado en la carpeta de datos.
   - **MCP:** `list_bookmarks { vault }` para saber qué considera importante la persona, y `add_bookmark { vault, path, heading?, query? }` con permiso de escritura. No se borran marcadores desde la IA.

## Nivel 2: fácil

Tocan el analizador de Markdown, el editor o la barra lateral, sin motores nuevos.

**Hecho** (sin probar aún en la app): 1, notas al pie. `src/footnotes.rs` (funciones puras: marcas, definiciones, siguiente número, añadir, compartidas por editor, exportación y MCP), `Mark::Footnote` en `src/input/visual.rs` (se oculta `[^…]` y el número se ve volado y del color de acento en `rich`), salto con Ctrl/⌘ + clic y tarjeta al pasar el ratón (`footnote_at`, `footnote_jump` y `footnote_card` en `src/input/markdown.rs`), «Nota al pie» en el menú `/` (`src/input/chrome.rs`), notas numeradas en `src/export/doc.rs` (`Document::notes`) y en cada escritor (notas de Word en `word/footnotes.xml`, `<sup>` con ida y vuelta en HTML, número volado y lista al final en PDF), y `add_footnote` en `src/mcp/kit.rs`. *Memoria:* la tarjeta solo existe mientras el ratón está sobre un número y es una sola; el tramo se busca en el bloque bajo el puntero, sin leer la nota entera. En PDF las notas van al final del documento, no al pie de cada página: el compositor no reserva sitio al pie todavía. Falta medir la RAM.

**Hecho** (sin probar aún en la app): 2, etiquetas. `src/tags.rs` (reconocer, propiedad `tags`, cambiar, renombrar y árbol), las etiquetas de cada nota en `links::Graph` (`tag_tree`, `tagged`, `tags_of`), `Mark::Tag` como píldora que busca al pulsarla (evento `TagClick`, `#etiqueta` en la paleta), la sección «Etiquetas» de la barra lateral (`src/workspace/tagging.rs`), nodos de etiqueta en el mapa con su botón para ocultarlos, y en el MCP `list_tags`, `tag_note`, `rename_tag` y `search_notes` con `tag` (`src/mcp/tagging.rs`). El historial gana grupos (`Change::group`): `rename_tag` se deshace de una vez, y fusionar o dividir notas lo reutilizará. *Memoria:* el recuento sale del grafo de la bóveda, que ya está en memoria y solo relee las notas que cambian, no del índice SQLite de la memoria, que es opcional y puede estar apagado; el árbol se guarda por versión del grafo y no se rehace en cada cuadro. Falta medir la RAM.

**Hecho** (sin probar aún en la app): 7, bloqueo de la app. `src/lock.rs` (sin GPUI) guarda la huella PBKDF2-SHA256 con sal en `settings.json`, comprueba sin cortar antes de tiempo y lleva el archivo `desbloqueada` que la app toca cada 20 s mientras está abierta y desbloqueada; `mcp_allowed` lo mira antes de cada herramienta. `src/lockscreen.rs` es la pantalla (un `Global`): con la app bloqueada, `Workspace::render` solo devuelve eso, sin atajos. `src/secret.rs` es el campo que no enseña lo escrito. El ajuste está en Configuración › Bóvedas y rendimiento › Bloqueo. Configuración queda tapada mientras está bloqueada.

   **Apartado de contraseña, mejorado** (sin probar aún en la app): el campo (`src/secret.rs`) recorta lo escrito, tiene cursor que se mueve, ojo para verlo mientras se pulsa y aviso de Bloq Mayús; `lock::pause` hace esperar 5, 15, 30 o 60 s a partir del tercer fallo (la cuenta se pierde al reiniciar la app).

**Hecho** (sin probar aún en la app): 6, diapositivas. `src/slides.rs` trocea por `---` (sin propiedades ni código), `src/workspace/presenting.rs` es la capa a pantalla completa con sus teclas, y `input::render_static` (compartido con la vista previa de enlaces) dibuja cada diapositiva sin editor. *Memoria:* las diapositivas existen solo mientras se presenta; cada cuadro dibuja una. Sin imágenes ni tablas por ahora: salen como texto.

**Hecho** (sin probar aún en la app): 5, fusionar y dividir notas. El texto, en `src/reshape.rs` (`merged`, `cut`, `body`); los enlaces, en `links::Relocate` (`merge` y `extract`, con `rewrite` desde la nota de origen hacia la de destino). En la app, `src/workspace/reshaping.rs` con dos órdenes de la paleta y su modo de elegir (`Pick`); las notas abiertas se cambian en su editor y las cerradas en el disco sin pisar lo de otros. En el MCP, `merge_notes` y `extract_note` (`src/mcp/reshape.rs`), en un grupo del historial. *Pendiente:* en la app, deshacer una fusión es a mano (la nota absorbida está en la papelera).

**Hecho** (sin probar aún en la app): 4, vista previa de enlaces. `src/peek.rs` saca el principio de la nota (sin propiedades, desde el título pedido, con tope de líneas y caracteres, y un bloque de código cortado se cierra). En el editor, `wiki_at`, `hover_link`, `load_peek` y `peek_card` en `markdown.rs`: tras 450 ms, o con ⌘/Ctrl si así lo pide el ajuste `link_peek_with_key` (Configuración › Escritura), se leen como mucho 64 KB de la nota en segundo plano. *Memoria:* hay una sola tarjeta; al irse el puntero o al hacer clic se suelta con su lectura pendiente. Al salir el ratón del editor sin moverse por él, la tarjeta sigue hasta el siguiente movimiento.

**Hecho** (sin probar aún en la app): 3, plegar listas y entrar en una viñeta. La lógica está en `src/input/fold.rs` (rama de una viñeta, qué se oculta, ruta), el dibujo en `markdown.rs` (`fold_toggle`, `zoom_trail`; lo oculto se salta al pintar como las propiedades) y lo plegado se guarda en `src/folds.rs`, en `settings.json`, por bóveda y nota, con tope. Una viñeta plegada se reconoce por su primera línea; al entrar, por dónde empieza. En el MCP, `read_note` con `item`. *Memoria:* lo oculto se calcula una vez por texto y plegado, no en cada cuadro; lo plegado de viñetas que ya no existen se olvida al plegar otra.

1. **Notas al pie.** Entender `[^1]` y `[^1]: texto`: número volado, texto al pasar el cursor, salto a la definición y vuelta. Insertar con `/`. Exportar a PDF, Word y HTML con notas al pie reales.
   - **MCP:** `add_footnote { vault, path, after, text }` busca el texto `after` en la nota, pone la marca con el siguiente número libre y escribe la definición al final. Evita que la IA numere mal o duplique marcas. `read_note` ya las devuelve tal cual, en Markdown.
2. **Etiquetas `#tag`.** Reconocer `#etiqueta` y `#grupo/sub` (no en código ni en enlaces) y la propiedad `tags`. Píldoras en el editor; al pulsarlas, buscar. Vista de etiquetas en árbol con recuento, y etiquetas como nodos en el Mapa de notas, con un filtro para ocultarlas. *Memoria:* el recuento sale del índice, no de releer notas.
   - **MCP:** `list_tags { vault, prefix? }` devuelve cada etiqueta con su recuento, en árbol. `search_notes` acepta `tag` (con subetiquetas incluidas). `tag_note { vault, path, add?, remove? }` cambia la propiedad `tags` sin tocar el texto. `rename_tag { vault, from, to }` renombra en toda la bóveda (texto y propiedades) y se deshace de una vez con `undo_change`.
3. **Plegar listas y zoom.** Plegar las sub-viñetas de un elemento con un triángulo al lado, y «entrar» en un elemento para trabajar solo con su rama, con una ruta para volver. El plegado se recuerda por nota en la carpeta de datos, no en el archivo.
   - **MCP:** no aplica al plegado, que es de la vista. Lo útil para la IA es leer una rama: `read_note` acepta `item: "texto de la viñeta"` y devuelve esa viñeta con sus hijas.
4. **Vista previa al pasar el cursor.** Sobre un `[[enlace]]` (con Ctrl/⌘ o tras una pausa, según un ajuste), una tarjeta flotante con el principio de la nota ya renderizado; con `#Título`, desde ese título. Es una capa flotante: tapa el ratón de lo que hay debajo. *Memoria:* la tarjeta se destruye al irse el cursor y solo hay una a la vez.
   - **MCP:** no aplica: es interfaz. Para la IA, lo equivalente es `read_note` con `section` (nivel 1).
5. **Fusionar y dividir notas.** «Fusionar con…» añade una nota al final de otra y corrige los enlaces que llevaban a la absorbida. «Extraer a una nota nueva» convierte la selección en una nota y deja un enlace en su lugar.
   - **MCP:** `merge_notes { vault, from, into }` y `extract_note { vault, path, text | section, to }`. Las dos corrigen los enlaces igual que la app, devuelven las notas tocadas y se deshacen de una vez. Así la IA puede reorganizar una bóveda de memoria sin dejar enlaces rotos.
6. **Diapositivas.** Presentar una nota a pantalla completa, una diapositiva por cada `---`, y avanzar con las flechas.
   - **MCP:** sin herramienta nueva: la IA prepara una presentación escribiendo una nota con `---` entre diapositivas. La guía del MCP lo explica en su descripción de `create_note`.
7. **Bloqueo de la app.** Pedir una contraseña al abrir o tras un rato sin usarla (ajuste en Configuración). La contraseña no se guarda: solo su huella, con un derivador lento.
   - **MCP:** sin herramienta. Mientras la app está bloqueada, el servidor MCP rechaza toda petición con un error que lo explica, para que el bloqueo no se salte desde fuera.

## Nivel 3: medio

Necesitan el índice de la memoria, guardar estado nuevo o reutilizar piezas complejas.

1. **Propiedades.** Editor clave-valor bajo la cabecera de la nota, con tipos (texto, número, fecha, casilla, lista, enlace). Se guardan en el frontmatter YAML y lo que no se entienda se conserva tal cual. Vista de propiedades de la bóveda: claves, cuántas notas y tipo, y renombrar una clave en todas.
   - **MCP:** `read_note` devuelve las propiedades aparte, ya interpretadas. `set_property { vault, path, key, value | null }` cambia o quita una propiedad, validando el tipo, sin reescribir el resto del frontmatter. `list_properties { vault }` lista claves, tipo y recuento. `search_notes` acepta filtros por propiedad (`status = hecho`, `fecha >= 2026-01-01`).

   **Hecho** (visto en la app; falta probar a editar una propiedad): `src/properties.rs` (sin GPUI) lee, escribe, valida y filtra; solo reescribe las líneas de la clave que cambia. La cabecera pinta las filas (`src/workspace/props_view.rs`); el tipo se deduce de lo escrito y se cambia pulsando el nombre. «Propiedades de la bóveda» es un modo de la paleta (`Pick::Properties` y `Pick::RenameProperty`) que lee los principios fuera de la interfaz (16 KB por nota como mucho). MCP: `read_note` con `properties`, `set_property`, `list_properties`, `rename_property` (en grupo) y `where` en `search_notes`. Las propiedades de la bóveda salen del índice de la memoria (`links::Note::props`, `Graph::properties` y `Graph::with_property`, que se rellenan al recorrer la bóveda y al guardar una nota); el disco solo se lee si el índice aún no está.
2. **Menciones sin enlazar.** Bajo «Enlazada desde», las notas que escriben el nombre de esta sin `[[ ]]`, con un botón «Enlazar» en cada una. Consultando el índice.
   - **MCP:** `unlinked_mentions { vault, path, limit? }` devuelve nota, línea y fragmento de cada mención. `link_notes` ya existe para convertir una en enlace. Juntas permiten que la IA teja la red de la memoria.

   **Hecho** (probado en la app): `src/mentions.rs` busca el nombre y los `aliases` como palabras enteras, plegando mayúsculas y tildes, fuera del principio, el código, los enlaces y las URL. En la app no se usa el índice: la búsqueda solo arranca al pulsar «Buscar menciones sin enlazar», va en segundo plano, lee las notas de una en una sin guardarlas y se queda en 30 notas; el resultado vive en la pestaña y se suelta al cambiar de nota. `link_notes` añade un apartado «Relacionado», así que hay una herramienta nueva, `link_mention`, que convierte la mención en su sitio.
3. **Enlaces sugeridos.** «Notas parecidas» al final de la nota, calculado con el índice local de la memoria, sin enviar nada fuera.
   - **MCP:** `related_notes` ya existe. Se amplía con `unlinked_only: true` para devolver solo las parecidas que aún no están enlazadas, y con el motivo (palabras o etiquetas en común).

   **Hecho** (probado en la app): `src/similar.rs` hace TF-IDF sobre las 40 palabras más frecuentes de cada nota (plegadas, sin palabras vacías ni código) más 0,15 por etiqueta en común; de cada nota solo guarda esas palabras mientras dura el cálculo. Como las menciones, «Ver notas parecidas» lo calcula solo al pedirlo, en segundo plano, y se suelta al cambiar de nota. No usa el índice de la memoria: el índice guarda fragmentos para buscar, no vectores de palabras por nota, y añadirlos ahí sería trabajo del nivel 4 si las bóvedas grandes lo piden.
4. **Diario continuo.** Una vista que encadena los días del diario para desplazarse por ellos. *Memoria:* cada día se carga al acercarse a la vista y se suelta al alejarse.
   - **MCP:** `read_journal { vault, from, to }` devuelve los días de ese tramo, paginados. Sirve para «¿qué hice esta semana?» sin abrir nota por nota.

   **Hecho** (probado en la app): `journal::days` encuentra los días leyendo cada ruta de la carpeta del diario con el formato de los ajustes. La pestaña (`src/workspace/journal_view.rs`, campo `journal` de `Tab`) usa la lista virtual de GPUI: solo pinta los días visibles, lee cada uno al acercarse (128 KB como mucho) y guarda 16 a la vez, soltando el más antiguo. Al guardar una nota (`learn`), el diario la vuelve a pintar. Atajo ⌘⇧J. MCP: `read_journal` con `from`, `to`, `limit` (7 por omisión) y `cursor`.
5. **Espacios de trabajo.** Guardar la disposición de paneles y pestañas con un nombre y cambiar entre ellos desde la paleta. Al cambiar, lo que no está en el espacio nuevo se cierra y se suelta.
   - **MCP:** no aplica: es estado de la ventana.

   **Hecho** (probado en la app): `src/spaces.rs` guarda la forma (`Shape`: paneles con rutas o `:mapa` y `:diario`, y divisiones) en `settings.json`, clave `spaces`, por bóveda, 20 como mucho. `src/workspace/spacing.rs` la captura y la reconstruye. Cambiar es una navegación (`Navigation::Space`) para pasar por el mismo guardado previo que cambiar de bóveda; luego `self.panes` se reemplaza entero, así que todo lo anterior se suelta, y se llama a `trim_soon`.
6. **Visor web integrado.** Abrir los enlaces externos en una pestaña con la vista web de los tableros (`src/workspace/embedded.rs`), con un ajuste para seguir usando el navegador. En Linux, navegador externo como los tableros. *Memoria:* la vista web se destruye al cerrar la pestaña.
   - **MCP:** no aplica. La IA tiene sus propias herramientas web.

   **Hecho** (probado en la app): `src/workspace/web.rs` (pestaña, barra y ajuste `web_in_app`) sobre la vista de `src/workspace/embedded.rs` (`Content::{Canvas, Web}`), con su propia carpeta de caché. Solo navega a http(s); una ventana emergente abre otra pestaña solo tras un clic reciente. *Memoria:* la pestaña que no se ve suelta su vista web y la recarga al volver. Las vistas nativas se esconden bajo menús, Configuración, diapositivas y la pantalla de bloqueo. Los espacios de trabajo no guardan estas pestañas.
7. **Temas.** Archivos de tema (colores de `Theme`, radios y tipografía, en JSON) en la carpeta de datos, elegibles en Apariencia. GPUI no usa CSS: los temas cambian valores, no reglas libres. Los plugins pueden traer temas.
   - **MCP:** no aplica a las notas. Si se pide, una herramienta para crear un archivo de tema podría llegar después; no entra en esta rama.

   **Hecho** (probado en la app): `src/themes.rs` lee los archivos de `temas/` y de `themes/` de los plugins activos; `Theme` gana `radius` y `font`, y los redondeos de la interfaz pasan por `t.round(…)`. Ajuste `theme_file`. *Memoria:* los tonos de cada tema distinto que se elige quedan en memoria hasta cerrar la app (unos 11 KB por tema).
8. **Instantáneas locales.** Copia de cada nota al editarla, como mucho cada pocos minutos, en la carpeta de datos, con límite de días y de espacio en Configuración › Historial. «Historial de la nota» con la diferencia y un botón para restaurar. Reutilizar `src/history.rs`.
   - **MCP:** `list_snapshots { vault, path }` devuelve fecha y tamaño de cada copia. `read_snapshot { vault, path, at }` devuelve una versión antigua o su diferencia con la actual. Restaurar queda en la app: la IA puede proponerlo, no hacerlo, para que nunca deshaga trabajo sin que la persona lo vea.

   **Hecho** (probado en la app): `src/snapshots.rs` (sin GPUI) guarda en `instantaneas/<huella de la ruta>/<milisegundos>.md`; `outside::save` copia lo que había antes de escribir, así que cuenta también lo que cambian la IA y los plugins. No reutiliza `src/history.rs`: ese registro es de cambios de la IA, por operación. Ajustes `snapshot_days` y `snapshot_megabytes`; se poda al guardar una copia, al cambiar el ajuste y al arrancar. Renombrar y mover llevan las copias detrás. El panel (`src/workspace/timeline.rs`) usa `merge::diff`, lee una copia cada vez y la suelta al cerrarse. MCP en `src/mcp/snapshots.rs`.

**RAM medida (2026-12-18, versión de lanzamiento, memoria privada comprometida, bóveda de prueba con 60 días de diario y 40 notas con propiedades):** bóveda en reposo, 30,2 MB. Diario continuo abierto y recorrido, 33,3 MB; cerrado, 33,4 MB. Menciones (30) y notas parecidas, 34,0 MB; nota cerrada, 33,9 MB. Visor web: la app no pasa de 34,9 MB y WebView2 suma unos 107 MB en 6 procesos que desaparecen al cerrar la pestaña y también al cambiar a otra (se recarga al volver). Propiedades de la bóveda, 35,6 MB; historial de la nota con su diferencia, 35,3 MB. Espacios: con tres pestañas (nota, diario y «Muchas fórmulas»), 46,3 MB; al cambiar a un espacio de una pestaña, 43,7 MB, y el segundo ciclo da lo mismo (46,4 → 43,8 MB); lo que queda es el punto alto de la nota con fórmulas ya medido en el nivel 4. Tema propio aplicado y cambiado tres veces, 40,2 MB. Tres ciclos de visor web y diario terminan en 40,3 MB, y todo cerrado en 40,2 MB: ninguna función crece de un ciclo a otro.

## Nivel 4: difícil

Formatos, motores y vistas nuevas que se apoyan en los niveles anteriores.

**Estado (2026-12-18):** el punto 1 (fórmulas) está hecho, probado en la app y con la RAM medida. El punto 2 (referencias de bloque) está hecho, sin probar en la app ni medir la RAM. El punto 3 (Bases: tabla) está hecho, probado en la app y con la RAM medida. **Del 4 al 11 quedan pendientes para después de la 1.6.0**, sin empezar (el 4 tiene un diseño propuesto, ver «Para retomar»), y se siguen en el orden de la lista: relaciones, consultas vivas, tipos, Bases (kanban, tarjetas y calendario), JSON Canvas, tableros con notas/PDFs/webs, de tablero a nota y captura rápida.

1. **Fórmulas matemáticas (LaTeX).** Ver la sección [Fórmulas matemáticas](#fórmulas-matemáticas-latex) más abajo: es la pieza más delicada del nivel y tiene su propio apartado.
   - **MCP:** `check_formula`, con la respuesta descrita en esa sección.

   **Hecho** (probado en la app y con la RAM medida, 2026-12-18): motor elegido y fórmulas de bloque, en línea y al exportar. `src/math.rs` (sin GPUI) busca las fórmulas y las compone a SVG; `src/formula.rs` las pinta y guarda las imágenes, y `trim::release` las suelta junto con la fuente leída. Los párrafos `$$…$$` y los bloques ```` ```math ```` se ven compuestos (`Block::math` en `src/input/markdown.rs`), con «/» › «Fórmula» y `check_formula` en el MCP. Las fórmulas en línea `$…$` también: GPUI no mete imágenes en un texto con estilo, así que `veil_formulas` cambia cada una por espacios duros de su ancho (`Preview::splice`, que apunta todos al `$` que abre) y `paint_formulas` la pinta encima, sentada en la línea base del renglón; el ancho del espacio duro se mide al pintar (`Body::space`). Con el cursor dentro se ve el LaTeX. Exportar también: `export::doc` compone cada fórmula una vez (`Block::Math`, `Style::math`, con la tinta `INK` que cada formato cambia por la suya); el PDF la dibuja en trazos con `krilla` y separa los renglones que no le caben, como TeX; el HTML la pone como SVG en `em` con `currentColor` y su LaTeX en `aria-label`; Word, como PNG a 300 ppp bajado con `w:position` (LibreOffice no baja las imágenes; en Word no se ha comprobado). `export::write` suelta la fuente al acabar, porque el hilo de fondo sigue vivo. Macros y numeración (`src/math/notation.rs`, `Notation`): `\newcommand`, `\renewcommand`, `\providecommand`, `\def` y `\DeclareMathOperator` en cualquier fórmula valen para toda la nota, y `.yggdrasil/macros.tex` para la bóveda; se expanden sobre el texto antes de componer, con un tope de vueltas para las que se llaman a sí mismas. Las ecuaciones de `equation`, `align`, `gather` y `multline` se cuentan a lo largo de la nota (el motor numera cada fórmula desde 1: `apply` le pasa el primer número con una marca que solo entiende `compose`), y `\eqref`/`\ref` se cambian por el número ya escrito, así que valen hacia atrás y hacia delante. El editor guarda la `Notation` en `Body` por dirección y largo del texto y fecha de `macros.tex`; la exportación la calcula una vez (`doc::parse_with`). `\pmod` y `\bmod`, que el motor no tiene, son macros de serie; `\DeclareMathOperator*` deja los límites al lado porque el motor no tiene `\operatorname*` ni `\mathop`; en `align` se pone `\;` antes de una relación al principio de celda, porque el motor descarta el `{}` de `amsmath`. «/» › «Fórmula en línea» y el botón Σ de la barra envuelven en `$…$`. `search_notes` con `formulas` y `check_formula` con `vault`. La vista previa del Markdown puro ya las componía (es un editor con formato). La batería tiene 120 fórmulas y todas se componen; la comparación por píxeles con LaTeX real no se hace porque no hay LaTeX instalado. Probado en la app (2026-12-18): macros de la nota y de la bóveda, números (1) (2) (3), citas y «(??)», botón Σ y vista previa. **Aparcado por la persona:** ecuaciones editables en Word (OMML) y, con ello, MathML en HTML: los dos necesitan traducir el árbol de LaTeX, y el HTML ya va sin internet y se lee en voz alta. El número va pegado a la derecha de la ecuación, no en el margen, porque el motor no conoce el ancho del renglón.

   **RAM medida (2026-12-18, versión de lanzamiento, memoria privada comprometida):** selector 29,7 MB (20,4 MB de conjunto de trabajo privado, el que enseña el Administrador de tareas); nota de 40 párrafos sin fórmulas abierta, 34,8 MB; nota con 40 fórmulas de bloque, 42,8 MB (+8 MB, dentro de los 10 MB por nota); al cerrarla, 40,1 MB frente a 36,0 MB con todo cerrado tras una nota sin fórmulas (+4 MB, dentro de ±5 MB). Tres ciclos de abrir, recorrer y cerrar la nota con fórmulas se quedan en 40,1 MB: no crece, es el punto alto del montón. El ejecutable pasa de 35,7 a 38,8 MB (+3,1 MB, con la fuente).
2. **Referencias e incrustaciones de bloque.** Un identificador `^id` al final de un párrafo o viñeta. `[[Nota#^id]]` enlaza a ese bloque y `![[Nota#^id]]` lo incrusta, de solo lectura, con un botón para ir al original. Los identificadores se crean al copiar la referencia de un bloque. Al editar el original, la incrustación se actualiza.
   - **MCP:** `block_ref { vault, path, text }` busca el bloque que contiene `text`, le pone un `^id` si no tiene y devuelve la referencia lista (`[[Nota#^id]]`). `read_note` acepta `block: "^id"`. La IA cita ideas concretas de su memoria en lugar de notas enteras.

   **Hecho** (sin probar en la app ni medir la RAM, 2026-12-18): `src/blocks.rs` (sin GPUI) encuentra los bloques con nombre: párrafos y viñetas (una viñeta abarca sus hijas, que son bloques a su vez), fuera de las propiedades y del código; el `^id` va al final de la última línea propia, tras un espacio, con letras ASCII, cifras y guiones, como Obsidian. `ensure` pone un nombre nuevo de 6 caracteres que no se repite en la nota, y `excerpt` devuelve el bloque sin su nombre. Una prueba combina 14 marcas (tabulaciones, `\r\n`, `ñ`, vallas, viñetas…) en 38 416 textos y comprueba que nada falla y que cada nombre puesto se vuelve a encontrar. En el editor: `go_to_heading` acepta `^id` y resalta el bloque, así que ⌘ + clic en `[[Nota#^id]]` lleva a él; la vista previa al pasar el ratón enseña solo el bloque (`peek::excerpt`); «Copiar referencia» en el menú ⠿ y «Copiar referencia del bloque» en la paleta (`copy_block_ref` en `src/input/embeds.rs`) ponen el nombre y copian el enlace, y en un título copian `[[Nota#Título]]`. Un párrafo que es solo `![[Nota#^id]]`, `![[Nota#Título]]` o `![[Nota]]` (no de imágenes ni de otros archivos) es `Block::embed` y se ve como tarjeta de solo lectura (`embed_view`), con «Ir al original»; al pulsarla se edita el `![[…]]`. Al guardar una nota, `Workspace::learn` pasa su texto a los editores abiertos (`embed_changed`) y las tarjetas que salen de ella se rehacen sin leer el disco. MCP: `block_ref` (permiso de añadir, deshacible) y `read_note` con `block`. *Memoria:* como mucho 16 incrustaciones guardadas por nota, solo las pintadas en el último cuadro (`Embeds::sweep`), cada lectura en segundo plano con tope de 256 KB, y todo se suelta al dejar de verse la nota (`rest`). *Pendiente:* las incrustaciones no salen al exportar (queda el `![[…]]` como texto), no se incrusta un bloque de la misma nota (`![[#^id]]`) y la tarjeta pinta el texto como la vista previa, sin imágenes ni tablas.
3. **Bases: tabla.** Un archivo `.base` describe una vista: carpeta o etiqueta de origen, columnas (propiedades), filtros y orden. Tabla editable: cambiar una celda cambia la propiedad de esa nota. Formato abierto y documentado. *Memoria:* filas paginadas desde el índice.
   - **MCP:** `query_base { vault, path | definition, limit?, cursor? }` ejecuta una Base guardada o una definición al vuelo y devuelve filas (ruta y columnas). `create_base { vault, path, definition }` crea el archivo `.base`, sin pisar. Cambiar una celda es `set_property` sobre esa nota.

   **Hecho** (probado en la app y con la RAM medida, 2026-12-18; diseño en [specs/2026-12-18-bases-tabla-design.md](superpowers/specs/2026-12-18-bases-tabla-design.md), formato en [bases.md](bases.md)): el formato es un subconjunto del de las Bases de Obsidian, leído con `saphyr` 0.4 (`src/bases.rs`, sin GPUI): `filters` (and/or/not o una expresión), `properties.*.displayName` y vistas `table` con `filters`, `order`, `sort` y `limit`; lo demás (`formulas`, `summaries`, `groupBy`, claves desconocidas, otros tipos de vista) se conserva y sale como aviso. Las expresiones (`src/bases/expr.rs`) son un analizador propio: propiedades, `file.*`, comparaciones, `! && ||`, `date()`, `today()`, `now()`, `file.inFolder/hasTag/hasLink/hasProperty`, `.contains()` e `.isEmpty()`; la aritmética y lo demás dan un error con su posición, nunca una tabla a medias (prueba combinatoria de 24 piezas, 331 776 textos). La consulta (`src/bases/query.rs`) recorre solo la carpeta de un `file.inFolder` del nivel `and` de arriba, lee las propiedades de los primeros 16 KB (el texto entero, hasta 256 KB, solo si se pregunta por etiquetas o enlaces) y guarda de cada nota la ruta y el texto de sus celdas. Al ordenar, los vacíos van al final en los dos sentidos. En la app, un `.base` sale en el explorador (icono de tabla) y en la paleta, y se abre como tabla con «Tabla / YAML» arriba (`src/workspace/bases_view.rs`); la consulta va en segundo plano, se repite 300 ms después de cambiar el YAML o de guardar una nota (`learn`), y las filas se pintan con `uniform_list`. Pulsar el nombre abre la nota, pulsar un título ordena (solo en la sesión) y pulsar una celda la edita: Intro guarda con el tipo de la columna (`properties::read`), Escape cancela, vacío quita la propiedad, una casilla cambia con un clic; se escribe en el editor si la nota está abierta y si no en el disco (`set_note_property`, con `note_text` y `put_text`). «Nueva Base» en la paleta y en el menú de carpeta crea `Sin título.base` con una tabla de esa carpeta. MCP: `query_base` (por páginas, con `next_cursor`) y `create_base` (YAML u objeto JSON, sin pisar, deshacible). *Probado en la app:* tabla, vistas, orden, YAML y vuelta, abrir una fila, casilla y número en una nota cerrada (se escriben en el disco), un número con letras enseña el error y no escribe, una nota abierta cambiada fuera rehace la tabla; en la prueba salió y se corrigió que el tipo de columna se deducía del texto pintado («sí»/«no»). *RAM medida (huella física de macOS, versión de lanzamiento, bóveda de 40 notas con propiedades):* bóveda en reposo, 44,2 MB; Base de 40 notas abierta, 42,7 MB; ordenada tres veces y con una celda editada, 42,9 MB; tabla soltada (YAML) 5 s después, 42,7 MB; un segundo ciclo, 42,7 → 42,8 MB. Con 1 000 notas: en reposo 44,7 MB; tabla abierta, 43,8 MB; ordenada tres veces, 43,6 MB; con una celda editada, 44,2 MB; soltada, 44,4 MB (pico 51,0 MB). La tabla cuesta menos de 1 MB y no crece de un ciclo a otro. Tras la revisión final: guardar una nota solo repite la consulta si está en la carpeta que la Base recorre, y si ya hay una en marcha se repite una vez al acabar, sin amontonarlas; una carpeta con «..» en `file.inFolder` es un error («fuera de la bóveda»); `date()` de una propiedad que falta o no se lee no cumple, en vez de romper la tabla; `x == null` vale para lo que falta; más de 64 niveles de paréntesis o «!» son un error, no un cierre de la app. El ejecutable pasa de 37 210 672 a 37 832 000 bytes (+0,6 MB con `saphyr`). *Pendiente:* sin probar en la app escribir en el YAML (GPUI no acepta teclear en segundo plano), editar una celda de una nota abierta con cambios sin guardar y «Nueva Base»; la RAM se midió soltando la tabla con «YAML» y no cerrando la pestaña (el botón de cerrar solo sale al pasar el ratón); sin fórmulas, agrupación ni resúmenes; no se puede añadir columnas ni filtros con botones.
4. **Relaciones entre notas.** Una propiedad de tipo enlace (el proyecto de una tarea) que Bases sabe seguir, y columnas que muestran datos de la nota enlazada.
   - **MCP:** `set_property` acepta enlaces (`[[Proyecto X]]`) y los valida. `query_base` puede seguir relaciones (`proyecto.estado`).
5. **Consultas vivas.** Un bloque `` ```consulta `` dentro de la nota (por etiqueta, propiedad, carpeta o texto) que lista las notas que cumplen y se actualiza solo. Es una Base en línea: comparte el motor.
   - **MCP:** sin herramienta propia: la IA escribe el bloque con `edit_note`, y `query_base` con `definition` le deja probar la consulta antes de escribirla.
6. **Tipos o «supertags».** Una etiqueta como `#persona` declara sus propiedades y su plantilla. Al ponerla en una nota, aparecen sus campos. Cada tipo tiene su vista de Base automática.
   - **MCP:** `list_types { vault }` devuelve cada tipo con sus campos. `create_note` acepta `type: "persona"` y `properties`, aplica la plantilla del tipo y valida los campos. La IA guarda personas, libros o reuniones con la forma que la persona definió.
7. **Bases: kanban, tarjetas y calendario.** Kanban por el valor de una propiedad (mover una tarjeta lo cambia), tarjetas con la cabecera de la nota y calendario por una propiedad de fecha.
   - **MCP:** son vistas de `query_base`; la definición acepta `view: "kanban" | "cards" | "calendar"` y la respuesta agrupa las filas por columna o por día.
8. **Tableros: JSON Canvas.** Importar y exportar el estándar abierto `.canvas`, para intercambiar con Obsidian. `.ycanvas` se mantiene para colaborar.
   - **MCP:** `create_canvas` y `read_canvas` aceptan también `.canvas`, con la misma respuesta.
9. **Tableros: notas, PDFs y webs.** Poner notas de la bóveda como tarjeta que se abre, PDFs y páginas web, además de imágenes.
   - **MCP:** `create_canvas` acepta tarjetas `note` (ruta), `file` (PDF o imagen de la bóveda) y `link` (dirección web). `read_canvas` las devuelve con su tipo.
10. **De tablero a nota.** Seleccionar tarjetas de un tablero y crear con ellas una nota resumen, enlazada a cada una.
    - **MCP:** sin herramienta nueva: `read_canvas` más `create_note` ya lo permiten. La descripción de `read_canvas` lo sugiere.
11. **Captura rápida.** Un atajo de todo el sistema abre una ventanita para apuntar algo en el diario o en una bandeja de entrada, sin abrir la bóveda. Necesita registrar el atajo en cada sistema. *Memoria:* la ventanita se destruye al guardar.
    - **MCP:** es `daily_note` con `append` (nivel 1), o `create_note` en la bandeja de entrada.

## Nivel 5: muy difícil

Código distinto por sistema o mucho trabajo de producto.

1. **Importador.** Desde Obsidian (casi todo ya es compatible: revisar adjuntos, `![[incrustaciones]]` y `.obsidian`), Notion (Markdown y CSV exportados), Bear y Evernote (`.enex`), con un informe de lo que no se pudo convertir. *Memoria:* procesar archivo a archivo, sin cargar la exportación entera.
   - **MCP:** `import { vault, from, source_path }` con permiso de escritura, que devuelve el informe. Nunca pisa notas existentes: las repetidas quedan como `Nota (importada).md`.
2. **Grabadora de audio.** Grabar desde la nota, guardar en `adjuntos` e insertar un reproductor. Permiso de micrófono en macOS. Grabación directa a archivo.
   - **MCP:** `list_attachments { vault, path }` devuelve los audios de una nota con su duración. La IA no graba; si su cliente transcribe, puede guardar la transcripción con `edit_note` junto al audio.
3. **Resumir y preguntar a la bóveda desde la app.** Con el proveedor de IA que la persona ya conectó, apoyándose en el índice de la memoria para mandar solo lo pertinente. Lo que se envía se ve antes de enviarlo.
   - **MCP:** no aplica en esa dirección: aquí la app es la cliente. Comparte con el MCP la selección de lo pertinente (`related_notes`, búsqueda), para que ambos caminos respondan igual.
4. **Leer PDFs con subrayados.** Abrir un PDF en una pestaña, subrayar y convertir lo subrayado en notas enlazadas a su página. Necesita un lector de PDF. *Memoria:* solo las páginas visibles en memoria.
   - **MCP:** `read_highlights { vault, pdf }` devuelve los subrayados con su página y la nota a la que van. Leer el PDF entero queda fuera: es grande y la IA tiene sus propios lectores.
5. **Notas y carpetas cifradas.** Cifradas en disco con una contraseña y abiertas solo dentro de la app. Lo descifrado nunca se escribe al disco, quedan fuera del índice de la memoria y de la IA, y la clave se borra de la memoria al bloquear.
   - **MCP:** deliberadamente nada. Las herramientas no las listan, no las leen y no las buscan; intentar abrir una por su ruta devuelve «nota cifrada, solo se abre en la app».

## Fórmulas matemáticas (LaTeX)

**Objetivo:** escribir fórmulas en LaTeX y que se vean como en un documento de LaTeX: misma tipografía, mismos espaciados, misma colocación de índices, fracciones, raíces y matrices. Fidedigno significa que lo que la persona escribe es lo que sale, sin reinterpretaciones, y que lo que no se entiende se dice con claridad en lugar de pintarse mal.

### Sintaxis, compatible con Obsidian y GitHub

- `$…$` dentro del texto y `$$…$$` en bloque, como en Obsidian, Typora y GitHub.
- Bloque de código `` ```math `` como alternativa (lo usa GitHub y no choca con los `$` de precios).
- `\$` escribe un signo de dólar. Un `$` seguido de espacio o de cifra (`$5`) no abre fórmula, la regla de Pandoc, para que los precios no se rompan.
- Lo que se guarda en el archivo es el LaTeX tal cual. Otras apps lo leen igual.

### Qué cubre

- Todo el modo matemático de LaTeX y AMS (`amsmath`, `amssymb`): fracciones, raíces, sumas e integrales con límites, matrices (`pmatrix`, `bmatrix`…), `cases`, `align`, `gather`, `split`, acentos, flechas extensibles, `\operatorname`, `\text`, `\mathbb`, `\mathcal`, `\mathfrak`, `\boldsymbol`, colores (`\color`).
- Numeración: `\tag{…}` y numeración automática de ecuaciones en bloque, con `\label{…}` y `\eqref{…}` para citarlas dentro de la nota.
- Macros propias: `\newcommand` y `\DeclareMathOperator` dentro de la nota, y un archivo de macros por bóveda (`.yggdrasil/macros.tex`) que se aplica a todas sus notas. Así cada persona escribe con su notación.
- Química con `\ce{…}` (`mhchem`) y unidades con `\SI{…}{…}` (`siunitx`), si el motor elegido lo permite; si no, quedan como mejora posterior.

### Motor y tipografía

- **Fidelidad tipográfica:** la composición tiene que usar una fuente matemática OpenType con tabla MATH y su algoritmo, que es el de TeX. Fuente incluida: **New Computer Modern Math** (o Latin Modern Math), con licencia libre (OFL / GFL), la misma familia que usa LaTeX por defecto.
- **Motor elegido (2026-12-18): `latex-rust` 3.0** con New Computer Modern Math (`assets/fonts`, GUST Font License). En una prueba con 26 fórmulas frente a Typst + MiTeX: 26/26 bien, unos 0,3 ms por fórmula, +2–7 MB de memoria y unos 2,5 MB de binario más la fuente (1,3 MB). Typst añadía unos 34 MB al ejecutable y 12 MB de memoria, y MiTeX necesita un paquete de Typst que no viene en el crate. KaTeX queda fuera: da HTML y CSS, que GPUI no pinta. Fallos vistos en `latex-rust`: la flecha de `\vec` sale grande y descolocada, `\text{si }` pierde el espacio final y `k!\,(n-k)!` lleva un espacio de más; van a la batería de prueba.
- **Motor recomendado en el plan original:** convertir el LaTeX con **MiTeX** a la sintaxis matemática de **Typst** y componerlo con Typst, que implementa el algoritmo de TeX en Rust puro (sin JavaScript ni LaTeX instalado) y produce SVG. Ese SVG se pinta una vez con `resvg` en una imagen, igual que los dibujos (`drawing::still`).
- **Alternativas a comparar** en la prueba inicial: ReX (Rust, más ligero, menos completo) y KaTeX dentro de un motor JS (muy fiel, pero añade un intérprete). Se elige el que pase la batería de fórmulas de prueba con menos memoria.
- **Batería de prueba:** un conjunto de unas 100 fórmulas (de libros y de la documentación de AMS) con su imagen de referencia generada por LaTeX real. La prueba compara el resultado por píxeles con un margen. Va en `tests/` y fija la fidelidad: nada entra si empeora un caso. *Cómo quedó:* 120 fórmulas que se componen todas; sin la comparación por píxeles, porque no hay LaTeX instalado.

### En el editor

- Una fórmula se ve compuesta. Al poner el cursor en ella (o pulsarla) aparece su LaTeX para editarlo, con la fórmula compuesta al lado en vivo. Al salir, se vuelve a componer. Es el mismo trato que los diagramas Mermaid.
- Lo que no se entiende no se pinta a medias: queda el LaTeX en rojo con el error del motor debajo (qué orden, en qué posición), como hoy los diagramas.
- Insertar con `/` («Fórmula» y «Fórmula en línea»), y un botón en la barra de formato que envuelve la selección en `$…$`.
- Las fórmulas en línea siguen la línea base del texto y su tamaño de letra, y no cambian la altura del renglón más de lo necesario.
- En el Markdown puro con vista previa, la vista previa las muestra compuestas.

### Exportar

- **PDF:** la fórmula va como vectores (el SVG del motor), así que se imprime nítida a cualquier tamaño.
- **Word:** como ecuación nativa de Word (OMML), editable en Word, convertida desde MathML. Si una fórmula no se puede convertir, va como imagen y el informe de la exportación lo dice. *Cómo quedó:* como PNG a 300 ppp en la línea base; OMML, aparcado por la persona.
- **HTML:** como MathML, que los navegadores actuales muestran sin cargar nada de internet, con el LaTeX original guardado como texto alternativo. *Cómo quedó:* SVG en `em` con `currentColor` y el LaTeX en `aria-label`; MathML, aparcado junto con OMML.

### Memoria y rendimiento

- El motor se carga al encontrar la primera fórmula y no antes: una bóveda sin fórmulas no paga nada.
- Cada fórmula compuesta se guarda como imagen por huella de su texto, tamaño, tema y escala, con `drawing::still`. Desplazarse no vuelve a componer.
- Las cachés del motor (Typst guarda resultados intermedios) se vacían en `trim::release`, junto con las imágenes, al cerrar notas o pasar a otro programa.
- La fuente matemática se lee con `memmap` y se comparte entre todas las fórmulas.
- Componer va al `background_executor`: mientras tanto, la fórmula ocupa su sitio con el LaTeX en gris, sin mover el texto cuando llega la imagen.

### MCP

- `read_note`, `edit_note` y `create_note` ya manejan las fórmulas, porque son texto LaTeX en el Markdown.
- **`check_formula { latex, display?: bool, vault? }`** compone la fórmula con el mismo motor de la app (y las macros de la bóveda si se da `vault`) y devuelve `ok` o el error exacto con su posición, más el LaTeX normalizado. Así la IA comprueba una fórmula antes de escribirla y nunca deja en la nota algo que la app no sabría pintar.
- `search_notes` acepta `formulas: true` para buscar dentro de las fórmulas (por ejemplo, las notas que usan `\nabla`).
- La guía del MCP explica la sintaxis aceptada (`$…$`, `$$…$$`, `` ```math ``) y las macros de la bóveda, para que la IA escriba igual que la persona.

## Fuera del alcance

Necesitan un servidor o una cuenta, y quedan fuera de la rama:

- Sincronización y cifrado en la nube. Hoy basta con poner la bóveda en una carpeta de la nube: Yggdrasil detecta los cambios externos.
- Coedición en tiempo real con cuentas y permisos de equipo. Lo que sí cabe es colaborar por red local, como ya hacen los tableros.
- Publicar la bóveda como sitio web con dominio propio, o compartir documentos con un enlace público. Una exportación de la bóveda a una carpeta HTML sí cabría más adelante.

## Para retomar

**Dónde se quedó (2026-12-18):** la versión 1.6.0 sale con lo hecho hasta aquí: niveles 0, 1, 2 y 3, el apartado de contraseña y los puntos 1 a 3 del nivel 4 (fórmulas LaTeX, referencias e incrustaciones de bloque y Bases en tabla), más las mejoras de antes del punto 4 (teclado, plantillas en la carpeta de sistema, títulos propios y propiedades desde el índice; commit b7c723b). Se integra en `develop`, luego en `main`, y se etiqueta `v1.6.0` (ver [publicar.md](publicar.md)). **Pendientes para la siguiente versión: del punto 4 al 11 del nivel 4.** El punto 4 (relaciones entre notas) tiene un diseño propuesto y sin aprobar: seguir una propiedad de tipo enlace en las Bases con `proyecto.estado` o la forma de Obsidian `proyecto.asFile().properties.estado`, un solo nivel, en columnas, filtros y orden; la columna de una relación es de solo lectura y abre la nota enlazada; una lista de enlaces da la lista de valores; en el MCP, `set_property` rechaza un enlace a una nota que no existe y `query_base` sigue las relaciones con el mismo motor. Antes de seguir, probar en la app lo que quedó sin probar: el punto 2 (copiar referencia, ⌘ + clic, vista previa, incrustar y editar el original, y medir la RAM con varias incrustaciones), en el punto 3 escribir en el YAML, editar una celda de una nota abierta sin guardar y «Nueva Base», y las órdenes de plantillas y el teclado en los menús de varias notas y de división.

**Mejoras antes del punto 4 (2026-12-18):**
- Propiedades de la bóveda desde el índice (ver nivel 3).
- Plantillas en la carpeta de sistema `.yggdrasil/templates` (`journal::TEMPLATES_DIR`, `ensure_template_dir`, `save_template`): se crea con cada bóveda (asistente, gestor y MCP `create_vault`), no sale en el explorador y se gestiona desde la paleta (`TemplateUse`: crear, editar y borrar; `Hit::NewTemplate`) y con «Convertir en plantilla» (una copia, `save_as_template` en `kit.rs`). La carpeta `Plantillas` antigua se sigue leyendo; en Configuración ya no hay ajuste de carpeta. MCP: `save_template`.
- Títulos propios con la propiedad `title` (`header::title_of`, como mucho 200 caracteres; `Names::title` en el índice; `Workspace::shown_name` para cabecera, pestaña, árbol y paleta). Editar el título de una nota con `title` cambia la propiedad (`set_title`) y no renombra el archivo.
- Teclado (`src/workspace/keyboard.rs`): F6 / ⇧F6 pasan por árbol, pestañas y nota con el foco en la raíz del espacio de trabajo (`Keys::region`); ⌘0 va al árbol. Árbol con cursor propio (`Keys::cursor`), letras para saltar, F2, Supr, ⇧F10 y desplazamiento para que la fila se vea. Pestañas con ← →. Los menús de nota, de varias notas, de pestaña y de división tienen un punto de entrada (`Keys::menu`, `ui::keyboard_menu`) y sus opciones (`ui::menu_item`) y los `icon_button` son paradas de Tab; Tab fuera de un campo recorre los botones. *Probado en la app:* F6 y el borde del árbol y la pestaña, flechas, plegar y desplegar, saltar con una letra, Intro abre, ⇧F10 y recorrer el menú con flechas, Escape, Tab entre botones, y los títulos propios en árbol, pestaña y cabecera. *Pendiente:* el menú de varias notas y el de división no se han probado con el teclado; los otros menús de la app (bóveda, propiedades, comentarios, editor) siguen sin entrada con flechas; sin probar en la app las órdenes de plantillas.

Sin probar en la app: del nivel 2, las diapositivas y el bloqueo; los niveles 0 y 1; del nivel 4, las referencias de bloque. Probado por la persona: notas al pie (con los arreglos del recuadro editable), etiquetas, plegar listas, vista previa de enlaces, extraer y fusionar.

1. Abrir la rama `version-1.6.0`, comprobar que todo pasa (comandos abajo) y leer la tabla de estado.
2. Cerrar el nivel 0: probarlo en la app y medir la RAM.
3. Seguir los niveles en orden. Dentro de cada uno, el orden de la lista.
4. Cada función, al terminar: cumplir las reglas de memoria y rendimiento (con su medida), `src/features.rs`, `CHANGELOG.md`, la guía (`docs/guia.md`) y, si aplica, el MCP.

## Comprobar

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

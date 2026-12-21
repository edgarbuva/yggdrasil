# Continuar la 1.7.0

Rama `1.7.0`, creada desde `main` tras publicar la 1.6.0. Este archivo dice qué está hecho, qué falta y en qué orden seguir. Se actualiza en cada commit de la rama.

La rama sigue los pendientes del nivel 4 de [continua_1.6.0.md](continua_1.6.0.md): puntos 4 a 11, en el orden de la lista. Las reglas de memoria y rendimiento, el presupuesto de RAM y cómo medirlo siguen siendo los de ese archivo. `Cargo.toml` dice 1.7.0 y el CHANGELOG tiene `## [1.7.0] - sin publicar`; las funciones nuevas llevan `since: "1.7.0"` en `src/features.rs`.

## Estado

| Punto | Qué | Estado |
| --- | --- | --- |
| 4 | Relaciones entre notas | Hecho y probado en la app (macOS), con la RAM medida |
| 5 | Consultas vivas (bloque `consulta`) | Hecho y probado en la app (macOS) |
| 6 | Tipos o «supertags» | Hecho y probado en la app (macOS) |
| 7 | Bases: kanban, tarjetas y calendario | Hecho y probado en la app (macOS), con la RAM medida |
| 8 | Tableros: JSON Canvas | Hecho y probado en la app (macOS) |
| 9 | Tableros: notas, PDFs y webs | Hecho y probado en la app (macOS) |
| 10 | De tablero a nota | Hecho y probado en la app (macOS) |
| 11 | Captura rápida | Hecho y probado en la app (macOS), con la RAM medida. Sin probar en Windows |

## 4. Relaciones entre notas

**Hecho (2026-12-19)**, con el diseño propuesto en la 1.6.0:

- `src/bases/expr.rs`: el nodo `Rel(enlace, campo)`. Se escribe `proyecto.estado`, `note.proyecto.estado`, `proyecto.asFile().properties.estado` o `.properties["con espacio"]`. Un solo nivel: `proyecto.cliente.estado` y `proyecto.asFile().name` son errores con posición. `Note::follow` resuelve los enlaces; sin él, una relación vale `null`. `targets()` saca los destinos de un `Value` (enlace, lista de `[[…]]` o texto `[[…]]`, sin lo que va tras «|»). Un enlace da su valor; una lista de enlaces, la lista de valores (aplanada).
- `src/bases/query.rs`: `Follower` se crea solo si un filtro, una columna o una clave de orden siguen relaciones. Resuelve con `links::Names::of_paths` (nombres de la bóveda sin leer las notas, misma regla que el resto de la app) y lee el principio (16 KB) de cada nota enlazada una vez; todo se suelta al acabar la consulta. Las columnas de relación no son editables y `Row::targets` lleva la nota enlazada de cada una. `Table::follows` dice que cualquier guardado de la bóveda puede cambiar la tabla.
- `src/workspace/bases_view.rs`: la celda de una relación es un enlace que abre la nota enlazada; con relaciones, guardar cualquier nota rehace la tabla (no solo las de la carpeta recorrida).
- MCP: `set_property` rechaza un enlace (`[[Nota]]`, solo o en lista) a una nota que no existe, nombrando las que faltan; `query_base` sigue las relaciones con el mismo motor. Descripciones de las dos herramientas al día.
- Pruebas: `relations_follow_one_link`, `link_targets_of_a_value`, `relations_in_columns_filters_and_sort`, `links_in_properties_must_exist_and_bases_follow_them`; la prueba combinatoria del analizador suma las piezas `.asFile()` y `.properties`.
- Documentado en `docs/bases.md` (apartado Relaciones), `docs/guia.md`, `CHANGELOG.md` y `src/features.rs`.

*Probado y medido* el 2026-12-19, con una Base de 1 000 tareas que enlazan a 50 proyectos (ver [Prueba en la app y RAM](#prueba-en-la-app-y-ram-2026-12-19)). La tabla con la relación suma 3,4 MB.

## 5. Consultas vivas

**Hecho (2026-12-19):**

- `bases::inline` lee el cuerpo de un bloque `consulta`: si es un mapa YAML con alguna clave de Base (`filters`, `properties`, `views`, `formulas`, `summaries`), es una Base; si no, cada línea (sin las vacías ni las que empiezan por `#`) es un filtro y se cumplen todas. Sin vistas, una vista «Lista» por `file.name`. Lo que no es un filtro (`estado: hecho`) da su error, nunca la bóveda entera.
- `file.hasText("…")` en las expresiones: lee el texto (hasta 256 KB, como etiquetas y enlaces), sin mayúsculas; vacío no cumple.
- `bases::found_of` pasa una tabla a lista (`Found`/`Hit`: ruta, nombre y el resto de columnas como «título: valor»), sin la nota que contiene la consulta y con un tope de filas.
- `src/input/queries.rs`: en el editor, mientras el cursor no está en el bloque, se pinta la lista (como las incrustaciones). Como mucho 8 consultas en caché, solo las pintadas en el último cuadro (`sweep`), 50 filas cada una; se suelta todo con `rest`. Cada guardado de cualquier nota (`embed_changed`) las marca para repetir y se repiten al volver a pintarse, con la lista vieja a la vista. Pulsar una nota emite `NoteLink` con `/ruta`; pulsar el recuadro lleva el cursor al bloque.
- «/» › **Consulta** inserta el bloque con el cursor en `file.hasTag("|")`.
- Exportar: `bases::expand_queries` cambia cada bloque por la lista Markdown (hasta 200 notas, «… y N más», o el error en cursiva) antes de `doc::parse_with`.
- MCP: sin herramienta propia; `query_base` lee `definition` con `bases::inline`, igual que el bloque.
- Pruebas: `an_inline_query_is_filters_or_a_base`, `exporting_fixes_each_query_as_a_list`, `an_inline_query_finds_by_text_and_sorts_by_name`, `the_list_leaves_out_its_own_note_and_names_the_columns` y `file.hasText` en `functions`.

*Pendiente:* lo básico ya se probó en la app (ver [Prueba en la app y RAM](#prueba-en-la-app-y-ram-2026-12-19)); falta probar lo demás de esta lista (insertar con «/», ver la lista, abrir una nota, guardar otra nota que entra o sale de la lista, varias consultas en una nota larga) y medir la RAM. La exclusión de la propia nota al exportar usa la carpeta y el título: una nota con `title` propio podría salir en su propia lista exportada.

## 6. Tipos o «supertags»

**Hecho (2026-12-19)**, formato en [tipos.md](tipos.md):

- `src/types.rs` (sin GPUI): un tipo es `.yggdrasil/types/<etiqueta>.md`. Cada clave del principio es un campo: con un nombre de tipo de propiedad como valor (`Kind::parse`), nace vacío; con otro valor, ese es su valor por defecto y su tipo. `tags`, `aliases`, `icon`, `cover` y `title` no son campos. El cuerpo es la plantilla (`journal::fill`). `list` lee como mucho 200 tipos de hasta 256 KB, sin seguir enlaces (`journal::real_folder`). `fields_for` junta los campos de los tipos de una nota (su etiqueta o una hija, sin mayúsculas). `note_text` escribe `tags: [tipo]`, los valores dados (validados con `validate`) o por defecto, y la plantilla; los campos sin valor no se escriben. `create` (sin pisar, nombre de etiqueta válido), `ensure_base` (la Base junto al tipo, solo la primera vez).
- `properties::body`: el texto tras el principio.
- App (`src/workspace/typed.rs`): `Workspace::types` se lee en segundo plano en cada `survey_links` (abrir la bóveda, cambios de fuera) y al guardar un archivo de la carpeta de tipos (`learn`). `props_block` pinta, tras las propiedades, los campos que faltan en gris; al pulsar uno se edita con su tipo (una casilla se marca con un clic) y vacío no se escribe. Cambio de conducta: vaciar una propiedad ya escrita la quita.
- Paleta: «Nuevo tipo» (`Pick::NewType`), «Nueva nota de un tipo», «Editar un tipo», «Abrir la Base de un tipo» y «Borrar un tipo» reutilizan la elección de plantillas (`TemplateUse::Type*`). Crear la nota pasa por el borrador normal: `controls.rs` ve que la «plantilla» es un archivo de tipo y usa `types::note_text`.
- MCP: `list_types` y `create_note` con `type` (no con `template`) y `properties` (objeto; con tipo se validan sus campos; los enlaces tienen que existir; sin tipo se escriben como vienen, también tras una plantilla).
- Pruebas: cuatro en `types::tests` y `types_are_listed_and_notes_are_created_with_their_fields`.

*Pendiente:* lo básico ya se probó en la app (ver [Prueba en la app y RAM](#prueba-en-la-app-y-ram-2026-12-19)); falta probar lo demás de esta lista (crear un tipo, ver los campos en una nota con la etiqueta, rellenarlos, nota de un tipo, Base del tipo, borrar) y medir la RAM. Sin hacer: cambiar el nombre de un tipo no cambia la etiqueta en las notas (es «Renombrar etiqueta»); un campo de un tipo no se puede declarar obligatorio.

## 7. Bases: kanban, tarjetas y calendario

**Hecho (2026-12-19)**, formato en [bases.md](bases.md#vistas):

- `src/bases.rs`: `View` lee `groupBy` (texto o `{ property }`), `groups`, `date` e `image`; `VIEW_KINDS` son los tipos que se ven. Un kanban sin `groupBy` avisa.
- `src/bases/query.rs`: cada `Row` lleva `group` (el valor de la columna en un kanban; el día `AAAA-MM-DD` en un calendario, con `day_of`) y, solo en tarjetas, `icon` y `cover`. `Table` lleva `kind` y, en un kanban, `Group` (clave, tipo, si se puede mover, y las columnas en orden: `groups`, las demás alfabéticas sin distinguir mayúsculas, «» al final). Calendario sin `date`: la primera columna de fecha.
- `src/workspace/bases_view/board.rs`: las tres vistas pintan de las filas ya consultadas, sin leer más (como mucho 50 tarjetas por columna o vista, 3 notas por día; eran 200, bajado tras medir la RAM). Kanban: arrastrar (`CardDrag`) o las flechas de la tarjeta emiten `BaseEvent::Edit` con el valor leído con el tipo de la columna (vacío lo quita); `edited` cambia ya el grupo de la fila. Calendario: `BasesView::month` (sin guardar; `None` es el mes de hoy). Tarjetas: `header::paint` para colores y degradados; una imagen solo se marca.
- MCP: `query_base` devuelve `type`, `group_by` (clave, si se mueve y cada columna con su número) y `group` en cada fila.
- Pruebas: `a_kanban_groups_by_a_property_in_order`, `a_calendar_puts_each_note_on_its_day`, `cards_read_the_icon_and_cover` y `a_kanban_base_reports_its_columns_and_groups`.

*Pendiente:* lo básico ya se probó en la app (ver [Prueba en la app y RAM](#prueba-en-la-app-y-ram-2026-12-19)); falta probar lo demás de esta lista (arrastrar entre columnas, flechas, meses, portadas) y medir la RAM. Sin hacer: reordenar tarjetas dentro de una columna (el orden es el de `sort`), crear una nota desde una columna o un día, cargar imágenes de portada en las tarjetas y la vista semanal.

## 8. Tableros: JSON Canvas

**Hecho (2026-12-19)**, explicado en la [guía](guia.md#tableros-de-obsidian-json-canvas):

- `src/json_canvas.rs` (sin GPUI): `to_ycanvas` y `from_ycanvas` convierten entre los dos formatos y cuentan en `dropped` lo que no tiene equivalente. Importar: tarjetas `text`, `file` y `link` son «Rectángulo» con su texto y guardan `file`/`subpath` o `url`; `group` es un rectángulo sin relleno con `group: true` y `z` debajo de lo demás; los colores «1»…«6» pasan a los de Obsidian, con relleno tintado (`#rrggbb26`); los ids se conservan si el tablero los admite (`usable`, igual que `canvas_server::valid_key`). Exportar: ordena por `z`, una «Escena» o un `group` es un grupo, cada forma es una tarjeta (redondeada a enteros, con ancho o alto negativo bien colocado), las líneas unidas por los dos extremos son aristas con `fromEnd`/`toEnd` según `arrows`, y los colores vuelven a su número. Dibujos a mano, imágenes adjuntas y líneas sueltas se cuentan. Tope: 32 MB.
- App (`src/workspace/canvases.rs`): `is_canvas` cubre también `.canvas` (no es una nota: no se lee, ni se exporta, ni se mueve de bóveda) y el explorador los lista. Abrir uno (`select` → `import_canvas`) escribe en segundo plano `Nombre.ycanvas` al lado sin pisar nada; si ya existe, abre ese y lo dice. Renombrar un `.canvas` conserva su extensión. «Exportar tablero a JSON Canvas (Obsidian)» en la paleta (`export_canvas`) escribe `Nombre.canvas` del tablero abierto, con lo que haya en disco; uno anterior va a la papelera.
- MCP: `create_canvas` con una ruta `.canvas` escribe JSON Canvas; `read_canvas` resume un `.canvas` como un tablero y añade cuántos elementos no tenían equivalente; `list_notes` los marca como tablero.
- Pruebas: cuatro en `json_canvas::tests` (también que un tablero importado lo abre `CanvasServer`) y `json_canvas_boards_are_created_and_read`.

*Pendiente:* lo básico ya se probó en la app (ver [Prueba en la app y RAM](#prueba-en-la-app-y-ram-2026-12-19)); falta probar lo demás de esta lista (abrir un `.canvas` de Obsidian, exportar y abrirlo en Obsidian) y medir la RAM. Sin hacer: un `.canvas` no se edita en su sitio ni se mantiene sincronizado con su `.ycanvas` (es importar y exportar, como pide el punto); las tarjetas de nota, PDF y web con su contenido son el punto 9.

## 9. Tableros: notas, PDFs y webs

**Hecho (2026-12-19)**, explicado en la [guía](guia.md#tarjetas-de-hojas-pdfs-y-webs):

- Formato: una tarjeta es una forma (`Rectángulo`) con `file` (ruta desde la raíz de la bóveda, como en JSON Canvas) o `url`. Así los tableros viejos y las importaciones de Obsidian ya las tienen, y JSON Canvas las exporta como `file` y `link` sin color propio (el aspecto de tarjeta lo pone el tablero web).
- **Seguridad:** el servidor del tablero no sirve nada de la bóveda: la guía promete que el enlace compartido no da acceso al resto. La tarjeta guarda la ruta y quien la abre es la app: el tablero web manda por el puente de la vista integrada `{"open": ruta}` o `{"web": dirección}` (`Signal::Card` y `Signal::Open` en `src/workspace/embedded.rs`), solo atendidos justo después de un clic. `json_canvas::vault_file` no deja salir de la bóveda (ni `..`, ni `C:`, ni enlaces simbólicos hacia fuera). En el navegador de un invitado, una nota avisa de que se abre desde Yggdrasil y una web se abre en otra pestaña.
- Tablero web (`canvas-web/app.js`): `card`, `cardIcon` y `openCard`; fondo y texto por defecto para las tarjetas (y el texto sin color de cualquier forma ya no sale del color del relleno); doble clic abre, Alt + doble clic edita el texto, «Abrir» en Editar selección; la herramienta «Enlace» crea una tarjeta web en vez de un texto.
- App (`src/workspace/canvases.rs`): `open_card` abre en una pestaña nueva lo que Yggdrasil sabe abrir y lo demás con la app del sistema (`open_with_system`). `CanvasServer::add` (en `src/canvas_server.rs`) pone un objeto como un cambio más, a la derecha y encima de lo que hay; los navegadores lo reciben al sincronizar. Paleta: «Añadir nota al tablero» (`Pick::Card`) y «Añadir PDF o imagen al tablero» (selector del sistema, `picker::file`; lo de fuera se copia con `header::copy_in`, la parte común de `adopt`).
- MCP: `create_canvas` con tarjetas `note` (path, `.md` añadido si falta), `file` (path) y `link` (url http(s)); lo de la bóveda tiene que existir. `read_canvas` las lista como «Tarjeta de nota/de archivo/web» y su descripción sugiere cómo resumir tarjetas en una nota (punto 10).
- Pruebas: `the_app_adds_objects_beside_the_others`, `cards_point_inside_the_vault` y `canvas_cards_lead_to_notes_files_and_webs`. `node --check` del tablero web.

*Pendiente:* lo básico ya se probó en la app (ver [Prueba en la app y RAM](#prueba-en-la-app-y-ram-2026-12-19)); falta probar lo demás de esta lista (añadir, abrir con doble clic y desde el menú, invitado por la red local) y medir la RAM. Sin hacer: la tarjeta no enseña el contenido de la nota ni una vista del PDF o de la web (para eso el servidor tendría que leer la bóveda, que hoy no hace a propósito); arrastrar una nota del explorador al tablero (la vista web nativa tapa la zona de soltar de GPUI); en Linux, con el editor en el navegador, las notas no se abren desde el tablero (no hay puente).

## 10. De tablero a nota

**Hecho (2026-12-19)**, explicado en la [guía](guia.md#de-tablero-a-hoja):

- Tablero web: «Crear nota con la selección» en Editar selección (solo con `window.ipc` y anfitrión). `summarize` manda `{summary: [{file, url, text}], at}` con las formas elegidas en orden de lectura (filas de 40 px, luego x), sin líneas, escenas, dibujos ni adjuntos, y el sitio a la derecha de la selección.
- App: `Signal::Summary` (tras un clic, como las demás) → `board_note` en `src/workspace/canvases.rs`. `picked` limpia lo recibido (200 tarjetas como mucho, 2000 letras cada texto, webs solo http(s)); `summary_text` escribe el título y una viñeta por tarjeta: nota → `[[enlace]]` más corto desde la nota nueva (`Names::shortest`, o `/id`), con el texto de la tarjeta si es otro; imagen → `![…](ruta relativa)`; otro archivo o web → enlace Markdown; texto → sus líneas. La nota se crea con `write_new` (prueba «2», «3»… sin pisar), entra en el explorador y en el índice (`learn`), se pone como tarjeta en `at` con `CanvasServer::add` y se abre en una pestaña nueva.
- MCP: sin herramienta nueva, como pide el punto; la descripción de `read_canvas` ya sugiere `read_note` y `create_note`.
- Prueba: `a_summary_links_each_card_in_reading_order`.

*Pendiente:* lo básico ya se probó en la app (ver [Prueba en la app y RAM](#prueba-en-la-app-y-ram-2026-12-19)); falta probar lo demás de esta lista y medir la RAM. Sin hacer: flechas del tablero de la nota nueva a cada tarjeta, y un extracto del contenido de cada nota en el resumen.

## 11. Captura rápida

**Hecho (2026-12-19)**, explicado en la [guía](guia.md#captura-rápida):

- `src/capture.rs`: la ventanita (`Capture`, 520×196, sin cambiar de tamaño, con la barra de título del sistema), una sola a la vez (`Open`), con el destino (`Target`: nota del día o «Bandeja de entrada.md» en la raíz) y la bóveda (la de la ventana activa primero; un clic pasa a la siguiente del registro). Intro apunta en segundo plano y cierra; Esc cierra. `store` crea la nota si falta (la del día con `journal::daily_text`, sin pisar con `create_new`), sin salir de la bóveda (`journal::ensure_parent`, rechaza lo que no sea archivo normal), y guarda con `outside::save`, que junta los cambios si alguien la tocaba a la vez. `entry` hace la viñeta `- HH:MM texto` con las demás líneas dentro; `appended` la pega tras otra viñeta o deja una línea en blanco. Tope de 64 KB.
- `src/capture/hotkey.rs`: el atajo sin bibliotecas nuevas. macOS, `RegisterEventHotKey` de Carbon (⌃⌥Espacio) en el hilo principal; Windows, `RegisterHotKey` (Ctrl+Alt+Espacio) en un hilo pequeño (64 KB de pila) que espera `WM_HOTKEY` y se acaba con `WM_QUIT`. Las pulsaciones llegan a la app por un canal de `tokio`. Linux no tiene uno común: `yggdrasil --captura` abre solo la ventanita (sin memoria, plugins ni bóveda) para ponerlo en un atajo del escritorio. Si otro programa ya tiene el atajo, se avisa por la consola y no pasa nada más.
- Configuración › Escritura › Captura rápida: dónde se apunta y el interruptor del atajo (`capture_target`, `capture_hotkey`). Paleta: «Captura rápida».
- MCP: sin herramienta nueva; es `daily_note` con `append` o `edit_note` sobre «Bandeja de entrada.md».
- Pruebas: `an_entry_is_a_bullet_with_the_time`, `captures_go_to_the_day_or_the_inbox`. El código de Windows se comprobó con `cargo check` y `clippy` para `x86_64-pc-windows-gnu` en un proyecto aparte (GPUI no compila para Windows desde macOS); no se ha ejecutado en Windows.

*Memoria:* la ventanita guarda solo el campo y la lista de rutas de bóvedas, y se destruye al apuntar o cerrar (`on_release` suelta `Open`). *Pendiente:* probar en Windows; elegir otro atajo desde Configuración; en macOS el atajo solo funciona con Yggdrasil abierto.

## Prueba en la app y RAM (2026-12-19)

Versión de lanzamiento en macOS, envuelta en una `.app` de prueba con su propia carpeta de datos y una bóveda de prueba. Huella física (`vmmap`, «Physical footprint»).

- **4.** La columna `proyecto.estado` lee el estado de cada proyecto; pulsar la celda abre el proyecto; cambiar su estado en la app rehace la tabla. Un cambio hecho por fuera, con la ventana en segundo plano, no la rehacía hasta guardar algo en la app. **Corregido:** `query::watched` saca los archivos de las filas y de sus relaciones (sin repetir, hasta 2 000) y `fingerprint` una huella de su fecha y tamaño; `BasesView::look` la repite cada 2 s en segundo plano mientras no hay consulta, y si cambió, repite la consulta. Probado: con la ventana detrás, la tabla pasa sola a «cerrado». Prueba `changes_from_outside_change_the_fingerprint`. Una nota nueva que aparece en la carpeta no está en la huella: no se ha comprobado si entra sin guardar algo en la app.
- **5.** El bloque `consulta` lista las tareas que cumplen sus filtros.
- **6.** Una nota con `#persona` enseña en gris los campos del tipo; rellenar uno lo escribe en el principio de la nota. *Visto de paso, de antes de esta rama:* una etiqueta sola en su línea (`#persona`) se pinta como título, porque el editor acepta títulos sin espacio (`compact_level` en `src/input/markdown.rs`).
- **7.** Kanban, tarjetas y calendario correctos; la flecha de una tarjeta escribe `estado: haciendo` en la nota.
- **8.** Abrir el `.canvas` crea el `.ycanvas` y se ve con colores, tarjetas, grupo y flecha.
- **9.** Doble clic en una tarjeta de nota la abre en otra pestaña (con la herramienta de selección; con la pluma dibuja).
- **10.** «Crear nota con la selección» crea la nota, la abre y la pone en el tablero; la segunda vez, «… 2». **Corregido tras probar:** el grupo entraba como viñeta y una tarjeta importada de Obsidian, con la ruta por texto, daba `[[Alfa|Proyectos/Alfa.md]]`. Ahora el grupo no entra, el enlace sale `[[Alfa]]` y la importación pone el nombre de la nota como texto, igual que una tarjeta hecha aquí.
- **11.** ⌃⌥Espacio abre la ventanita desde cualquier programa, también sin bóveda abierta; apunta en la nota del día y en la bandeja; con la nota abierta se ve al momento; `--captura` abre solo la ventanita y el proceso se cierra al apuntar. **Corregido tras probar:** los botones de la ventana tapaban «Nota del día» (ahora lleva la barra del sistema) y elegir el destino quitaba el foco del campo.

**RAM:** bóveda de prueba con 1 000 tareas que enlazan a 50 proyectos (1 050 notas más).

| Momento | Huella |
| --- | --- |
| Bóveda abierta, nada más | 41,8 MB |
| Base de 1 000 tareas, tabla con la relación | +3,4 MB |
| Kanban (50 tarjetas por columna) | 51,5 MB |
| Tras el calendario y cerrar la pestaña | 53,3 MB; otro ciclo, 52,7 MB (no crece) |
| Captura rápida abierta / cerrada | +3 MB / +0,9 MB |
| `--captura` sola | 84 MB de RSS (proceso aparte, se cierra al apuntar) |

Con 200 tarjetas por columna el kanban subía a 71 MB y quedaban 77 MB tras cerrarlo: GPUI construye cada tarjeta pintada y su arena de elementos (trozos de 1 MB) no encoge. Por eso el tope bajó a 50. Lo que queda tras cerrar (+11 MB, unos 7 MB vivos en el montón) es de GPUI y no crece al repetir. El tablero corre en WebKit, en otro proceso, y no se midió.

## Para retomar

1. Probar la captura rápida en Windows.
2. El nivel 4 está completo. Lo siguiente es el nivel 5 de `continua_1.6.0.md` o publicar la 1.7.0 ([publicar.md](publicar.md)).
3. Cada función, al terminar: reglas de memoria y rendimiento (con su medida), `src/features.rs`, `CHANGELOG.md`, la guía (`docs/guia.md`) y, si aplica, el MCP.

## Comprobar

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Vista avanzada (fase 1 de 7)

**Hecho (2026-12-20)**, sin commit. Diseño, maqueta y fases en la carpeta de notas de la sesión (`vista-avanzada-maqueta.html`, `vista-avanzada-fases.md`).

- `theme::advanced` / `set_advanced`: global `Advanced`, ajuste `layout` (`advanced` o `simple`), cambia al momento con `refresh_windows`. `settings::layout_choice` (dos tarjetas) va en Configuración › Apariencia y en la bienvenida (`Control::Layout`).
- `storage::Vault` gana `title` e `icon` (opcionales, en `vaults.json`), `Vault::name()` y `storage::set_look`. Se ven en la barra avanzada, en el selector de bóvedas y en la pantalla de inicio.
- `src/workspace/advanced.rs`: barra lateral con Todas las notas, Plantillas, todas las bóvedas (la abierta con sus carpetas de primer nivel; clic en otra cambia de bóveda; «…» o clic derecho abre el diálogo de nombre e icono), marcadores, etiquetas y plugins. Lista de notas en `uniform_list` desde un índice de ruta y fecha (`survey`, sin leer notas, tope 50 000) que se rehace con `survey_links` y se suelta al pasar a la vista simple (`rest`). Guardar sube la nota sin recorrer la bóveda (`touched`).
- MCP: `set_vault_look`; `list_vaults` devuelve `title` e `icon`.
- Pruebas: `a_vault_keeps_its_own_name_and_icon`, `a_vault_gets_its_own_name_and_icon`, `ago_reads_like_a_person`, `the_list_has_every_note_newest_first_and_templates_apart`, `a_saved_note_goes_first_without_a_new_survey`.

*Probado en la app (macOS, compilación de depuración):* cambio de vista en vivo y tras reiniciar, abrir nota, carpeta, plantillas, cambiar de bóveda, icono desde el diálogo. *RAM* con una bóveda de 10 000 notas en 50 carpetas: 57 MB en vista simple, 65–66 MB en la avanzada (la lista desplazada no sube). Escribir el nombre en el diálogo no se pudo probar con control en segundo plano (GPUI no recibe esas teclas); la lógica está probada en `set_look` y en el MCP.

*Pendiente para las fases 2 a 7:* estados y filtros, lista rica, plantillas desde «Nueva ▾» con menú propio (hoy abre la paleta), agentes en la barra lateral, arrastrar fuera de la app y medida final. «Todas las notas» es solo de la bóveda abierta mientras no se decida otra cosa.

## Vista avanzada (fase 2 de 7): estados y filtros

**Hecho (2026-12-20)**, sin commit.

- `src/status.rs`: `Status` (activa, en espera, completada, descartada), `of` y `set` sobre la propiedad `estado`; lee también `status` (y palabras en inglés) y al cambiarlo lo pasa a `estado`. Iconos `status-*.svg` rellenos, coloreados con `Status::color` (tono claro u oscuro).
- El grafo (`links.rs`) guarda el estado de cada nota al leerla, sin otra lectura: `status_of`, `status_counts`. `learn` devuelve cambio si cambió el estado, para que suba la versión.
- `advanced.rs`: `Filter { status, tag }` que se suma al sitio; `select` consulta el grafo (sin grafo, un filtro no deja pasar nada). La lista se rehace cuando sube la versión del grafo (`follow`) y los recuentos se guardan por versión. Sección «Estados» en la barra; las etiquetas filtran en vez de abrir la paleta en la vista avanzada; fichas con aspa sobre la lista; icono de estado en cada fila.
- Botón de estado bajo el título de la nota (`status_pill`) con menú de los cuatro y «Quitar el estado»; reescribe el texto del editor, así que se deshace y se guarda como cualquier cambio. En la vista avanzada la propiedad `estado` no se repite en el bloque de propiedades.
- MCP: `set_status`; `search_notes` con `status`.
- Decidido: la propiedad es `estado`; los filtros se suman y pulsar el puesto lo quita.

*Probado en la app:* recuentos por estado, filtro por estado, filtro por etiqueta sumado, fichas, icono en cada fila, botón y menú de estado en la nota, cambio de estado escrito desde fuera (como por MCP) que llega a la lista, los recuentos y la nota abierta, y el filtro que se reinicia al cambiar de bóveda. *RAM* con la bóveda de 10 000 notas en vista avanzada: 62 MB. Elegir una opción del menú con el ratón no se pudo probar con control en segundo plano (los `MenuItem` de GPUI no responden a AXPress, igual que los demás menús de la app); la escritura que hace está probada en `status::set`.

## Vista avanzada (fase 3 de 7): lista rica

**Hecho (2026-12-20)**, sin commit.

- `status::tasks` cuenta las casillas de una nota (listas con `-`, `*`, `+` o número; salta bloques de código y el principio). El grafo las guarda por nota (`tasks_of`, cuatro bytes), leídas en la misma pasada que el estado.
- Fila de dos líneas: estado y título; debajo, fecha, círculo de tareas (iconos `ring` y `ring-1`…`ring-7` en octavos, verde al terminar, «N de N tareas» de pista), dos etiquetas y «+N», y la carpeta a la derecha en «Todas las notas». Todo sale del grafo y solo para las filas visibles.
- La bóveda no se enseña en la fila: la lista es de una sola bóveda mientras «Todas las notas» no las junte.

*Probado en la app* con la bóveda de 10 000 notas: anillo a medias, aro verde con todas hechas, dos etiquetas y «+1», carpeta a la derecha. *RAM:* 66 MB (antes 62–66 MB). La pista «N de N tareas» no se pudo ver: el control en segundo plano no pasa el ratón por encima. Las notas que se crean desde fuera en carpetas que no están a la vista llegan al volver a la ventana o al cambiar de bóveda, como ya pasaba con el árbol: la app solo vigila las carpetas visibles.

## Vista avanzada (fase 4 de 7): plantillas al crear

**Hecho (2026-12-20)**, sin commit.

- La flecha de «Nueva» abre un menú propio (`new_menu`, con `deferred` + `anchored` como los demás menús): «Nota vacía», cada plantilla (`journal::templates`, leídas al abrirlo y soltadas al cerrarlo), «Nueva plantilla…» y «Ver las plantillas». Crear desde plantilla usa `create_from`, el mismo camino que la paleta.
- «Nueva» y el menú crean en la carpeta que se está viendo (`new_note_dir`), o en la raíz.
- Las plantillas viven en `.yggdrasil/templates`, que ya nacía con cada bóveda desde la 1.6; las bóvedas antiguas sin esa carpeta funcionan igual (la lista la da por vacía).

*Probado en la app:* el menú se abre bajo la flecha con «Reunión» de `.yggdrasil/templates`, se cierra al pulsar fuera, y «Nueva» abre el diálogo en la raíz o en la carpeta que se está viendo («Trabajo / Proyectos»). *RAM:* 50 MB en una bóveda pequeña. Pulsar una opción del menú no se pudo probar en segundo plano (los `MenuItem` no responden a AXPress); crear desde plantilla es el mismo `create_from` que ya usaba la paleta.

## Vista avanzada (fase 5 de 7): agentes en la barra lateral

**Hecho (2026-12-20)**, sin commit.

- `src/agents.rs`: cada servidor MCP crea en `datos/agentes/` un `<id>.json` (quién, desde cuándo, última herramienta y hora) y un `<id>.lock` que tiene bloqueado (`File::try_lock`) mientras vive. `connected` borra los que la app consigue bloquear: su proceso ya no existe. Se borran también al cerrarse la sesión (`Drop`). Sin dependencias nuevas y igual en los tres sistemas.
- `history::recent` (los últimos cambios de una bóveda sin sus textos, mirando como mucho 300 apuntes), `history::stamp` (la fecha de la carpeta, para no releerla si no cambió) y `history::changed_line`.
- `src/workspace/agents_panel.rs`: sección «Agentes» plegable bajo Etiquetas. Mientras la vista avanzada está puesta se mira cada 4 s en segundo plano; se repinta solo si algo cambió (y cada minuto con la sección abierta, por las horas). En la vista simple la tarea se cancela y se suelta todo. Pulsar un cambio abre la nota y resalta la primera línea que cambió (`reveal_change`, que espera a que la nota tenga texto).
- MCP: `list_changes`.
- Los cambios que se enseñan son los de la bóveda abierta.

Probado en la app con un servidor MCP de verdad (`yggdrasil --mcp` con los datos de prueba), que se presentó como «claude» e hizo dos cambios:
- plegada, la sección ocupa una línea con el punto verde y el número de agentes; abierta, enseña «claude · ahora» y los dos cambios;
- pulsar «Editó «Bruno»» abre la nota y resalta la línea que añadió el agente;
- al cerrar el servidor desaparecen sus archivos y la sección pasa a «Ningún agente conectado ahora».

RAM con la bóveda pequeña y la sección abierta: 49 MB. El trabajo no crece con la bóveda: cada 4 s se leen la carpeta `agentes` y, solo si cambió, como mucho 300 apuntes del historial. Por eso no se midió con la bóveda de 10.000 notas.

## Vista avanzada (fase 6 de 7): arrastrar una nota a otra app

**Hecho (2026-12-20)**, sin commit.

- GPUI 0.3 ya permite que un arrastre interno salga de la ventana como archivos (`external_drag_payload` tras `on_drag`). Solo funciona en macOS y en Linux con Wayland; en Windows y X11 la nota no sale de la ventana.
- `note_drag::outbound` entrega los archivos de las notas que existen. Se usa en el arrastre del explorador, que también mueve notas entre carpetas y ahora además sale de la ventana con toda la selección, y en un arrastre nuevo de la lista de la vista avanzada (`ListDrag`, con la etiqueta «Suéltala en otra app»), que dentro de la ventana no hace nada.
- La nota se copia: el archivo sigue en la bóveda.

Probado en la app: Bruno, arrastrado de la lista a un documento de texto enriquecido de TextEdit, llegó como adjunto. Con eventos de ratón sueltos (pulsar, mover, soltar) la sesión nativa empieza pero no recibe el soltar; con un arrastre continuo sí. Un documento de texto plano de TextEdit no acepta archivos. RAM justo después del arrastre: 55 MB (49 MB antes, por el icono de la sesión nativa).

## Vista avanzada (fase 7 de 7): repaso final

**Hecho (2026-12-20)**, sin commit.

- Los menús de estado y de «Nueva» van en la capa 3, por encima de los paneles de la cabecera (icono y portada, capa 2). Llegó una captura con las propiedades pintadas encima del menú de estado; con la versión actual no se reproduce (ni con el ratón encima ni justo después de cambiar el estado), así que esto es una protección, no el arreglo de un fallo visto.
- La «Léeme» de `examples/boveda-pruebas` tiene un apartado «Vista avanzada» con qué probar de cada parte.
- Repaso en la app con la bóveda de 10 000 notas: de avanzada a simple y de vuelta, sin reiniciar; cada vista sale entera.

RAM (huella física), bóveda de 10 000 notas:

| Situación | RAM |
| --- | --- |
| Vista simple, recién abierta | 57 MB (igual que antes de la vista avanzada) |
| Vista avanzada, recién abierta | 67 MB |
| Avanzada → simple → avanzada | 70 MB |

Al volver a la vista simple se sueltan la lista, los filtros, los recuentos y la vigilancia de agentes. La huella no baja porque GPUI no devuelve al sistema la memoria donde pinta los elementos: se queda en el máximo alcanzado.

### Lo que pedía el trabajo

- Las dos vistas, cambiables sin reiniciar: sí.
- Todas las bóvedas, icono y nombre, estados, menú de estados y de etiquetas que filtran, lista rica, estado desde la nota, panel de agentes, arrastrar una nota a un agente, menú de plantillas al crear, plantillas en `.yggdrasil/templates`: sí. Arrastrar fuera de la ventana solo en macOS y Wayland, por GPUI.
- Cada función en `src/features.rs` y en el CHANGELOG: sí.
- Equivalentes MCP: `set_vault_look`, `list_vaults` con nombre e icono, `set_status`, `search_notes` con `status`, `list_changes`; las plantillas ya tenían `list_templates` y `save_template`.
- Queda abierto: «Todas las notas» cubre solo la bóveda abierta, no todas a la vez.

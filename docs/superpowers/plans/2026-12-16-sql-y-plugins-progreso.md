# Progreso: SQL básico y plugins (1.4.0)

Plan: [2026-12-16-sql-y-plugins.md](2026-12-16-sql-y-plugins.md). Rama `version-1.4.0`, PR #31 (sin fusionar).

## Dónde me quedé (16/12/2026, noche)

Las 15 tareas están hechas y probadas. Falta: subir la rama, actualizar la descripción de la
PR #31 y crear el repositorio `edgarbuva/yggdrasil-plugins` con su `catalog.json` (sin él, el
catálogo de Configuración › Plugins sale vacío).

| Tarea | Estado |
|---|---|
| 1–6b SQL: parser, posiciones, cambios, archivos, diagrama, edición, bóveda | hechas y probadas a mano |
| 7 MCP `read_schema` / `edit_schema` | hecha |
| 8 SQL en la bienvenida y el CHANGELOG | hecha |
| 9 Manifiesto y versiones | hecha |
| 10 Protocolo y proceso (JSON-RPC por stdio) | hecha |
| 11 Componentes de interfaz | hecha |
| 12 Huecos: secciones, vistas, botones, órdenes, menús, `schema` | hecha y probada a mano con el ejemplo |
| 13 Configuración › Plugins | hecha y probada a mano (instalar, desactivar, desinstalar) |
| 14 Guía `docs/plugins.md` y `examples/plugin-tablas` | hecha; prueba ignorada `example_plugin_lists_tables` pasa |
| 15 Bienvenida, CHANGELOG, revisión final | hecha (autorrevisión, sin subagente) |

## Forma de trabajo

- El usuario pidió **no usar subagentes**: se sigue con `superpowers:executing-plans` en la sesión.
  Al final, una revisión de toda la rama (sin subagente: autorrevisión, anotada como tal).
- Antes de cada commit: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`,
  `cargo test --locked` (hoy: 54 + 285 pruebas y 3 ignoradas, todo en verde).
- Las tareas 8 y 15 registran las funciones en `src/features.rs` y `CHANGELOG.md`.

## Registro (copia de `.superpowers/sdd/…/progress.md`, que git no guarda)

Para retomar en otra máquina con las herramientas de superpowers, copia este bloque a
`.superpowers/sdd/2026-12-16-sql-y-plugins/progress.md`.

```text
# SDD ledger — plan: docs/superpowers/plans/2026-12-16-sql-y-plugins.md

Spec: decisiones en la sección «Decisiones» del propio plan (conversación 2026-12-16). Rama: version-1.4.0. Plan commit: see git log.

## Pre-flight scan
| Tareas | Produce → consume | Hallazgo |
|---|---|---|
| 1→2,3,5,7 | Schema/Table/Column/Relation, parse() | coherente |
| 2→3 | layout::read/write/auto, Positions | coherente (Move usa layout::write) |
| 3→5,6,7 | SchemaEdit, ColumnSpec, apply, SqlError | coherente; T7 usa serde de SchemaEdit |
| 4→5,12 | vault_has_sql, Tab::is_sql, list() en workspace.rs:48 | T12 vuelve a tocar workspace.rs:48 (extensiones de plugins) — secuencial, ok |
| 5→6 | SchemaMap, SchemaEvent, route::Card | coherente |
| 6→12 | menú contextual de schema_map.rs | T12 después de T6 — ok |
| 7→10 | split/join de src/mcp.rs pasan a pub(crate) en T10 | ok |
| 9→10,11,12,13 | Manifest, Permission, Contributes, check | coherente |
| 10→12 | Host, ToPlugin, HostError | Registry::send devuelve Task<Result<Value,HostError>> — ok |
| 11→12 | Node, render, PluginEvent | ok |
| 13 | update.rs curl/fetch/sum_of pub(crate) | ok |
| T1 interna | prueba de 200 ms en debug | posible fragilidad (ver Ruling 1) |
| T8/T15 vs Global «features en el mismo cambio» | features se registran al final de cada parte | Ruling 2 |
| Global «clippy en Linux» | máquina Windows | Ruling 3 |
| demás tareas | texto coherente consigo mismo | ok |

Ruling 1: T1 `skips_big_insert_dumps_quickly` usa 200 ms con `cfg!(debug_assertions)` → 2 s en debug, 200 ms en release — las pruebas corren en debug y un umbral de release sería frágil — si es errado, la prueba no detecta regresiones pequeñas.
Ruling 2: registrar features/CHANGELOG en T8 y T15 en lugar de en cada tarea — todo va en la misma PR antes de fusionar y la prueba solo exige el apartado de versión — coste: commits intermedios sin entrada en la bienvenida.
Ruling 3: el código específico de sistema lleva `cfg`/`cfg_attr(..., allow(dead_code))`; el revisor vigila funciones usadas solo bajo un cfg — no hay clippy de Linux local — coste: CI de Linux puede fallar y se arregla en la ronda final.

## Tasks
T1: BASE e7dff4c, implementer agent a175b716e033e5018 (sonnet) dispatched
T1: implementer DONE_WITH_CONCERNS 425156c (allow dead_code+unused_imports; no $$/# comments; multi-FK ALTER shares span → note for T3). Reviewer a3aac33d656fd54de dispatched.
T1 review: Needs fixes — Important: (1) skip_default panic on `DEFAULT 1.` / `DEFAULT 'x'::`; (2) MySQL backslash escapes in strings.
Task 1: minor (deferred): unused_imports allow broader than ruling
Task 1: minor (deferred): no `#` comments / `$$` dollar quoting / E'' strings
Task 1: minor (deferred): multi-FK ALTER shares one span (T3 DropRelation must not delete sibling FKs)
Task 1: minor (deferred): unfinished-text test light; add non-ASCII identifiers
Ruling: T1 backslash escapes on in all ' strings — mysqldump O\'Brien is common, PG literals ending in backslash are rare in DDL files — cost: a PG 'C:\' literal may mis-split until next quote.
Task 1: fix round 1/5 (2 addressed, 0 open; commits 425156c..27a8297)
Task 1: complete (commits e7dff4c..27a8297, review clean)
Task 2: dispatched (base 27a8297, implementer a39f8c957a84462ec, sonnet)
Task 2: minor (deferred): auto() starts each column at y=0 ignoring known tables -> new table can overlap a known one (carry to T5)
Task 2: minor (deferred): f32 positions serialize as widened f64 (100.30000305...); round before writing; NaN -> null dropped
Task 2: minor (deferred): two layout lines -> only first replaced/read
Task 2: minor (deferred): cycle test only asserts len==2
Task 2: minor (deferred): no RED run captured (TDD evidence gap)
Task 2: fix round 1/5 (1 addressed, 0 open; commits dd7273a..1673992)
Task 2: minor (deferred): exponential remains when one big cycle spans a fan-out ladder (SCC/Tarjan would fix)
Task 2: complete (commits 27a8297..1673992, review clean)
Task 3: dispatched (base 1673992, implementer a807f31bcbfe6328e, sonnet)
Ruling: T3 AddTable template `id INTEGER PRIMARY KEY`, case-insensitive existence, DropColumn drops its relations, AlterColumn rename updates relations, DropRelation keeps sibling FKs in a shared ALTER — brief silent; cost if wrong: small rewrite of edit.rs
Executor change: user asked to stop using subagents (2026-12-16); continuing inline with executing-plans; final review will be a self-review
Task 3: Ruling: DropTable also removes the table's layout key — consistent with RenameTable updating it — cost: none
Task 3: Ruling: inline FKs re-render as column-level REFERENCES; rewritten ALTERs get fk_<t>_<c> names — original constraint names lost only on statements we rewrite
Task 3: minor (deferred): an ALTER mixing FK and non-FK clauses (ADD COLUMN + FK) loses the non-FK clauses if one of its FKs changes
Task 3: complete (commits 1673992..9757c88, tests: cargo test --locked → 44 + 228 passed, fmt/clippy clean)
Task 4: Ruling: SQL opens in the Markdown editor in a forced-raw 'code' mode (TextInput::code: plain text, mono, no Markdown colors) instead of input::new — input::new is a single-line field — cost: Markdown typing helpers may still act in raw mode
Task 4: Ruling: vault_has_sql takes cx (needs it to search in the background) and is allow(dead_code) until T5
Task 4: Ruling: header::peek skips SQL (no reading content before opening); renaming a SQL keeps its extension (controls::file_name)
Task 4: minor (deferred): raw/preview toggle buttons still show on a SQL tab (raw toggle is a no-op; the preview split would render SQL as Markdown)
Task 4: minor (deferred): in-app delete of the last SQL does not invalidate vault_has_sql (only outside.rs listing changes do)
Task 4: complete (commits 9757c88..9fc8efc, tests: cargo test --locked → 44 + 230 passed; manual: opened tienda.sql, typed, saved to disk, Ctrl+Z reverted and saved)
Task 5: Ruling: SchemaEvent also has Step(bool) so Ctrl+Z/Ctrl+Y in the diagram undo/redo in the tab's editor (the map has the focus, not the editor) — brief listed only Edit
Task 5: Ruling: added TextInput::replace_all (one undo step) and step_back; diagram edits go through them so they enter undo and the normal save path
Task 5: Ruling: diagram view is dropped when returning to code (lighter; rebuilt on demand); Move rounds positions to whole units (fixes T2 float-noise minor for the UI path)
Task 5: Ruling: card border is fully tinted with the table colour (GPUI has one border colour per element), not only the top 3 px
Task 5: Ruling: "open the search with .sql" uses the command palette (Ctrl+K), where SQL files are listed by full file name and their content is not read
Task 5: Ruling: SQL tabs show a Code/Diagram switch instead of the raw/preview buttons (fixes T4 deferred minor)
Task 5: minor (deferred): new table placed by auto() may overlap known ones (T2 minor) — visible in the diagram
Task 5: complete (commits 9fc8efc..534758a, tests: cargo test --locked → 44 + 234 passed; manual: shop example renders like the reference, dragging categorias wrote the layout comment, Ctrl+Z restored the file, Code button returns to the editor)
Task 6: PARTIAL (commit above): hit_column/hit_relation/free_name + tests, "+ Tabla" button, link handles on hover + drag-to-relate (AddRelation), click line to select + Supr/Retroceso DropRelation, SqlError -> announce. MISSING: card `more` menu (Renombrar / Añadir columna / Borrar tabla con confirmación), double-click column editor (nombre, tipo con sugerencias, PK, nulo, Guardar/Quitar) -> put in src/workspace/schema_edit.rs as #[path] submodule of schema_map; manual check not done.
Task 6: Ruling: «Añadir columna» añade directamente `columna` (text, nulo) con nombre libre y se edita con doble clic — más corto que un campo y coherente con «+ Tabla» — coste: un paso más para nombrarla
Task 6: Ruling: la prueba a mano de la tarea 6 se hace junto con la de la 6b, con la app abierta una vez — ahorra un arranque — coste: un fallo de la 6 se ve más tarde
Task 6: complete (commits 534758a..e3866bd, tests: cargo test --locked → 54 + 241 passed, fmt/clippy clean; manual pending with 6b)
Task 6b: Ruling: la vista de la bóveda es un modo de SchemaMap (vault_schema.rs como submódulo) en vez de una entidad aparte — reutiliza dibujo, gestos y popovers sin extraer código — coste: SchemaMap crece
Task 6b: Ruling: con dos tablas del mismo nombre en archivos distintos, los cambios van a la primera — raro y el diagrama no los distingue por nombre — coste: un cambio puede ir al archivo equivocado
Task 6b: Ruling: renombrar en la bóveda reescribe también las FK de los demás archivos (vault::changes) y todo es un solo paso de deshacer — la regla de RenameTable del plan lo pide — coste: ninguno
Task 6b: Ruling: crear nueva_tabla.sql no entra en el deshacer de la vista — borrar un archivo con Ctrl+Z sería sorprendente — coste: hay que borrarla a mano
Task 6b: Ruling: arreglado el minor diferido de T2 (auto pisaba tablas conocidas) porque en la bóveda se veía — prueba new_tables_do_not_cover_known_ones RED→GREEN
Task 6b: minor (deferred): un popover cerca del borde inferior queda un poco cortado (el tope usa 120 px fijos)
Task 6b: minor (deferred): editar un SQL en su pestaña con el diagrama de la bóveda abierto no lo refresca hasta el siguiente cambio de fuera o del diagrama
Task 6b: minor (deferred): una clave vieja (tras renombrar) queda en .yggdrasil-diagrama.json
Task 6 + 6b: manual check done (debug .app): diagrama unido con FK entre archivos, filtro PostgreSQL, + Tabla crea nueva_tabla.sql, relación entre archivos escribe el ALTER en tienda.sql, Ctrl+Z la quita, renombrar users→usuarios cambia users.sql y posts.pgsql y conserva la posición, doble clic en email → varchar(255) por sugerencia, dos Ctrl+Z restauran ambos archivos byte a byte, mover tarjeta, Borrar tabla con confirmación
Task 6b: complete (commits e3866bd..349df7f, tests: cargo test --locked → 54 + 248 passed, fmt/clippy clean)
Task 7: Ruling: render_table no la necesita el MCP (read_schema devuelve JSON, edit_schema usa apply) — queda #[cfg(test)] en vez de allow(dead_code) — si un plugin la quiere, se quita el cfg
Task 7: Ruling: la op «move» no se anuncia en la descripción de edit_schema (es la posición del diagrama, no esquema) pero se acepta — coste nulo
Task 7: complete (commits db92c67..7d800b2, tests: cargo test --locked → 54 + 253 passed, fmt/clippy clean)
Task 8: complete (commits 7d800b2..3393be3, tests: cargo test --locked features → 3 passed; suite 54 + 253, fmt/clippy clean)
Task 9: Ruling: los iconos desconocidos se cambian por spark en load(), no en check() (check recibe &Manifest) — coste: quien llame a check sin load ve iconos sin normalizar
Task 9: Ruling: los ids se comprueban únicos dentro de cada hueco, no entre huecos (un botón y un comando pueden compartir id) — si se quería unicidad global, un plugin podría confundir eventos de dos huecos
Task 9: Ruling: #![allow(dead_code)] en src/plugins/mod.rs hasta que la tarea 12 use las piezas — se quita en la tarea 12
Task 9: complete (commits 3393be3..977f60b, tests: cargo test --locked plugins:: → 7 passed; suite 54 + 260, fmt/clippy clean)
Task 10: Ruling: vault:write no implica vault:read (leer y listar piden vault:read) — un plugin que solo escribe debe pedir los dos; coste: manifiestos algo más largos
Task 10: Ruling: Host es síncrono; el hilo de fondo por plugin y el canal con la interfaz van en el registro (tarea 12) — el plan los pone en host.rs, pero el registro es quien los usa
Task 10: Ruling: vault/write usa outside::save (une con cambios ajenos) o outside::restore si el archivo es nuevo, sin apunte en el historial del MCP — si se quiere deshacer lo de un plugin, falta ese apunte
Task 10: complete (commits 977f60b..4b41fc7, tests: cargo test --locked plugins::host → 6 passed; suite 54 + 266, fmt/clippy clean)
Task 11: Ruling: view::render recibe también &App (drawing::view lo necesita para los gráficos) — firma distinta a la del plan
Task 11: Ruling: Field se dibuja como caja de solo lectura (valor o marcador, puntos si es secreto); un formulario envía los valores que trae el árbol — editar texto exige entidades TextInput que viven en la pestaña (tarea 12); coste: los plugins no reciben texto escrito hasta entonces
Task 11: Ruling: Table usa columnas fijas de 140 px con barra horizontal, no el componente de tablas de las notas (vive dentro del editor Markdown y no se puede reutilizar suelto) — aspecto parecido, no idéntico
Task 11: nota: la prueba extra forms_send_the_values_of_their_fields se escribió con el código, no antes (no se vio fallar)
Task 11: complete (commits 4b41fc7..b874c43, tests: cargo test --locked plugins::ui → 4 passed; suite 54 + 271, fmt/clippy clean)
Task 12: Ruling: cada plugin tiene un Host tras Arc<Mutex<>> y cada petición va en cx.background_executor(), sin hilo propio por plugin — la interfaz nunca espera; coste: peticiones a un mismo plugin van en fila
Task 12: Ruling: un proceso por plugin y bóveda; cambiar de bóveda cierra el anterior y lanza otro con su initialize
Task 12: Ruling: punto de extensión schema: contributes.schema [{extensions}] y método schema/read {files} que devuelve el JSON de read_schema con "file" por tabla; esas tablas se dibujan en el diagrama de la bóveda y editarlas da SqlError::FromPlugin — prueba tables_from_plugins_are_drawn_but_not_edited
Task 12: Ruling: las entradas de contexto «column» van en el editor de columna (doble clic), no en un menú propio: el diagrama no tiene menú por columna
Task 12: Ruling: los archivos con extensiones reclamadas se listan vía un RwLock global (EXTENSIONS) porque list() no recibe cx
Task 12: Ruling: #[allow(dead_code)] temporal en Manifest y SettingSpec hasta la página de la tarea 13
Task 12: nota: la comprobación a mano (sección «Tablas», proceso solo tras desplegar) se hace con el plugin de ejemplo de la tarea 14
Task 12: complete (commits b874c43..371caaf, tests: cargo test --locked plugins::registry → 4 passed, sql::vault → 7 passed; suite 54 + 276, fmt/clippy clean)
Task 13: Ruling: from_archive/from_catalog se parten en stage_archive/stage_catalog (abren y comprueban, sin instalar) + from_folder, para enseñar los permisos antes de copiar nada — los nombres del plan no existen como tales
Task 13: Ruling: todos los ajustes de un plugin (no solo los Secret) van en plugins/<id>/settings.json; al actualizar se conservan settings.json y log.txt
Task 13: Ruling: los campos Secret empiezan vacíos y no enseñan lo guardado (TextInput no tiene modo contraseña) — coste: no se ve si ya hay una clave guardada
Task 13: Ruling: instalar activa el plugin (el usuario ya confirmó los permisos)
Task 13: Ruling: el catálogo marca en gris lo que pide otra API u otra versión de Yggdrasil (usa los campos yggdrasil/api de Entry)
Task 13: complete (commits 371caaf..c7518ca, tests: cargo test --locked plugins::install → 6 passed; suite 54 + 282, fmt/clippy clean)
Task 13: Final-like fix (revisión de seguridad automática): settings.json del plugin con 0600 en Unix — plugin_settings_are_only_for_their_owner RED→GREEN
Task 14: Ruling: en Windows el ejemplo se lanza con run.cmd (Python no se ejecuta solo); en macOS/Linux main.py es ejecutable con shebang
Task 14: complete (commits 7bb235b..f783bd8, tests: cargo test --locked -- --ignored example_plugin_lists_tables → 1 passed (RED antes: sin plugin.json))
Task 15: features + CHANGELOG (f783bd8..8274a67); fmt/clippy clean; cargo test --locked → 54 + 283 passed, 3 ignored
Task 15: prueba a mano (app de depuración, YGGDRASIL_DATA apartado): plugin de ejemplo no arranca hasta desplegar «Tablas»; lista tablas; clic → vista Columnas; desactivar quita la sección y cierra el proceso; desinstalar e instalar desde carpeta funcionan
Task 15: Ruling: los permisos van en su propia línea en la confirmación (se recortaban tras la descripción) — visto a mano, sin prueba automática (vista GPUI) — coste: ninguno
Task 15: Ruling: un catálogo 404 es catálogo vacío (el repo edgarbuva/yggdrasil-plugins aún no existe) — a_missing_catalog_is_an_empty_catalog RED→GREEN — coste: si el repo cambia de nombre, el catálogo se verá vacío sin error
Task 15: fixes (8274a67..8076c91); suite 54 + 284 passed, 3 ignored; fmt/clippy clean
Final review: self-review (no subagent tool)
Final: fixed paquete .tar.gz con enlace simbólico/duro escribía fuera de la carpeta temporal al abrirlo (antes de confirmar) — archives_with_links_are_rejected_before_opening RED→GREEN, suite 54 + 285
Final: minor (deferred): el aviso «Desinstalado «tablas-sql»» enseña el id y no el nombre
Final: minor (deferred): la cabecera de una sección de plugin no es un botón accesible (VoiceOver no la pulsa)
RAM: bóveda sin SQL ni plugins, release, phys_footprint — 1.3.2: 39 MB; 1.4.0: 39–40 MB (margen ±5 MB cumplido)
```

# Progreso: SQL básico y plugins (1.4.0)

Plan: [2026-12-16-sql-y-plugins.md](2026-12-16-sql-y-plugins.md). Rama `version-1.4.0`, PR #31 (sin fusionar).

## Dónde me quedé (16/12/2026, noche)

Siguiente: **tarea 7** (MCP `read_schema` / `edit_schema`). Las notas de la tarea 6 de abajo ya están hechas.

| Tarea | Estado |
|---|---|
| 1 Parser de DDL | hecha y revisada |
| 2 Posiciones en el comentario `-- yggdrasil:layout` | hecha y revisada |
| 3 Cambios sobre el SQL (`sql::edit::apply`) | hecha |
| 4 Archivos SQL en la bóveda, editor de código | hecha y probada a mano |
| 5 Diagrama (ver, mover, Ctrl+Mayús+G, deshacer) | hecha y probada a mano |
| 6 Edición gráfica | hecha y probada a mano |
| 6b Diagrama de toda la bóveda | hecha y probada a mano |
| 7–15 | sin empezar (la 9–12 debe incluir el punto de extensión `schema` para el plugin de Laravel) |

### Tarea 6: lo que falta

Hecho (commit `7e26b3b`): `hit_column`, `hit_relation` y `free_name` con pruebas; botón «+ Tabla»;
tiradores en cada columna al pasar el puntero, y arrastrar de uno a otra columna crea la relación;
clic en una línea la elige y Supr/Retroceso la borra; los `SqlError` salen con `announce`.

Falta:
- Menú `more` de la tarjeta: «Renombrar» (campo con Enter/Escape → `RenameTable`), «Añadir columna»
  (`AddColumn` con nombre libre) y «Borrar tabla» (pide confirmación → `DropTable`).
- Doble clic en una columna (`MouseDownEvent::click_count == 2` + `hit_column`) abre el editor:
  nombre, tipo con sugerencias (`int`, `bigint`, `varchar(255)`, `text`, `boolean`, `date`,
  `timestamp`, `decimal(10,2)`), PK y nulo; «Guardar» → `AlterColumn`, «Quitar» → `DropColumn`.
- Ponerlo en `src/workspace/schema_edit.rs` como submódulo de `schema_map.rs`
  (`#[path = "schema_edit.rs"] mod schema_edit;`) para acceder a sus campos privados.
- Las teclas de los campos ya llegan a `SchemaMap::key_down`, que ignora lo que no viene del propio
  diagrama (`focus.is_focused`): el Enter/Escape de los popovers se maneja en el contenedor del popover.
- Prueba a mano: crear `nueva_tabla` y relacionar `detalle_pedido.cantidad` con ella (segunda imagen).
  La versión de depuración se lanza con `YGGDRASIL_DATA` apuntando a una carpeta de datos de prueba.

Después, la tarea 6b (diagrama de toda la bóveda, en el plan) y luego la tarea 7 (MCP `read_schema` / `edit_schema`; `sql::edit::render_table` está
lista para ella) y el resto del plan en orden.

## Forma de trabajo

- El usuario pidió **no usar subagentes**: se sigue con `superpowers:executing-plans` en la sesión.
  Al final, una revisión de toda la rama (sin subagente: autorrevisión, anotada como tal).
- Antes de cada commit: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`,
  `cargo test --locked` (hoy: 44 + 237 pruebas, todo en verde).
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
```

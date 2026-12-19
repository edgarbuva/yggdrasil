# Continuar la 1.7.0

Rama `1.7.0`, creada desde `main` tras publicar la 1.6.0. Este archivo dice qué está hecho, qué falta y en qué orden seguir. Se actualiza en cada commit de la rama.

La rama sigue los pendientes del nivel 4 de [continua_1.6.0.md](continua_1.6.0.md): puntos 4 a 11, en el orden de la lista. Las reglas de memoria y rendimiento, el presupuesto de RAM y cómo medirlo siguen siendo los de ese archivo. `Cargo.toml` dice 1.7.0 y el CHANGELOG tiene `## [1.7.0] - sin publicar`; las funciones nuevas llevan `since: "1.7.0"` en `src/features.rs`.

## Estado

| Punto | Qué | Estado |
| --- | --- | --- |
| 4 | Relaciones entre notas | Hecho, con pruebas. Sin probar en la app ni medir la RAM |
| 5 | Consultas vivas (bloque `consulta`) | Hecho, con pruebas. Sin probar en la app ni medir la RAM |
| 6 | Tipos o «supertags» | Sin empezar |
| 7 | Bases: kanban, tarjetas y calendario | Sin empezar |
| 8 | Tableros: JSON Canvas | Sin empezar |
| 9 | Tableros: notas, PDFs y webs | Sin empezar |
| 10 | De tablero a nota | Sin empezar |
| 11 | Captura rápida | Sin empezar |

## 4. Relaciones entre notas

**Hecho (2026-12-19)**, con el diseño propuesto en la 1.6.0:

- `src/bases/expr.rs`: el nodo `Rel(enlace, campo)`. Se escribe `proyecto.estado`, `note.proyecto.estado`, `proyecto.asFile().properties.estado` o `.properties["con espacio"]`. Un solo nivel: `proyecto.cliente.estado` y `proyecto.asFile().name` son errores con posición. `Note::follow` resuelve los enlaces; sin él, una relación vale `null`. `targets()` saca los destinos de un `Value` (enlace, lista de `[[…]]` o texto `[[…]]`, sin lo que va tras «|»). Un enlace da su valor; una lista de enlaces, la lista de valores (aplanada).
- `src/bases/query.rs`: `Follower` se crea solo si un filtro, una columna o una clave de orden siguen relaciones. Resuelve con `links::Names::of_paths` (nombres de la bóveda sin leer las notas, misma regla que el resto de la app) y lee el principio (16 KB) de cada nota enlazada una vez; todo se suelta al acabar la consulta. Las columnas de relación no son editables y `Row::targets` lleva la nota enlazada de cada una. `Table::follows` dice que cualquier guardado de la bóveda puede cambiar la tabla.
- `src/workspace/bases_view.rs`: la celda de una relación es un enlace que abre la nota enlazada; con relaciones, guardar cualquier nota rehace la tabla (no solo las de la carpeta recorrida).
- MCP: `set_property` rechaza un enlace (`[[Nota]]`, solo o en lista) a una nota que no existe, nombrando las que faltan; `query_base` sigue las relaciones con el mismo motor. Descripciones de las dos herramientas al día.
- Pruebas: `relations_follow_one_link`, `link_targets_of_a_value`, `relations_in_columns_filters_and_sort`, `links_in_properties_must_exist_and_bases_follow_them`; la prueba combinatoria del analizador suma las piezas `.asFile()` y `.properties`.
- Documentado en `docs/bases.md` (apartado Relaciones), `docs/guia.md`, `CHANGELOG.md` y `src/features.rs`.

*Pendiente:* probarlo en la app (columna de relación, clic que abre la nota, cambiar el estado del proyecto y ver la tabla rehacerse) y medir la RAM con una Base de 1 000 tareas que enlazan a 50 proyectos. Coste esperado: los nombres de la bóveda y el principio de las notas enlazadas, solo mientras dura la consulta.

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

*Pendiente:* probarlo en la app (insertar con «/», ver la lista, abrir una nota, guardar otra nota que entra o sale de la lista, varias consultas en una nota larga) y medir la RAM. La exclusión de la propia nota al exportar usa la carpeta y el título: una nota con `title` propio podría salir en su propia lista exportada.

## Para retomar

1. Probar los puntos 4 y 5 en la app y medir la RAM; anotar las cifras arriba.
2. Seguir con el punto 6 (tipos o «supertags»).
3. Cada función, al terminar: reglas de memoria y rendimiento (con su medida), `src/features.rs`, `CHANGELOG.md`, la guía (`docs/guia.md`) y, si aplica, el MCP.

## Comprobar

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

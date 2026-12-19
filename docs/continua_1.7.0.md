# Continuar la 1.7.0

Rama `1.7.0`, creada desde `main` tras publicar la 1.6.0. Este archivo dice qué está hecho, qué falta y en qué orden seguir. Se actualiza en cada commit de la rama.

La rama sigue los pendientes del nivel 4 de [continua_1.6.0.md](continua_1.6.0.md): puntos 4 a 11, en el orden de la lista. Las reglas de memoria y rendimiento, el presupuesto de RAM y cómo medirlo siguen siendo los de ese archivo. `Cargo.toml` dice 1.7.0 y el CHANGELOG tiene `## [1.7.0] - sin publicar`; las funciones nuevas llevan `since: "1.7.0"` en `src/features.rs`.

## Estado

| Punto | Qué | Estado |
| --- | --- | --- |
| 4 | Relaciones entre notas | Hecho, con pruebas. Sin probar en la app ni medir la RAM |
| 5 | Consultas vivas (bloque `consulta`) | Sin empezar |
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

## Para retomar

1. Probar el punto 4 en la app y medir la RAM; anotar las cifras arriba.
2. Seguir con el punto 5 (consultas vivas): un bloque `` ```consulta `` es una Base en línea y comparte `bases::query`.
3. Cada función, al terminar: reglas de memoria y rendimiento (con su medida), `src/features.rs`, `CHANGELOG.md`, la guía (`docs/guia.md`) y, si aplica, el MCP.

## Comprobar

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

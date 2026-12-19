# Bases: tabla (nivel 4, punto 3)

Fecha: 2026-12-18. Rama `version-1.6.0`. Plan: [continua_1.6.0.md](../../continua_1.6.0.md), nivel 4, punto 3.

## Intención

Ver y editar en una tabla las notas de una carpeta o una etiqueta, con sus propiedades como columnas, igual que las Bases de Obsidian. Un archivo `.base` guarda la vista. Cambiar una celda cambia la propiedad de esa nota. La IA consulta la misma vista por el MCP y ve lo mismo que la persona.

Es la pieza que reutilizan los puntos siguientes: relaciones (4), consultas vivas (5), tipos (6) y kanban, tarjetas y calendario (7).

## Objetivos

- Leer los `.base` de Obsidian (subconjunto de abajo) y que un `.base` creado en Yggdrasil se abra en Obsidian.
- Tabla editable de propiedades de las notas, con orden y filtros del archivo.
- MCP: `query_base` y `create_base`.
- Formato documentado (`docs/bases.md`).

## No objetivos (por ahora)

- Vistas kanban, tarjetas y calendario: punto 7. Se conservan en el archivo y se avisa de que aún no se ven.
- Seguir relaciones (`proyecto.estado`): punto 4.
- `formulas`, `summaries`, `groupBy`: se conservan en el archivo, no se calculan, y se avisa.
- Editar la definición desde la tabla (añadir columnas o filtros con botones). Se edita el YAML.

## Anti-objetivos

- **Filtrar mal en silencio.** Una expresión que no se entiende no se ignora ni se da por cierta: la vista enseña el error con la expresión y no lista filas.
- **Estropear el archivo.** Yggdrasil no reescribe un `.base` que no creó; lo que no entiende queda tal cual.
- **Romper el presupuesto de memoria** (35 MB con la bóveda en reposo, +10 MB por vista abierta, volver al nivel al cerrar).

## Restricciones

- Las propiedades no están en el índice de la memoria (es opcional y guarda fragmentos de búsqueda). Se leen del disco: los primeros 16 KB de cada nota (`properties::head`), en segundo plano, como «Propiedades de la bóveda».
- Ordenar exige ver todas las notas que cumplen: la consulta es una pasada, y lo paginado es lo que se pinta y lo que devuelve el MCP.
- Todo local, sin red.

## Enfoques considerados

1. **Formato.** Elegido por la persona: **subconjunto del de Obsidian** (YAML). Descartados un JSON propio (Obsidian no lo lee) y un YAML propio sencillo (tampoco compatible).
2. **Lector de YAML.** Elegido por la persona: **`saphyr` 0.4** (Rust puro, YAML 1.2, árbol sin serde, MIT/Apache). Descartados un lector a mano (cada forma de YAML que se escape es un archivo mal abierto) y `serde_yaml_ng` (más pesado y sin ventaja). Se mide cuánto crece el ejecutable.
3. **Dónde se ve.** Decisión del constructor: como los archivos SQL, el `.base` se abre en el editor de código con un conmutador «Tabla / YAML»; la tabla es lo que se ve al abrirlo y se rehace al cambiar el YAML. Así no hace falta un editor de definiciones aparte.

## Subconjunto del formato

```yaml
filters:                       # global; se suma (y) a los de cada vista
  and:
    - file.inFolder("Libros")
    - 'estado != "leído"'
properties:
  estado:
    displayName: Estado
views:
  - type: table
    name: Por leer
    filters:
      or:
        - file.hasTag("novela")
        - 'paginas > 300'
    order: [file.name, autor, estado, paginas]   # columnas, en este orden
    sort:
      - property: paginas
        direction: DESC
    limit: 100
```

- **Claves de arriba:** `filters`, `properties.<clave>.displayName`, `views`. `formulas` y `summaries` se conservan y producen un aviso.
- **Vista:** `type` (solo `table` se ve; otras dan «esta vista aún no se puede ver»), `name`, `filters`, `order`, `sort` (lista de `property` + `direction` `ASC`/`DESC`, como lo escribe Obsidian aunque su ayuda no lo documente), `limit`. `groupBy`, `summaries` y demás se conservan y avisan.
- **Filtros:** una cadena, o un objeto `and` / `or` / `not` con una lista de filtros o cadenas.
- **Expresiones:**
  - Literales: `"texto"` o `'texto'`, números, `true`, `false`.
  - Referencias: `estado` = `note.estado` = `note["estado"]`; `file.name`, `file.basename`, `file.path`, `file.folder`, `file.ext`, `file.size`, `file.mtime`, `file.ctime`, `file.tags`.
  - Operadores: `==`, `!=`, `>`, `>=`, `<`, `<=`, `!`, `&&`, `||` y paréntesis.
  - Funciones: `file.inFolder(c)` (con subcarpetas), `file.hasTag(a, b…)` (con subetiquetas), `file.hasLink(n)`, `file.hasProperty(c)`, `x.contains(y)` (texto o lista), `x.isEmpty()`, `date("AAAA-MM-DD")`, `today()`, `now()`.
  - Comparar: números como números, fechas como fechas, texto sin distinguir mayúsculas, casillas como `true`/`false`; `==` con una lista exige la lista igual (para «contiene», `.contains`). Sin la propiedad, la comparación es falsa salvo `!=`.
  - Lo demás (aritmética, duraciones como `"1 week"`, `if`, métodos de lista…) es un error con la expresión y la posición.
- **Sin `order`:** `file.name` y las propiedades que aparecen en las filas, por orden de aparición, hasta 8.

## Cómo se construye

### Motor `src/bases.rs` (sin GPUI)

- `Base::parse(yaml) -> Result<Base, String>`: definición, vistas y avisos. Un YAML que no se lee es un error con la línea.
- `Expr::parse(&str) -> Result<Expr, String>` y `Expr::eval(&Row) -> bool`.
- `query(root, &Base, view: Option<&str>) -> Result<Table, String>`: recorre las notas (`properties::notes`; si el filtro global exige `file.inFolder("X")` en su nivel `and`, solo esa carpeta), lee el principio de cada una y, solo si alguna expresión usa etiquetas o enlaces, la nota entera hasta 256 KB. Guarda de cada fila la ruta y los valores de las columnas y del orden, nada más. Ordena y aplica `limit`.
- `Table { columns: Vec<Column>, rows: Vec<Row>, warnings: Vec<String> }`. Una `Column` sabe si es editable (las propiedades de nota sí, las `file.*` no) y su nombre visible.
- `to_yaml(&Definition)` para `create_base` con una definición en JSON.

### Vista `src/workspace/bases_view.rs`

- Un `.base` aparece en el explorador y en la búsqueda de la paleta, con su icono. Se abre en el editor de código (como SQL) con «Tabla / YAML» arriba; por omisión, Tabla.
- La consulta va al `background_executor` y su `Task` vive en la vista; al cambiar el YAML (con 300 ms de pausa) o al guardar una nota (`Workspace::learn`) se repite. Mientras, se ven las filas anteriores.
- Cabecera: selector de vista (si hay varias), recuento de filas y avisos en una línea discreta; un error de expresión ocupa el lugar de las filas.
- Filas con `uniform_list`: solo se pintan las visibles. Pulsar el nombre abre la nota. Pulsar el título de una columna ordena por ella en esta sesión, sin tocar el archivo.
- Celda editable: al pulsarla, un campo de una línea; ↩ valida con `properties::read` según el tipo de la columna y guarda; Esc cancela. Se escribe como `set_property`: en el editor si la nota está abierta, si no en el disco con `outside::save` (cuenta para el historial de la nota). Un error de tipo se ve bajo la celda.
- «Nueva Base» en la paleta y en el menú de carpeta: crea `Sin título.base` con una vista de tabla de esa carpeta y la abre.

### MCP `src/mcp/bases.rs`

- `query_base { vault, path | definition, view?, limit? = 50, cursor? }` → `{ view, columns, rows: [{ path, values }], total, next_cursor?, warnings }`. `definition` es YAML en texto. Solo lee y pide permiso de lectura. Lee las mismas notas que `search_notes` y `list_properties` (hoy ninguna herramienta del MCP aplica las exclusiones de la memoria; si se añaden, esta también).
- `create_base { vault, path, definition }`: `definition` en YAML (se valida leyéndolo) o como objeto JSON (se convierte a YAML). Nunca pisa; queda en el historial y se deshace con `undo_change`.
- Cambiar una celda es `set_property`.

### Memoria

- La vista guarda solo la tabla (texto de las celdas visibles en el archivo, no las notas). Al cerrar la pestaña o cambiar a YAML se suelta, y se llama a `trim_soon`.
- La consulta no guarda las notas leídas: cada principio se suelta tras sacar sus valores.
- Medida pedida: bóveda de prueba con 40 notas con propiedades y otra con 1 000; abrir, ordenar, editar, cerrar.

### Pruebas

- Motor: lectura del formato (con un `.base` escrito por Obsidian), cada operador y función, avisos, orden, `limit`, columnas por omisión.
- El analizador de expresiones recibe una prueba combinatoria de piezas (comillas, paréntesis, operadores, `ñ`, `\r\n`, tabulaciones) que comprueba que nada hace fallar al programa y que todo error dice su posición.
- MCP en `src/mcp/tests.rs`: consulta paginada, definición al vuelo, `create_base` sin pisar y deshecho, rutas no ASCII, errores.

### Entrega

`src/features.rs` (`since: "1.6.0"`, recorrido), `CHANGELOG.md`, `docs/guia.md`, `docs/bases.md` (el formato) y el plan.

## Lo que queda al constructor

Estilo exacto de la tabla (anchos, tipografía), iconos, textos de los avisos, cómo se ve una celda de lista o de casilla al editarla (texto con comas y casilla que cambia al pulsarla, salvo que algo mejor encaje con `props_view.rs`).

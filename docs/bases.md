# Bases

Una Base es un archivo `.base` que describe una vista de hojas: cuáles entran, qué propiedades salen como columnas y en qué orden. Drasil la abre como una tabla editable; el archivo es YAML y sigue el formato de las Bases de Obsidian, así que las dos apps leen el mismo archivo.

Esta página describe la parte del formato que Drasil entiende hoy. Lo demás no se pierde: se conserva en el archivo tal cual y la tabla avisa arriba de que no se usa.

## Ejemplo

```yaml
filters:
  and:
    - file.inFolder("Libros")
    - 'paginas > 100'
properties:
  paginas:
    displayName: Páginas
views:
  - type: table
    name: Por páginas
    order: [file.name, paginas, estado, leido]
    sort:
      - property: paginas
        direction: DESC
    limit: 50
  - type: table
    name: Pendientes
    filters: estado == "pendiente"
    order: [file.name, estado]
```

## Claves

| Clave | Qué hace |
|-------|----------|
| `filters` | Qué hojas entran en todas las vistas. Una expresión o `and:`, `or:` y `not:` con una lista de filtros (se pueden anidar). |
| `properties.<clave>.displayName` | El título de esa columna. |
| `views` | Las vistas, una por elemento. La tabla enseña la primera; arriba se elige otra. |
| `views[].type` | `table`, `cards`, `kanban` o `calendar` (ver [Vistas](#vistas)). Otro tipo (`list`, `map`…) se conserva y se avisa de que aún no se puede ver. |
| `views[].groupBy` | Kanban: la propiedad que hace las columnas, `estado` o como Obsidian `{ property: estado }`. |
| `views[].groups` | Kanban: las columnas en este orden, aunque no tengan hojas. |
| `views[].date` | Calendario: la propiedad de fecha. Sin ella, la primera columna de fecha. |
| `views[].image` | Tarjetas: la propiedad con la portada. Sin ella, `cover`. |
| `views[].name` | El nombre de la vista. |
| `views[].filters` | Un filtro más, solo para esa vista. Se suma al de arriba. |
| `views[].order` | Las columnas, en orden. `file.name` es el nombre de la hoja. Sin `order` salen el nombre y las propiedades de las hojas. |
| `views[].sort` | Lista de `{ property, direction }`, con `direction` `ASC` o `DESC`. |
| `views[].limit` | Cuántas hojas se enseñan como mucho. La cabecera dice «20 de 340 hojas». |

| `formulas` | Columnas calculadas: un nombre y su cuenta (ver [Fórmulas](#fórmulas)). Se usan como `formula.nombre`. |
| `views[].summaries` | El resumen al pie de cada columna: `paginas: Sum` (ver [Resúmenes](#resúmenes)). |
| `summaries` | Resúmenes propios: un nombre y una cuenta sobre `values`. |
| `views[].cardOrder` | Kanban y tarjetas: las hojas en el orden en que se dejaron al arrastrarlas. Propia de Drasil. |
| `views[].span` | Calendario: `week` enseña una semana. Propia de Drasil. |

Las claves que Drasil no conoce se conservan sin usarse, y la tabla lo avisa.

## Expresiones

- Propiedades por su nombre: `estado`, `note.estado` o `note["con espacio"]`.
- Campos del archivo: `file.name` (con la extensión), `file.basename` (sin ella), `file.path`, `file.folder`, `file.ext`, `file.size`, `file.mtime`, `file.ctime` y `file.tags`.
- Valores: números (`3`, `2.5`), textos entre comillas (`"hecho"` o `'hecho'`), `true`, `false`, `null`, `date("2026-03-01")`, `date("2026-03-01 10:00")`, `today()` y `now()`.
- Comparar: `==`, `!=`, `>`, `>=`, `<`, `<=`. El texto se compara sin mayúsculas. Una propiedad que la hoja no tiene no cumple ninguna comparación salvo `!=`.
- Combinar: `!`, `&&`, `||` y paréntesis.
- Cuentas: `+`, `-`, `*`, `/` y `%`. Con un texto, `+` los junta. Una cuenta con algo que falta, o dividir entre cero, da vacío.
- Fechas: `fecha + "1d"`, `now() - "2 weeks"` (también `M`, `y`, `h`, `m`, o en español: `"3 días"`, `"1 mes"`). Un número suelto son días. Restar dos fechas da los días que hay entre ellas: `(entrega - today()).days`.
- Elegir: `if(paginas > 300, "largo", "corto")`.
- Más funciones: `min(a, b)`, `max(a, b)` y `number("3,5")`; de un número, `round(2)`, `floor()`, `ceil()`, `abs()` y `toFixed(2)`; de un texto, `lower()`, `upper()`, `title()`, `trim()`, `replace("a", "b")`, `startsWith("a")`, `endsWith("a")`, `toString()` y `length`; de una lista, `length`, `join(", ")`, `unique()`, `sum()`, `mean()`, `median()`, `min()` y `max()`; de una fecha, `year`, `month`, `day`, `hour`, `minute`, `date()` y `format("DD/MM/YYYY")`.
- Funciones: `file.inFolder("Libros")` (también sus subcarpetas), `file.hasTag("idea")` (también `idea/sub`; admite varias), `file.hasLink("Nota")`, `file.hasProperty("estado")`, `file.hasText("palabra")` (el texto de la hoja contiene eso, sin mayúsculas; propia de Drasil), `x.contains("y")` (en texto y en listas) y `x.isEmpty()`.

## Consultas en una hoja

Un bloque de código `consulta` dentro de una hoja es una Base en línea: mientras no se edita, se ve como la lista de hojas que cumplen, y se rehace sola al guardar cualquier hoja.

````markdown
```consulta
file.hasTag("idea")
estado != "hecho"
```
````

- Dentro va uno o varios filtros, uno por línea, que tienen que cumplirse todos (las líneas que empiezan por `#` no cuentan), o el YAML entero de una Base (con `filters`, `views`, `order`, `sort`, `limit`, relaciones…).
- Sin vistas, salen todas por nombre. Con `order`, cada hoja enseña también esas columnas: «Una — estado: hecho».
- La hoja que tiene la consulta no sale en su propia lista.
- Se ven las 50 primeras y cuántas más hay. Al pulsar una hoja se abre; al pulsar el resto del recuadro se edita el bloque.
- Se inserta con «/» › **Consulta**.
- Al exportar a HTML, Word o PDF, el bloque sale como la lista que se veía en ese momento (hasta 200 hojas).

## Relaciones

Una propiedad de tipo enlace (`proyecto: "[[Alfa]]"`) apunta a otra hoja, y la Base puede leer las propiedades de esa hoja: `proyecto.estado` es el `estado` de la hoja a la que lleva `proyecto`. También vale la forma de Obsidian, `proyecto.asFile().properties.estado` (o `.properties["con espacio"]`).

- Sirve en columnas (`order: [file.name, proyecto.estado]`), en filtros (`proyecto.estado == "activo"`) y en el orden (`sort`). En `properties.proyecto.estado.displayName` se le da título.
- Una lista de enlaces (`proyectos: ["[[Alfa]]", "[[Beta]]"]`) da la lista de sus valores: `proyectos.estado.contains("parado")`.
- Solo se sigue un nivel: `proyecto.cliente.estado` es un error.
- Si el enlace no lleva a ninguna hoja, o la hoja no tiene esa propiedad, el valor es vacío (`null`).
- La columna de una relación no se edita desde la tabla: pulsarla abre la hoja enlazada, y ahí se cambia.
- Los enlaces se resuelven como en el resto de la app: por nombre, prefiriendo la hoja de la misma carpeta, o por ruta (`[[Proyectos/Alfa]]`). De cada hoja enlazada solo se lee el principio, una vez por consulta.
- La tabla se rehace sola si cambian sus hojas o las enlazadas, también desde otro programa o con Drasil en segundo plano: cada 2 segundos se mira la fecha y el tamaño de esos archivos (hasta 2 000), sin leerlos.

Aún no: `this` y las demás funciones de Obsidian. Una expresión con algo de eso no da una tabla a medias: da un error que dice qué no se entiende y en qué posición.

## Fórmulas

```yaml
formulas:
  total: precio * cantidad
  con iva: (formula.total * 1.21).round(2)
  faltan: (entrega - today()).days
views:
  - type: table
    order: [file.name, precio, cantidad, formula.total, 'formula["con iva"]']
    sort:
      - property: formula.total
        direction: DESC
```

Una fórmula sirve en columnas, filtros, orden y otras fórmulas. No se puede editar en la tabla: se calcula. Si se llama a sí misma, o no se entiende, su columna sale vacía y arriba se dice por qué; en un filtro, es un error. `total` vale también en `properties.formula.total.displayName` para darle otro título.

## Resúmenes

```yaml
summaries:
  con margen: (values.sum() * 1.1).round(2)
views:
  - type: table
    order: [file.name, paginas, leido]
    summaries:
      paginas: Average
      leido: Checked
```

Salen al pie de la tabla y cuentan las hojas que se ven, después de `limit`. De serie, con los nombres de Obsidian: `Sum`, `Average`, `Median`, `Min`, `Max`, `Range`, `Stddev`, `Earliest`, `Latest`, `Checked`, `Unchecked`, `Filled`, `Empty` y `Unique`.

## Vistas

```yaml
views:
  - type: kanban
    name: Tablero
    groupBy: estado
    groups: [pendiente, en curso, hecho]
    order: [file.name, fecha]
  - type: cards
    name: Fichas
  - type: calendar
    name: Mes
    date: fecha
```

- **Kanban**: una columna por cada valor de `groupBy`. Primero las de `groups`, aunque estén vacías; luego las demás por orden alfabético; al final «Sin valor», si alguna hoja no lo tiene. Mayúsculas y minúsculas caen en la misma columna. Arrastrar una tarjeta a otra columna, o pulsar sus flechas, cambia la propiedad en su hoja (en «Sin valor», la quita). No se mueven de columna las tarjetas de una `file.*`, de una fórmula ni de una relación. Soltar una tarjeta encima de otra la deja delante; también se sube y se baja con sus flechas. El «+» de una columna crea una hoja ya con ese valor.
- **Tarjetas**: una ficha por hoja, con su portada (un color, un degradado o una imagen de la rama en `cover`) y su icono. Se ordenan arrastrándolas.
- **Calendario**: un mes o una semana, con cada hoja en el día de su fecha (`AAAA-MM-DD`, con hora o sin ella). Se pasa de mes o de semana con las flechas; el «+» de un día crea una hoja con esa fecha; «Hoy» vuelve al actual. Arriba se cuentan las hojas sin fecha.
- En las tres, las tarjetas enseñan las columnas de `order` que tienen valor, y pulsar el nombre abre la hoja. Como mucho se pintan 50 tarjetas por columna o vista, y 3 hojas por día del mes o 12 por día de la semana; el resto se cuenta.

El orden de las tarjetas se guarda en el `.base` (`cardOrder`), no en las hojas: moverlas no toca ningún archivo más. Las que no están en la lista van detrás, en el orden de la vista. Si se cambia el nombre de una hoja, vuelve al final.

## Con botones

Arriba a la derecha, sin escribir YAML:

- **Columnas**: las que se ven (al pulsarlas se quitan), las propiedades de la rama y los datos del archivo para añadirlas, y una fórmula nueva con su nombre y su cuenta.
- **Condiciones**: las de la vista, que se quitan al pulsarlas, y otra nueva: qué propiedad, cómo se compara y con qué valor. Las de `filters` de arriba, comunes a todas las vistas, se cambian en el YAML.
- **Vistas**: una nueva (tabla, tarjetas, kanban o calendario) y, en un kanban o un calendario, por qué propiedad se reparte.
- **Hoja nueva**: nace en la carpeta de la Base con lo que piden sus condiciones (`estado == "pendiente"` le pone ese estado, `file.hasTag("libro")` esa etiqueta).
- Al pie de cada columna de una tabla, **Resumir**.

Cada botón cambia solo su parte del archivo: los comentarios y el resto del YAML quedan igual, y se deshace con ⌘Z desde el YAML. Si el archivo está escrito en una sola línea, se reescribe entero.

## Orden y edición

- Pulsar el título de una columna ordena por ella; otro clic, al revés. Es solo para esa sesión: el archivo no cambia.
- Al ordenar, los valores vacíos van siempre al final, y los de otro tipo que el de la mayoría de la columna, justo antes.
- Pulsar el nombre abre la hoja. Pulsar una celda de propiedad la edita: Intro guarda en la hoja y Escape cancela. Un valor que no vale para el tipo de la columna (un número con letras, una fecha que no es AAAA-MM-DD) no se guarda y se ve el motivo arriba. Vaciar la celda quita la propiedad. Una casilla cambia con un clic.
- Si la hoja está abierta, el cambio va a su editor, con lo que no se haya guardado aún.

## Desde la IA

El servidor MCP tiene `query_base` (las filas de una Base, guardada o al vuelo, por páginas; con `type` de la vista, y en un kanban `group_by` con cada columna y su número de hojas y el `group` de cada fila; en un calendario, el día de cada fila en `group`; con resúmenes, `summaries` con el de cada columna) y `create_base` (crea un `.base` sin pisar ninguno; se deshace con `undo_change`). Para cambiar una celda, `set_property` en esa hoja; si el valor es un enlace (`[[Nota]]`, solo o en una lista), tiene que llevar a una hoja que exista. `query_base` sigue las relaciones igual que la tabla, y su `definition` se lee como un bloque `consulta` (filtros sueltos o YAML): la IA puede probar una consulta antes de escribirla en la hoja con `edit_note`.

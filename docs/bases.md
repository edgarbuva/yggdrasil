# Bases

Una Base es un archivo `.base` que describe una vista de notas: cuáles entran, qué propiedades salen como columnas y en qué orden. Yggdrasil la abre como una tabla editable; el archivo es YAML y sigue el formato de las Bases de Obsidian, así que las dos apps leen el mismo archivo.

Esta página describe la parte del formato que Yggdrasil entiende hoy. Lo demás no se pierde: se conserva en el archivo tal cual y la tabla avisa arriba de que no se usa.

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
| `filters` | Qué notas entran en todas las vistas. Una expresión o `and:`, `or:` y `not:` con una lista de filtros (se pueden anidar). |
| `properties.<clave>.displayName` | El título de esa columna. |
| `views` | Las vistas, una por elemento. La tabla enseña la primera; arriba se elige otra. |
| `views[].type` | `table`, `cards`, `kanban` o `calendar` (ver [Vistas](#vistas)). Otro tipo (`list`, `map`…) se conserva y se avisa de que aún no se puede ver. |
| `views[].groupBy` | Kanban: la propiedad que hace las columnas, `estado` o como Obsidian `{ property: estado }`. |
| `views[].groups` | Kanban: las columnas en este orden, aunque no tengan notas. |
| `views[].date` | Calendario: la propiedad de fecha. Sin ella, la primera columna de fecha. |
| `views[].image` | Tarjetas: la propiedad con la portada. Sin ella, `cover`. |
| `views[].name` | El nombre de la vista. |
| `views[].filters` | Un filtro más, solo para esa vista. Se suma al de arriba. |
| `views[].order` | Las columnas, en orden. `file.name` es el nombre de la nota. Sin `order` salen el nombre y las propiedades de las notas. |
| `views[].sort` | Lista de `{ property, direction }`, con `direction` `ASC` o `DESC`. |
| `views[].limit` | Cuántas notas se enseñan como mucho. La cabecera dice «20 de 340 notas». |

Se conservan sin usarse: `formulas`, `summaries`, `groupBy` y las claves que Yggdrasil no conoce.

## Expresiones

- Propiedades por su nombre: `estado`, `note.estado` o `note["con espacio"]`.
- Campos del archivo: `file.name` (con la extensión), `file.basename` (sin ella), `file.path`, `file.folder`, `file.ext`, `file.size`, `file.mtime`, `file.ctime` y `file.tags`.
- Valores: números (`3`, `2.5`), textos entre comillas (`"hecho"` o `'hecho'`), `true`, `false`, `null`, `date("2026-03-01")`, `date("2026-03-01 10:00")`, `today()` y `now()`.
- Comparar: `==`, `!=`, `>`, `>=`, `<`, `<=`. El texto se compara sin mayúsculas. Una propiedad que la nota no tiene no cumple ninguna comparación salvo `!=`.
- Combinar: `!`, `&&`, `||` y paréntesis.
- Funciones: `file.inFolder("Libros")` (también sus subcarpetas), `file.hasTag("idea")` (también `idea/sub`; admite varias), `file.hasLink("Nota")`, `file.hasProperty("estado")`, `file.hasText("palabra")` (el texto de la nota contiene eso, sin mayúsculas; propia de Yggdrasil), `x.contains("y")` (en texto y en listas) y `x.isEmpty()`.

## Consultas en una nota

Un bloque de código `consulta` dentro de una nota es una Base en línea: mientras no se edita, se ve como la lista de notas que cumplen, y se rehace sola al guardar cualquier nota.

````markdown
```consulta
file.hasTag("idea")
estado != "hecho"
```
````

- Dentro va uno o varios filtros, uno por línea, que tienen que cumplirse todos (las líneas que empiezan por `#` no cuentan), o el YAML entero de una Base (con `filters`, `views`, `order`, `sort`, `limit`, relaciones…).
- Sin vistas, salen todas por nombre. Con `order`, cada nota enseña también esas columnas: «Una — estado: hecho».
- La nota que tiene la consulta no sale en su propia lista.
- Se ven las 50 primeras y cuántas más hay. Al pulsar una nota se abre; al pulsar el resto del recuadro se edita el bloque.
- Se inserta con «/» › **Consulta**.
- Al exportar a HTML, Word o PDF, el bloque sale como la lista que se veía en ese momento (hasta 200 notas).

## Relaciones

Una propiedad de tipo enlace (`proyecto: "[[Alfa]]"`) apunta a otra nota, y la Base puede leer las propiedades de esa nota: `proyecto.estado` es el `estado` de la nota a la que lleva `proyecto`. También vale la forma de Obsidian, `proyecto.asFile().properties.estado` (o `.properties["con espacio"]`).

- Sirve en columnas (`order: [file.name, proyecto.estado]`), en filtros (`proyecto.estado == "activo"`) y en el orden (`sort`). En `properties.proyecto.estado.displayName` se le da título.
- Una lista de enlaces (`proyectos: ["[[Alfa]]", "[[Beta]]"]`) da la lista de sus valores: `proyectos.estado.contains("parado")`.
- Solo se sigue un nivel: `proyecto.cliente.estado` es un error.
- Si el enlace no lleva a ninguna nota, o la nota no tiene esa propiedad, el valor es vacío (`null`).
- La columna de una relación no se edita desde la tabla: pulsarla abre la nota enlazada, y ahí se cambia.
- Los enlaces se resuelven como en el resto de la app: por nombre, prefiriendo la nota de la misma carpeta, o por ruta (`[[Proyectos/Alfa]]`). De cada nota enlazada solo se lee el principio, una vez por consulta.
- La tabla se rehace sola si cambian sus notas o las enlazadas, también desde otro programa o con Yggdrasil en segundo plano: cada 2 segundos se mira la fecha y el tamaño de esos archivos (hasta 2 000), sin leerlos.

Aún no: aritmética (`precio * 2`), fórmulas, `if()`, `this` y las demás funciones de Obsidian. Una expresión con algo de eso no da una tabla a medias: da un error que dice qué no se entiende y en qué posición.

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

- **Kanban**: una columna por cada valor de `groupBy`. Primero las de `groups`, aunque estén vacías; luego las demás por orden alfabético; al final «Sin valor», si alguna nota no lo tiene. Mayúsculas y minúsculas caen en la misma columna. Arrastrar una tarjeta a otra columna, o pulsar sus flechas, cambia la propiedad en su nota (en «Sin valor», la quita). No se mueven las tarjetas de una columna `file.*`, de una fórmula ni de una relación.
- **Tarjetas**: una ficha por nota, con su portada (un color o degradado de `cover`; una imagen solo se marca, no se carga) y su icono.
- **Calendario**: un mes, con cada nota en el día de su fecha (`AAAA-MM-DD`, con hora o sin ella). Se pasa de mes con las flechas; «Hoy» vuelve al actual. Arriba se cuentan las notas sin fecha.
- En las tres, las tarjetas enseñan las columnas de `order` que tienen valor, y pulsar el nombre abre la nota. Como mucho se pintan 50 tarjetas por columna o vista, y 3 notas por día; el resto se cuenta.

## Orden y edición

- Pulsar el título de una columna ordena por ella; otro clic, al revés. Es solo para esa sesión: el archivo no cambia.
- Al ordenar, los valores vacíos van siempre al final, y los de otro tipo que el de la mayoría de la columna, justo antes.
- Pulsar el nombre abre la nota. Pulsar una celda de propiedad la edita: Intro guarda en la nota y Escape cancela. Un valor que no vale para el tipo de la columna (un número con letras, una fecha que no es AAAA-MM-DD) no se guarda y se ve el motivo arriba. Vaciar la celda quita la propiedad. Una casilla cambia con un clic.
- Si la nota está abierta, el cambio va a su editor, con lo que no se haya guardado aún.

## Desde la IA

El servidor MCP tiene `query_base` (las filas de una Base, guardada o al vuelo, por páginas; con `type` de la vista, y en un kanban `group_by` con cada columna y su número de notas y el `group` de cada fila; en un calendario, el día de cada fila en `group`) y `create_base` (crea un `.base` sin pisar ninguno; se deshace con `undo_change`). Para cambiar una celda, `set_property` en esa nota; si el valor es un enlace (`[[Nota]]`, solo o en una lista), tiene que llevar a una nota que exista. `query_base` sigue las relaciones igual que la tabla, y su `definition` se lee como un bloque `consulta` (filtros sueltos o YAML): la IA puede probar una consulta antes de escribirla en la nota con `edit_note`.

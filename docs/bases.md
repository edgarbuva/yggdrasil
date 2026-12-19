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
| `views[].type` | Solo `table`. Otro tipo (`cards`, `list`…) se conserva y la tabla avisa de que aún no se puede ver. |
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
- Funciones: `file.inFolder("Libros")` (también sus subcarpetas), `file.hasTag("idea")` (también `idea/sub`; admite varias), `file.hasLink("Nota")`, `file.hasProperty("estado")`, `x.contains("y")` (en texto y en listas) y `x.isEmpty()`.

## Relaciones

Una propiedad de tipo enlace (`proyecto: "[[Alfa]]"`) apunta a otra nota, y la Base puede leer las propiedades de esa nota: `proyecto.estado` es el `estado` de la nota a la que lleva `proyecto`. También vale la forma de Obsidian, `proyecto.asFile().properties.estado` (o `.properties["con espacio"]`).

- Sirve en columnas (`order: [file.name, proyecto.estado]`), en filtros (`proyecto.estado == "activo"`) y en el orden (`sort`). En `properties.proyecto.estado.displayName` se le da título.
- Una lista de enlaces (`proyectos: ["[[Alfa]]", "[[Beta]]"]`) da la lista de sus valores: `proyectos.estado.contains("parado")`.
- Solo se sigue un nivel: `proyecto.cliente.estado` es un error.
- Si el enlace no lleva a ninguna nota, o la nota no tiene esa propiedad, el valor es vacío (`null`).
- La columna de una relación no se edita desde la tabla: pulsarla abre la nota enlazada, y ahí se cambia.
- Los enlaces se resuelven como en el resto de la app: por nombre, prefiriendo la nota de la misma carpeta, o por ruta (`[[Proyectos/Alfa]]`). De cada nota enlazada solo se lee el principio, una vez por consulta.

Aún no: aritmética (`precio * 2`), fórmulas, `if()`, `this` y las demás funciones de Obsidian. Una expresión con algo de eso no da una tabla a medias: da un error que dice qué no se entiende y en qué posición.

## Orden y edición

- Pulsar el título de una columna ordena por ella; otro clic, al revés. Es solo para esa sesión: el archivo no cambia.
- Al ordenar, los valores vacíos van siempre al final, y los de otro tipo que el de la mayoría de la columna, justo antes.
- Pulsar el nombre abre la nota. Pulsar una celda de propiedad la edita: Intro guarda en la nota y Escape cancela. Un valor que no vale para el tipo de la columna (un número con letras, una fecha que no es AAAA-MM-DD) no se guarda y se ve el motivo arriba. Vaciar la celda quita la propiedad. Una casilla cambia con un clic.
- Si la nota está abierta, el cambio va a su editor, con lo que no se haya guardado aún.

## Desde la IA

El servidor MCP tiene `query_base` (las filas de una Base, guardada o al vuelo, por páginas) y `create_base` (crea un `.base` sin pisar ninguno; se deshace con `undo_change`). Para cambiar una celda, `set_property` en esa nota; si el valor es un enlace (`[[Nota]]`, solo o en una lista), tiene que llevar a una nota que exista. `query_base` sigue las relaciones igual que la tabla.

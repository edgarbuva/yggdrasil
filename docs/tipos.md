# Tipos

Un tipo (lo que otros editores llaman «supertag») es una etiqueta, como `#persona`, que declara qué campos tienen sus hojas y con qué texto nacen. Al poner la etiqueta en una hoja, sus campos aparecen bajo el título, vacíos, para rellenarlos.

## Dónde se guardan

Cada tipo es una hoja de la carpeta de sistema `.yggdrasil/types` de la rama, que no sale en la barra lateral. El nombre del archivo es la etiqueta: `persona.md` es el tipo `#persona`. Se crean y se abren desde la paleta.

## Formato

```markdown
---
empresa: texto
cumpleaños: fecha
correo: texto
proyecto: enlace
estado: pendiente
horas: 3
---
## Notas sobre {{titulo}}
```

- Cada clave del principio YAML es un campo.
- Si el valor es el nombre de un tipo de propiedad (`texto`, `número`, `fecha`, `casilla`, `lista`, `enlace`, o en inglés `text`, `number`, `date`, `checkbox`, `list`, `link`), el campo es de ese tipo y nace vacío.
- Con `obligatorio` detrás (`empresa: texto obligatorio`, `alta: fecha obligatoria`, o `texto!`), toda hoja del tipo tiene que llevarlo: mientras falte, sale en rojo bajo el título. No impide guardar ni crear la hoja desde la app; la IA sí tiene que darlo al crearla.
- Cualquier otro valor es el valor con el que nace el campo, y su tipo es el de ese valor: `estado: pendiente` es un texto que empieza en «pendiente», `horas: 3` un número.
- `tags`, `aliases`, `icon`, `cover` y `title` no son campos.
- El cuerpo es la plantilla de la hoja, con las mismas variables que las plantillas: `{{titulo}}`, `{{fecha}}`, `{{hora}}` y `{{fecha:%d/%m/%Y}}`.

## En una hoja

- Una hoja es de un tipo si lleva su etiqueta, en el texto o en `tags`, o una etiqueta suya (`#persona/cliente`). Puede ser de varios tipos: se juntan sus campos, sin repetir claves.
- Bajo el título salen, en gris, los campos de sus tipos que la hoja aún no tiene. Al pulsar uno se escribe su valor, que se lee con el tipo del campo (una fecha tiene que ser AAAA-MM-DD). Una casilla se marca con un clic. Un campo que se deja vacío no se escribe.
- Vaciar el valor de cualquier propiedad la quita de la hoja.

## Desde la paleta

- **Nuevo tipo**: pide la etiqueta y crea el tipo con unos campos de ejemplo, abierto para cambiarlos.
- **Nueva hoja de un tipo**: elige el tipo y el nombre; la hoja nace con la etiqueta en `tags`, los valores por defecto y la plantilla. Los campos sin valor no se escriben: salen vacíos bajo el título.
- **Renombrar un tipo**: cambia su archivo, su Base y la etiqueta (con sus subetiquetas) en todas las hojas que la llevan.
- **Editar un tipo** y **Borrar un tipo** (a la papelera).
- **Abrir la Base de un tipo**: una tabla de las hojas con su etiqueta, con sus campos como columnas. Si tiene campos obligatorios, otra vista, «Por completar», enseña las hojas a las que les falta alguno. Se crea la primera vez junto al tipo (`.yggdrasil/types/persona.base`) y después se respeta como se deje.

## Desde la IA

- `list_types` devuelve cada tipo con su etiqueta, su archivo y sus campos (clave, tipo, valor por defecto y si es obligatorio).
- `create_note` acepta `type` (el nombre de un tipo, no a la vez que `template`) y `properties` (un objeto). Con `type`, los valores de sus campos se validan con su tipo y la hoja nace como desde la paleta; un `[[enlace]]` en `properties` tiene que llevar a una hoja que exista. Sin `type`, las propiedades se escriben como vienen.

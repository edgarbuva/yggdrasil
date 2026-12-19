# Escribir plugins para Yggdrasil

Un plugin es un **programa aparte** que Yggdrasil lanza cuando hace falta y con el que habla
por su entrada y su salida estándar. Puede estar escrito en cualquier lenguaje: Python, Node,
Go, Rust… La interfaz no la dibuja el plugin: el plugin la **describe** con un árbol de
componentes en JSON y Yggdrasil la dibuja con su propio aspecto, en claro y en oscuro.

El ejemplo completo está en [`examples/plugin-tablas`](../examples/plugin-tablas): Python 3
sin dependencias, unas 200 líneas.

## 1. Qué puede y qué no puede hacer

Puede:

- añadir **secciones** plegables en la barra lateral, bajo «Notas»;
- abrir **vistas** propias en una pestaña;
- abrir **archivos** con extensiones que Yggdrasil no conoce (p. ej. `.php`);
- entregar **tablas al diagrama SQL** a partir de otros archivos (p. ej. migraciones);
- poner **botones** en la barra de las pestañas de nota y de SQL;
- añadir **órdenes** a la paleta y **entradas** a los menús de notas, tablas y columnas;
- declarar **ajustes** que el usuario cambia en Configuración › Plugins;
- leer y escribir en la bóveda abierta **a través de la app**, si tiene el permiso.

No puede:

- dibujar píxeles, cargar HTML ni ejecutar código dentro de Yggdrasil;
- bloquear la interfaz: cada petición caduca a los **5 segundos**;
- pedir a la app rutas fuera de la bóveda abierta, ni carpetas ocultas.

> Un plugin es un programa que corre con los permisos del usuario. Los permisos de
> `plugin.json` solo controlan lo que el plugin **pide a la app**; nada impide a un programa
> abrir archivos por su cuenta. Por eso la app avisa al instalarlo.

## 2. Estructura de la carpeta

```
mi-plugin/
├── plugin.json      el manifiesto (obligatorio, en la raíz)
├── main.py          el programa, o un ejecutable por sistema
├── run.cmd          (opcional) lanzador para Windows
├── themes/          (opcional) temas de la app
└── README.md
```

Al instalarlo, la carpeta se copia en `<datos de Yggdrasil>/plugins/<id>/`. Ahí viven
también `settings.json` (sus ajustes) y `log.txt` (su stderr), que se conservan al actualizar.

Un plugin puede traer temas: cada `.json` de su carpeta `themes/` aparece en Configuración ›
Apariencia › Colores mientras el plugin esté activo. El formato está en
[la guía](guia.md#tema).

## 3. `plugin.json`, campo a campo

```json
{
  "id": "tablas-sql",
  "name": "Tablas SQL",
  "version": "0.1.0",
  "description": "Lista las tablas de los archivos SQL de la bóveda.",
  "author": "Ana",
  "yggdrasil": ">=1.4.0",
  "api": "^1",
  "run": {
    "windows": ["run.cmd"],
    "macos": ["main.py"],
    "linux": ["main.py", "--modo", "stdio"]
  },
  "permissions": ["vault:read"],
  "contributes": { "…": "ver «Huecos»" }
}
```

| Campo | Obligatorio | Qué es |
|---|---|---|
| `id` | sí | Minúsculas, cifras y guiones, de 3 a 40 caracteres. Es la carpeta de instalación. |
| `name` | sí | Nombre que ve el usuario. |
| `version` | sí | Versión del plugin (semver). |
| `description`, `author` | no | Se enseñan al instalarlo. |
| `yggdrasil` | sí | Versiones de la app que admite. |
| `api` | sí | Versiones de la API de plugins que habla. |
| `run` | sí | Programa y argumentos de cada sistema, **relativos a la carpeta**. No puede salir de ella (`..`, rutas absolutas). |
| `permissions` | no | `vault:read`, `vault:write`, `network`, `process`. |
| `contributes` | no | Dónde aparece. |

Los campos desconocidos se ignoran: un manifiesto escrito para una versión más nueva sigue
cargando en una más vieja, sin los huecos que esta no conozca. Un icono que la app no tiene
se dibuja como `spark`.

## 4. Versiones

`yggdrasil` y `api` son requisitos al estilo semver, separados por comas:
`>=1.4.0`, `^1`, `>=1.4.0, <2`, `=1.4.2`. `^1` admite cualquier `1.x.y`; `^0.3` admite `0.3.x`
pero no `0.4.0`.

Esta versión de Yggdrasil habla la **API 1**. Una API nueva (2) solo llegará si algo deja de
ser compatible; añadir huecos, métodos o componentes no cambia el número, porque lo
desconocido se ignora. Si el plugin no cumple, la app no lo carga y dice por qué en
Configuración › Plugins («El plugin usa la API 2…», «El plugin necesita Yggdrasil 9.0.0…»).

## 5. El protocolo

JSON-RPC 2.0, **un mensaje por línea**, en UTF-8, por stdin (de la app al plugin) y stdout
(del plugin a la app). Lo que escribas en **stderr** va a `log.txt`. Una línea de más de 8 MB
o que no sea JSON-RPC se descarta.

El proceso arranca la primera vez que hace falta (al desplegar su sección, abrir su vista,
pulsar su botón o ejecutar su orden) y vive mientras la app sigue abierta. Si se cae, se
relanza en la siguiente petición; tras **3 caídas** en una sesión queda desactivado.

### De la app al plugin

**`initialize`**: lo primero, siempre.

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"api":1,"app":"1.4.0","vault":"Notas","permissions":["vault:read"],"settings":{"modo":"a"}}}
```
Respuesta: cualquier objeto, p. ej. `{"jsonrpc":"2.0","id":1,"result":{}}`.

**`sidebar/children`**: el contenido de una sección desplegada. Devuelve un árbol de componentes.

```json
{"jsonrpc":"2.0","id":2,"method":"sidebar/children","params":{"section":"tablas","node":null}}
```

**`view/render`**: el contenido de una vista. `args` es lo que se pasó al abrirla (para un
archivo, `{"path":"ruta/relativa"}`).

```json
{"jsonrpc":"2.0","id":3,"method":"view/render","params":{"view":"columnas","args":{"table":"clientes"}}}
```

**`event`**: el usuario pulsó o cambió un componente. `target` es la sección o la vista;
`id`, el del componente; `value`, el valor nuevo (en un formulario, un objeto con los campos).

```json
{"jsonrpc":"2.0","id":4,"method":"event","params":{"target":"tablas","id":"tabla:clientes","value":"open"}}
```
Si respondes con un árbol, ese es el contenido nuevo; con `null`, la app vuelve a pedirlo.

**`command/run`**: una orden de la paleta, un botón de la barra o una entrada de menú.
`context` dice sobre qué: `{"path":…}` para notas, `{"table":…}` o `{"table":…,"column":…}`
en el diagrama.

```json
{"jsonrpc":"2.0","id":5,"method":"command/run","params":{"id":"recargar","context":{"path":"Proyectos/Web.md"}}}
```

**`schema/read`**: las tablas que el plugin saca de estos archivos, para el diagrama SQL.

```json
{"jsonrpc":"2.0","id":6,"method":"schema/read","params":{"files":["database/migrations/2024_01_01_create_users.php"]}}
```
Respuesta, con el mismo formato que `read_schema` del servidor MCP y el archivo de cada tabla:

```json
{"tables":[{"name":"users","file":"database/migrations/2024_01_01_create_users.php","columns":[{"name":"id","type":"bigint","primary":true,"nullable":false}]}],"relations":[{"from":"posts.user_id","to":"users.id"}]}
```
Esas tablas se dibujan en el diagrama, pero no se editan desde él.

**`shutdown`**: la app se cierra o cambia de bóveda. Termina en cuanto puedas.

### Del plugin a la app

Puedes mandarlos mientras atiendes una petición de la app (antes de responderla). Los que
llevan `id` esperan respuesta; espérala leyendo stdin antes de seguir.

| Método | Parámetros | Respuesta |
|---|---|---|
| `ui/refresh` | `{"target":"tablas"}` | aviso: vuelve a pedir esa sección o vista |
| `app/openView` | `{"view":"columnas","args":{…},"title":"clientes"}` | aviso: abre la vista en una pestaña. `title` (opcional) se añade al de la vista: «Columnas · clientes». Si ya hay una pestaña con esa vista y esos `args`, se enseña esa |
| `app/notify` | `{"text":"Hecho","kind":"info"}` (`info` o `error`) | aviso abajo a la derecha |
| `vault/list` | `{"folder":"bd"}` (vacío: la raíz) | `["bd/tienda.sql","bd/viejo/"]` (las carpetas acaban en `/`) |
| `vault/read` | `{"path":"bd/tienda.sql"}` | el texto |
| `vault/write` | `{"path":"bd/nuevo.sql","text":"…"}` | `null` |

```json
{"jsonrpc":"2.0","id":"p1","method":"vault/read","params":{"path":"bd/tienda.sql"}}
{"jsonrpc":"2.0","id":"p1","result":"CREATE TABLE clientes (…);"}
```

Sin el permiso, o con una ruta fuera de la bóveda, la app responde un error `-32001`
(«El plugin no tiene permiso para …»). Otros fallos (no existe, demasiado grande) son `-32000`.

## 6. Componentes

Un árbol de objetos con `"type"`. Un tipo desconocido se dibuja como «Componente no compatible
con esta versión» y no rompe el resto. Límites: 32 niveles, 5000 componentes, 10 000 filas
por tabla.

| Tipo | Campos | Ejemplo |
|---|---|---|
| `text` | `text`, `style`: `body` · `muted` · `title` · `mono` | `{"type":"text","text":"Hola","style":"title"}` |
| `button` | `id`, `label`, `icon`, `kind`: `plain` · `primary` · `danger` | `{"type":"button","id":"ok","label":"Aceptar","kind":"primary"}` |
| `field` | `id`, `value`, `placeholder`, `secret` | `{"type":"field","id":"nombre","placeholder":"Nombre"}` |
| `select` | `id`, `options`, `value` | `{"type":"select","id":"modo","options":["a","b"],"value":"a"}` |
| `check` | `id`, `label`, `value` | `{"type":"check","id":"activo","label":"Activo","value":true}` |
| `form` | `id`, `children`, `submit` | `{"type":"form","id":"alta","submit":"Guardar","children":[…]}` |
| `list` | `children` | `{"type":"list","children":[…]}` |
| `tree` | `nodes`: `{id, label, icon, leaf, children}` | `{"type":"tree","nodes":[{"id":"n1","label":"Raíz","children":[]}]}` |
| `table` | `columns`, `rows` | `{"type":"table","columns":["a","b"],"rows":[[1,"dos"]]}` |
| `code` | `text`, `language` | `{"type":"code","text":"select 1;","language":"sql"}` |
| `chart` | `kind`: `bar` · `line` · `area` · `pie`, `labels`, `series` | `{"type":"chart","kind":"bar","labels":["L","M"],"series":[["Ventas",[3,5]]]}` |
| `canvas` | `width`, `height`, `shapes` | ver abajo |
| `stack` | `row`, `children` | `{"type":"stack","row":true,"children":[…]}` |

En esta versión, `field` se ve pero no se escribe en él: los valores llegan al pulsar el
botón de su `form` con lo que trae el árbol. Para pedir texto al usuario, usa un ajuste
(«Ajustes», abajo).

`canvas` dibuja `rect`, `circle`, `line` y `text`. Los colores son **nombres del tema**
(`accent`, `text`, `muted`, `faint`, `line`, `code`, `danger`, `raised`); un color como
`#ff0000` se rechaza, para que el dibujo encaje en claro y en oscuro.

```json
{"type":"canvas","width":200,"height":80,"shapes":[
  {"type":"rect","x":10,"y":10,"width":60,"height":40,"fill":"accent"},
  {"type":"circle","x":120,"y":30,"radius":20,"stroke":"line"},
  {"type":"line","from":[70,30],"to":[100,30],"stroke":"muted"},
  {"type":"text","x":10,"y":58,"text":"Hola","color":"muted"}]}
```

## 7. Huecos

Todos van en `contributes` y todos son opcionales.

```json
"contributes": {
  "sidebar":  [{"id":"tablas","title":"Tablas","icon":"table","actions":[{"id":"recargar","icon":"restore","label":"Recargar"}]}],
  "views":    [{"id":"columnas","title":"Columnas"}],
  "files":    [{"extensions":["php"],"view":"migracion"}],
  "schema":   [{"extensions":["php"]}],
  "toolbar":  [{"where":"note","id":"resumir","icon":"spark","label":"Resumir"}],
  "commands": [{"id":"recargar","label":"Recargar tablas","keys":"Ctrl+Alt+R"}],
  "context":  [{"where":"table","id":"datos","label":"Generar datos de prueba"}],
  "settings": [{"id":"token","label":"Clave de la API","kind":"secret","default":""},
               {"id":"modo","label":"Modo","kind":{"choice":["rápido","completo"]},"default":"rápido"}]
}
```

- **sidebar**: secciones bajo «Notas». Empiezan plegadas; la app recuerda cuáles están abiertas.
  Las `actions` son botones en su cabecera y llegan como `event` con su `id`.
- **views**: vistas que se abren en una pestaña (con `app/openView` o desde `files`).
- **files**: la barra lateral lista esos archivos y, al abrirlos, enseña la vista con
  `args: {"path": …}` y el nombre del archivo en la pestaña.
- **schema**: el diagrama SQL de la bóveda pide `schema/read` con los archivos que tengan esas
  extensiones. Así un plugin de Laravel puede dibujar las tablas de sus migraciones.
- **toolbar**: botones en la barra de la pestaña; `where` es `note` o `sql`. Llegan como
  `command/run` con `context: {"path": …}`.
- **commands**: órdenes de la paleta (Ctrl/⌘+K). `keys` solo se enseña como pista.
- **context**: entradas de menú; `where` es `note`, `table` o `column`.
- **settings**: ajustes en Configuración › Plugins; `kind` es `text`, `secret`, `check` o
  `{"choice": […]}`. Llegan en `initialize` y se guardan en `plugins/<id>/settings.json`,
  nunca en los ajustes de la app. Ese archivo solo lo puede leer el usuario (0600).

Los `id` no se repiten dentro de un mismo hueco; dos plugins sí pueden usar el mismo.

## 8. Permisos y seguridad

| Permiso | Qué deja pedir a la app |
|---|---|
| `vault:read` | `vault/list` y `vault/read` |
| `vault:write` | `vault/write` (no incluye leer: pide los dos si los necesitas) |
| `network` | se declara para que el usuario lo sepa: la app no hace peticiones por el plugin |
| `process` | lo mismo, si lanzas otros programas |

Antes de instalar, la app enseña los permisos y avisa: «Un plugin es un programa que corre
con tus permisos. Instala solo los de autores en los que confíes.» Pide solo lo que uses.

## 9. Registro y depuración

- Todo lo que escribas en **stderr** va a `<datos>/plugins/<id>/log.txt`. Cuando pasa de 1 MB,
  empieza de nuevo.
- Para probar sin tocar tus datos, lanza Yggdrasil con otra carpeta de datos:
  `YGGDRASIL_DATA=/tmp/ygg-prueba yggdrasil`.
- Un error al responder se enseña en la sección o en la vista, no rompe la app.
- Si tu plugin no responde en 5 s, la petición falla con «El plugin no respondió a tiempo».
- Prueba el protocolo a mano: `echo '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' | ./main.py`.

## 10. Empaquetar y publicar

Un paquete es un `.tar.gz` con `plugin.json` en la raíz (o dentro de una sola carpeta). Sin
rutas absolutas ni `..`: la app las rechaza antes de abrirlo. Un plugin interpretado (Python,
Node) puede usar el mismo paquete en los tres sistemas; uno compilado necesita uno por sistema.

```sh
tar -czf dist/tablas-sql-0.1.0.tar.gz plugin.json main.py run.cmd README.md
shasum -a 256 dist/tablas-sql-0.1.0.tar.gz
```

El usuario lo instala con Configuración › Plugins › «Instalar paquete…». Para que aparezca en
el **catálogo de la comunidad**, añade una entrada a su `catalog.json` (repositorio
`yggdrasil-plugins`):

```json
{
  "plugins": [
    {
      "id": "tablas-sql",
      "name": "Tablas SQL",
      "version": "0.1.0",
      "description": "Lista las tablas de los archivos SQL de la bóveda.",
      "yggdrasil": ">=1.4.0",
      "api": "^1",
      "packages": {
        "macos":   ["https://…/tablas-sql-0.1.0.tar.gz", "<sha256>"],
        "linux":   ["https://…/tablas-sql-0.1.0.tar.gz", "<sha256>"],
        "windows": ["https://…/tablas-sql-0.1.0.tar.gz", "<sha256>"]
      }
    }
  ]
}
```

La app baja el paquete de su sistema, comprueba la suma SHA-256 y, si no coincide, no instala
nada. Una entrada que pide otra API u otra versión de Yggdrasil se ve en gris con el motivo.

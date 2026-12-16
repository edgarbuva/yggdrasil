# Continuar la 1.2.0

Rama `version-1.2.0`, creada desde `develop`. Este archivo dice qué está hecho, qué falta y en qué orden seguir. Se actualiza en cada commit de la rama.

Pedido original:

1. Actualizar el servidor MCP con todas las herramientas, funciones y ajustes nuevos, y optimizarlo para que la IA use Yggdrasil como banco de memoria y aproveche los enlaces entre notas.
2. Sistema de actualización: detectar versiones nuevas y actualizar desde la app.
3. Dibujar a mano alzada en las notas.
4. Comentarios.
5. Enlazar una nota desde la barra de formato: seleccionar un texto, pulsar un botón y elegir la nota. Hoy el enlace a una nota solo se crea escribiendo `[[`; la barra solo ofrece enlaces web.
6. Editar el Markdown puro para quien escribe `.md` a mano: un modo con el código fuente a la izquierda y el renderizado al lado, y colores de sintaxis para que el código no se vea plano.

La versión de la rama ya es 1.2.0 y el CHANGELOG tiene `## [1.2.0] - sin publicar`: al publicar, cambia «sin publicar» por la fecha.

Recordatorio del proyecto: cada función que el usuario vea entra en `src/features.rs` (`since: "1.2.0"`) y en `CHANGELOG.md`. Ver [`CLAUDE.md`](../CLAUDE.md).

## La 1.3.0

Rama `version-1.3.0`. Hechas las partes 3 (comentarios en la app), 4 (dibujo), 5 (enlazar nota desde la barra) y 6 (Markdown puro con vista a un lado), cada una probada en la app con datos aislados (`YGGDRASIL_DATA`). Queda probar el actualizador desde una 1.2.0 instalada.

## La 1.2.0 ya salió

Se publicó con el MCP para memoria, el actualizador y los comentarios que hace la IA. **Lo que queda va en la 1.3.0**, en una rama nueva desde `develop`:

- Terminar los comentarios en la app (apartado 3, «Lo que falta»).
- Dibujo a mano alzada (apartado 4).
- Subir `Cargo.toml` a 1.3.0, con `cargo check` para `Cargo.lock`, y añadir `## [1.3.0]` al CHANGELOG. Las funciones nuevas llevan `since: "1.3.0"` en `src/features.rs`.
- **Probar el actualizador:** con la 1.2.0 instalada desde el release (no una compilación local), publicar la 1.3.0 y pulsar Configuración › General › Buscar › Instalar. Debe bajar el paquete, cerrarse, reemplazarse y abrirse ya en la 1.3.0. Si falla, el error sale en esa misma fila.

## Para retomar

1. Abrir la rama `version-1.2.0`, comprobar que todo pasa (comandos al final) y leer la tabla de estado.
2. Terminar los comentarios en la app (apartado 3, «Lo que falta»).
3. Dibujo a mano alzada (apartado 4). Al terminar, registrarlo en `src/features.rs` y en el CHANGELOG.
4. Probar el MCP con Claude de verdad sobre una bóveda de memoria: pedirle que recuerde cosas y comprobar que usa `related_notes` y `link_notes`.
5. Publicar la 1.3.0 igual que la 1.2.0 (ver [publicar.md](publicar.md)) y probar con ella el botón de actualizar.

## Estado

| Parte | Estado |
| --- | --- |
| 1. MCP para memoria con enlaces | Hecho: `note_links`, `related_notes`, `read_notes`, `link_notes` e instrucciones nuevas, con pruebas en `src/mcp/tests.rs`. Falta probarlo con Claude de verdad |
| 2. Actualizador | Hecho en `src/update.rs`: busca al abrir (una vez al día, se puede apagar) y desde Configuración › General; punto de aviso en el botón de Configuración; baja el paquete con `curl`, comprueba su SHA-256 e instala. Probado: consulta real a GitHub, y descarga y suma del `.dmg` de la 1.1.1 (`cargo test -- --ignored downloads_and_verifies`). **Sin probar: el paso de instalar** (script de macOS, Inno Setup en Windows, reemplazo en Linux); se prueba de verdad al publicar la 1.2.0 desde una 1.2.0 instalada con una versión inventada más alta, o con la 1.2.1 |
| 3. Comentarios | Hecho. En la 1.3.0, desde la app: botón «Comentar» en la barra (`src/input/comment.rs`, marca por posición con `comments::add_at`), tarjeta bajo el cursor en un trozo comentado con «Resolver», y en la lista del final «Responder» y «Resolver» (respuestas con `respuesta_a`). Firma con «Tu nombre» (Configuración › General) o el usuario del sistema. La IA responde con `add_comment` y `reply_to`. Falta: tooltip al pasar el puntero (hoy se ve al poner el cursor) |
| 4. Dibujo a mano alzada | Hecho en la 1.3.0: bloque ` ```dibujo ` con JSON compacto (`src/sketch.rs`: formato, suavizado Catmull-Rom, escena). Lienzo en `src/input/sketching.rs` con lápiz, goma, 6 colores, 3 grosores y «Deshacer trazo»; cada trazo se guarda al soltar, con deshacer. Se inserta desde el menú + («Dibujo») o la paleta («Insertar dibujo»). Al exportar sale como figura. Falta: cambiar el tamaño del lienzo |
| 5. Enlazar nota desde la barra | Hecho en la 1.3.0: botón «Enlazar nota» en la barra de formato (`open_find` en `src/input/chrome.rs`). Abre un buscador en la propia barra, con la selección como búsqueda; ↑↓ y ↩ eligen, Esc cierra sin tocar el texto. Escribe `[[Nota\|texto]]`, o `[[Nota]]` si el texto ya es el nombre |
| 6. Markdown puro con vista lateral | Hecho en la 1.3.0: botón </> en la barra de la nota (`toggle_raw` en `src/workspace/editing.rs`). El editor trata todo el archivo como un solo bloque literal (`parse` en `src/input/markdown.rs`), así que se escribe tal cual, y `syntax` colorea títulos, formatos, enlaces, código, listas, citas y propiedades. «Vista a un lado» divide el panel y abre la misma nota con formato; las dos se sincronizan como cualquier nota abierta dos veces. Ajuste global en Configuración › General; el modo de cada pestaña se cambia con el botón. Sin atajo de teclado |

## 1. MCP como banco de memoria

El servidor está en `src/mcp.rs` (despacho y lógica) y `src/mcp/tools.rs` (lo que ve la IA). Los enlaces `[[…]]` se leen con `src/links.rs` (`Graph`, `Names`, `find`).

Herramientas nuevas:

- `note_links`: enlaces de una nota (salientes, rotos y entrantes, con un extracto de cada mención). Sirve para seguir el hilo sin leer notas enteras.
- `related_notes`: notas a uno o dos saltos de una nota, ordenadas por cuántos caminos llevan a ellas. Es la forma barata de juntar contexto.
- `read_notes`: varias notas en una sola llamada, para ahorrar idas y vueltas.
- `link_notes`: añade un enlace de una nota a otra (en su apartado «Relacionado») con el nombre más corto que resuelve.
- Instrucciones del servidor: cómo usar la memoria con notas pequeñas y enlazadas, y la sintaxis de las funciones nuevas (efectos de texto).

Ideas para más adelante, en orden de utilidad:

1. **Resumen de cada nota en sus propiedades** (`resumen:` en el frontmatter), que `list_notes` y `related_notes` devuelvan sin leer el cuerpo. Con miles de notas es la mayor ganancia: la IA decide qué leer con una línea por nota.
2. **Etiquetas y tipos de nota** (`tipo: persona | proyecto | decisión | hecho`) con búsqueda por tipo. Ayuda a ordenar la memoria.
3. **Fecha de vigencia** (`revisar: 2027-01-01`) y una herramienta que liste lo vencido, para que la memoria no se quede vieja.
4. **Búsqueda por significado**: el índice SQLite de `src/memory` ya trocea las notas; faltaría exponerlo por MCP con su ranking.
5. **Notas huérfanas**: una herramienta que liste las notas sin enlaces entrantes, para que la IA las conecte o las fusione.
6. **Ver en el mapa lo que tocó la IA**: resaltar en el mapa de notas lo creado o cambiado en la última sesión.
7. **Ajustes por MCP**: leer y cambiar tema, ancho, transparencia o rendimiento. Necesita que la app vea cambios de `settings.json` hechos desde fuera; hoy solo los lee al arrancar.

## 2. Actualizador

Los releases de GitHub publican paquetes por sistema y `SHA256SUMS.txt`.

- Consultar `https://api.github.com/repos/edgarbuva/yggdrasil/releases/latest` al arrancar (como mucho una vez al día) y desde Configuración › General con «Buscar actualizaciones». Comparar con `features::newer`.
- Avisar en la app cuando hay versión nueva, con sus notas.
- Instalar:
  - **Windows:** bajar `…-windows-x64-setup.exe`, comprobar su SHA-256 y lanzarlo con `/SILENT`. La app se cierra y el instalador la reemplaza.
  - **macOS:** bajar el `.dmg`, comprobarlo, montarlo, reemplazar el `.app` y reiniciar. La firma es ad-hoc, así que puede que Gatekeeper pida permiso. Si da problemas, solo abrir la descarga.
  - **Linux:** con `.tar.gz`, reemplazar el binario; con `.deb`, abrir la descarga (necesita administrador).
- Ajuste «Buscar actualizaciones al abrir» en Configuración y su entrada en la bienvenida.

## 3. Comentarios

**Lo que falta, en orden:**

1. Botón «Comentar» en la barra de formato (`src/input/chrome.rs`, junto a los efectos). Abre un campo pequeño bajo la selección. Al aceptar llama a `comments::add` con el texto seleccionado; si el trozo aparece varias veces, hay que marcar por posición y no por texto (añadir `comments::add_at(text, range, …)`).
2. En la tarjeta de comentarios (`comments_view` en `src/input/markdown.rs`): «Resolver» (`comments::resolve`) y «Responder» en cada uno. Las respuestas pueden ir en el mismo JSON con un campo `respuesta_a`.
3. Al pasar el puntero o pulsar el trozo resaltado, mostrar su comentario (como un tooltip) y saltar a la tarjeta.
4. Autor de los comentarios hechos desde la app: un ajuste «Tu nombre» en Configuración, o el nombre de usuario del sistema.

Diseño original:

Comentarios sobre un trozo de texto, sin estropear el Markdown en otras apps.

- **Formato propuesto:** el trozo marcado se guarda con `<mark data-comment="c1">texto</mark>` y los comentarios van al final de la nota en un bloque HTML que otras apps no muestran:
  `<!-- yggdrasil:comments {"c1": {"autor": "…", "fecha": "…", "texto": "…", "resuelto": false}} -->`.
  La alternativa es un archivo aparte (`.nota.comments.json`), pero se pierde al mover la nota con otra app.
- **Vista:** el trozo se resalta; al pasar el puntero o pulsarlo se abre el comentario en el margen. Un panel lateral lista los de la nota, con «Resolver».
- **IA:** herramientas `add_comment`, `list_comments` y `resolve_comment` para revisar notas.
- **Partes del editor que tocar:** el lector de marcas (`src/input/visual.rs`, como los efectos), el pintado (`src/input/markdown.rs`) y la barra de formato (`src/input/chrome.rs`).

## 4. Dibujo a mano alzada

- **Formato propuesto:** un bloque de código ` ```dibujo ` con los trazos en JSON compacto (puntos en coordenadas relativas, color y grosor). Otras apps muestran un bloque de código; Yggdrasil lo pinta. Al exportar a HTML o PDF se convierte en SVG.
- **Base existente:** `src/scene.rs` y `src/drawing.rs` ya pintan escenas (gráficas y diagramas) con GPUI. Habría que añadir trazos libres (`PathBuilder`) a `Shape`.
- **Edición:** al pulsar el bloque se abre el lienzo con lápiz, goma, color y grosor. Captura con `on_mouse_down`, `on_mouse_move` y `on_mouse_up`, y suavizado de trazos (Catmull-Rom o media móvil).
- **Comando:** «Insertar dibujo» en la paleta y en el menú de bloque.

## 5. Enlazar una nota desde la barra de formato

- **Qué ve el usuario:** al seleccionar texto aparece la barra flotante; junto al botón de enlace web (icono de cadena, ⌘⇧K) va un botón «Enlazar nota». Al pulsarlo se abre el mismo buscador que `[[`, y el texto seleccionado queda como texto del enlace: `[[Nota|menciona]]`.
- **Dónde:** la barra está en `src/input/chrome.rs` (hacia la línea 1192, con el botón de enlace en ~1228 y ~1275). El buscador de notas es `Menu::Note` y `link_note` (~627); hay que hacer que, con selección, en vez de reemplazar lo escrito tras `[[` envuelva la selección.
- **Sin selección:** el botón no aparece en la barra, porque la barra solo sale con texto seleccionado; `[[` sigue funcionando como hasta ahora.
- **Pendiente de confirmar:** que el buscador respete la selección al cerrarlo con Esc (debe dejar el texto como estaba).
- **Funcionalidad nueva:** entra en `src/features.rs` (`since: "1.3.0"`) con su línea en el CHANGELOG, y en la bienvenida como «Tour» con los pasos.

## 6. Markdown puro con vista lateral

Para quien prefiere escribir el `.md` al natural, sin el editor por bloques.

- **Qué hace:** un modo (en Configuración, y un interruptor en la cabecera de la nota) que muestra el archivo tal cual, como texto plano editable. Con la opción «Vista a un lado», el renderizado aparece en la mitad derecha y se actualiza al escribir.
- **Colores de sintaxis:** títulos, negritas, cursivas, enlaces `[[…]]`, código, listas, citas y propiedades del frontmatter, cada uno con un color del tema (`src/theme.rs`), para que el código no se vea plano. Los colores de `[[…]]` deben coincidir con los del editor por bloques.
- **Dónde:** el editor por bloques está en `src/input/markdown.rs` y `src/input.rs`; el modo de texto plano necesita un camino aparte que guarde el texto tal cual sin reconvertirlo a bloques. El lector de marcas de `src/input/visual.rs` no se usa aquí.
- **Preguntas abiertas:** si el modo se recuerda por nota o es global; si la vista lateral se puede ocultar con un atajo; si el cambio de modo puede perder el cursor.
- **Funcionalidad nueva:** igual que el 5: `src/features.rs` con `since: "1.3.0"`, CHANGELOG y, si tiene ajuste, en Configuración.

## Comprobar antes de entregar

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

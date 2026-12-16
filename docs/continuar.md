# Continuar el trabajo

Documento temporal. Bórralo cuando estén terminadas las seis funciones.

## Dónde está todo

| Rama | Qué tiene | Estado |
| --- | --- | --- |
| `develop` | Marca, documentación y publicación de versiones (PR #5) | Fusionada |
| `enlaces-entre-notas` | Función 1, terminada | PR #6 hacia `develop`, abierta |
| `tablas` | Lo anterior, más las funciones 2 a 5 y este documento | PR #7 hacia `enlaces-entre-notas`, abierta |

Las funciones 2 a 5 van juntas en `tablas`, no en una rama cada una. La PR #7 va encima de la #6: al fusionar la #6 y borrar su rama, GitHub la cambia sola a `develop`; si la rama no se borra, cámbiala a mano.

| # | Función | Estado |
| --- | --- | --- |
| 1 | Enlaces entre notas | Hecha |
| 2 | Edición visual de tablas | Hecha |
| 3 | Exportar a Word, HTML y PDF | Hecha |
| 4 | Gráficos a partir de tablas | Hecha |
| 5 | Diagramas Mermaid | Hecha |
| 6 | Mapa de nodos | Hecha, en la rama `mapa` |
| 7 | Compilar, abrir y probar todo en la app | Por hacer |

## Empezar en otro equipo

```bash
git clone https://github.com/edgarbuva/yggdrasil.git   # o «git fetch» si ya lo tienes
cd yggdrasil
git switch tablas
cargo test --locked
```

Para pedírselo a Claude Code, abre la carpeta y escribe:

> Lee docs/continuar.md y sigue donde se quedó: la función 6, el mapa de nodos, y después el paso 7. Haz un commit por función y al final compila, abre la app y prueba todo.

## Reglas acordadas

- Cada función va en su rama, sale de la anterior y tiene su propia PR hacia `develop`. Las pruebas completas solo se ejecutan al pasar `develop` a `main`.
- El archivo `.md` es la verdad. Cada gesto es una edición del Markdown y otro editor debe poder leerlo.
- Poca memoria: nada de navegador integrado, y las dependencias nuevas, solo si hacen falta.
- La lógica va en funciones puras con pruebas. Comentarios y textos de la app, en español.
- No entran plugins, colaboración en tiempo real, sincronización propia ni bases de datos como las de Notion.

## Función 1: enlaces entre notas

Hecha en `src/links.rs` y `src/workspace/backlinks.rs`. Se usa como dice la [guía](guia.md#enlaces-entre-notas).

Quedan dos cosas por probar a mano: arrastrar una nota enlazada a otra carpeta y pulsar una fila de «Enlazada desde». Fuera de esta versión: `![[…]]`, enlaces entre bóvedas y corregir enlaces cuando renombra la IA.

## Función 2: tablas

Hecha en `src/input/table.rs`, conectada al editor y probada a mano en la app (macOS, los dos temas). Se usa como dice la [guía](guia.md#tablas).

Cómo encaja: `table::open()` convierte cada celda en un bloque de texto, así `typing.rs` y el formato la tratan como un párrafo. Una selección que entra o sale de una tabla vacía las celdas que cubre; solo si la cubre entera la borra.

Queda por probar a mano: pegar desde una hoja de cálculo real (las pruebas automáticas sí lo cubren). Fuera de esta versión: celdas combinadas y ordenar por columna.

## Función 3: exportar

Hecha en `src/export/` y en `src/workspace/exporting.rs`. Se usa como dice la [guía](guia.md#exportar).

Cómo encaja: `doc.rs` lee la nota una vez con `pulldown-cmark` y `html.rs`, `docx.rs` y `pdf.rs` escriben esa misma estructura. Todo corre en segundo plano y el archivo aparece entero o no aparece. Las imágenes se leen de una en una.

- **Word**: el ZIP se escribe a mano con `flate2`, sin otra dependencia.
- **PDF**: con `krilla`. Comparado con escribirlo sobre `pdf-writer`, un programa mínimo crecía 3,6 MB con `krilla` y 0,2 MB con `pdf-writer`, pero este último obliga a hacer a mano el recorte de fuentes, la composición de letras y los emojis en color. En la app, el ejecutable de macOS pasa de 22,5 MB a 26,7 MB (+4,3 MB). Primero se componen las páginas como una lista de dibujos (con pruebas) y luego `krilla` los escribe.
- Las fuentes se buscan en el equipo con `fontdb` y se abren proyectadas en memoria, sin copiarlas. Si una letra falta, se busca en las demás fuentes, primero en las de emojis.

Probado en Vista Previa, Pages y un navegador, y desde la app con la paleta y el diálogo de guardar. Queda por probar a mano: Microsoft Word y LibreOffice, que no están en este equipo, y Windows y Linux. En macOS, Pages avisa de que faltan Calibri y Consolas, las fuentes del documento de Word, y las sustituye.

## Función 4: gráficos

Hecha en la rama `tablas`. El gráfico sale de una tabla y cambia con ella.

- **Formato:** un comentario en la línea justo encima de la tabla, `<!-- gráfico: barras -->` (también sin tilde o en mayúsculas). Tipos: barras, líneas, áreas y circular.
- **Código:**
  - `src/scene.rs`: la escena común (rectángulos, líneas, polígonos y textos con colores con significado) y su salida SVG. Las series usan tonos de Okabe e Ito, uno para cada tema.
  - `src/drawing.rs`: la escena en GPUI, con los colores del tema.
  - `src/chart.rs`: leer el comentario, los números y los datos de la tabla; componer la escena; poner, cambiar y quitar el comentario.
  - En el editor, el bloque del comentario se pinta como el gráfico; al pulsarlo se ve el texto. El menú de la tabla tiene sus cinco acciones.
  - Al exportar: SVG en el HTML, las mismas piezas dibujadas en el PDF y, en Word, un PNG hecho con `resvg`, que ya venía con GPUI.
- **Probado:** pruebas de números, escala, formato y encaje de cada tipo; las tres exportaciones revisadas a ojo; en la app, los cuatro tipos en tema claro y oscuro, cambiar y quitar desde el menú y deshacer.
- **Sin probar:** el Word con los gráficos en Word o LibreOffice (solo se revisaron las imágenes que lleva).
- **Para los diagramas y el mapa:** reutilizar `scene::Scene`, `drawing::view` y `scene::svg`.

## Función 5: diagramas Mermaid

Hecha en la rama `tablas`. Se dibujan los bloques ```` ```mermaid ````, sin navegador.

- **Código:** `src/diagram.rs`.
  - Analizador propio para `flowchart`/`graph`, `sequenceDiagram` y `pie`.
  - Los de flujo se colocan por capas: rompe ciclos, asigna niveles, pone vértices de paso en las flechas largas, ordena por baricentros quedándose con el orden que menos cruza y acerca cada nodo a sus vecinos sin pisarse. Las flechas entre los mismos dos nodos van una al lado de otra.
  - Límite de 150 nodos y 400 flechas. Con 150 nodos tarda unos 3 ms en `release`, y el resultado se guarda en una caché de 16 diagramas.
- **Escena:** `Scene::scaled`, `fit` y `shift`, y dos colores nuevos para las cajas (`Node` y `Border`). La exportación trata gráficos y diagramas como un mismo `Figure`; en el PDF la escena se compone en píxeles y se pasa a puntos, y si no cabe en una página se reduce.
- **Editor:** sin el cursor dentro, el bloque se ve dibujado; al pulsarlo se edita el código. Si no se entiende, se queda como código con «No se dibuja: …» debajo.
- **Probado:** pruebas de lectura, errores, colocación sin solapes en las cuatro direcciones y escenas dentro de su tamaño; PDF, Word y HTML revisados a ojo; en la app, los cuatro tipos en los dos temas, el aviso y pulsar para editar.
- **Sin probar:** los Word con diagramas en Word o LibreOffice.
- **Falta, si se pide:** subgrafos dibujados (ahora sus nodos se colocan sin el recuadro), estilos `classDef` y otros tipos (`classDiagram`, `gantt`…).

## Extra: selección múltiple y mover entre bóvedas

Pedido aparte, en la rama `tablas`. Código en `src/workspace/selection.rs`, conectado al árbol (`note_drag.rs`), al menú de la nota (`explorer.rs`), a `Navigation::Batch` (`editing.rs`, que guarda antes lo pendiente) y a `export_many` (`exporting.rs`). Se usa como dice la [guía](guia.md#varias-notas-a-la-vez).

- El traslado pasa por `memory::guarded_move`, así que respeta las exclusiones de memoria y pide permiso si hace falta. Entre discos, copia y manda el original a la papelera.
- **Probado** en la app (macOS): selección con ⌘ y Mayús, menú y barra, crear una bóveda y mover 3 notas a ella, mover una nota a una carpeta sin registrar (queda registrada con el contexto pendiente) y exportar 2 notas a HTML.
- **Sin probar a mano:** la papelera en lote, porque la app de prueba no tiene permiso de macOS para pedírselo al Finder (sí mostró el error bien y dejó las notas). Tampoco el traslado entre discos distintos (lo cubre una prueba) ni el aviso de notas excluidas.

## Función 6: mapa de nodos

Hecha en la rama `mapa`, que sale de `develop`. Se abre con ⌘G, desde la paleta («Mapa de notas») o desde una pestaña vacía, y vive en su propia pestaña.

- **Código:**
  - `src/map.rs`: el modelo (notas, enlaces sin dirección, carpetas, vecinas, subconjuntos y búsqueda) y la colocación por fuerzas. La repulsión solo mira las celdas vecinas de una rejilla y se reparte entre núcleos. La energía baja hasta que se detiene.
  - `src/raster.rs`: dibuja enlaces y notas en una imagen propia (líneas de Wu, círculos suavizados).
  - `src/workspace/mapping.rs`: la vista. Arrastrar el fondo, rueda para acercar, arrastrar notas, clic para abrir en otra pestaña, buscar, filtrar por carpeta y «Solo vecinos» de la última nota abierta. Al señalar una nota, un velo apaga el resto y se repintan ella y sus vecinas.
  - `src/budget.rs`: Configuración › General › Rendimiento. **Ahorro** (por omisión) dibuja la imagen a 1× y escribe hasta 150 nombres; **Rápido** la dibuja a la resolución de la pantalla y escribe hasta 400.
  - `links::Graph::edges` e `ids`. La vista no retiene el grafo (un `Weak`): si lo hiciera, cada tecla que cambia un enlace lo copiaría entero.
- **Memoria:** la primera versión dibujaba los enlaces con `PathBuilder`, y GPUI reparte cada trazo en mosaicos en el CPU: con 10 000 notas y 49 000 enlaces ocupaba 900 MB en reposo y más de 1,3 GB al señalar una nota. Dibujando en una imagen, la app ocupa **69 MB** en reposo, al señalar, al acercar y al desplazar, y 68 MB en modo Rápido (`footprint`, macOS, release). Vacía ocupa 34 MB.
- **Tiempo:** con 10 000 notas y 49 000 enlaces, el modelo tarda 5 ms y la colocación unos 13 ms por paso: unos 4 s en segundo plano hasta quedarse quieta (`cargo test --release map::tests::measure -- --ignored --nocapture`).
- **Probado en la app (macOS):** bóveda de 15 notas y de 10 000; señalar, arrastrar, acercar, desplazar, buscar sin tildes, filtrar por carpeta, «Solo vecinos», abrir con un clic y cambiar el modo de rendimiento.
- **Sin probar:** Windows y Linux; el tema claro en el mapa.

## Fase nueva: efectos de texto

Como los de iMessage, en la rama `efectos`, que sale de `mapa`. Hechos: **Sacudir** (`shake`, todo el tramo de lado), **Asentir** (`nod`, todo arriba y abajo), **Temblar** (`jitter`, cada letra por su lado), **Ondear** (`ripple`, una ola que levanta las letras una tras otra) y **Florecer** (`bloom`, las letras crecen una tras otra).

- **Formato:** `<span class="shake">texto</span>`. Markdown lo admite como HTML; Obsidian, GitHub y VS Code quitan la etiqueta y muestran el texto, así que la nota no se rompe fuera de Yggdrasil. Una etiqueta sin cerrar o con otra clase se ve tal cual.
- **Cómo se pinta:** GPUI coloca el texto como siempre y el tramo queda invisible (`fade_out`; un color transparente no tapa nada porque GPUI lo mezcla). Encima se pinta letra por letra con `paint_glyph` en la misma posición más el desplazamiento del efecto. El cursor, la selección y los saltos de línea no cambian. Florecer pinta la letra con otro tamaño, abierta desde su centro; el hueco no crece, así que tapa un poco a sus vecinas mientras dura. En los que recorren el tramo, el retraso entre letras se acorta en los tramos largos para que la última termine a tiempo (1,1 s). Código: `src/input/effects.rs` (`pose`: desplazamiento y tamaño de cada letra en cada instante) y `paint_effects` en `src/input/markdown.rs`.
- **Cuándo se mueve:** todos los tramos al abrir la nota, uno nuevo al aplicarlo y otra vez al pasar el puntero. Se queda quieto con el cursor dentro, mientras se escribe, y siempre con «Reducir movimiento» del sistema.
- **Aplicarlo:** un botón por efecto en la barra de formato, tras un separador. Quita el efecto si ya lo tiene.
- **Exportar:** el HTML lleva el efecto con CSS (`fx fx-<clase>`); en Temblar, Ondear y Florecer cada letra va en su caja (`fx-l`, con `--i` para el retraso). Cada animación existe dos veces con distinto nombre para que el puntero la vuelva a lanzar. Respeta `prefers-reduced-motion`. Word y PDF dejan el texto sin efecto. El contador de palabras no cuenta las etiquetas.
- **Probado en la app (macOS):** los cinco al abrir la nota, el texto sin doble trazo, los cinco botones, que se mueva al aplicarlo (Ondear), que el archivo guarde la etiqueta y el contador de palabras.
- **Sin probar:** que se repita al pasar el puntero (el control remoto de la app no mueve el puntero); el HTML exportado en un navegador; Windows y Linux.
- **Siguiente:** Big y Small necesitan otro tamaño de letra a mitad de párrafo, que GPUI 0.3 no permite en un `StyledText`: hay que elegir entre aplicarlos al párrafo entero o escribir un motor de texto propio. Explode, el último.

## Bienvenida y novedades

Desde la 1.1.0. La primera vez que se abre la app, un asistente recorre todas las funciones para dejarla al gusto: tema, ancho de las notas, ventanas translúcidas, mapa, rendimiento, efectos e IA. Tras actualizar, enseña solo lo que llegó después de la última versión vista y deja activarlo; quien venía de la 1.0.0 (sin bienvenida) ve lo nuevo desde la 1.0.0.

- **Registro:** `src/features.rs` (`ALL`). Cada función lleva su versión (`since`) y su control: un ajuste o `Control::Tour` con los pasos para usarla. **Toda función nueva entra aquí sin que nadie lo pida**; la regla está en [`CLAUDE.md`](../CLAUDE.md) y una prueba exige que su versión tenga apartado en `CHANGELOG.md`.
- **Ventana:** `src/welcome.rs`. Portada, un paso por función y «Listo»; «Saltar» la cierra. Se marca como vista (`seen_version` en `settings.json`) al abrirse, así que cerrarla a medias no la repite.
- **Volver a verla:** Configuración › General › Bienvenida, con «Novedades» (las de esta versión) y «Configurar» (el asistente completo).
- **Probado en la app (macOS):** datos vacíos (asistente completo, tema claro al momento, permiso de la IA guardado) y datos de la 1.0.0 (novedades de la 1.1.0, Ahorro guardado).

## Fase nueva: actualizarse desde la app

Un botón «Buscar actualizaciones» en Configuración que mire el último release de GitHub, lo descargue y lo instale. El repo es público y cada release ya publica paquetes y `SHA256SUMS.txt`.

1. Consultar `https://api.github.com/repos/edgarbuva/yggdrasil/releases/latest` y comparar `tag_name` con `CARGO_PKG_VERSION`. Al abrir la app, como mucho una vez al día, y siempre al pulsar el botón.
2. Descargar en segundo plano el paquete del sistema y comprobarlo con `SHA256SUMS.txt` antes de tocar nada.
3. Instalar según el sistema:
   - **Windows:** lanzar `…-setup.exe` en modo silencioso (`/VERYSILENT /SUPPRESSMSGBOXES`, Inno Setup) y cerrar la app; el instalador la reemplaza y la vuelve a abrir.
   - **Linux `.tar.gz`:** reemplazar el ejecutable y reiniciar. **`.deb`:** pide administrador; avisar y abrir la descarga.
   - **macOS:** hoy el paquete solo lleva firma ad-hoc (`codesign --sign -`) y el release v1.0.0 no trae `.dmg`. Hasta tener firma Developer ID con notarización, solo avisar y abrir la página del release; reemplazar el `.app` a mano puede chocar con Gatekeeper.
4. Antes de reiniciar, guardar las notas pendientes por la vía normal de salir (`quit`).
5. Pruebas: comparar versiones (`1.0.0` < `1.0.1` < `1.1.0`), elegir el paquete de cada sistema y rechazar un archivo con la suma equivocada.

## Probar en la app

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
```

Para no tocar tus notas, abre la app con otra carpeta de datos. En macOS o Linux:

```bash
YGGDRASIL_DATA=/tmp/yggdrasil-prueba cargo run --locked --release
```

En PowerShell:

```powershell
$env:YGGDRASIL_DATA = "$env:TEMP\yggdrasil-prueba"; cargo run --locked --release
```

Sin `YGGDRASIL_DATA`, la app usa tus bóvedas de siempre.

Prueba en los dos temas: escribir, deshacer, seleccionar, copiar y pegar, y que el `.md` guardado se lea bien en otro editor.

## Pendiente de ti

- Revisar y fusionar la PR #6 y después la #7.
- Probar a mano lo que quedó sin probar: los `.docx` en Word o LibreOffice, Windows y Linux, y pegar desde una hoja de cálculo real.
- Cuando esté todo, pasar `develop` a `main` y crear la etiqueta `v0.1.0` para [publicar](publicar.md).

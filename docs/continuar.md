# Continuar el trabajo

Documento temporal. Bórralo cuando estén terminadas las seis funciones.

## Dónde está todo

| Rama | Qué tiene | Estado |
| --- | --- | --- |
| `develop` | Marca, documentación y publicación de versiones (PR #5) | Fusionada |
| `enlaces-entre-notas` | Función 1, terminada | Sin PR |
| `tablas` | Lo anterior, más las funciones 2 y 3 y este documento | Sin PR |

| # | Función | Estado |
| --- | --- | --- |
| 1 | Enlaces entre notas | Hecha |
| 2 | Edición visual de tablas | Hecha |
| 3 | Exportar a Word, HTML y PDF | Hecha |
| 4 | Gráficos a partir de tablas | Por hacer |
| 5 | Diagramas Mermaid | Por hacer |
| 6 | Mapa de nodos | Por hacer, la última |
| 7 | Compilar, abrir y probar todo en la app | Por hacer |

## Empezar en otro equipo

```bash
git clone https://github.com/edgarbuva/yggdrasil.git   # o «git fetch» si ya lo tienes
cd yggdrasil
git switch tablas
cargo test --locked
```

Para pedírselo a Claude Code, abre la carpeta y escribe:

> Lee docs/continuar.md y sigue donde se quedó. Termina las tablas y continúa con las demás funciones en orden. Haz un commit por función y al final compila, abre la app y prueba todo.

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

Rama `graficos`. El gráfico sale de una tabla y cambia con ella.

1. Propuesta de formato: un comentario en la línea de encima, `<!-- gráfico: barras -->`. Otros editores no lo muestran y la tabla sigue siendo una tabla.
2. Tipos: barras, líneas, áreas y circular. La primera columna son las etiquetas y las demás, las series. Entiende `1.234,56`, `1,234.56`, `%` y monedas.
3. Crea una escena común de rectángulos, líneas, polígonos y textos, con dos salidas: GPUI en pantalla y SVG al exportar. Los diagramas y el mapa la reutilizan.
4. Se crea y se cambia desde el menú de la tabla. Colores distinguibles en los dos temas.

## Función 5: diagramas Mermaid

Rama `diagramas`. Se dibujan los bloques ```` ```mermaid ````, sin navegador.

1. Analizador propio para `flowchart`/`graph`, `sequenceDiagram` y `pie`. Lo que no se entienda se queda como código, con un aviso discreto.
2. Diagramas de flujo por capas: asigna niveles, ordena para reducir cruces y coloca. Limita el número de nodos.
3. Se ve el diagrama. Al pulsarlo, aparece el código para editarlo.
4. Usa la escena común, así que también se exporta.

## Función 6: mapa de nodos

Rama `mapa`, la última. Los datos ya existen en `links::Graph`.

1. Vista en su propia pestaña: notas como nodos y enlaces como líneas.
2. Colocación por fuerzas en segundo plano, con rejilla para no comparar todos con todos. Se detiene al estabilizarse: sin movimiento, no debe gastar procesador.
3. Arrastrar, acercar, buscar, filtrar por carpeta y abrir con un clic. Modo local, con los vecinos de la nota abierta.
4. Mide con 10 000 notas y 50 000 enlaces. Con enlaces, la app ocupaba 39 MB.

## Probar en la app

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
```

Para no tocar tus notas, abre la app con otra carpeta de datos, en PowerShell:

```powershell
$env:YGGDRASIL_DATA = "$env:TEMP\yggdrasil-prueba"; cargo run --locked --release
```

Prueba en los dos temas: escribir, deshacer, seleccionar, copiar y pegar, y que el `.md` guardado se lea bien en otro editor.

## Pendiente de ti

- Abrir la PR de `enlaces-entre-notas` hacia `develop`.
- Cuando esté todo, pasar `develop` a `main` y crear la etiqueta `v0.1.0` para [publicar](publicar.md).

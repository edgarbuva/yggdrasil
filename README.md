<div align="center">

<img src="assets/brand/logo.png" width="200" alt="Logo de Yggdrasil: un árbol de cristales verdes">

# Yggdrasil

**Tus notas Markdown, en carpetas que son tuyas.**

Una aplicación de escritorio para escribir por bloques, encontrar lo que guardaste<br>y, si quieres, dejar que una IA te ayude a ordenarlo.

[![CI](https://github.com/edgarbuva/yggdrasil/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/edgarbuva/yggdrasil/actions/workflows/ci.yml)
[![Versión](https://img.shields.io/github/v/release/edgarbuva/yggdrasil?label=versi%C3%B3n&color=1d7a55)](https://github.com/edgarbuva/yggdrasil/releases/latest)
![Windows, macOS y Linux](https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-1d7a55)
![Rust 1.100](https://img.shields.io/badge/Rust-1.100-1d7a55?logo=rust)

**[Descargar](https://github.com/edgarbuva/yggdrasil/releases/latest)** ·
**[Guía de uso](docs/guia.md)** ·
**[Documentación](docs/README.md)** ·
**[Cambios](CHANGELOG.md)**

</div>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/editor-oscuro.png">
  <img src="docs/images/editor-claro.png" alt="Una nota sobre un viaje a Islandia con cabecera de color, icono, tareas y lista, junto al explorador de notas">
</picture>

## Qué puedes hacer

| | |
| :---: | --- |
| ✍️ | **Escribir por bloques.** Títulos, listas, tareas, citas, tablas, código e imágenes con `+` o `/`, sin ver los símbolos de Markdown. Arrastra `⠿` para reordenar. |
| 🗂️ | **Conservar tus archivos.** Una bóveda es una carpeta normal con archivos `.md`. Ábrela con cualquier otro programa cuando quieras. |
| 🔗 | **Enlazar tus notas.** Escribe `[[` y elige una. Cada nota muestra cuáles la mencionan, las menciones aún sin enlazar y las notas parecidas, y los enlaces se corrigen solos al renombrar. |
| 🏷️ | **Ordenar con propiedades y etiquetas.** Propiedades con tipo bajo el título, `#etiquetas` en árbol, tipos que dan campos a las notas de una etiqueta y Bases: tablas, kanban, tarjetas y calendario de notas que se editan en su sitio. |
| 🧭 | **Pensar en tableros.** Lienzos con formas, textos y tarjetas que abren notas, PDFs y webs; se convierten en una nota resumen y se abren y guardan en el formato JSON Canvas de Obsidian. |
| 📅 | **Llevar un diario.** La nota de hoy con su plantilla, un diario continuo con todos los días seguidos, plantillas con fecha y hora y una captura rápida desde cualquier programa. |
| 🪟 | **Trabajar con varias notas.** Pestañas, paneles divididos, espacios de trabajo con nombre y guardado automático. |
| 🌳 | **Consultar tus memorias.** Busca en todas las bóvedas globales y copia citas que llevan a su nota original. Las bóvedas aisladas quedan aparte. |
| 🤖 | **Conectar una IA.** Un asistente como Claude trabaja solo en las bóvedas que elijas. Viene apagado y sus cambios se pueden revertir. |

## Novedades de la 1.7

- **Relaciones en las Bases**: `proyecto.estado` lee las propiedades de la nota enlazada, en columnas, filtros y orden.
- **Consultas vivas**: un bloque `consulta` dentro de una nota es una lista que se rehace sola.
- **Tipos** («supertags»): una etiqueta como `#persona` declara campos y plantilla para sus notas.
- **Kanban, tarjetas y calendario** como vistas de una Base.
- **Tableros de Obsidian**: abre y guarda archivos `.canvas` (JSON Canvas).
- **Notas, PDFs y webs en los tableros**, y **de tablero a nota**: elige tarjetas y crea con ellas una nota resumen.
- **Captura rápida**: ⌃⌥Espacio (Ctrl+Alt+Espacio en Windows) apunta en la nota del día o en la bandeja de entrada sin abrir la bóveda.

## Novedades de la 1.6

- **Fórmulas matemáticas** en LaTeX, compuestas con el algoritmo de TeX, en el editor y al exportar a PDF, Word y HTML.
- **Referencias de bloque**: enlaza o incrusta un párrafo concreto de otra nota con `[[Nota#^id]]`.
- **Bases**: una tabla de notas con sus propiedades como columnas, en el formato `.base` de Obsidian.
- **Notas al pie, etiquetas, listas plegables, vista previa de enlaces, diapositivas** y fusionar o dividir notas.
- **Historial de cada nota**, bloqueo con contraseña y temas propios.
- **Todo con el teclado**: F6 para pasar entre el árbol, las pestañas y la nota, y flechas en el árbol y los menús.
- **Títulos propios** con espacios, distintos del nombre del archivo, y plantillas guardadas aparte en cada bóveda.

La lista completa está en el [registro de cambios](CHANGELOG.md).

## En qué se diferencia

Yggdrasil comparte la idea de otros editores de notas en Markdown, como Obsidian: tus notas son archivos que viven en una carpeta tuya, y muchos de sus formatos (enlaces, etiquetas, notas al pie, referencias de bloque, Bases) se leen igual en los dos. Algunas cosas lo hacen distinto:

- **Es una aplicación nativa**, escrita en Rust con [GPUI], sin un navegador por dentro. Arranca rápido y suelta la memoria de lo que dejas de ver.
- **Editas por bloques**, sin ver los símbolos de Markdown, y el archivo sigue siendo Markdown normal.
- **La IA viene integrada y con límites.** Un servidor MCP propio da acceso solo a las bóvedas que elijas, con permisos por tipo de cambio, y cada cambio se puede deshacer.
- **Memorias entre bóvedas**: una búsqueda que cruza tus bóvedas globales y deja fuera las aisladas.
- **Convive con otros programas.** Si otro editor o una sincronización cambia una nota abierta, se reúnen los dos textos en lugar de pisarse.
- **Trae de serie** lo que en otros sitios suele ser un complemento: diario, plantillas, exportar a PDF, Word y HTML, fórmulas, diagramas Mermaid, un canvas para dibujar y webs en una pestaña.

[GPUI]: https://www.gpui.rs/

<table>
  <tr>
    <td width="50%"><img src="docs/images/portada.png" alt="Portada con el logo y tres bóvedas, en el tema oscuro"></td>
    <td width="50%"><img src="docs/images/paleta.png" alt="Paleta de búsqueda abierta sobre una nota, en el tema claro"></td>
  </tr>
  <tr>
    <td align="center">Tus bóvedas, en la portada</td>
    <td align="center">Notas, texto y órdenes con <kbd>Ctrl</kbd> <kbd>K</kbd> o <kbd>⌘</kbd> <kbd>K</kbd></td>
  </tr>
</table>

## Instalación

Descarga el archivo de tu sistema desde la [última versión](https://github.com/edgarbuva/yggdrasil/releases/latest).

| Sistema | Archivo |
| --- | --- |
| **Windows** 10 y 11 | `…-windows-x64-setup.exe`, o `.zip` para usarlo sin instalar |
| **macOS**, Apple Silicon e Intel | `…-macos-universal.dmg` |
| **Linux** x64 | `…-linux-x64.deb` o `.tar.gz` |

Los paquetes aún no están firmados y el sistema avisa la primera vez. La [guía de instalación](docs/instalar.md) explica cómo abrirlos.

## Compilar desde el código

Con [Rust](https://rustup.rs/) y las [herramientas de tu sistema](docs/compilar.md):

```bash
git clone https://github.com/edgarbuva/yggdrasil.git
cd yggdrasil
cargo run --locked --release
```

## Documentación

| Para usar Yggdrasil | Para trabajar en el proyecto |
| --- | --- |
| [Instalación](docs/instalar.md) | [Compilar y probar](docs/compilar.md) |
| [Guía de uso y atajos](docs/guia.md) | [Arquitectura](docs/arquitectura.md) |
| [Memoria local](docs/memoria.md) | [Publicar una versión](docs/publicar.md) |
| [Conectar una IA](docs/ia.md) | [Marca](docs/marca.md) |

<div align="center">
<br>
<img src="assets/brand/logo-simple.png" width="40" alt="">
<br>
<sub>Hecho con Rust y <a href="https://www.gpui.rs/">GPUI</a>. La licencia de GPUI está en <a href="LICENSE-GPUI">LICENSE-GPUI</a>.</sub>
</div>

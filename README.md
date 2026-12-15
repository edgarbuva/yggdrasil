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
| ✍️ | **Escribir por bloques.** Títulos, listas, tareas, citas, código e imágenes con `+` o `/`, sin ver los símbolos de Markdown. Arrastra `⠿` para reordenar. |
| 🗂️ | **Conservar tus archivos.** Una bóveda es una carpeta normal con archivos `.md`. Ábrela con cualquier otro programa cuando quieras. |
| 🔗 | **Enlazar tus notas.** Escribe `[[` y elige una. Cada nota muestra cuáles la mencionan, y los enlaces se corrigen solos al renombrar. |
| 🎨 | **Dar carácter a cada nota.** Un emoji y una cabecera de color, degradado o imagen. |
| 🪟 | **Trabajar con varias notas.** Pestañas, paneles divididos y guardado automático. |
| 🌳 | **Consultar tus memorias.** Busca en todas las bóvedas globales y copia citas que llevan a su nota original. Las bóvedas aisladas quedan aparte. |
| 🔀 | **Editar desde varios sitios.** Si otro programa cambia la misma nota, se reúnen los dos textos. Si chocan, se conservan ambos. |
| 🤖 | **Conectar una IA.** Un asistente como Claude trabaja solo en las bóvedas que elijas. Viene apagado y sus cambios se pueden revertir. |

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

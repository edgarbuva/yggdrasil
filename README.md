# Yggdrasil

Yggdrasil es una aplicación de escritorio para organizar y editar notas Markdown en bóvedas locales. Está escrita en Rust con GPUI. Permite trabajar con pestañas y paneles divididos, mover notas entre carpetas y guardar los cambios automáticamente.

- **Edición por bloques**: escribe sin ver los símbolos de Markdown. Con `+` o `/` añades títulos, listas, tareas, citas, código, separadores e imágenes. Arrastra `⠿` para reordenar o púlsalo para convertir, duplicar o eliminar el bloque. Las tablas se muestran con formato y se editan como texto.
- **Icono y cabecera**: cada nota puede llevar un emoji y un color, un degradado o una imagen. Se guardan en las propiedades `icon` y `cover` del archivo. Las imágenes se copian en la carpeta `adjuntos` de la bóveda.
- **Paleta**: busca por nombre o contenido, ejecuta órdenes y crea notas.
- **Bóvedas**: crea una nueva o abre una carpeta que ya tengas. Son carpetas normales con archivos `.md`.
- **Cambios de otros programas**: las notas y carpetas que cambian fuera de Yggdrasil se actualizan solas. Si editas una nota a la vez que otro programa, se reúnen los dos textos. Si ambos tocaron el mismo párrafo, o párrafos pegados, la otra versión queda al lado como `Nota (otra versión).md`. Si la nota está excluida de la memoria o no se puede comprobar su participación, la copia termina en `.md.bak` para que el índice no la incorpore.
- **Conexión con IA**: un asistente como Claude puede crear bóvedas, carpetas y notas, con iconos e imágenes. Está apagada de fábrica y solo llega a las bóvedas que elijas. Cada cambio queda en el historial y se puede revertir.
- **Tema** claro, oscuro o el del sistema.

## Atajos

En Linux y Windows usa Ctrl en lugar de ⌘.

| Acción | Atajo |
| --- | --- |
| Buscar notas, texto y órdenes | ⌘K o ⌘P |
| Consultar memorias | ⌘⇧F |
| Nueva nota / nueva carpeta | ⌘N / ⌘⇧N |
| Configuración | ⌘, |
| Nueva pestaña / cerrar pestaña | ⌘T / ⌘W |
| Negrita / cursiva | ⌘B / ⌘I |
| Tachado / código | ⌘⇧S / ⌘E |
| Poner o cambiar un enlace | ⌘⇧K |
| Duplicar el bloque | ⌘D |
| Subir / bajar el bloque | ⌥⇧↑ / ⌥⇧↓ |
| Deshacer / rehacer | ⌘Z / ⌘⇧Z |
| Sangrar o reducir un elemento de lista | Tab / ⇧Tab |
| Abrir un enlace | ⌘ + clic |

## Conectar una IA

En Configuración → Inteligencia artificial, activa la conexión, elige a qué bóvedas puede entrar y pulsa **Conectar** para Claude Code. Para otros programas, **Copiar** da el texto de su archivo de configuración.

La IA arranca Yggdrasil con `--mcp` y habla con él por la entrada y la salida estándar ([MCP](https://modelcontextprotocol.io)). No se abre ningún puerto. Para probar sin tocar tus datos, la variable `YGGDRASIL_DATA` cambia la carpeta de ajustes e historial.

## Consultar memorias

Abre **Memorias** en la barra lateral, escribe los términos y pulsa Intro. En Global se consultan las notas guardadas de las bóvedas globales de este equipo, incluso si están cerradas. En Aislado solo participa la bóveda activa.

Usa ↑ y ↓ para elegir una coincidencia e Intro para ampliar el texto original. Esc vuelve a la lista y, desde la lista, al editor. Si hay más resultados, pulsa **Mostrar más** o ⌘ + Intro. Si una fuente cambia, repite la búsqueda para consultar la revisión actual.

Desde el detalle, pulsa **Abrir nota** para enfocar la pestaña y resaltar la cita durante tres segundos. Si el borrador difiere del archivo, se conserva sin aplicar el salto. Al abrir otra bóveda global, puedes cancelar un conflicto de guardado y regresar a la consulta.

Pulsa **Añadir** en la lista o el detalle para reunir citas entre búsquedas. En **Revisar** puedes quitar citas, vaciar la selección o usar **Copiar citas**. Si alguna fuente cambió, revisa las restantes y vuelve a pulsar **Copiar citas**. Cerrar la consulta o cambiar de bóveda descarta la selección.

## Estado de memoria

Abre **Estado de memoria** junto a **Memorias**. El panel muestra las bóvedas autorizadas, el último recorrido de esta sesión y los cambios guardados que no se pudieron indexar. Puedes cerrarlo y seguir editando mientras trabaja.

Usa **Actualizar** después de mover o editar archivos Markdown con otra aplicación. Si la cobertura es incompleta, vuelve a conectar las fuentes y reintenta. Una nota guardada se conserva aunque falle la indexación.

Usa **Reconstruir** si el índice está dañado. Revisa el destino antes de confirmar. La operación global abarca todas las bóvedas globales. La aislada solo afecta al UUID indicado. Si falla, comprueba los permisos y la disponibilidad de las notas y reintenta. Tras el reemplazo, repite la consulta para obtener citas vigentes. Si hay un cambio de contexto pendiente, complétalo desde el administrador de bóvedas.

Consulta las [pruebas de mantenimiento en Linux y Windows](VALIDACION-MEMORIA.md).

## Exclusiones de memoria

Haz clic derecho en una nota o carpeta para ver si participa en la memoria. **Excluir de memoria** retira la ruta y sus descendientes actuales y futuros. Puedes seguir editando los archivos y buscándolos por nombre. En una bóveda anidada se aplican sus propias reglas.

Usa **Exclusiones de memoria** junto a **Notas** para revisar las rutas, incluso si ya no existen. Retirar una regla conserva las demás. Si una carpeta superior sigue excluida, el explorador indica cuál es. Las reglas permanecen en la ruta original. Antes de trasladar o renombrar una nota privada hacia una ruta habilitada, puedes cancelar el cambio.

La restricción entra en vigor al guardarse. Si falla la limpieza del índice local, usa **Reintentar actualización** en la lista de exclusiones o **Reintentar limpieza** en el administrador de bóvedas. La limpieza elimina las entradas lógicas de SQLite y FTS5. Las copias ya entregadas al portapapeles permanecen fuera del control de la aplicación.

## Compilación

Ejecuta los comandos desde la carpeta que contiene `Cargo.toml`. Instala [Rust con rustup](https://rustup.rs/) en el entorno donde vayas a compilar. El proyecto usa la edición 2024 de Rust. Para actualizar una instalación existente, ejecuta `rustup update stable`.

| Plataforma de destino | Entorno de compilación | Ejecutable optimizado |
| --- | --- | --- |
| macOS | [macOS](#macos) | `target/release/yggdrasil` |
| Linux x64 | [Ubuntu](#linux) | `target/release/yggdrasil` |
| Windows x64 | [PowerShell](#windows-desde-powershell) | `target/x86_64-pc-windows-msvc/release/yggdrasil.exe` |
| Windows x64 | [Ubuntu en WSL](#windows-desde-wsl) | `target/x86_64-pc-windows-gnu/release/yggdrasil.exe` |

### macOS

Instala las herramientas de línea de comandos con `xcode-select --install`. No hace falta Xcode completo: los shaders de Metal se compilan al abrir la aplicación.

```bash
cargo run --locked --release
```

GPUI necesita una versión reciente de Rust. Con la 1.98.1 no compila; con la 1.100.1 sí.

### Linux

En Ubuntu 24.04, instala las herramientas de compilación y las bibliotecas de escritorio.

```bash
sudo apt update
sudo apt install build-essential pkg-config libfontconfig1-dev libfreetype6-dev \
  libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libvulkan1 mesa-vulkan-drivers libglib2.0-bin xdg-utils
```

Para compilar y abrir la aplicación durante el desarrollo, ejecuta `cargo run --locked` en una sesión gráfica X11 o Wayland. En WSL necesitas WSLg para abrir la versión de Linux.

Para generar y ejecutar la versión optimizada, usa estos comandos.

```bash
cargo build --locked --release
./target/release/yggdrasil
```

### Windows desde PowerShell

Instala Visual Studio Build Tools con **Desarrollo para el escritorio con C++**, las herramientas MSVC para x64 y el SDK de Windows 10 u 11. El SDK incluye `fxc.exe`, que GPUI utiliza para compilar los shaders de Direct3D.

Abre PowerShell en el proyecto y ejecuta los siguientes comandos.

```powershell
rustup toolchain install stable-x86_64-pc-windows-msvc
cargo +stable-x86_64-pc-windows-msvc build --locked --release --target x86_64-pc-windows-msvc
.\target\x86_64-pc-windows-msvc\release\yggdrasil.exe
```

Si GPUI no encuentra `fxc.exe`, define `$env:GPUI_FXC_PATH` con la ruta completa del archivo en el SDK y repite la compilación.

### Windows desde WSL

Usa Ubuntu en WSL con Rust instalado dentro de Linux. Comprueba que puedes ejecutar programas de Windows desde esa terminal con `cmd.exe /c ver`.

Instala MinGW-w64 y añade el destino de Rust para Windows x64.

```bash
sudo apt update
sudo apt install build-essential python3 gcc-mingw-w64-x86-64-posix binutils-mingw-w64-x86-64
rustup target add x86_64-pc-windows-gnu
```

Compila con el [script del proyecto](scripts/build-windows.sh). El script detecta MinGW-w64 en el PATH o en `~/.local/opt/mingw-w64/usr/bin` y configura Cargo automáticamente.

```bash
bash scripts/build-windows.sh --release
```

Puedes iniciar la aplicación directamente desde WSL.

```bash
./target/x86_64-pc-windows-gnu/release/yggdrasil.exe
```

El script compila y ejecuta [un programa auxiliar](scripts/compile-shaders.c) para generar los shaders de Direct3D que GPUI integra en el ejecutable. **Abre `yggdrasil.exe`**. El archivo `compile-shaders.exe` es una herramienta de consola que termina al completar ese paso.

Si aparece `Exec format error` al ejecutar el auxiliar, comprueba que WSL tenga habilitada la ejecución de programas de Windows. Una compilación cruzada con solo `cargo build --target x86_64-pc-windows-gnu` puede producir un ejecutable de desarrollo sin shaders válidos.

## Desarrollo y pruebas

Para compilar en modo de desarrollo, omite `--release` y busca el ejecutable en la carpeta `debug` en lugar de `release`. Desde WSL, usa `bash scripts/build-windows.sh --debug` para generar la versión de desarrollo de Windows.

Estos comandos verifican el formato, ejecutan las pruebas y analizan el código.

```bash
rustup component add rustfmt clippy
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

En Linux o Windows con escritorio gráfico, ejecuta por separado la prueba de salida segura. Abre una ventana oculta de GPUI, simula una nota temporal ilegible, cancela el cambio y reintenta el salto a otra bóveda.

```bash
cargo test --locked --bin yggdrasil cancel_global_jump_in_workspace -- --ignored
```

Para comprobar la cancelación de una regla y del traslado de una nota excluida, ejecuta esta segunda prueba gráfica en un proceso independiente.

```bash
cargo test --locked --bin yggdrasil cancel_rule_and_private_move_in_workspace -- --ignored
```

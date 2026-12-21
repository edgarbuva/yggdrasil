# Compilar y probar

[← Documentación](README.md)

Ejecuta los comandos desde la carpeta que contiene `Cargo.toml`. Instala [Rust con rustup](https://rustup.rs/) en el entorno donde vayas a compilar. La primera vez, rustup descarga la versión que fija [`rust-toolchain.toml`](../rust-toolchain.toml).

| Plataforma de destino | Entorno de compilación | Ejecutable optimizado |
| --- | --- | --- |
| macOS | [macOS](#macos) | `target/release/yggdrasil` |
| Linux x64 | [Ubuntu](#linux) | `target/release/yggdrasil` |
| Windows x64 | [PowerShell](#windows-desde-powershell) | `target/x86_64-pc-windows-msvc/release/yggdrasil.exe` |
| Windows x64 | [Ubuntu en WSL](#windows-desde-wsl) | `target/x86_64-pc-windows-gnu/release/yggdrasil.exe` |

## macOS

Instala las herramientas de línea de comandos con `xcode-select --install`. No hace falta Xcode completo: los shaders de Metal se compilan al abrir la aplicación.

```bash
cargo run --locked --release
```

## Linux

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

## Windows desde PowerShell

Instala Visual Studio Build Tools con **Desarrollo para el escritorio con C++**, las herramientas MSVC para x64 y el SDK de Windows 10 u 11. El SDK incluye `fxc.exe`, que GPUI utiliza para compilar los shaders de Direct3D.

Abre PowerShell en el proyecto y ejecuta los siguientes comandos.

```powershell
cargo build --locked --release --target x86_64-pc-windows-msvc
.\target\x86_64-pc-windows-msvc\release\yggdrasil.exe
```

Si GPUI no encuentra `fxc.exe`, define `$env:GPUI_FXC_PATH` con la ruta completa del archivo en el SDK y repite la compilación.

## Windows desde WSL

Usa Ubuntu en WSL con Rust instalado dentro de Linux. Comprueba que puedes ejecutar programas de Windows desde esa terminal con `cmd.exe /c ver`.

Instala MinGW-w64 y añade el destino de Rust para Windows x64.

```bash
sudo apt update
sudo apt install build-essential python3 gcc-mingw-w64-x86-64-posix binutils-mingw-w64-x86-64
rustup target add x86_64-pc-windows-gnu
```

Compila con el [script del proyecto](../scripts/build-windows.sh). El script detecta MinGW-w64 en el PATH o en `~/.local/opt/mingw-w64/usr/bin` y configura Cargo automáticamente.

```bash
bash scripts/build-windows.sh --release
```

El script copia `WebView2Loader.dll` junto a `yggdrasil.exe`. Distribuye ambos archivos juntos en las compilaciones GNU. El editor integrado usa Microsoft Edge WebView2 Runtime en Windows. El destino MSVC enlaza el cargador de forma estática.

Puedes iniciar la aplicación directamente desde WSL.

```bash
./target/x86_64-pc-windows-gnu/release/yggdrasil.exe
```

El script compila y ejecuta [un programa auxiliar](../scripts/compile-shaders.c) para generar los shaders de Direct3D que GPUI integra en el ejecutable. **Abre `yggdrasil.exe`**. El archivo `compile-shaders.exe` es una herramienta de consola que termina al completar ese paso.

Si aparece `Exec format error` al ejecutar el auxiliar, comprueba que WSL tenga habilitada la ejecución de programas de Windows. Una compilación cruzada con solo `cargo build --target x86_64-pc-windows-gnu` puede producir un ejecutable de desarrollo sin shaders válidos.

## Pruebas

Para compilar en modo de desarrollo, omite `--release` y busca el ejecutable en la carpeta `debug` en lugar de `release`. Desde WSL, usa `bash scripts/build-windows.sh --debug` para generar la versión de desarrollo de Windows.

Estos comandos verifican el formato, ejecutan las pruebas y analizan el código.

```bash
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

GitHub ejecuta las comprobaciones anteriores, salvo las pruebas gráficas, en cada pull request: en Linux si va hacia `develop` y en los tres sistemas si va hacia `main`. Están en [`ci.yml`](../.github/workflows/ci.yml).

## Probar sin tocar tus notas

`YGGDRASIL_DATA` cambia la carpeta de ajustes, registro de bóvedas e historial. Sin ella, la carpeta es `%USERPROFILE%\.drasil` en Windows y `yggdrasil` dentro de la carpeta de datos locales del sistema en Linux y macOS. En Windows no está en AppData porque la app de escritorio de Claude desvía lo que escriben sus procesos (el servidor MCP y los hooks) a una copia privada de AppData. Al arrancar, la app mueve a la carpeta nueva lo que quedara en `%LOCALAPPDATA%\yggdrasil`.

```powershell
$env:YGGDRASIL_DATA = "$env:TEMP\yggdrasil-pruebas"; cargo run --locked
```

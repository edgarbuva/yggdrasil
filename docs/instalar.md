# Instalación

[← Documentación](README.md)

Los archivos están en la [última versión](https://github.com/edgarbuva/yggdrasil/releases/latest).

| Sistema | Archivo |
| --- | --- |
| Windows 10 y 11, x64 | `yggdrasil-…-windows-x64-setup.exe` |
| Windows, sin instalar | `yggdrasil-…-windows-x64.zip` |
| macOS, Apple Silicon e Intel | `yggdrasil-…-macos-universal.dmg` |
| Ubuntu 24.04 o posterior, x64 | `yggdrasil-…-linux-x64.deb` |
| Otras distribuciones, x64 | `yggdrasil-…-linux-x64.tar.gz` |

Los paquetes todavía no llevan la firma de un desarrollador reconocido, así que Windows y macOS avisan la primera vez.

## Windows

Abre el instalador. Si aparece SmartScreen, pulsa **Más información** y **Ejecutar de todas formas**. Se instala solo para tu usuario y no pide permisos de administrador.

## macOS

Abre el `.dmg` y arrastra Yggdrasil a Aplicaciones. Si macOS impide abrirla, ve a Ajustes del Sistema → Privacidad y seguridad y pulsa **Abrir igualmente**.

## Linux

En Ubuntu y derivadas:

```bash
sudo apt install ./yggdrasil-*-linux-x64.deb
```

En otras distribuciones con glibc 2.39 o posterior, extrae el paquete en tu carpeta personal. Añade también el icono y la entrada del menú.

```bash
mkdir -p ~/.local
tar -xzf yggdrasil-*-linux-x64.tar.gz --strip-components=1 -C ~/.local
```

`~/.local/bin` debe estar en el `PATH`. Yggdrasil necesita un controlador de Vulkan.

## Comprobar la descarga

Cada versión incluye `SHA256SUMS.txt`. Descárgalo junto al paquete y ejecuta:

```bash
sha256sum --check --ignore-missing SHA256SUMS.txt
```

En Windows, compara el resultado de este comando con la línea del archivo:

```powershell
Get-FileHash .\yggdrasil-*.exe
```

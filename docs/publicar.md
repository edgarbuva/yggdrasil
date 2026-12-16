# Publicar una versión

[← Documentación](README.md)

Al subir una etiqueta `v…`, GitHub compila los paquetes de Windows, macOS y Linux y los publica en [Releases](https://github.com/edgarbuva/yggdrasil/releases).

```mermaid
flowchart LR
    A[Etiqueta v0.2.0] --> B{¿Coincide con Cargo.toml<br>y está en CHANGELOG.md?}
    B -- no --> X[Se detiene]
    B -- sí --> C[Windows<br>instalador y zip]
    B -- sí --> D[macOS<br>dmg universal]
    B -- sí --> E[Linux<br>deb y tar.gz]
    C & D & E --> F[Sumas SHA-256]
    F --> G[Versión publicada]
```

## Pasos

El trabajo se integra en `develop` y las versiones salen de `main`.

| Pull request | Qué se comprueba |
| --- | --- |
| Hacia `develop` | Formato, clippy y pruebas en Linux |
| De `develop` a `main` | Formato, clippy y pruebas en Linux y Windows, y que la versión tenga su apartado en el CHANGELOG. No se compilan paquetes |
| Etiqueta `v…` | Nada más: solo compila los paquetes de Windows, macOS y Linux y los publica. Las pruebas ya pasaron en la pull request |

1. En una rama creada desde `develop`, cambia `version` en `Cargo.toml` y ejecuta `cargo check` para que `Cargo.lock` la recoja.
2. En [`CHANGELOG.md`](../CHANGELOG.md), añade un apartado `## [0.2.0] - AAAA-MM-DD` con los cambios. Ese texto encabeza la página de la versión.
3. Une la rama a `develop`. Después abre una pull request de `develop` a `main` y únela cuando pasen las comprobaciones.
4. Crea la etiqueta sobre `main` y súbela.

```bash
git switch main
git pull
git tag v0.2.0
git push origin v0.2.0
```

Si falla un paquete, no se publica nada. Un fallo pasajero se resuelve con **Re-run failed jobs** en la pestaña Actions. Si hay que corregir código, elimina la etiqueta con `git push origin :v0.2.0` y `git tag -d v0.2.0`, une el arreglo y vuelve a crearla.

Una versión con guion, como `0.2.0-beta.1`, se publica como versión previa y no sustituye a la última estable.

## Ensayar sin publicar

Para compilar los paquetes sin publicar, lánzalo en Actions → **Versión** → **Run workflow**. Los paquetes quedan adjuntos a esa ejecución.

En tu equipo, cada script deja su resultado en `dist/`:

| Sistema | Comando |
| --- | --- |
| Windows, con [Inno Setup 6](https://jrsoftware.org/isdl.php) | `.\packaging\windows\package.ps1` |
| macOS | `bash packaging/macos/package.sh` |
| Ubuntu | `bash packaging/linux/package.sh` |

## Firma

Los paquetes salen sin firma de desarrollador. Para evitar los avisos del sistema hacen falta un certificado de firma de código en Windows y una cuenta de Apple Developer en macOS.

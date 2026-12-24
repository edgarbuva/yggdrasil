# Colaborar en Drasil

El código, los comentarios, la interfaz y los commits van en español.

## Avisar de un fallo o proponer algo

Abre una [incidencia](https://github.com/edgarbuva/yggdrasil/issues/new/choose). Los fallos de seguridad van por otro camino: mira [SECURITY.md](SECURITY.md).

## Cambiar el código

1. Prepara tu equipo con [Compilar y probar](docs/compilar.md). La [arquitectura](docs/arquitectura.md) cuenta cómo se reparte el código.
2. Crea una rama desde `develop` y abre la pull request hacia `develop`.
3. Comprueba antes de entregar:

   ```bash
   cargo fmt --check
   cargo clippy --locked --all-targets -- -D warnings
   cargo test --locked
   ```

4. Si añades una función que el usuario ve, regístrala en [`src/features.rs`](src/features.rs) y en el [registro de cambios](CHANGELOG.md).

Drasil cuida la memoria: libera lo que deje de usarse y evita dependencias que no hagan falta.

## Licencia

Al enviar un cambio aceptas que se distribuya con la licencia [Apache 2.0](LICENSE) del proyecto.

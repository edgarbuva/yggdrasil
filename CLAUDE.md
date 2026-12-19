# Yggdrasil

Editor de notas Markdown nativo, en Rust con GPUI. El código, los comentarios, la interfaz y los commits van en español.

## Cada función nueva entra en la bienvenida

Sin que nadie lo pida: toda función que el usuario vea, use o configure se registra en
[`src/features.rs`](src/features.rs) (`ALL`), en el mismo cambio que la crea.

- `since`: la versión en la que sale (la próxima que se publique).
- `control`: el ajuste que se puede tocar desde la bienvenida (añade un caso a `Control` y su vista en `src/welcome.rs` si es nuevo) o `Control::Tour` con los pasos para usarla.
- Así aparece en el asistente de la primera vez y en las novedades de quien actualiza desde una versión anterior. No hay que tocar nada más para que se muestre.
- Añade también la línea en `CHANGELOG.md`, en el apartado de esa versión. La prueba `every_feature_version_is_published_in_the_changelog` falla si la versión de una función no tiene apartado o es posterior a la de `Cargo.toml`.

Si la función tiene un ajuste, va también en Configuración (`src/settings.rs`).

## Comprobar antes de entregar

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Publicar una versión: [docs/publicar.md](docs/publicar.md). Escribir plugins: [docs/plugins.md](docs/plugins.md), con el ejemplo en `examples/plugin-tablas`. Estado del trabajo y fases: [docs/continuar.md](docs/continuar.md).

## Learned rules

- Always minimize RAM usage and keep good performance, and free memory for anything that is no longer in use.

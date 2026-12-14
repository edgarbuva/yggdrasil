# Arquitectura

[← Documentación](README.md)

Yggdrasil es un solo ejecutable de Rust. Abre ventanas con [GPUI](https://www.gpui.rs/) o, con `--mcp`, atiende a un asistente de IA sin interfaz.

```mermaid
flowchart TB
    U([Persona]) --> W[Ventanas<br>main · workspace · settings]
    AI([Asistente de IA]) -- JSON-RPC por stdin y stdout --> M[mcp]
    W --> I[Editor por bloques<br>input]
    W --> S[storage]
    I --> S
    M --> P{access<br>¿permitido?}
    P --> S
    M --> H[(history)]
    S --> V[(Bóvedas<br>archivos .md)]
    S -- guardado --> X[memory]
    X --> D[(SQLite + FTS5)]
    W -- consultas --> X
```

## Principios

- **El archivo `.md` es la verdad.** Cada gesto del editor es una edición del Markdown. No hay otro formato.
- **El índice se puede perder.** SQLite solo guarda datos derivados y se reconstruye desde las notas. Guardar una nota nunca espera al índice.
- **Los permisos se comprueban al actuar.** La memoria y la conexión con IA consultan el registro vigente, no una copia de la sesión.
- **Las versiones en conflicto se conservan.** Si otra aplicación cambia la misma nota, se reúnen los textos o se guardan los dos.

## Módulos

| Ruta | Responsabilidad |
| --- | --- |
| `src/main.rs` | Arranque, portada y ventana de bóvedas |
| `src/workspace/` | Ventana de una bóveda: paneles, pestañas, explorador, paleta y memorias |
| `src/input/` | Editor. `visual.rs` y `typing.rs` son funciones puras sobre el texto |
| `src/storage/` | Lectura y escritura de notas, registro de bóvedas y papelera |
| `src/memory/` | Índice, consultas, mantenimiento, exclusiones y aislamiento |
| `src/mcp/`, `src/access.rs`, `src/history.rs` | Conexión con IA, permisos y cambios reversibles |
| `src/merge.rs` | Unión de dos ediciones, párrafo a párrafo |
| `src/pictures.rs` | Carga de imágenes al tamaño en que se ven |
| `src/theme.rs`, `src/ui.rs`, `src/motion.rs` | Colores, piezas compartidas y animación |
| `build.rs` | Icono y datos de versión del ejecutable de Windows |
| `packaging/` | Instaladores de cada sistema |

`storage` y `memory` forman una biblioteca que compila sin la interfaz (`--no-default-features`).

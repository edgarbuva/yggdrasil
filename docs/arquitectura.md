# Arquitectura

[← Documentación](README.md)

Drasil es un solo ejecutable de Rust. Abre ventanas con [GPUI](https://www.gpui.rs/) o, con `--mcp`, atiende a un asistente de IA sin interfaz.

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
    S -- guardado de Markdown --> X[memory]
    W --> C[canvas_server]
    C --> F[Archivos .ycanvas]
    C --> B[Editor web local y LAN opcional]
    X --> D[(SQLite + FTS5)]
    W -- consultas --> X
```

## Principios

- **El archivo `.md` es la verdad.** Cada gesto del editor es una edición del Markdown. Los [canvas](canvas-tecnica.md) usan archivos independientes `.ycanvas` y quedan fuera de la memoria.
- **El índice se puede perder.** SQLite solo guarda datos derivados y se reconstruye desde las notas. Guardar una nota nunca espera al índice.
- **Los permisos se comprueban al actuar.** La memoria y la conexión con IA consultan el registro vigente, no una copia de la sesión.
- **Las versiones en conflicto se conservan.** Si otra aplicación cambia la misma nota, se reúnen los textos o se guardan los dos.

## Módulos

| Ruta | Responsabilidad |
| --- | --- |
| `src/main.rs` | Arranque, portada y ventana de bóvedas |
| `src/workspace/` | Ventana de una bóveda: paneles, pestañas, explorador, paleta y memorias |
| `src/canvas_server.rs`, `src/workspace/canvases.rs`, `canvas-web/` | Documentos de canvas, sesiones, panel de GPUI y editor de navegador |
| `src/input/` | Editor. `visual.rs` y `typing.rs` son funciones puras sobre el texto |
| `src/board.rs`, `src/input/boards.rs` | El kanban de una hoja: la tabla de Markdown y cómo se pinta |
| `src/player.rs`, `src/input/sounds.rs` | Leer un audio, su onda y su salida en cada sistema, y el reproductor de la hoja |
| `src/links.rs` | Enlaces entre notas: a cuál lleva cada `[[…]]`, quién enlaza con quién y cómo se reescriben |
| `src/storage/` | Lectura y escritura de notas, registro de bóvedas y papelera |
| `src/memory/` | Índice, consultas, mantenimiento, exclusiones y aislamiento |
| `src/mcp/`, `src/access.rs`, `src/history.rs` | Conexión con IA, permisos y cambios reversibles |
| `src/merge.rs` | Unión de dos ediciones, párrafo a párrafo |
| `src/pictures.rs` | Carga de imágenes al tamaño en que se ven |
| `src/theme.rs`, `src/ui.rs`, `src/motion.rs` | Colores, piezas compartidas y animación |
| `build.rs` | Icono y datos de versión del ejecutable de Windows |
| `packaging/` | Instaladores de cada sistema |

`storage` y `memory` forman una biblioteca que compila sin la interfaz (`--no-default-features`).

## Enlaces

Al abrir una bóveda se lee en segundo plano y se guarda en memoria un grafo con el nombre, el icono y los enlaces de cada nota, nunca su texto. Las líneas que se ven en «Enlazada desde» se leen del disco al mostrarlas. Con 10 000 notas y 50 000 enlaces, el grafo ocupa unos 5 MB.

El grafo se actualiza al guardar, crear, mover o borrar, y al volver a la ventana. Entonces solo se releen los archivos cuya fecha o tamaño cambió. No usa el índice de `memory`, que deja fuera las notas excluidas.

Al mover una nota solo se reescriben los enlaces que llevarían a otro sitio. Los de notas cerradas pasan por el mismo guardado que reúne ediciones. Los de notas abiertas se cambian en su editor, para no perder lo que esté sin guardar.

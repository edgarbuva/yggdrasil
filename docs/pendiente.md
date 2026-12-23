# Pendiente

Junta lo que quedaba abierto en los documentos de continuación de la 1.6.0 y la 1.7.0, que están en el historial de git. Lo hecho se cuenta en el [CHANGELOG](../CHANGELOG.md). Revisado el 2026-12-22, en la rama `1.8.0`.

## 1.8.0: memoria

- [ ] Publicarla ([publicar.md](publicar.md)): la última etiqueta es `v1.7.2`.
- [ ] Probarla en la app: crear la rama de memoria, activar «Resumen de cada sesión» y ver una sesión real de Claude Code entrar y recuperarse. Los dos hooks ya se probaron a mano con datos aislados.
- [ ] La lista de comandos del resumen toma por acción algunas consultas, como `git ls-files` (`acts` en `src/mcp/sessions.rs`).

## Probar en la app

De las versiones ya publicadas quedó esto sin comprobar.

- [ ] Arreglos y piezas sueltas de la 1.6.0 (paneles translúcidos, desplazamiento a la par, diario, plantillas, marcadores, modo foco, esquema) y su RAM. Falta medirla también en notas al pie y etiquetas.
- [ ] Diapositivas y bloqueo con contraseña.
- [ ] Referencias de bloque: copiar referencia, ⌘ + clic, vista previa, incrustar y editar el original, y RAM con varias incrustaciones.
- [ ] Bases: escribir en el YAML, editar una celda de una nota abierta sin guardar, «Nueva Base» y si una nota creada por fuera entra sola en la tabla.
- [ ] Teclado en el menú de varias notas y en el de división; órdenes de plantillas.
- [ ] Consultas vivas: insertar con «/», abrir una nota, notas que entran o salen, varias en una nota larga, y RAM.
- [ ] Tipos: crear, rellenar campos, nota de un tipo, Base del tipo, borrar, y RAM.
- [ ] Kanban entre columnas, meses del calendario y portadas.
- [ ] JSON Canvas: abrir un `.canvas` de Obsidian y abrir en Obsidian uno exportado.
- [ ] Tarjetas de tablero: añadir, abrir, invitado por red local; y el resto de «De tablero a nota».
- [ ] Captura rápida en Windows.
- [ ] Vista avanzada: menús de estado y de «Nueva» con el ratón, y la pista «N de N tareas».

## Fallos y límites conocidos

- [ ] Una etiqueta sola en su línea (`#persona`) se pinta como título (`compact_level` en `src/input/markdown.rs`).
- [ ] Una nota con `title` propio puede salir en su propia consulta exportada.
- [ ] Las incrustaciones no salen al exportar, no se incrusta un bloque de la misma nota y la tarjeta no pinta imágenes ni tablas.
- [ ] Deshacer una fusión de notas desde la app es a mano.
- [ ] Menús de rama, propiedades, comentarios y editor sin recorrido con flechas.

## Mejoras sin hacer

- [ ] Bases: fórmulas, resúmenes, añadir columnas y filtros con botones, reordenar tarjetas, crear nota desde una columna o un día, portadas en tarjetas, vista semanal.
- [ ] Tipos: campos obligatorios; renombrar un tipo no cambia la etiqueta.
- [ ] Tableros: ver el contenido en la tarjeta, arrastrar una nota desde el explorador, abrir notas desde el navegador en Linux, sincronizar `.canvas`, flechas y extractos en «De tablero a nota».
- [ ] Captura rápida: elegir otro atajo.
- [ ] Vista avanzada: «Todas las notas» de todas las ramas a la vez.
- [ ] Notas al pie al pie de cada página en PDF.
- [ ] Aparcado: ecuaciones editables en Word (OMML) y MathML en HTML.

## Funciones grandes (nivel 5)

Ninguna está empezada.

- [ ] **Importador** de Obsidian, Notion, Bear y Evernote, archivo a archivo, con informe y sin pisar. MCP: `import`.
- [ ] **Grabadora de audio** en la nota, directa a archivo en `adjuntos`. MCP: `list_attachments`.
- [ ] **Resumir y preguntar a la rama** desde la app, con el proveedor conectado y viendo antes lo que se envía.
- [ ] **PDFs con subrayados** convertidos en notas enlazadas a su página. MCP: `read_highlights`.
- [ ] **Notas y carpetas cifradas**, fuera del índice y de la IA. El MCP no las lista ni las lee.

Fuera del alcance, porque necesitan servidor o cuenta: sincronización en la nube, coedición con cuentas y publicación web.

## Reglas para cada función

- Lo que se deja de usar se suelta: vistas y tareas caen con su dueño, las cachés tienen tope y se vacían en `trim::release`, y tras cerrar algo se llama a `trim_soon`. Solo se pinta lo que está en pantalla.
- Presupuesto de RAM: 25 MB en el selector, 35 MB con una rama abierta, 10 MB más por nota, y al cerrar volver al reposo (±5 MB). Se mide en release, esperando 3 s tras cerrar. En macOS la huella medida ya ronda los 42–44 MB en reposo.
- MCP: mismos permisos que la app, escribir se puede deshacer, nunca pisa, respeta las exclusiones, respuestas cortas y paginadas, y prueba en `src/mcp/tests.rs`.
- Además: `src/features.rs`, `CHANGELOG.md`, `docs/guia.md` y Configuración si tiene ajuste.

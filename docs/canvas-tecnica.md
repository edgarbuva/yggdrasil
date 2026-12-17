# Canvas colaborativo en Yggdrasil

Implementación y validación local del 16 de diciembre de 2026. Consultar la [guía](guia.md#canvas-colaborativo) y la [matriz de herramientas](canvas-paridad.md).

## Arquitectura elegida

GPUI administra los archivos, las pestañas y el acceso. El anfitrión Rust mantiene un documento por sesión en [canvas_server.rs](../src/canvas_server.rs). Cada pestaña de Windows y macOS conserva una [vista web integrada](../src/workspace/embedded.rs) que utiliza el mismo [editor](../canvas-web/) que los invitados. GPUI coloca la vista en coordenadas lógicas y la oculta durante los diálogos o al cambiar de pestaña. La aplicación mantiene el control de la sesión. En Linux se conserva el navegador externo. El editor mide su superficie en píxeles CSS y ajusta la resolución interna según la densidad de la pantalla. La posición del puntero se calcula sobre el mismo rectángulo antes de aplicar el desplazamiento y el zoom.

El editor se sirve en la interfaz de bucle local al abrir el archivo. Compartir inicia otra escucha en una IPv4 privada o de enlace local. Se priorizan las interfaces físicas frente a varios adaptadores virtuales comunes. Las redes aisladas por el router, una VPN o un cortafuegos pueden impedir la conexión. Tras cambiar de red, detener la sesión y compartir de nuevo. El anfitrión y los invitados usan enlaces diferentes. Los invitados pueden editar todos los objetos. La identidad visual es informativa.

El fragmento de la URL contiene una credencial aleatoria de sesión. El navegador la presenta en el cuerpo de cada POST a /sync. El servidor comprueba el origen, la autoridad y la credencial. Las únicas rutas de lectura sirven el editor común. El documento contiene todos sus adjuntos y nunca proporciona acceso al sistema de archivos del anfitrión. El enlace y los datos viajan por HTTP sin cifrado. Usar exclusivamente una red de confianza. Revocar elimina la escucha LAN, quienes ya descargaron el documento conservan su copia. El cliente que pierde el canal puede no distinguir la revocación de un corte de red.

## Formato, guardado y recuperación

El archivo .ycanvas contiene JSON de versión 1. Cada identificador de objeto tiene geometría y propiedades de estilo o contenido. Las escenas son encuadres guardados. Los adjuntos se incluyen como datos base64. Un documento admite 32 MiB y un adjunto original hasta 20 MB antes de codificación. La presencia y las credenciales solo permanecen en memoria. La sesión limita las operaciones aceptadas a 250 000 y admite hasta 32 entradas simultáneas de presencia antes de reservar los últimos espacios al anfitrión. Volver a abrir el archivo comienza otra sesión.

1. El cliente carga el estado completo y envía lotes ordenados con identidad por pestaña y operación. Al recuperar el canal se reenvían los cambios aún sin confirmar.
2. El servidor combina campos independientes. Si cambia el mismo campo prevalece la última operación aceptada. En texto se comparan los extremos comunes en Unicode con la base del diálogo. Dos cambios separados se combinan. En un solapamiento ambiguo se conservan ambas variantes separadas por un salto de línea. El borrado prevalece sobre parches tardíos, salvo una recreación explícita al deshacer.
3. Antes de sustituir el archivo, se escribe y sincroniza un temporal del mismo directorio y se comprueba la huella del original. Ante sustitución o modificación externa se devuelve conflicto. La copia local se puede rescatar desde el menú. El indicador Guardado requiere una respuesta posterior a la persistencia. Las operaciones repetidas se deduplican durante la sesión.
4. Cada petición normal solicita solo objetos modificados desde la revisión anterior, incluidos borrados. Se envían los cambios locales al terminar la petición en curso. Entre respuestas y nuevas consultas se esperan 120 ms en solitario, 60 ms con participantes en reposo y 16 ms durante la actividad compartida y los 900 ms siguientes. Solo se mantiene una petición en curso por cliente. Los cursores y trazos provisionales caducan después de cinco segundos sin noticias. Ante un corte se incrementa la espera. El cierre de una pestaña descartada por el sistema puede perder cambios pendientes. El anfitrión únicamente puede avisar de errores de escritura que recibió.

## Mediciones exploratorias

Linux x86_64, Intel Core Ultra 5 125U, Node 25.8.1 y Chromium 160.0.8195.19. Dos réplicas locales crearon 20 trazos de 250 puntos cada una e intercambiaron sus datos. Se tomó la mediana de cinco ejecuciones tras una de calentamiento. Los tiempos incluyen construir, unir y serializar el estado. JSON usa objetos y las bibliotecas comparadas usan una cadena inmutable por trazo. El ensayo no incluye renderizado, transporte, disco ni edición simultánea de un mismo campo.

| Representación | Mediana | Bytes finales | Bytes gzip |
|---|---:|---:|---:|
| JSON en Node | 7,9 ms | 148 645 | 23 047 |
| Yrs mediante ywasm 0.28.2 | 0,7 ms | 149 082 | 23 294 |
| Automerge 3.5.0 | 23,5 ms | 27 032 | 12 217 |

Yrs obtuvo la menor duración en esta muestra y Automerge el menor tamaño de archivo. Sus módulos WASM ocuparon aproximadamente 984 KiB y 3,5 MiB respectivamente. Ambas bibliotecas declaran MIT y se usaron únicamente para el experimento. El protocolo propio aprovecha la disponibilidad de un único anfitrión durante la sesión y evita enviar esos módulos al teléfono. Los cuatro recursos del editor sumaron 53 199 bytes, unos 17 kB al comprimirlos juntos como referencia. El servidor entrega los recursos sin compresión. La revisión de licencias transitivas para distribución sigue pendiente.

En una prueba aparte con el anfitrión de desarrollo y dos páginas de Chromium en la misma computadora, abrir ambas en frío y recibir la primera respuesta tomó 154 ms. Para doce trazos de 250 puntos, la mediana de tiempo hasta observar el objeto en el otro cliente fue de 133,5 ms, con un máximo de 698 ms. La primera llamada local a crear y dibujar tardó 115 ms y las once siguientes entre 0,9 y 2,1 ms. El proceso de prueba ocupaba 7168 KiB residentes al terminar, sin contar navegador ni aplicación de escritorio. Las cifras son orientativas y dependen de la carga del equipo. No caracterizan una red wifi real.

## Reproducción

Desde la raíz del proyecto Rust, en una red privada de confianza, ejecutar lo siguiente. Los paquetes de Node solo se usan en desarrollo. La aplicación funciona sin ellos.

```sh
cargo test
cargo test --no-default-features --lib canvas
cargo build --example canvas_test
TOOLS=$(mktemp -d)
npm install --prefix "$TOOLS" playwright @automerge/automerge@3.5.0 ywasm@0.28.2
"$TOOLS/node_modules/.bin/playwright" install chromium
export NODE_PATH="$TOOLS/node_modules"
node scripts/benchmark-canvas.cjs
node scripts/test-canvas-geometry.cjs
node scripts/test-canvas.cjs
```

## Evidencia y pendientes

- Rust cubre formato, creación, permisos entre documentos, recuperación, exclusiones al reconstruir la memoria, ediciones y reintentos. Las pruebas del espacio de trabajo cubren la visibilidad en el explorador y la separación de las notas.
- Chromium con tres contextos independientes cubre edición concurrente, eventos táctiles simulados, seguimiento vertical y horizontal, desconexión y reconexión, deshacer local, texto concurrente, exportaciones y caducidad del enlace. Las pruebas de geometría cubren anclajes, borrado y restauración, guías, ocho instrumentos, escenas y recarga.
- En una pantalla virtual Xvfb se creó una bóveda temporal desde GPUI, se leyó el QR de la pantalla y se comprobó la escritura desde Chromium. Se provocó un cambio externo, se canceló el cierre ante la advertencia y se verificó el reintento tras restaurar el original.
- Faltan la validación en iOS y Android físicos, presión y rechazo de palma reales, suspensión por el sistema, usabilidad de las herramientas con teclado virtual, documentos grandes, cambios de interfaz de red y una comparación de las salidas en visores independientes. Los resultados del emulador no acreditan estas condiciones.

### Última pasada de validación

La suite completa de Rust dio 254 pruebas aprobadas, 5 ignoradas y 0 fallidas. Las 11 pruebas filtradas por canvas en la biblioteca sin escritorio también pasaron. Se ejecutaron `cargo fmt --check`, `cargo clippy --all-targets` y `git diff --check` sin diagnósticos. Al arrancar con `--mcp` en un directorio temporal no se observaron sockets abiertos.

Se comprobó la entrada de un invitado durante un trazo provisional, su reemplazo por un trazo definitivo, la retirada del cursor tras desconexión, la reunión de prefijo y sufijo de dos ediciones y el guardado tras reconectar. Las pruebas de geometría incluyeron la descarga de un adjunto con comparación de bytes, recuperación de formato después de reabrir, bloqueo, deshacer agrupado, dos contactos, cancelación y dos niveles de presión inyectados desde Chromium.

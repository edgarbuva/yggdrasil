# Memoria local

[← Documentación](README.md)

La memoria es un índice de tus notas que vive en este equipo. Sirve para encontrar una frase en todas las bóvedas globales y copiarla con su cita.

## Consultar memorias

Abre **Memorias** en la barra lateral, escribe los términos y pulsa Intro. En Global se consultan las notas guardadas de las bóvedas globales de este equipo, incluso si están cerradas. En Aislado solo participa la bóveda activa.

Usa ↑ y ↓ para elegir una coincidencia e Intro para ampliar el texto original. Esc vuelve a la lista y, desde la lista, al editor. Si hay más resultados, pulsa **Mostrar más** o ⌘ + Intro. Si una fuente cambia, repite la búsqueda para consultar la revisión actual.

Desde el detalle, pulsa **Abrir nota** para enfocar la pestaña y resaltar la cita durante tres segundos. Si el borrador difiere del archivo, se conserva sin aplicar el salto. Al abrir otra bóveda global, puedes cancelar un conflicto de guardado y regresar a la consulta.

Pulsa **Añadir** en la lista o el detalle para reunir citas entre búsquedas. En **Revisar** puedes quitar citas, vaciar la selección o usar **Copiar citas**. Si alguna fuente cambió, revisa las restantes y vuelve a pulsar **Copiar citas**. Cerrar la consulta o cambiar de bóveda descarta la selección.

## Estado de memoria

Abre **Estado de memoria** junto a **Memorias**. El panel muestra las bóvedas autorizadas, el último recorrido de esta sesión y los cambios guardados que no se pudieron indexar. Puedes cerrarlo y seguir editando mientras trabaja.

Usa **Actualizar** después de mover o editar archivos Markdown con otra aplicación. Si la cobertura es incompleta, vuelve a conectar las fuentes y reintenta. Una nota guardada se conserva aunque falle la indexación.

Usa **Reconstruir** si el índice está dañado. Revisa el destino antes de confirmar. La operación global abarca todas las bóvedas globales. La aislada solo afecta al UUID indicado. Si falla, comprueba los permisos y la disponibilidad de las notas y reintenta. Tras el reemplazo, repite la consulta para obtener citas vigentes. Si hay un cambio de contexto pendiente, complétalo desde el administrador de bóvedas.

Consulta las [pruebas de mantenimiento en Linux y Windows](validacion-memoria.md).

## Exclusiones de memoria

Haz clic derecho en una nota o carpeta para ver si participa en la memoria. **Excluir de memoria** retira la ruta y sus descendientes actuales y futuros. Puedes seguir editando los archivos y buscándolos por nombre. En una bóveda anidada se aplican sus propias reglas.

Usa **Exclusiones de memoria** junto a **Notas** para revisar las rutas, incluso si ya no existen. Retirar una regla conserva las demás. Si una carpeta superior sigue excluida, el explorador indica cuál es. Las reglas permanecen en la ruta original. Antes de trasladar o renombrar una nota privada hacia una ruta habilitada, puedes cancelar el cambio.

La restricción entra en vigor al guardarse. Si falla la limpieza del índice local, usa **Reintentar actualización** en la lista de exclusiones o **Reintentar limpieza** en el administrador de bóvedas. La limpieza elimina las entradas lógicas de SQLite y FTS5. Las copias ya entregadas al portapapeles permanecen fuera del control de la aplicación.

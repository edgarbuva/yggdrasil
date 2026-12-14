# Validación de la memoria local

14 de diciembre de 2026 · SPEC 11

## Entorno y reproducción

Se usó el perfil de pruebas de Rust en Linux x64 bajo WSL y Windows x64. Los ejecutables de Windows se compilaron desde Linux para `x86_64-pc-windows-gnu` y se ejecutaron de forma nativa en Windows. Cada plataforma ejecutó 42 pruebas de biblioteca y 44 de aplicación. Las tres pruebas gráficas adicionales se ejecutaron por separado con ventanas GPUI ocultas.

Para repetir en un entorno de desarrollo con escritorio, ejecuta cada comando por separado desde el repositorio.

```sh
cargo test --locked
cargo test --locked --bin yggdrasil maintenance_matrix -- --nocapture
cargo test --locked --bin yggdrasil cancel_rebuild_in_workspace -- --ignored
cargo test --locked --bin yggdrasil cancel_rule_and_private_move -- --ignored
cargo test --locked --bin yggdrasil cancel_global_jump -- --ignored
```

## Resultados de la matriz

Trabajo y Estudios comparten el índice global. Cliente A y Cliente B tienen índices aislados. La prueba usa directorios temporales, añade 5 000 párrafos a una nota y cronometra desde la solicitud de actualización hasta su finalización. Son observaciones individuales, sin umbrales de rendimiento.

| Plataforma | Actualización de 185 042 bytes | Citas Markdown | Dos notas originales | Aperturas por fase |
| --- | ---: | ---: | ---: | ---: |
| Linux | 222,74 ms | 229 bytes | 185 131 bytes | 3/3 |
| Windows | 216,84 ms | 229 bytes | 185 131 bytes | 3/3 |

| Consulta global | Coincidencias | Evidencia |
| --- | ---: | --- |
| PostgreSQL | 2 | Decisión en Trabajo, aprobado. Alternativa en Estudios, descartado. |
| pendiente validar | 1 | Seguimiento en Estudios, validar respaldo. |
| repetido | 2 | Una aparición en cada nota global. |
| motor elegido | 0 | La paráfrasis carece de términos compartidos con la decisión. La búsqueda es léxica. |
| calendario lunar | 0 | Sin evidencia verificable. |
| confidencial | 0 | La única aparición está excluida. |

Se verificaron los rangos de apertura y el contenido literal de las citas antes de reconstruir, después de provocar un fallo con Markdown de UTF-8 inválido y tras la recuperación. Las tres fases produjeron las mismas citas ordenadas por sección. Cada índice aislado dañado rechazó la búsqueda y recuperó únicamente su propia coincidencia tras reconstruir. El archivo global conservó exactamente los mismos bytes.

## Cobertura y fallos reproducibles

| Regla | Comprobación |
| --- | --- |
| RN-MEM-01 | La matriz excluye Privada.md y comprueba su ausencia incluso después del reemplazo. |
| RN-MEM-02 | `refresh_reconciles_external_edits_offline_sources_and_concurrent_save` detiene el trabajador entre lectura y publicación, guarda una revisión extensa y repite el recorrido. |
| RN-MEM-03 | `maintenance_matrix` abre cada cita local y remota y compara los bytes en el rango del editor. |
| RN-MEM-04 | La prueba de actualización renombra, elimina y agrega notas, desconecta una raíz y comprueba que no aparezcan duplicados al reconectarla. |
| RN-MEM-05 | La matriz comprueba las consultas vacías de evidencia y distingue material excluido, términos ausentes y paráfrasis. |
| RN-MEM-06 | `failed_transaction_rolls_back_fts_and_restart_recovers` interrumpe una escritura SQLite y verifica que el Markdown se conserva. `replacement_rejects_reused_rows_and_preserves_failed_target` provoca un fallo antes de publicar y comprueba el rechazo de referencias previas. |
| RN-MEM-07 | Revisión de código de `start_form` y `scope::options` para la preselección Global y la opción Aislado. `versioned_registry_keeps_identity_and_scope` comprueba la persistencia. |
| RN-MEM-08 | La matriz comprueba el aislamiento. `concurrent_global_requests_join_and_scoped_retries_never_redirect` verifica un recorrido global compartido y el rechazo de reintentos obsoletos. `pending_change_survives_restart_and_failed_retries` recupera la transición suspendida. |

La prueba `fresh_request_does_not_inherit_a_stale_startup_scan` registra otra bóveda durante un recorrido de arranque. La solicitud posterior vuelve a resolver el registro y recupera la nota recién incorporada.

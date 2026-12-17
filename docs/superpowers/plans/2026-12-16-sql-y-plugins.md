# SQL básico y plugins de la comunidad — plan de implementación (1.4.0)

> **Para agentes:** SUB-SKILL OBLIGATORIA: superpowers:subagent-driven-development (recomendada) o superpowers:executing-plans para ejecutar este plan tarea a tarea. Los pasos usan casillas (`- [ ]`).

**Objetivo:** abrir y editar archivos SQL como código o como diagrama de tablas, editarlos también desde el MCP, y abrir Yggdrasil a plugins de la comunidad que añaden secciones, botones, vistas y comandos sin hacer más pesada la app.

**Arquitectura:** el SQL es un módulo puro (`src/sql/`) que lee y reescribe el DDL; la vista de diagrama es una entidad GPUI que solo se crea al pedirla. Los plugins son **procesos aparte** que hablan JSON-RPC por stdio; declaran en `plugin.json` dónde aparecen (huecos) y describen su interfaz con un árbol de componentes que Yggdrasil dibuja. Nada de SQL ni de plugins se ejecuta, se reserva o se lanza si la bóveda no tiene `.sql` o no hay plugins activos.

**Tecnología:** Rust, GPUI 0.3, serde_json, sha2. Sin dependencias nuevas: los paquetes se descargan con `curl` y se abren con `tar`, como ya hace `src/update.rs`.

**Spec:** las decisiones acordadas en la conversación del 2026-12-16, recogidas abajo en «Decisiones».

## Decisiones

1. Va todo en la 1.4.0 y en la misma rama `version-1.4.0`. La PR #31 crece con estos cambios.
2. Extensiones SQL: `sql`, `ddl`, `pgsql`, `psql`, `mysql`, sin distinguir mayúsculas. El parser tolera los dialectos PostgreSQL, MySQL y SQLite: comillas `"x"`, `` `x` `` y `[x]`, `IF NOT EXISTS`, nombres con esquema (`public.x`), `SERIAL` y `AUTO_INCREMENT`.
3. Parser propio, solo de DDL: `CREATE TABLE`, `PRIMARY KEY`, `REFERENCES` en línea y `FOREIGN KEY` de tabla, `ALTER TABLE … ADD [CONSTRAINT n] FOREIGN KEY`. Cualquier otra sentencia se guarda tal cual y nunca se toca. Se descarta `sqlparser` porque es grande y no conserva el texto original.
4. La posición de cada tabla se guarda en el mismo archivo, en un comentario final: `-- yggdrasil:layout {"tables":{"clientes":[120,80]}}`. Las claves van en inglés.
5. El diagrama se abre con **Ctrl/⌘+Mayús+G** («Diagrama SQL») y con el botón «Código / Diagrama» de la pestaña. Cada cambio gráfico reescribe solo la sentencia afectada y entra en el deshacer del editor.
6. Edición gráfica básica: mover tablas, crear y borrar tablas, renombrar, añadir, quitar y cambiar columnas (nombre, tipo, PK, nulo) y crear o borrar relaciones arrastrando de columna a columna.
7. Carga diferida: si la bóveda no tiene archivos SQL, no se parsea nada, no se crea ninguna vista y «Diagrama SQL» no sale en la paleta. Rust enlaza el código igual; «no cargar» significa cero trabajo, cero memoria y cero hilos.
8. Plugins: un proceso por plugin, lanzado **la primera vez que hace falta**: al desplegar su sección, abrir su vista, pulsar su botón o ejecutar su comando. Un plugin que se cae 3 veces en una sesión se desactiva.
9. Huecos de la API 1: `sidebar`, `views`, `files`, `toolbar`, `commands`, `context`, `settings`, `status`.
10. Componentes de la API 1: `text`, `button`, `field`, `select`, `check`, `form`, `list`, `tree`, `table`, `code`, `chart`, `canvas` y `stack`. Un tipo desconocido se dibuja como «Componente no compatible» y no rompe nada.
11. Versiones: `API_VERSION = 1`. El manifiesto declara `"api": "^1"` y `"yggdrasil": ">=1.4.0"`, y la app rechaza, con el motivo, lo que no cumple.
12. Instalación desde Configuración › Plugins: desde una carpeta, desde un `.tar.gz` o desde el catálogo comunitario (JSON con `sha256` por sistema). La URL del catálogo es una constante; crear su repo es tarea de los dueños del proyecto y queda fuera de este plan.
13. Permisos: `vault:read`, `vault:write`, `network` y `process`. Solo controlan lo que el plugin pide a la app. El aviso al instalar dice claramente que un plugin es un programa con los permisos del usuario.

## Restricciones globales

- Código, comentarios, interfaz y commits en español. Claves JSON, bloques y marcadores en inglés.
- Cada función visible va en `src/features.rs` (`since: "1.4.0"`) y en el apartado `## [1.4.0]` del `CHANGELOG.md`, en el mismo cambio que la crea. Si tiene un ajuste, va también en `src/settings.rs`.
- Antes de cada commit: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` y `cargo test --locked`. Clippy corre también en Linux: el código solo de un sistema lleva `cfg`.
- El hilo de la interfaz nunca espera a un plugin ni lee archivos grandes: eso va en `cx.background_executor()`.
- Ningún dato del usuario va en una URL.

## Revisión: casos que ninguna prueba cubre todavía

1. **Un `.sql` a medio escribir** (paréntesis sin cerrar, `CREATE TABLE x (` al final): el parser no entra en pánico y el diagrama muestra lo que sí se entendió. Prueba en la tarea 1: `parses_what_it_can_from_unfinished_text`.
2. **Un volcado enorme** (10 MB de `INSERT`): el parser salta las sentencias que no son DDL sin trocearlas y el diagrama tarda menos de 200 ms. Prueba en la tarea 1: `skips_big_insert_dumps_quickly`.
3. **Un plugin que no responde, escribe basura en stdout o inunda de mensajes:** la petición caduca a los 5 s, la línea basura se descarta y la interfaz no se bloquea. Pruebas en la tarea 10: `a_silent_plugin_times_out`, `garbage_lines_are_ignored`.
4. **El `.sql` cambia por fuera** (otro editor, el MCP) con el diagrama abierto: se vuelve a parsear y se conserva el comentario de posiciones. Prueba en la tarea 3: `edits_keep_the_layout_comment`. En la tarea 6, el diagrama se refresca con `set_text`.
5. **Nombres con comillas, espacios o mayúsculas** (`"Order Items"`, `` `Clientes` ``): la ida y vuelta los conserva. Prueba en la tarea 3: `quoted_names_survive_a_round_trip`.

---

## Parte A — SQL

### Task 1: Modelo y parser de DDL

**Archivos:**
- Crear: `src/sql/mod.rs` (modelo y `pub mod parse; pub mod layout; pub mod edit;`), `src/sql/parse.rs`
- Modificar: `src/main.rs` / `src/lib.rs`: declarar `mod sql;` donde están los demás módulos

**Interfaces que deja:**
```rust
pub const EXTENSIONS: [&str; 5] = ["sql", "ddl", "pgsql", "psql", "mysql"];
pub fn is_sql(path: &Path) -> bool;
#[derive(Clone, Debug, PartialEq, Default)] pub struct Schema { pub tables: Vec<Table>, pub relations: Vec<Relation> }
#[derive(Clone, Debug, PartialEq)] pub struct Table { pub name: String, pub columns: Vec<Column>, pub span: Range<usize> }
#[derive(Clone, Debug, PartialEq)] pub struct Column { pub name: String, pub ty: String, pub primary: bool, pub nullable: bool, pub unique: bool, pub default: Option<String> }
#[derive(Clone, Debug, PartialEq)] pub struct Relation { pub from: (String, String), pub to: (String, String), pub span: Option<Range<usize>> } // span = ALTER TABLE propio, None si va en línea
pub fn parse(text: &str) -> Schema; // en parse.rs, reexportada
```
`span` es el rango en bytes de la sentencia entera, incluido el `;`. Los nombres se guardan sin comillas. Una FK en línea o de tabla crea su `Relation` con `span: None`.

- [ ] **Paso 1: pruebas que fallan** (en `src/sql/parse.rs`, `mod tests`)
  - `reads_the_shop_example`: el esquema de las imágenes (clientes, pedidos, categorias, productos, direcciones, detalle_pedido). Comprueba 6 tablas y 5 relaciones (`pedidos.cliente_id→clientes.id`, `direcciones.cliente_id→clientes.id`, `detalle_pedido.pedido_id→pedidos.id`, `detalle_pedido.producto_id→productos.id`, `productos.categoria_id→categorias.id`), que `precio` de productos tiene `ty == "decimal(10,2)"` y que `clientes.id` es `primary`.
  - `understands_each_dialect`: `"Order Items"`, `` `Clientes` ``, `[dbo].[x]`, `public.pedidos`, `IF NOT EXISTS`, `SERIAL`, `INT AUTO_INCREMENT PRIMARY KEY` y `PRIMARY KEY (a, b)` de tabla. Los nombres quedan como `Order Items`, `Clientes`, `x` y `pedidos`.
  - `reads_foreign_keys_added_later`: `ALTER TABLE p ADD CONSTRAINT fk FOREIGN KEY (c) REFERENCES q(id);` da una `Relation` con `span == Some(rango exacto de esa sentencia)`.
  - `ignores_other_statements_and_semicolons_in_strings`: `INSERT … ';' …`, `-- ;`, `/* ; */`, `CREATE INDEX` y `CREATE VIEW` no crean tablas ni cortan sentencias.
  - `parses_what_it_can_from_unfinished_text`: `"CREATE TABLE a (id int);\nCREATE TABLE b ("` da 1 tabla completa y la `b` sin columnas. No entra en pánico.
  - `skips_big_insert_dumps_quickly`: 10 MB de `INSERT INTO t VALUES (…);` más un `CREATE TABLE` se parsean en menos de 200 ms (`Instant`) y dan 1 tabla.
- [ ] **Paso 2:** `cargo test --locked sql::parse` → FALLA (no existe el módulo).
- [ ] **Paso 3:** escribir `parse`. Primero un lexer de una pasada que respeta comillas y comentarios y parte por `;` de nivel superior. Luego, por sentencia, mirar solo las primeras palabras clave; las que no son `CREATE TABLE` ni `ALTER TABLE … FOREIGN KEY` no se trocean.
- [ ] **Paso 4:** `cargo test --locked sql::parse` → PASA.
- [ ] **Paso 5:** commit: «Lee el DDL de los archivos SQL».

### Task 2: Posiciones de las tablas

**Archivos:** crear `src/sql/layout.rs`

**Interfaces que deja:**
```rust
pub type Positions = BTreeMap<String, (f32, f32)>;
pub const MARK: &str = "-- yggdrasil:layout ";
pub fn read(text: &str) -> Positions;                        // vacío si no hay comentario o está roto
pub fn write(text: &str, positions: &Positions) -> String;   // sustituye el comentario o lo añade al final, con el salto de línea del archivo
pub fn auto(schema: &Schema, known: &Positions) -> Positions; // completa las que faltan
```
`auto` coloca las tablas sin posición en columnas según su profundidad de relaciones: primero las que no apuntan a nadie. Las columnas van separadas 340 px y las filas `28 * (columnas + 2) + 60` px.

- [ ] **Paso 1: pruebas que fallan**: `reads_and_writes_the_layout_comment` (ida y vuelta, `\r\n` conservado, un solo comentario aunque se escriba dos veces), `a_broken_comment_reads_as_empty` y `auto_places_referenced_tables_first` (con el ejemplo de la tarea 1, `clientes` y `categorias` en la columna 0 y `detalle_pedido` en una columna mayor que `pedidos`; las ya conocidas no se mueven).
- [ ] **Paso 2:** ejecutar → FALLA.
- [ ] **Paso 3:** escribir las tres funciones.
- [ ] **Paso 4:** ejecutar → PASA.
- [ ] **Paso 5:** commit: «Guarda dónde va cada tabla en el propio archivo SQL».

### Task 3: Cambios sobre el SQL

**Archivos:** crear `src/sql/edit.rs`

**Interfaces que deja:**
```rust
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SchemaEdit {
    AddTable { name: String },
    DropTable { name: String },
    RenameTable { from: String, to: String },
    AddColumn { table: String, column: ColumnSpec },
    AlterColumn { table: String, name: String, column: ColumnSpec },
    DropColumn { table: String, name: String },
    AddRelation { from_table: String, from_column: String, to_table: String, to_column: String },
    DropRelation { from_table: String, from_column: String },
    Move { table: String, x: f32, y: f32 },
}
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct ColumnSpec { pub name: String, #[serde(rename = "type")] pub ty: String, #[serde(default)] pub primary: bool, #[serde(default = "yes")] pub nullable: bool }
#[derive(Debug, thiserror::Error)] pub enum SqlError { #[error("No existe la tabla «{0}».")] NoTable(String), #[error("No existe la columna «{0}».")] NoColumn(String), #[error("Ya existe «{0}».")] Exists(String) }
pub fn apply(text: &str, edit: &SchemaEdit) -> Result<String, SqlError>;
pub fn render_table(table: &Table, relations: &[Relation]) -> String; // CREATE TABLE con 4 espacios de sangría y las FK en línea que tenía
```
Reglas:
- Solo se reescribe el `span` de la tabla afectada. El resto del archivo queda byte a byte igual.
- Los nombres se citan con `"` solo si lo necesitan (espacios, mayúsculas o una palabra reservada).
- `AddRelation` añade al final, antes del comentario de posiciones, `ALTER TABLE <t> ADD CONSTRAINT fk_<t>_<c> FOREIGN KEY (<c>) REFERENCES <rt>(<rc>);`.
- `DropTable` quita también las relaciones que la nombran.
- `RenameTable` cambia sus referencias y su clave en las posiciones.
- `Move` solo toca el comentario de posiciones (`layout::write`).

- [ ] **Paso 1: pruebas que fallan**:
  - `adding_a_column_rewrites_only_that_table` (las demás sentencias y un `INSERT` quedan idénticos);
  - `add_and_drop_relation_round_trip`;
  - `dropping_a_table_removes_its_relations`;
  - `renaming_updates_references_and_layout`;
  - `quoted_names_survive_a_round_trip` (`"Order Items"`);
  - `edits_keep_the_layout_comment`;
  - `errors_name_what_is_missing` (`NoTable("x")`).
  - Cada prueba vuelve a parsear el resultado con `parse` y compara el `Schema`.
- [ ] **Paso 2:** ejecutar → FALLA.
- [ ] **Paso 3:** escribir `apply` y `render_table`.
- [ ] **Paso 4:** ejecutar → PASA.
- [ ] **Paso 5:** commit: «Reescribe el SQL desde cambios sobre su esquema».

### Task 4: Los archivos SQL en la bóveda y su editor de código

**Archivos:**
- Modificar: `src/workspace.rs:48` (`list` admite `sql::is_sql`), el árbol de la barra lateral en `src/workspace/explorer.rs` (icono `code` para los SQL) y la apertura de notas en `src/workspace/panes.rs` / `editing.rs` (un SQL se abre con `input::new` sin cuerpo Markdown, en fuente mono, con `bare` y sin efectos de texto)
- Crear: `src/workspace/sql_files.rs`

**Interfaces que deja:**
```rust
impl Workspace { pub(super) fn vault_has_sql(&mut self) -> bool; } // cacheado; se invalida con los eventos de `outside.rs`
impl Tab { pub fn is_sql(&self) -> bool; }
```
`vault_has_sql` recorre la bóveda en segundo plano una sola vez, se detiene en el primer SQL que encuentra y guarda el resultado. Un SQL creado o borrado por fuera lo invalida. Ninguna otra parte de la app lee el contenido de un SQL hasta que se abre.

- [ ] **Paso 1: pruebas que fallan**: `lists_sql_files_next_to_notes` (`list` incluye `a.sql` y `b.PSQL`; no incluye `c.sqlite` ni `d.sql.bak`) y `finds_sql_only_when_there_is_some` (función pura `any_sql(dir) -> bool` sobre un `tempdir`).
- [ ] **Paso 2:** ejecutar → FALLA.
- [ ] **Paso 3:** escribir los cambios. Un SQL guardado usa el mismo camino de guardado y conflicto que una nota. La memoria de la IA (`src/memory`) sigue mirando solo `.md`.
- [ ] **Paso 4:** ejecutar → PASA. A mano: abrir un `.sql`, escribir, guardar y ver que Ctrl+Z funciona.
- [ ] **Paso 5:** commit: «Abre y edita archivos SQL como código».

### Task 5: Vista de diagrama (solo ver y mover)

**Archivos:**
- Crear: `src/workspace/schema_map.rs` (vista), `src/sql/route.rs` (trazado puro de las líneas)
- Modificar: `src/workspace/panes.rs` (`Tab.schema: Option<(Entity<SchemaMap>, Subscription)>`), `src/workspace/palette.rs` (`Command::Schema`, icono `table`, «Diagrama SQL», atajo `Mayús+G`, solo si `vault_has_sql()`), `src/workspace/controls.rs:249` (`("g", true) => self.run(Command::Schema, …)`), la barra de la pestaña en `src/workspace/header.rs` (conmutador «Código / Diagrama» solo en pestañas SQL)

**Interfaces que deja:**
```rust
pub(crate) enum SchemaEvent { Edit(sql::edit::SchemaEdit) }
impl SchemaMap { pub(crate) fn new(cx: &mut Context<Self>) -> Self; pub(crate) fn set_text(&mut self, text: SharedString, cx: &mut Context<Self>); }
// route.rs
pub struct Card { pub x: f32, pub y: f32, pub w: f32, pub row_y: f32 } // row_y = centro de la fila, relativo a la tarjeta
pub fn route(from: Card, to: Card) -> Vec<(f32, f32)>; // ortogonal: sale por el lado más cercano a `to`, 24 px recto, codo, entra por el lado de `to`
```
Cómo se ve (como en las imágenes):
- Tarjetas de 260 px de ancho, con fondo `t.raised` y un borde superior de 3 px del color de la tabla. Ese color sale de una paleta de 6, por el índice de la tabla.
- Cabecera con icono `table`, nombre en seminegrita y botón `more`.
- Filas de 28 px: icono de llave si es PK, icono `link` si es FK, nombre y tipo en mono, alineado a la derecha, con `t.faint`.
- Las líneas usan `t.line_strong` y llevan una insignia redonda «1» en el extremo de la PK y «N» en el de la FK.
- Fondo de puntos; arrastrar el fondo mueve la vista y la rueda acerca (mismo patrón que `NoteMap`); botones «encajar», «−» y «+».
- Arrastrar una tarjeta emite `SchemaEvent::Edit(Move{…})` al soltar. El workspace lo aplica al editor de la pestaña con `sql::edit::apply`, así entra en el deshacer y se guarda como cualquier cambio.
- `set_text` se llama cada vez que cambia el contenido del editor de esa pestaña. El parseo va en segundo plano, con una generación para descartar resultados viejos.

- [ ] **Paso 1: pruebas que fallan** (en `route.rs`): `routes_leave_toward_the_target` (`to` a la derecha: el primer tramo va hacia +x; `to` debajo y a la izquierda: sale por la izquierda), `routes_are_orthogonal` (cada tramo es horizontal o vertical) y `routes_end_at_the_row_centres`.
- [ ] **Paso 2:** ejecutar → FALLA.
- [ ] **Paso 3:** escribir `route` y la vista. La vista se crea solo al pulsar «Diagrama» o Ctrl+Mayús+G sobre una pestaña SQL. En otra pestaña, el atajo abre la búsqueda con el texto `.sql`.
- [ ] **Paso 4:** ejecutar → PASA. A mano: el ejemplo de la tarea 1 se ve como la primera imagen, mover una tabla deja la posición en el comentario y Ctrl+Z la devuelve.
- [ ] **Paso 5:** commit: «Dibuja los archivos SQL como diagrama de tablas».

### Task 6: Edición gráfica

**Archivos:** modificar `src/workspace/schema_map.rs`. Crear `src/workspace/schema_edit.rs` (popovers y menú), si `schema_map.rs` pasa de unas 900 líneas.

**Interfaces:** consume `SchemaEdit` (tarea 3) y `SchemaEvent` (tarea 5). Añade funciones puras en `schema_map.rs`:
```rust
fn hit_column(cards: &[(String, Card, usize)], at: (f32, f32)) -> Option<(String, usize)>; // tabla e índice de columna en un punto del mundo
fn hit_relation(paths: &[Vec<(f32, f32)>], at: (f32, f32), tolerance: f32) -> Option<usize>;
```
Gestos:
- Botón «+ Tabla» en la barra de herramientas → `AddTable{name:"nueva_tabla"}` con nombre libre (`nueva_tabla_2`…).
- Menú `more` de la tarjeta: «Renombrar», «Añadir columna» y «Borrar tabla» (esta pide confirmación).
- Doble clic en una columna abre el editor de columna: nombre, tipo (campo con sugerencias `int`, `bigint`, `varchar(255)`, `text`, `boolean`, `date`, `timestamp`, `decimal(10,2)`), PK y nulo, con los botones «Guardar» y «Quitar».
- Cada columna tiene un tirador redondo a cada lado, visible al pasar el puntero. Arrastrar de uno a otra columna emite `AddRelation`, con origen = la columna desde la que se arrastra.
- Clic en una línea la selecciona; Supr o Retroceso → `DropRelation`.

- [ ] **Paso 1: pruebas que fallan**: `hits_the_column_under_the_pointer` (fila 0 = cabecera, sin columna; fila 2 = columna 1) y `hits_a_relation_within_tolerance`.
- [ ] **Paso 2:** ejecutar → FALLA.
- [ ] **Paso 3:** escribir las funciones y los gestos. Un `SqlError` se muestra con el aviso flotante de la pestaña (`announce`).
- [ ] **Paso 4:** ejecutar → PASA. A mano: crear `nueva_tabla` y relacionar `detalle_pedido.cantidad` con ella, como en la segunda imagen; el código SQL refleja cada paso.
- [ ] **Paso 5:** commit: «Edita el esquema SQL desde el diagrama».

### Task 6b: Diagrama de toda la bóveda

Decidido con el usuario el 16/12/2026. Va después de la tarea 6 y antes de la 7.

**Qué es:** Ctrl+Mayús+G abre, como el mapa de nodos (Ctrl+G), una pestaña con **todas las tablas de todos los SQL de la bóveda**, unidas. Las relaciones entre archivos sí se dibujan (una migración por tabla, como en Laravel o en carpetas de migraciones SQL). Dentro de una pestaña SQL, el botón «Diagrama» sigue mostrando solo ese archivo.

**Archivos:**
- Crear: `src/sql/vault.rs`, que es puro: recorre la bóveda, lee y une los esquemas de cada archivo con `(ruta, Schema)`, y resuelve las relaciones por nombre de tabla entre archivos.
- Crear: `src/workspace/vault_schema.rs` para la vista. Reutiliza el dibujo de `schema_map.rs`; conviene extraer a funciones compartidas la tarjeta, las líneas y la cámara.
- Modificar: `Command::Schema`. En cualquier pestaña abre el diagrama de la bóveda. Si se pulsa desde un SQL, se abre filtrado a la carpeta de ese archivo.

**Filtros** (barra de herramientas, como el mapa de nodos):
- Por carpeta: todas, la raíz o una carpeta concreta, con sus subcarpetas.
- Por tipo de archivo, mostrado con **nombre de lenguaje e icono SVG propio**, no con la extensión: `.sql`/`.ddl` → «SQL», `.pgsql`/`.psql` → «PostgreSQL», `.mysql` → «MySQL».
  - Los iconos son dibujos propios y genéricos, no los logotipos de las marcas.
  - Mismo icono y nombre en la barra lateral y en la cabecera de la tarjeta, que lleva un indicador pequeño del archivo de origen.
- Buscar tabla por nombre.

**Posiciones:** se guardan en un archivo oculto en la raíz de la bóveda, `.yggdrasil-diagrama.json`, que viaja con la bóveda y con git: `{"version":1,"tables":{"<ruta relativa>#<tabla>":[x,y]}}`. No se tocan los SQL ni las migraciones al mover. Lo que no tenga posición se coloca con `layout::auto` sobre el esquema unido.

**Editar desde el diagrama unido:**
- Cada cambio va al archivo que define la tabla, con `sql::edit::apply` y el mismo camino de guardado y conflicto que una nota.
- Si el archivo está abierto en una pestaña, el cambio pasa por su editor (`replace_all`), para que entre en su deshacer.
- `AddRelation` entre archivos escribe el `ALTER TABLE` en el archivo de la tabla origen.
- «+ Tabla» crea `nueva_tabla.sql` en la carpeta filtrada, o en la raíz.
- Ctrl+Z en esta vista deshace con una pila propia de `(ruta, antes, después)`.

**Rendimiento:** solo se recorre la bóveda al abrir la vista y con los cambios de `outside.rs`. Se lee y parsea en segundo plano, con un tope de tamaño por archivo. Un `INSERT` enorme ya se salta rápido (tarea 1).

**Laravel** (migraciones `.php` con `Schema::create`): no entra en la app. Será el primer plugin de ejemplo de la comunidad. El hueco `files`/`views` de la API de plugins (tareas 9–12) debe permitir que un plugin **entregue tablas al diagrama**, así que hay que añadir el punto de extensión `schema`: el plugin devuelve tablas y relaciones con el mismo formato JSON que `read_schema` del MCP. Mientras tanto, `php artisan schema:dump` genera un único `.sql` que ya se ve completo.

- [ ] Pruebas: `merges_tables_from_many_files` (una tabla por archivo; la FK de `posts.user_id` a `users` en otro archivo se resuelve), `filters_by_folder_and_dialect`, `positions_live_in_the_hidden_file` (ida y vuelta, con claves por ruta y tabla), `edits_go_to_the_file_that_defines_the_table`.
- [ ] Commit: «Diagrama de todas las tablas de la bóveda, con filtros por carpeta y lenguaje».

### Task 7: MCP para SQL

**Archivos:** modificar `src/mcp/tools.rs` (dos herramientas nuevas y textos), `src/mcp.rs` (`call`, `place`/`note_name` y `list_notes`) y `src/mcp/tests.rs`

**Interfaces que deja:**
- `read_schema { vault, path }` (Read): devuelve el JSON `{"tables":[{"name","columns":[{"name","type","primary","nullable"}]}],"relations":[{"from":"t.c","to":"t.c"}]}`.
- `edit_schema { vault, path, edits }` (Write): `edits` es un array de `SchemaEdit` en JSON. Se aplican en orden y en una sola transacción: si uno falla, no se guarda nada. Devuelve el número de cambio, como `edit_note`, así que `undo_change` lo deshace.
- `create_note`, `read_note`, `edit_note` y `replace_note` aceptan rutas con una extensión SQL. `list_notes` las lista con su extensión; las notas siguen sin `.md`.
- En `tools::all()`, el campo `edits` es `{"type":"array","items":{"type":"object"}}`.
- Las instrucciones del servidor (`instructions`) añaden una línea: «Los archivos .sql se leen con read_schema y se cambian con edit_schema; su texto también se edita con edit_note.»

- [ ] **Paso 1: pruebas que fallan** (`src/mcp/tests.rs`): `reads_the_schema_of_a_sql_file`, `edit_schema_is_all_or_nothing` (el segundo cambio falla y el archivo queda igual), `sql_files_are_listed_and_editable` y `undo_reverts_a_schema_edit`.
- [ ] **Paso 2:** ejecutar → FALLA.
- [ ] **Paso 3:** escribirlo.
- [ ] **Paso 4:** ejecutar → PASA.
- [ ] **Paso 5:** commit: «El MCP lee y cambia archivos SQL».

### Task 8: Bienvenida y CHANGELOG del SQL

**Archivos:** `src/features.rs` y `CHANGELOG.md`
- [ ] Añadir en `ALL`:
  - «Archivos SQL»: icono `code`, `Control::Tour` con 3 pasos: abrirlo, editar como código y Ctrl+Mayús+G.
  - «Diagrama de tablas»: icono `table`, `Control::Tour` con los gestos de la tarea 6.
  - «La IA edita SQL»: icono `spark`, `Control::Ai`.
- [ ] Añadir 3 líneas al apartado `## [1.4.0]` del CHANGELOG.
- [ ] Ejecutar `cargo test --locked features` → PASA.
- [ ] Commit: «Presenta el SQL en la bienvenida y en los cambios».

---

## Parte B — Plugins

### Task 9: Manifiesto y compatibilidad de versiones

**Archivos:** crear `src/plugins/mod.rs` (`pub mod manifest; pub mod version; …`), `src/plugins/manifest.rs` y `src/plugins/version.rs`. Declarar `mod plugins;`.

**Interfaces que deja:**
```rust
pub const API_VERSION: u32 = 1;
// version.rs
pub struct Requirement(Vec<(Op, [u64; 3])>); pub enum Op { Ge, Gt, Le, Lt, Eq, Caret }
impl Requirement { pub fn parse(text: &str) -> Result<Self, String>; pub fn matches(&self, version: &str) -> bool; }
// manifest.rs (serde, claves en inglés)
pub struct Manifest { pub id: String, pub name: String, pub version: String, pub description: String, pub author: String,
    pub yggdrasil: String, pub api: String, pub run: Run, pub permissions: Vec<Permission>, pub contributes: Contributes }
pub struct Run { pub windows: Option<Vec<String>>, pub macos: Option<Vec<String>>, pub linux: Option<Vec<String>> } // programa y argumentos, relativos a la carpeta del plugin
pub enum Permission { VaultRead, VaultWrite, Network, Process } // "vault:read", …
pub struct Contributes { pub sidebar: Vec<Section>, pub views: Vec<View>, pub files: Vec<FileView>, pub toolbar: Vec<ToolButton>,
    pub commands: Vec<CommandSpec>, pub context: Vec<ContextItem>, pub settings: Vec<SettingSpec> } // todos con #[serde(default)]
pub struct Section { pub id: String, pub title: String, pub icon: String, pub actions: Vec<Action> }
pub struct Action { pub id: String, pub icon: String, pub label: String }
pub struct View { pub id: String, pub title: String }
pub struct FileView { pub extensions: Vec<String>, pub view: String }
pub struct ToolButton { pub r#where: Place, pub id: String, pub icon: String, pub label: String } // Place: Note | Sql
pub struct CommandSpec { pub id: String, pub label: String, pub keys: Option<String> }
pub struct ContextItem { pub r#where: Target, pub id: String, pub label: String } // Target: Note | Table | Column
pub struct SettingSpec { pub id: String, pub label: String, pub kind: SettingKind, pub default: serde_json::Value } // Text | Secret | Check | Choice(Vec<String>)
#[derive(Debug, thiserror::Error)] pub enum Incompatible { … }
pub fn load(dir: &Path) -> Result<Manifest, Incompatible>; // lee plugin.json y valida
pub fn check(m: &Manifest, app_version: &str) -> Result<(), Incompatible>;
```
Validaciones de `check`, cada una con su mensaje en español:
- `id` en kebab-case, de 3 a 40 caracteres;
- `api` incluye `API_VERSION`;
- `yggdrasil` incluye `app_version`;
- hay `run` para el sistema actual;
- `run[0]` no sale de la carpeta del plugin;
- los iconos existen en `assets/icons` (los demás pasan a `spark`);
- los ids de huecos no se repiten.

Los campos desconocidos se ignoran: un manifiesto más nuevo, que use un hueco que esta versión no conoce, sigue cargando.

- [ ] **Paso 1: pruebas que fallan**: `requirements_follow_semver` (`>=1.4.0`, `^1`, `>=1.4.0, <2`, `^0.3` excluye `0.4.0`), `rejects_a_plugin_for_another_api` (`"api":"^2"` → mensaje que contiene «API 2»), `rejects_a_plugin_for_a_newer_app` (`">=9.0.0"` → «necesita Yggdrasil 9.0.0»), `unknown_contribution_points_are_ignored` y `a_run_path_cannot_escape_the_plugin_folder` (`../x.exe`).
- [ ] **Paso 2:** ejecutar → FALLA.
- [ ] **Paso 3:** escribirlo.
- [ ] **Paso 4:** ejecutar → PASA.
- [ ] **Paso 5:** commit: «Lee el manifiesto de los plugins y comprueba su versión».

### Task 10: Protocolo y proceso del plugin

**Archivos:** crear `src/plugins/protocol.rs` y `src/plugins/host.rs`

**Interfaces que deja:**
```rust
// protocol.rs: JSON-RPC 2.0, un mensaje por línea, UTF-8
pub enum ToPlugin { Initialize { api: u32, app: String, vault: String, permissions: Vec<Permission>, settings: Value },
    SidebarChildren { section: String, node: Option<String> }, ViewRender { view: String, args: Value },
    Event { target: String, id: String, value: Value }, CommandRun { id: String, context: Value }, Shutdown }
// métodos: "initialize", "sidebar/children", "view/render", "event", "command/run", "shutdown"
pub enum FromPlugin { Refresh { target: String }, OpenView { view: String, args: Value }, Notify { text: String, kind: NotifyKind },
    VaultList { folder: String }, VaultRead { path: String }, VaultWrite { path: String, text: String } }
// métodos: "ui/refresh", "app/openView", "app/notify", "vault/list", "vault/read", "vault/write"
pub fn encode_request(id: u64, msg: &ToPlugin) -> String; pub fn decode(line: &str) -> Option<Incoming>; // None si no es JSON-RPC válido
// host.rs
pub trait Transport: Send { fn send(&mut self, line: &str) -> io::Result<()>; fn recv(&mut self, timeout: Duration) -> io::Result<Option<String>>; }
pub struct Host { … }
impl Host {
    pub fn spawn(manifest: &Manifest, dir: &Path) -> io::Result<Self>;            // proceso real, sin ventana en Windows (0x0800_0000)
    pub fn with_transport(manifest: &Manifest, t: Box<dyn Transport>) -> Self;    // pruebas
    pub fn request(&mut self, msg: ToPlugin, vault: &Path) -> Result<Value, HostError>; // atiende por el camino las peticiones FromPlugin
    pub fn crashes(&self) -> u32;
}
pub const TIMEOUT: Duration = Duration::from_secs(5);
pub const MAX_LINE: usize = 8 * 1024 * 1024;
```
- `vault/*` resuelve las rutas dentro de la bóveda con las mismas reglas que el MCP (`split`/`join` de `src/mcp.rs`, que pasan a `pub(crate)`).
- Sin el permiso, o con una ruta fuera de la bóveda, contesta un error JSON-RPC `-32001` con el texto «El plugin no tiene permiso para …».
- stderr del plugin va a `storage::data()/plugins/<id>/log.txt`, que se corta a 1 MB.
- `Host` vive en un hilo de fondo por plugin. La interfaz le habla con un canal y nunca espera en el hilo principal.

- [ ] **Paso 1: pruebas que fallan** (con un `Transport` falso basado en una cola): `initialize_sends_the_api_and_permissions`, `a_silent_plugin_times_out` (devuelve `HostError::Timeout` tras `TIMEOUT`; la prueba usa un tiempo inyectado de 50 ms), `garbage_lines_are_ignored`, `vault_write_needs_its_permission`, `vault_paths_cannot_leave_the_vault` (`../fuera.md`) y `three_crashes_disable_the_plugin`.
- [ ] **Paso 2:** ejecutar → FALLA.
- [ ] **Paso 3:** escribirlo.
- [ ] **Paso 4:** ejecutar → PASA.
- [ ] **Paso 5:** commit: «Habla con los plugins por stdio con JSON-RPC».

### Task 11: Componentes declarativos

**Archivos:** crear `src/plugins/ui.rs` (modelo y validación) y `src/plugins/view.rs` (dibujo con GPUI)

**Interfaces que deja:**
```rust
#[derive(Deserialize)] #[serde(tag = "type", rename_all = "snake_case")]
pub enum Node {
    Text { text: String, #[serde(default)] style: TextStyle }, // TextStyle: Body | Muted | Title | Mono
    Button { id: String, label: String, icon: Option<String>, #[serde(default)] kind: ButtonKind },
    Field { id: String, #[serde(default)] value: String, #[serde(default)] placeholder: String, #[serde(default)] secret: bool },
    Select { id: String, options: Vec<String>, value: Option<String> },
    Check { id: String, label: String, #[serde(default)] value: bool },
    Form { id: String, children: Vec<Node>, submit: String },
    List { children: Vec<Node> },
    Tree { nodes: Vec<TreeNode> }, // TreeNode { id, label, icon, #[serde(default)] leaf: bool, #[serde(default)] children: Vec<TreeNode> }
    Table { columns: Vec<String>, rows: Vec<Vec<Value>> },
    Code { text: String, language: Option<String> },
    Chart { kind: String, labels: Vec<String>, series: Vec<(String, Vec<f64>)> }, // usa crate::chart
    Canvas { width: f32, height: f32, shapes: Vec<Shape> }, // Shape: Rect | Line | Text | Circle, con colores por nombre de tema
    Stack { #[serde(default)] row: bool, children: Vec<Node> },
    #[serde(other)] Unknown,
}
pub struct Limits; impl Limits { pub const DEPTH: usize = 32; pub const NODES: usize = 5_000; pub const ROWS: usize = 10_000; }
pub fn parse(value: &Value) -> Result<Node, String>; // corta en los límites y avisa
// view.rs
pub fn render(node: &Node, t: &'static Theme, on: Rc<dyn Fn(PluginEvent, &mut Window, &mut App)>) -> AnyElement;
pub struct PluginEvent { pub id: String, pub value: Value }
```
- Los colores de `Canvas` solo aceptan nombres del tema (`accent`, `text`, `muted`, `line`, `code`…), así el dibujo encaja en claro y oscuro.
- `Table` se dibuja con el mismo aspecto que las tablas de las notas y su barra a lo ancho.
- `Unknown` se dibuja como una caja `t.faint` con el texto «Componente no compatible con esta versión».

- [ ] **Paso 1: pruebas que fallan**: `parses_every_component` (un JSON con los 13 tipos), `unknown_components_do_not_break_the_tree` (`{"type":"globe"}` → `Unknown` y sus hermanos intactos), `limits_cut_huge_trees` (nodos de más → `Err` con el límite) y `canvas_colors_come_from_the_theme` (`"#ff0000"` se rechaza).
- [ ] **Paso 2:** ejecutar → FALLA.
- [ ] **Paso 3:** escribir el modelo y el dibujo.
- [ ] **Paso 4:** ejecutar → PASA.
- [ ] **Paso 5:** commit: «Dibuja la interfaz que describen los plugins».

### Task 12: Los huecos en la app

**Archivos:**
- Crear: `src/plugins/registry.rs` (plugins instalados y activos, y sus huecos) y `src/workspace/plugin_ui.rs` (integración)
- Modificar: `src/workspace/explorer.rs` (secciones bajo «Notas»), `src/workspace/header.rs` (botones `toolbar`), `src/workspace/palette.rs` (comandos), los menús contextuales de `explorer.rs` y `schema_map.rs` (`context`), `src/workspace/panes.rs` (`Tab.plugin: Option<PluginTab>`, con `struct PluginTab { plugin: String, view: String, args: Value, tree: Option<Node> }`), `src/workspace.rs:48` (las extensiones de `files` también se listan)

**Interfaces que deja:**
```rust
pub struct Registry { … } impl Global for Registry {}
impl Registry {
    pub fn load(cx: &mut App);   // lee manifiestos al abrir; no lanza ningún proceso
    pub fn sections(&self) -> Vec<(String, Section)>; pub fn commands(&self) -> Vec<(String, CommandSpec)>;
    pub fn toolbar(&self, place: Place) -> Vec<(String, ToolButton)>; pub fn context(&self, target: Target) -> Vec<(String, ContextItem)>;
    pub fn view_for(&self, path: &Path) -> Option<(String, String)>; pub fn extensions(&self) -> Vec<String>;
    pub fn send(&self, plugin: &str, msg: ToPlugin, cx: &mut App) -> Task<Result<Value, HostError>>; // lanza el proceso si hace falta
}
```
- Una sección empieza plegada; su estado se guarda en los ajustes (`plugin_sections_open`). El proceso solo arranca al desplegarla.
- `ui/refresh` vuelve a pedir el contenido de lo que se ve.
- `app/notify` usa `announce`.
- Un error del plugin se muestra en su sección o vista como `ui::problem`, nunca como un pánico.

- [ ] **Paso 1: pruebas que fallan** (en `registry.rs`, con manifiestos de prueba en un `tempdir`): `loading_starts_no_process`, `disabled_and_incompatible_plugins_contribute_nothing`, `file_views_claim_their_extensions` y `commands_are_namespaced_by_plugin` (dos plugins con el comando `run` no chocan).
- [ ] **Paso 2:** ejecutar → FALLA.
- [ ] **Paso 3:** escribir el registro y la integración.
- [ ] **Paso 4:** ejecutar → PASA. A mano con el plugin de ejemplo de la tarea 14: aparece «Tablas» bajo «Notas» y el proceso solo existe tras desplegarla (Administrador de tareas).
- [ ] **Paso 5:** commit: «Los plugins añaden secciones, botones, vistas y comandos».

### Task 13: Instalar y gestionar plugins

**Archivos:**
- Crear: `src/plugins/install.rs`
- Modificar: `src/update.rs` (`curl`, `fetch` y `sum_of` pasan a `pub(crate)`), `src/settings.rs` (`Page::Plugins`, icono `spark`, «Plugins»)

**Interfaces que deja:**
```rust
pub const CATALOG: &str = "https://raw.githubusercontent.com/edgarbuva/yggdrasil-plugins/main/catalog.json";
pub struct Entry { pub id: String, pub name: String, pub version: String, pub description: String, pub yggdrasil: String, pub api: String,
    pub packages: BTreeMap<String, (String, String)> } // sistema → (url, sha256)
pub fn folder() -> io::Result<PathBuf>;                       // storage::data()/plugins
pub fn from_folder(src: &Path) -> Result<Manifest, Incompatible>;   // valida y copia a folder()/<id>, sustituyendo una versión anterior
pub fn from_archive(file: &Path) -> Result<Manifest, Incompatible>; // `tar -tf` primero: rechaza rutas absolutas o con `..`; luego `tar -xzf` en una carpeta temporal y from_folder
pub fn catalog() -> io::Result<Vec<Entry>>;
pub fn from_catalog(entry: &Entry) -> Result<Manifest, Incompatible>; // curl, comprueba sha256, from_archive
pub fn uninstall(id: &str) -> io::Result<()>;
pub fn set_enabled(id: &str, on: bool, cx: &mut App);          // ajuste "plugins_enabled": [ids]
```
Página Configuración › Plugins:
- Instalados: nombre, versión, autor, permisos e interruptor. «Desinstalar» pide confirmación.
- Un plugin incompatible se ve gris y con el motivo de `check`.
- Botones «Instalar desde carpeta…» y «Instalar paquete…» (selector de archivos `.tar.gz`).
- Lista «Catálogo»: se carga al abrir la página, no al arrancar la app.
- Antes de instalar, un diálogo enumera los permisos y dice: «Un plugin es un programa que corre con tus permisos. Instala solo los de autores en los que confíes.»
- Los ajustes que declara el plugin (`settings`) se muestran bajo su fila. Los de tipo `Secret` se guardan en `plugins/<id>/settings.json`, nunca en `settings.json` de la app.

- [ ] **Paso 1: pruebas que fallan**: `installs_a_valid_folder`, `rejects_an_incompatible_folder_without_copying`, `archives_with_escaping_paths_are_rejected` (`.tar.gz` creado en la prueba con `tar`, con una entrada `../x`), `a_bad_checksum_stops_the_install` (función pura `verify(file, sha)`) y `upgrading_replaces_the_old_version`.
- [ ] **Paso 2:** ejecutar → FALLA.
- [ ] **Paso 3:** escribirlo. La página de ajustes se dibuja con `settings::group`/`row`, como el resto.
- [ ] **Paso 4:** ejecutar → PASA.
- [ ] **Paso 5:** commit: «Instala, activa y quita plugins desde Configuración».

### Task 14: Guía para desarrolladores y plugin de ejemplo

**Archivos:**
- Crear: `docs/plugins.md` y `examples/plugin-tablas/` (`plugin.json`, `main.py`, `README.md`, `empaquetar.sh`)
- Modificar: `CLAUDE.md` (una línea que enlaza la guía), `src/plugins/host.rs` (prueba de integración ignorada)

`docs/plugins.md` (en español) cubre:
1. Qué puede y qué no puede hacer un plugin.
2. Estructura de la carpeta.
3. Referencia de `plugin.json`, campo a campo.
4. Versiones: `api` y `yggdrasil`, y qué cambia entre versiones de la API.
5. El protocolo, método a método, con un ejemplo JSON de cada uno.
6. Catálogo de componentes, con un ejemplo de cada uno.
7. Huecos.
8. Permisos y seguridad.
9. Registro y depuración (`log.txt`).
10. Empaquetar un `.tar.gz` por sistema y publicarlo en el catálogo, con el formato de `catalog.json`.

`examples/plugin-tablas`, en Python 3 sin dependencias:
- sección «Tablas» que lista los `CREATE TABLE` de los `.sql` de la bóveda (`vault/list` y `vault/read`);
- clic en una tabla → vista «Columnas» con un `table`;
- comando «Recargar tablas»;
- permiso `vault:read`.

- [ ] **Paso 1:** prueba de integración `#[ignore] example_plugin_lists_tables` que lanza el ejemplo con `Host::spawn` sobre una bóveda temporal con un `.sql` y comprueba que `sidebar/children` devuelve sus tablas.
- [ ] **Paso 2:** `cargo test --locked -- --ignored example_plugin_lists_tables` → FALLA (el ejemplo no existe).
- [ ] **Paso 3:** escribir el ejemplo y la guía.
- [ ] **Paso 4:** ejecutar la prueba ignorada → PASA, con Python en el PATH.
- [ ] **Paso 5:** commit: «Guía para escribir plugins y un plugin de ejemplo».

### Task 15: Bienvenida, CHANGELOG, comprobación final y PR

- [ ] Añadir en `features.rs`:
  - «Plugins de la comunidad»: icono `spark`, `Control::Tour` con los pasos de Configuración › Plugins y el aviso de seguridad.
  - «Secciones de plugins en la barra lateral»: `Control::Tour`.
- [ ] Añadir las líneas al apartado `## [1.4.0]` del CHANGELOG.
- [ ] Ejecutar `cargo fmt --check && cargo clippy --locked --all-targets -- -D warnings && cargo test --locked` → todo en verde.
- [ ] A mano, con el ejecutable de depuración y `YGGDRASIL_DATA` apartado:
  - una bóveda sin SQL ni plugins gasta la misma RAM que la 1.3.2, con un margen de ±5 MB;
  - el ejemplo SQL se edita por código y por diagrama;
  - el plugin de ejemplo se instala desde su carpeta y muestra «Tablas».
- [ ] `git push` a `version-1.4.0` y actualizar la descripción de la PR #31 con las dos partes nuevas.

---

## Orden y dependencias

- Parte A: 1 → 2 → 3 → (4, 7 en paralelo) → 5 → 6 → 8.
- Parte B: 9 → 10 → 11 → 12 → 13 → 14 → 15.
- Las dos partes no comparten archivos hasta la tarea 12, que toca el menú contextual de `schema_map.rs` (tarea 5). Por eso, la tarea 12 va después de la 6.

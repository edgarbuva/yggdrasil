# Bases: tabla — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Abrir archivos `.base` (subconjunto del formato de Obsidian) como una tabla editable de notas y sus propiedades, y consultarlos y crearlos desde el MCP.

**Architecture:** Un motor sin GPUI en `src/bases.rs` (formato, con `saphyr`), `src/bases/expr.rs` (expresiones de filtro) y `src/bases/query.rs` (recorrer notas, filtrar, ordenar). La app abre el `.base` como los SQL: editor de código con un conmutador «Tabla / YAML», y la tabla en `src/workspace/bases_view.rs`. El MCP en `src/mcp/bases.rs`.

**Tech Stack:** Rust, GPUI, `saphyr` 0.4 (nuevo), `jiff` (ya está), `serde_json`.

**Spec:** [docs/superpowers/specs/2026-12-18-bases-tabla-design.md](../specs/2026-12-18-bases-tabla-design.md)

## Global Constraints

- Código, comentarios, interfaz, mensajes de error y commits en español. Las cabeceras `### Task N` de este plan quedan en inglés.
- Función nueva: `src/features.rs` con `since: "1.6.0"` y línea en `CHANGELOG.md`, apartado `## [1.6.0] - sin publicar`.
- Presupuesto: bóveda en reposo 35 MB, +10 MB por vista abierta, volver al nivel (±5 MB) al cerrar. Lo que se cierra se suelta; `Task` y `Subscription` viven en su dueño; tras cerrar, `trim_soon`.
- Las propiedades se leen con `properties::head` (16 KB); la nota entera, hasta 256 KB y solo si una expresión usa etiquetas o enlaces.
- Una expresión que no se entiende nunca filtra: la vista da error y no lista filas.
- Yggdrasil no reescribe un `.base` que no creó.
- Antes de cada commit: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`.

## Review Focus

- Un `.base` escrito por Obsidian con claves que no conocemos (`formulas`, `summaries`, `groupBy`, `columnSize`, vistas `cards`): debe abrirse con avisos, no fallar. Prueba en Task 1.
- Texto a medio escribir en el YAML o en una expresión (`'estado ==`, `file.inFolder("`): nunca un pánico, siempre un error con posición. Prueba combinatoria en Task 2 y YAML roto en Task 1.
- Propiedad que falta o de otro tipo en algunas notas (`paginas: mucho` junto a `paginas: 300`): comparar y ordenar sin fallar; las que no tienen valor van al final en ASC y DESC. Prueba en Task 3.
- Rutas y nombres con `ñ`, tildes y espacios en carpetas de `file.inFolder` y en `create_base`. Pruebas en Task 3 y Task 4.
- Editar una celda de una nota que está abierta en otra pestaña con cambios sin guardar: el cambio va a ese editor, no al disco. Prueba manual en Task 6 (paso de verificación en la app).

---

### Task 1: Formato `.base` con `saphyr`

**Files:**
- Modify: `Cargo.toml` (`saphyr = "0.4"`, sin `default-features` si `encoding` no hace falta)
- Create: `src/bases.rs`
- Modify: `src/main.rs` (`mod bases;`)

**Interfaces:**
- Produces:
  ```rust
  pub struct Base { pub filters: Option<Filter>, pub names: BTreeMap<String, String>, pub views: Vec<View>, pub warnings: Vec<String> }
  pub struct View { pub kind: String, pub name: String, pub filters: Option<Filter>, pub order: Vec<String>, pub sort: Vec<(String, bool)>, pub limit: Option<usize>, pub warnings: Vec<String> }
  pub enum Filter { And(Vec<Filter>), Or(Vec<Filter>), Not(Vec<Filter>), Expr(expr::Expr), Bad { text: String, error: String } }
  impl Base { pub fn parse(yaml: &str) -> Result<Base, String>; pub fn view(&self, name: Option<&str>) -> Option<&View> }
  pub fn key(reference: &str) -> String   // "note.estado" / "note[\"estado\"]" / "estado" → "estado"; "file.name" queda igual
  ```
  `sort` es `(clave, descendente)`. `Base::view(None)` da la primera vista. `Filter::Expr` usa `expr::Expr` de Task 2: en esta tarea crea `src/bases/expr.rs` con `pub struct Expr(String)` provisional y `Expr::parse(&str) -> Result<Expr, String>` que acepta todo; Task 2 lo sustituye.

- [ ] **Step 1: Write the failing tests** en `src/bases.rs`:
  - `reads_the_obsidian_example`: el YAML del apartado «Subconjunto del formato» del spec → `filters` es `And` de 2, `names["estado"] == "Estado"`, una vista `table` «Por leer» con `order == ["file.name","autor","estado","paginas"]`, `sort == [("paginas", true)]`, `limit == Some(100)`, filtros `Or` de 2.
  - `unknown_keys_become_warnings`: añade `formulas:`, `summaries:`, `groupBy:` en la vista y una segunda vista `type: cards` → `Base::parse` da `Ok`, `base.warnings` nombra `formulas` y `summaries`, la vista de tabla nombra `groupBy`, la de tarjetas dice que aún no se puede ver.
  - `broken_yaml_is_an_error_with_its_line`: `"views:\n  - type: table\n   name: [\n"` → `Err` que contiene `línea`.
  - `references_name_the_same_property`: `key("note.estado") == key("note[\"estado\"]") == key("estado") == "estado"`, `key("file.name") == "file.name"`.
  - `a_filter_can_be_a_plain_string`: `filters: 'estado == "hecho"'` → `Some(Filter::Expr(_))`.
- [ ] **Step 2:** `cargo test --locked bases::` → FAIL (no compila o los asertos fallan).
- [ ] **Step 3:** Implementa con `saphyr::Yaml::load_from_str`; un error de carga se traduce a «No se puede leer el YAML (línea N, columna M): …». `sort` acepta lista de mapas `{property, direction}` (`direction` ASC/DESC, sin distinguir mayúsculas, ASC por omisión). Una expresión que `Expr::parse` rechaza queda como `Filter::Bad`.
- [ ] **Step 4:** `cargo test --locked bases::` → PASS. Mide el ejecutable de lanzamiento antes y después (`cargo build --release`, `ls -l target/release/yggdrasil`) y apunta la diferencia para el plan de la rama.
- [ ] **Step 5: Commit** `Bases: leer el formato .base de Obsidian`.

### Task 2: Expresiones de filtro

**Files:**
- Create/replace: `src/bases/expr.rs`

**Interfaces:**
- Consumes: `properties::{Prop, Value, Kind}`.
- Produces:
  ```rust
  pub struct Expr { /* árbol */ }
  pub enum Val { Null, Bool(bool), Num(f64), Text(String), Date(jiff::civil::DateTime), List(Vec<Val>) }
  pub struct Note<'a> { pub path: &'a str, pub props: &'a [Prop], pub tags: Option<&'a [String]>, pub links: Option<&'a [String]>, pub size: u64, pub mtime: Option<jiff::civil::DateTime>, pub ctime: Option<jiff::civil::DateTime> }
  impl Expr {
      pub fn parse(text: &str) -> Result<Expr, String>;     // error con «posición N»
      pub fn eval(&self, note: &Note) -> Result<Val, String>;
      pub fn truthy(&self, note: &Note) -> Result<bool, String>;
      pub fn needs_body(&self) -> bool;                     // usa file.tags, hasTag o hasLink
      pub fn folder(&self) -> Option<String>;               // si es exactamente file.inFolder("X")
  }
  pub fn value_of(value: &properties::Value) -> Val;        // Date desde AAAA-MM-DD, Number→Num, Check→Bool, List→List, resto Text
  pub fn compare(a: &Val, b: &Val) -> Option<std::cmp::Ordering>;
  ```
  `Note::path` es la ruta dentro de la bóveda con `/` y extensión (`Libros/Año ñandú.md`). `tags` sin `#`, con subetiquetas tal cual (`novela/negra`).

- [ ] **Step 1: Write the failing tests:**
  - `operators_and_literals`: con props `estado: hecho`, `paginas: 320`, `leido: true` → `estado == "hecho"`, `'estado' != "x"` con comillas simples en el literal, `paginas > 300`, `paginas <= 320`, `leido == true`, `!(paginas < 10) && estado == "Hecho"` (texto sin mayúsculas), `paginas > 1000 || leido` son verdad; `paginas > "abc"` es falso, sin error.
  - `references_and_file_fields`: `note.estado`, `note["estado"]`, `file.name == "Año ñandú"`, `file.basename`, `file.ext == "md"`, `file.folder == "Libros"`, `file.path`.
  - `functions`: `file.inFolder("Libros")` verdad para `Libros/Sub/x.md` y falso para `Librosa/x.md`; `file.hasTag("novela")` verdad con tag `novela/negra`; `file.hasTag("a", "novela")`; `file.hasLink("Plan")`; `file.hasProperty("estado")`; `estado.contains("ech")`; lista `autores.contains("Ana")`; `estado.isEmpty()` falso; `fecha >= date("2026-01-01")` con `fecha: 2026-03-01`; `today()` y `now()` dan `Val::Date`.
  - `missing_property_compares_false_except_not_equal`: sin `estado` → `estado == "x"` falso, `estado != "x"` verdad.
  - `unsupported_is_an_error_with_position`: `precio * 2 > 3`, `if(a, b)`, `file.mtime > now() - "1 week"`, `estado ==` → `Err` que contiene `posición`.
  - `needs_body_and_folder`: `file.hasTag("x").needs_body()`, `!estado.needs_body()`, `Expr::parse("file.inFolder(\"Ñu\")").folder() == Some("Ñu")`.
  - `no_combination_of_pieces_panics` (observación 0020): las piezas `["estado", " ", "==", "!=", ">=", "\"", "'", "(", ")", "!", "&&", "||", "file.", "inFolder", "hasTag", ",", "ñ", "3", ".5", "\t", "\r\n", "[", "]"]` combinadas de 4 en 4 (24⁴ ≈ 330 000 textos; si tarda más de 5 s en depuración, 3 de 4 con todas y 4 de 4 con las 12 primeras): `parse` nunca entra en pánico; si da `Err`, el mensaje contiene `posición`; si da `Ok`, `eval` sobre una nota de prueba tampoco entra en pánico.
- [ ] **Step 2:** `cargo test --locked bases::expr` → FAIL.
- [ ] **Step 3:** Implementa un analizador de descenso recursivo por bytes con posiciones en caracteres; precedencia `||` < `&&` < `!` < comparación < llamada/campo. Comparar: `compare` ordena Num con Num, Date con Date, Text sin mayúsculas, Bool solo igualdad; tipos distintos → `None` (falso salvo `!=`).
- [ ] **Step 4:** `cargo test --locked bases::` → PASS (también las de Task 1, ya con el `Expr` real).
- [ ] **Step 5: Commit** `Bases: expresiones de filtro`.

### Task 3: Consulta

**Files:**
- Create: `src/bases/query.rs`

**Interfaces:**
- Consumes: `Base`, `View`, `Filter`, `key` (Task 1); `Expr`, `Note`, `Val`, `value_of`, `compare` (Task 2); `properties::{notes, head, parse, Kind}`; `tags::` para las etiquetas del texto.
- Produces:
  ```rust
  pub struct Column { pub key: String, pub title: String, pub editable: bool, pub kind: properties::Kind }
  pub struct Row { pub path: PathBuf, pub cells: Vec<String> }
  pub struct Table { pub view: String, pub views: Vec<String>, pub columns: Vec<Column>, pub rows: Vec<Row>, pub total: usize, pub warnings: Vec<String> }
  pub fn query(root: &Path, base: &Base, view: Option<&str>) -> Result<Table, String>;
  pub fn sort_rows(rows: &mut [Row], column: usize, descending: bool);   // para pulsar un título: números si ambos lo son, si no texto sin mayúsculas, vacíos al final
  pub fn to_yaml(definition: &serde_json::Value) -> Result<String, String>; // vuelve a leer el resultado con Base::parse antes de devolverlo
  ```
  `total` es cuántas cumplen antes de `limit`. `cells[i]` es `Value::plain()` de la propiedad, o el campo `file.*` (`file.mtime` como `AAAA-MM-DD HH:MM`); vacío si falta. `editable` es falso para `file.*`. `kind` es el tipo de la mayoría de valores de la columna (Text si no hay).

- [ ] **Step 1: Write the failing tests** (bóveda temporal con `tempfile`, como `src/mcp/tests.rs`):
  - `filters_sorts_and_limits`: `Libros/Año ñandú.md` (`paginas: 320`, `estado: pendiente`), `Libros/B.md` (`paginas: 120`), `Libros/C.md` (`paginas: mucho`), `Libros/Sub/D.md` (sin `paginas`), `Otra/E.md` (`paginas: 900`); base con `file.inFolder("Libros")`, `order: [file.name, paginas]`, `sort: paginas DESC` → filas `Año ñandú, B, C, D` (los sin número o sin valor al final), `total == 4`; con `limit: 2`, 2 filas y `total == 4`.
  - `missing_values_go_last_both_ways`: la misma base con `ASC` → `B, Año ñandú, C, D`.
  - `a_bad_expression_lists_nothing`: vista con `'paginas >'` → `Err` con la expresión y `posición`.
  - `tags_come_from_text_and_properties`: `#novela/negra` en el texto de una nota y `tags: [novela]` en otra → `file.hasTag("novela")` encuentra las dos.
  - `default_columns`: sin `order` → `file.name` y las propiedades en orden de aparición, como mucho 8 más el nombre; `displayName` cambia `title`.
  - `only_the_named_folder_is_walked`: `Libros` con 2 notas y `Otra` con una nota cuyo archivo no se puede leer como UTF-8 válido no debe importar; comprueba que `query` con `file.inFolder("Libros")` no la cuenta ni falla.
  - `to_yaml_round_trips`: `{"filters": {"and": ["file.inFolder(\"Ñu\")"]}, "views": [{"type":"table","name":"T","order":["file.name"]}]}` → `Base::parse(&to_yaml(..)?)` da la misma vista y el mismo filtro.
- [ ] **Step 2:** `cargo test --locked bases::query` → FAIL.
- [ ] **Step 3:** Implementa: filtro efectivo = global `And` vista. Si el nivel `And` de arriba tiene `Expr::folder()`, recorre solo esa carpeta (`properties::notes(&root.join(folder))`). Por nota: `head` (o hasta 256 KB si `needs_body`), `properties::parse`, etiquetas con `crate::tags` y enlaces con `crate::links::find` solo si hacen falta; guarda `Row` y las claves de orden como `Val`, suelta el texto. Ordena con `compare` (los `Null` o incomparables al final), aplica `limit`.
- [ ] **Step 4:** `cargo test --locked bases::` → PASS.
- [ ] **Step 5: Commit** `Bases: consultar, ordenar y paginar`.

### Task 4: MCP `query_base` y `create_base`

**Files:**
- Create: `src/mcp/bases.rs`
- Modify: `src/mcp.rs` (`mod bases;` y los dos casos en `call`), `src/mcp/tools.rs` (las dos herramientas), `src/mcp/tests.rs`

**Interfaces:**
- Consumes: `Base::parse`, `query`, `to_yaml` (Tasks 1 y 3); `Session::{vault, change}`, `outside::restore`, `file_name`, `split`, `ensure`, `inside`, como `create_canvas` en `src/mcp.rs`.
- Produces: `query_base { vault?, path | definition, view?, limit? = 50, cursor? }` (permiso de lectura) → JSON `{ view, views, columns: [{key, title, editable, type}], rows: [{path, values}], total, next_cursor?, warnings }`, `cursor` = número de fila en texto; `create_base { vault?, path, definition }` (permiso de añadir) → `Creada «ruta.base». Cambio N.`

- [ ] **Step 1: Write the failing test** `bases_query_paginate_and_create_without_overwriting` en `src/mcp/tests.rs`: crea `Libros/Año ñandú.md` y 2 notas más con `paginas`; `create_base { path: "Vistas/Lecturas", definition: <YAML con file.inFolder("Libros"), sort paginas DESC> }` → mensaje con `Vistas/Lecturas.base` y `Cambio`; repetirlo → error que contiene `Ya existe`; `query_base { path: "Vistas/Lecturas", limit: 2 }` → 2 filas, `total == 3`, `next_cursor == "2"`; con ese `cursor`, 1 fila y sin `next_cursor`; `query_base { definition: "views: [{type: table}]" }` sin `path` funciona; con ni `path` ni `definition` → error; `definition` como objeto JSON en `create_base` escribe YAML que `Base::parse` lee; `undo_change` del primer `create_base` borra el archivo. Control negativo (observación 0019): `query_base` con una expresión rota da error y no filas.
- [ ] **Step 2:** `cargo test --locked bases_query` → FAIL.
- [ ] **Step 3:** Implementa siguiendo `create_canvas` (`Action::Create`, `change.run` con `outside::restore`; `AlreadyExists` → «Ya existe una Base ahí.»). Descripciones en `tools.rs` que digan el subconjunto (filtros de Obsidian, `order`, `sort`, `limit`) y que cambiar una celda es `set_property`.
- [ ] **Step 4:** `cargo test --locked` → PASS (toda la batería: la lista de herramientas puede tener su propia prueba).
- [ ] **Step 5: Commit** `Bases: query_base y create_base en el MCP`.

### Task 5: Abrir un `.base` como tabla

**Files:**
- Modify: `src/workspace.rs` (`children` lista `.base`), `src/workspace/panes.rs` (`Tab::is_base`, campo `base: Option<(Entity<bases_view::BasesView>, Subscription)>`), `src/workspace/editing.rs` (abrir como código, conmutador «Tabla / YAML» junto al de SQL, `show_base` como `show_schema`, pasar el texto al cambiar), `src/workspace/controls.rs` (pintar la vista si `tab.base` es `Some`), `src/workspace/palette.rs` (los `.base` salen en la búsqueda), `src/workspace/backlinks.rs` (`learn` avisa a las vistas de Base abiertas), `src/workspace/spacing.rs` (los espacios no guardan esta vista: se reabre como archivo)
- Create: `src/workspace/bases_view.rs`

**Interfaces:**
- Consumes: `Base::parse`, `query`, `sort_rows`, `Table` (Tasks 1 y 3).
- Produces:
  ```rust
  pub enum BaseEvent { Open(PathBuf), Edit { path: PathBuf, key: String, kind: properties::Kind, value: String } }
  impl BasesView {
      pub fn new(root: PathBuf, text: SharedString, cx: &mut Context<Self>) -> Self;
      pub fn set_text(&mut self, text: SharedString, cx: &mut Context<Self>);   // relee la definición con 300 ms de pausa
      pub fn changed(&mut self, path: &Path, cx: &mut Context<Self>);         // una nota se guardó: repetir la consulta si es .md
  }
  ```
  La consulta va al `background_executor`; la `Task` vive en la vista y la siguiente la sustituye (la anterior se cancela al soltarla). Mientras, se ven las filas anteriores.

- [ ] **Step 1: Write the failing test** en `src/workspace.rs` (pruebas existentes de `children`): una carpeta con `a.md`, `v.base` y `x.txt` lista `a.md` y `v.base`, no `x.txt`.
- [ ] **Step 2:** `cargo test --locked children` → FAIL.
- [ ] **Step 3:** Implementa la lista, `is_base`, la apertura como código y la vista: cabecera con el selector de vista (si hay varias), «N notas» y los avisos en una línea; error en lugar de filas; filas con `gpui::uniform_list`; pulsar el nombre emite `Open`; pulsar un título ordena con `sort_rows` (segundo clic invierte); al pasar a YAML, `tab.base = None` y `trim_soon`.
- [ ] **Step 4:** `cargo test --locked` → PASS; `cargo run`, abre una bóveda con un `.base` de prueba: se ve la tabla, el conmutador cambia a YAML y vuelve, editar el YAML rehace la tabla, guardar una nota de la carpeta la actualiza.
- [ ] **Step 5: Commit** `Bases: abrir un .base como tabla`.

### Task 6: Editar celdas y «Nueva Base»

**Files:**
- Modify: `src/workspace/bases_view.rs` (campo de celda), `src/workspace/editing.rs` o `src/workspace/props_view.rs` (escribir la propiedad), `src/workspace/palette.rs` (`Command::NewBase`, «Nueva Base»), `src/workspace/explorer.rs` (menú de carpeta)

**Interfaces:**
- Consumes: `BaseEvent::Edit` (Task 5); `properties::{read, set}`; `TextInput::rewrite` (como `put_prop`); `outside::save(registry, path, base, text)`.
- Produces: `Workspace::set_note_property(path: &Path, key: &str, value: Option<&properties::Value>, window, cx) -> Result<(), String>`: si alguna pestaña tiene la nota abierta, `editor.rewrite(properties::set(..))`; si no, lee el disco, `properties::set` y `outside::save` en segundo plano; después `learn`.

- [ ] **Step 1: Write the failing test** de la parte pura: en `src/bases/query.rs`, `edit_value_follows_the_column_type`: `properties::read(Kind::Number, "3,5")` da `Value::Number`, `read(Kind::List, "a, b")` da lista de 2, `read(Kind::Date, "ayer")` da `Err`; y `new_base_yaml(folder: &str) -> String` (nueva, en `src/bases.rs`) para `Libros/Ñu` lee con `Base::parse` una vista `table` con `file.inFolder("Libros/Ñu")` y `order: [file.name]`.
- [ ] **Step 2:** `cargo test --locked edit_value_follows new_base_yaml` → FAIL.
- [ ] **Step 3:** Implementa `new_base_yaml`, el campo de celda (↩ guarda, Esc cancela, error bajo la celda; casilla cambia al pulsar) y `set_note_property`; «Nueva Base» crea `Sin título.base` (o `Sin título 2.base`…) en la carpeta elegida y la abre.
- [ ] **Step 4:** `cargo test --locked` → PASS; en la app: editar una celda de una nota cerrada cambia el archivo; con la nota abierta en otra pestaña y sin guardar, el cambio aparece en ese editor (Review Focus); un valor de tipo erróneo enseña el error y no escribe.
- [ ] **Step 5: Commit** `Bases: editar celdas y crear una Base`.

### Task 7: Documentación, bienvenida y medida

**Files:**
- Create: `docs/bases.md` (el subconjunto: claves, expresiones, qué se conserva sin usarse, ejemplo)
- Modify: `src/features.rs`, `CHANGELOG.md`, `docs/guia.md`, `docs/continua_1.6.0.md`

- [ ] **Step 1:** `Feature { icon: "table", title: "Bases", since: "1.6.0", control: Control::Tour(&[…]) }` con 3–4 pasos: «Nueva Base» en la paleta, filtros y columnas en YAML, editar una celda, pulsar un título para ordenar.
- [ ] **Step 2:** `cargo test --locked every_feature_version_is_published_in_the_changelog` → PASS tras añadir las líneas del CHANGELOG (app y MCP).
- [ ] **Step 3:** Medir la RAM en versión de lanzamiento (bóveda en reposo, Base de 40 notas abierta, ordenada y con una celda editada, cerrada y 3 s después) y apuntarla con el aumento del ejecutable en `docs/continua_1.6.0.md`, punto 3, con lo que queda pendiente. Si no se puede medir en esta sesión, escribirlo así.
- [ ] **Step 4:** `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` → todo pasa.
- [ ] **Step 5: Commit** `Bases: documentación y bienvenida`.

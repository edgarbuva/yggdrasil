//! Todas las tablas de todos los SQL de la bóveda, unidas en un solo esquema.
//! Es puro: recorre la bóveda, une los esquemas de cada archivo y dice a qué
//! archivo va cada cambio. Las posiciones del diagrama unido se guardan aparte,
//! en un archivo oculto de la raíz, para no tocar los SQL al mover tablas.

use super::{
    Schema,
    edit::{self, SchemaEdit, SqlError},
    layout::{self, Positions},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// Archivo oculto, en la raíz de la bóveda, con las posiciones del diagrama unido.
pub const POSITIONS: &str = ".yggdrasil-diagrama.json";

/// Un archivo más grande no se lee para el diagrama.
pub const MAX_FILE: u64 = 8 * 1024 * 1024;

/// Lenguaje de un archivo SQL, por su extensión.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Dialect {
    Sql,
    Postgres,
    Mysql,
}

impl Dialect {
    pub fn of(path: &Path) -> Option<Dialect> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "sql" | "ddl" => Some(Dialect::Sql),
            "pgsql" | "psql" => Some(Dialect::Postgres),
            "mysql" => Some(Dialect::Mysql),
            _ => None,
        }
    }

    /// Nombre del lenguaje, no de la extensión.
    pub fn label(self) -> &'static str {
        match self {
            Dialect::Sql => "SQL",
            Dialect::Postgres => "PostgreSQL",
            Dialect::Mysql => "MySQL",
        }
    }

    /// Icono propio y genérico (no el logotipo de la marca), en `assets/icons`.
    pub fn icon(self) -> &'static str {
        match self {
            Dialect::Sql => "lang-sql",
            Dialect::Postgres => "lang-postgres",
            Dialect::Mysql => "lang-mysql",
        }
    }
}

/// Lee los SQL de la bóveda: ruta relativa y texto. Salta lo oculto, lo ilegible
/// y lo que pasa de `MAX_FILE`. Sale ordenado por ruta.
pub fn scan(root: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for item in fs::read_dir(&dir).into_iter().flatten().flatten() {
            if item.file_name().as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let Ok(kind) = item.file_type() else { continue };
            let path = item.path();
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file()
                && super::is_sql(&path)
                && item.metadata().is_ok_and(|m| m.len() <= MAX_FILE)
                && let Ok(text) = fs::read_to_string(&path)
                && let Ok(relative) = path.strip_prefix(root)
            {
                out.push((relative.to_owned(), text));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Rutas relativas de los archivos con alguna de estas extensiones (sin distinguir
/// mayúsculas), para los plugins que sacan tablas de ellos. Salta lo oculto.
pub fn find(root: &Path, extensions: &[String]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for item in fs::read_dir(&dir).into_iter().flatten().flatten() {
            if item.file_name().as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let Ok(kind) = item.file_type() else { continue };
            let path = item.path();
            let wanted = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| extensions.iter().any(|x| x.eq_ignore_ascii_case(e)));
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file()
                && wanted
                && let Ok(relative) = path.strip_prefix(root)
            {
                out.push(relative.to_owned());
            }
        }
    }
    out.sort();
    out
}

/// Las tablas que entrega un plugin, con el formato de `read_schema` del MCP y el
/// archivo de cada una en `file`. Sin `file`, la tabla cuenta como de `fallback`.
pub fn from_plugin(value: &serde_json::Value, fallback: &Path) -> Vec<(PathBuf, Schema)> {
    let mut files: BTreeMap<PathBuf, Schema> = BTreeMap::new();
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
    for table in value["tables"].as_array().into_iter().flatten() {
        let file = table["file"]
            .as_str()
            .map_or_else(|| fallback.to_owned(), PathBuf::from);
        let columns = table["columns"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| super::Column {
                name: text(&c["name"]),
                ty: text(&c["type"]),
                primary: c["primary"].as_bool().unwrap_or(false),
                nullable: c["nullable"].as_bool().unwrap_or(true),
                unique: false,
                default: None,
            })
            .collect();
        files.entry(file).or_default().tables.push(super::Table {
            name: text(&table["name"]),
            columns,
            span: 0..0,
        });
    }
    let split = |v: &serde_json::Value| {
        let (t, c) = v.as_str()?.split_once('.')?;
        Some((t.to_owned(), c.to_owned()))
    };
    let relations: Vec<_> = value["relations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            Some(super::Relation {
                from: split(&r["from"])?,
                to: split(&r["to"])?,
                span: None,
            })
        })
        .collect();
    let mut out: Vec<_> = files.into_iter().collect();
    match out.first_mut() {
        Some((_, schema)) => schema.relations = relations,
        None if !relations.is_empty() => out.push((
            fallback.to_owned(),
            Schema {
                tables: Vec::new(),
                relations,
            },
        )),
        None => {}
    }
    out
}

/// El esquema unido y, por cada tabla, el archivo (relativo) que la define.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Merged {
    pub schema: Schema,
    pub files: Vec<PathBuf>,
}

impl Merged {
    /// Clave de la tabla `i` en el archivo de posiciones: `<ruta>#<tabla>`, con `/`.
    pub fn key(&self, i: usize) -> String {
        format!("{}#{}", slashes(&self.files[i]), self.schema.tables[i].name)
    }

    /// El archivo de la primera tabla con ese nombre.
    pub fn owner(&self, table: &str) -> Option<&Path> {
        let i = self.find(table)?;
        Some(&self.files[i])
    }

    fn find(&self, table: &str) -> Option<usize> {
        let tables = &self.schema.tables;
        tables.iter().position(|t| t.name == table).or_else(|| {
            tables
                .iter()
                .position(|t| t.name.eq_ignore_ascii_case(table))
        })
    }
}

pub fn slashes(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Une los esquemas de varios archivos. Las relaciones se resuelven por nombre de
/// tabla, así que una FK hacia una tabla de otro archivo se dibuja igual.
pub fn merge(mut files: Vec<(PathBuf, Schema)>) -> Merged {
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Merged::default();
    for (path, schema) in files {
        for table in schema.tables {
            out.files.push(path.clone());
            out.schema.tables.push(table);
        }
        out.schema.relations.extend(schema.relations);
    }
    out
}

/// Qué carpeta se ve.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Folder {
    #[default]
    All,
    /// Solo los archivos de la raíz.
    Root,
    /// Una carpeta y sus subcarpetas.
    Path(PathBuf),
}

/// Las tablas que pasan los filtros. `dialects` vacío = todos los lenguajes.
pub fn filter(m: &Merged, folder: &Folder, dialects: &BTreeSet<Dialect>, query: &str) -> Merged {
    let query = query.trim().to_lowercase();
    let mut out = Merged::default();
    for (table, path) in m.schema.tables.iter().zip(&m.files) {
        let place = match folder {
            Folder::All => true,
            Folder::Root => path.parent().is_none_or(|p| p.as_os_str().is_empty()),
            Folder::Path(dir) => path.starts_with(dir),
        };
        let dialect =
            dialects.is_empty() || Dialect::of(path).is_some_and(|d| dialects.contains(&d));
        if place && dialect && table.name.to_lowercase().contains(&query) {
            out.schema.tables.push(table.clone());
            out.files.push(path.clone());
        }
    }
    let shown = |name: &str| out.schema.tables.iter().any(|t| t.name == name);
    let relations = m
        .schema
        .relations
        .iter()
        .filter(|r| shown(&r.from.0) && shown(&r.to.0))
        .cloned()
        .collect();
    out.schema.relations = relations;
    out
}

/// Posiciones por clave de las tablas que se ven: las conocidas se quedan y las que
/// faltan se colocan con `layout::auto`. Las de las tablas ocultas no se olvidan.
pub fn place(shown: &Merged, known: &Positions) -> Positions {
    let tables = &shown.schema.tables;
    let by_name: Positions = (0..tables.len())
        .filter_map(|i| Some((tables[i].name.clone(), *known.get(&shown.key(i))?)))
        .collect();
    let placed = layout::auto(&shown.schema, &by_name);
    let mut out = known.clone();
    for (i, table) in tables.iter().enumerate() {
        if let Some(at) = placed.get(&table.name) {
            out.entry(shown.key(i)).or_insert(*at);
        }
    }
    out
}

/// Las carpetas que tienen algún SQL, para el filtro.
pub fn folders(m: &Merged) -> Vec<PathBuf> {
    m.files
        .iter()
        .filter_map(|p| p.parent().filter(|p| !p.as_os_str().is_empty()))
        .map(Path::to_owned)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Lee el archivo de posiciones. Vacío si está roto.
pub fn read_positions(text: &str) -> Positions {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return Positions::new();
    };
    let Some(tables) = value.get("tables").and_then(|t| t.as_object()) else {
        return Positions::new();
    };
    tables
        .iter()
        .filter_map(|(key, pos)| {
            let [x, y] = pos.as_array()?.as_slice() else {
                return None;
            };
            Some((key.clone(), (x.as_f64()? as f32, y.as_f64()? as f32)))
        })
        .collect()
}

pub fn write_positions(positions: &Positions) -> String {
    let tables: serde_json::Map<String, serde_json::Value> = positions
        .iter()
        .map(|(key, (x, y))| (key.clone(), serde_json::json!([x.round(), y.round()])))
        .collect();
    let value = serde_json::json!({ "version": 1, "tables": tables });
    serde_json::to_string_pretty(&value).unwrap_or_default() + "\n"
}

/// La tabla que un cambio toca en su archivo: la de origen en las relaciones.
fn table_of(edit: &SchemaEdit) -> Option<&str> {
    match edit {
        SchemaEdit::AddTable { .. } => None,
        SchemaEdit::DropTable { name } => Some(name),
        SchemaEdit::RenameTable { from, .. } => Some(from),
        SchemaEdit::AddColumn { table, .. }
        | SchemaEdit::AlterColumn { table, .. }
        | SchemaEdit::DropColumn { table, .. }
        | SchemaEdit::Move { table, .. } => Some(table),
        SchemaEdit::AddRelation { from_table, .. }
        | SchemaEdit::DropRelation { from_table, .. } => Some(from_table),
    }
}

/// El archivo (relativo) al que va un cambio: el que define su tabla.
pub fn target(m: &Merged, edit: &SchemaEdit) -> Option<PathBuf> {
    m.owner(table_of(edit)?).map(Path::to_owned)
}

/// Los textos nuevos de cada archivo que cambia: primero el que define la tabla.
/// Renombrar una tabla cambia también las claves foráneas de los demás archivos.
pub fn changes(
    m: &Merged,
    texts: &BTreeMap<PathBuf, String>,
    edit: &SchemaEdit,
) -> Result<Vec<(PathBuf, String)>, SqlError> {
    let missing = || SqlError::NoTable(table_of(edit).unwrap_or_default().to_owned());
    let path = target(m, edit).ok_or_else(missing)?;
    if !super::is_sql(&path) {
        return Err(SqlError::FromPlugin(
            table_of(edit).unwrap_or_default().to_owned(),
        ));
    }
    let text = texts.get(&path).ok_or_else(missing)?;
    let mut out = vec![(path.clone(), apply_in(text, edit, m)?)];
    if let SchemaEdit::RenameTable { from, to } = edit {
        for (other, text) in texts.iter().filter(|(p, _)| **p != path) {
            let new = edit::rename_references(text, from, to);
            if new != *text {
                out.push((other.clone(), new));
            }
        }
    }
    Ok(out)
}

/// Aplica un cambio al texto del archivo que define su tabla. Una relación hacia
/// una tabla de otro archivo escribe el `ALTER TABLE` en el archivo de origen.
pub fn apply_in(text: &str, edit: &SchemaEdit, m: &Merged) -> Result<String, SqlError> {
    if let SchemaEdit::AddRelation {
        from_table,
        from_column,
        to_table,
        to_column,
    } = edit
        && m.owner(to_table) != m.owner(from_table)
    {
        let i = m
            .find(to_table)
            .ok_or_else(|| SqlError::NoTable(to_table.clone()))?;
        let to = &m.schema.tables[i];
        let column = to
            .columns
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(to_column))
            .ok_or_else(|| SqlError::NoColumn(to_column.clone()))?;
        return edit::relate_across(text, from_table, from_column, (&to.name, &column.name));
    }
    edit::apply(text, edit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::{edit::SchemaEdit, parse};
    use std::{
        collections::{BTreeMap, BTreeSet},
        fs, io,
        path::PathBuf,
    };

    fn merged(files: &[(&str, &str)]) -> Merged {
        merge(
            files
                .iter()
                .map(|(path, text)| (PathBuf::from(path), parse(text)))
                .collect(),
        )
    }

    fn names(m: &Merged) -> Vec<&str> {
        m.schema.tables.iter().map(|t| t.name.as_str()).collect()
    }

    #[test]
    fn merges_tables_from_many_files() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        fs::write(
            dir.path().join("users.sql"),
            "CREATE TABLE users (id int PRIMARY KEY);",
        )?;
        fs::create_dir(dir.path().join("blog"))?;
        fs::write(
            dir.path().join("blog").join("posts.sql"),
            "CREATE TABLE posts (id int, user_id int REFERENCES users(id));",
        )?;
        fs::write(dir.path().join("nota.md"), "CREATE TABLE no (id int);")?;
        fs::create_dir(dir.path().join(".oculta"))?;
        fs::write(
            dir.path().join(".oculta").join("x.sql"),
            "CREATE TABLE x (id int);",
        )?;
        let files = scan(dir.path())
            .into_iter()
            .map(|(path, text)| (path, parse(&text)))
            .collect();
        let m = merge(files);
        assert_eq!(names(&m), ["posts", "users"]);
        assert_eq!(m.owner("posts"), Some(Path::new("blog/posts.sql")));
        let r = &m.schema.relations[0];
        assert_eq!(r.from, ("posts".into(), "user_id".into()));
        assert_eq!(r.to, ("users".into(), "id".into()));
        Ok(())
    }

    #[test]
    fn filters_by_folder_and_dialect() {
        let m = merged(&[
            ("a.sql", "CREATE TABLE t1 (id int);"),
            ("blog/b.pgsql", "CREATE TABLE t2 (id int);"),
            ("blog/deep/c.mysql", "CREATE TABLE t3 (id int);"),
        ]);
        let all = BTreeSet::new();
        assert_eq!(names(&filter(&m, &Folder::Root, &all, "")), ["t1"]);
        let blog = Folder::Path("blog".into());
        assert_eq!(names(&filter(&m, &blog, &all, "")), ["t2", "t3"]);
        let pg = BTreeSet::from([Dialect::Postgres]);
        assert_eq!(names(&filter(&m, &Folder::All, &pg, "")), ["t2"]);
        assert_eq!(names(&filter(&m, &Folder::All, &all, "T3")), ["t3"]);
        assert_eq!(Dialect::of(Path::new("x.PSQL")), Some(Dialect::Postgres));
        assert_eq!(Dialect::Postgres.label(), "PostgreSQL");
        assert_eq!(Dialect::of(Path::new("x.ddl")), Some(Dialect::Sql));
        assert_eq!(folders(&m), [PathBuf::from("blog"), "blog/deep".into()]);
    }

    #[test]
    fn positions_live_in_the_hidden_file() {
        let m = merged(&[("blog/posts.sql", "CREATE TABLE posts (id int);")]);
        assert_eq!(m.key(0), "blog/posts.sql#posts");
        let mut positions = Positions::new();
        positions.insert(m.key(0), (120., 80.));
        let text = write_positions(&positions);
        assert!(text.contains("\"version\": 1"), "{text}");
        assert_eq!(read_positions(&text), positions);
        assert!(read_positions("{roto").is_empty());
        assert!(POSITIONS.starts_with('.'));
    }

    #[test]
    fn hidden_tables_keep_their_place() {
        let m = merged(&[
            ("a.sql", "CREATE TABLE a (id int);"),
            ("b.pgsql", "CREATE TABLE b (id int);"),
        ]);
        let all = place(&m, &Positions::new());
        let only_b = filter(&m, &Folder::All, &BTreeSet::from([Dialect::Postgres]), "");
        let after = place(&only_b, &all);
        assert_eq!(after, all, "filtrar no mueve ni olvida ninguna tabla");
    }

    #[test]
    fn renaming_updates_references_in_other_files() {
        let users = "CREATE TABLE users (id int PRIMARY KEY);";
        let posts = "CREATE TABLE posts (id int, user_id int REFERENCES users(id));";
        let notes = "CREATE TABLE notas (id int);";
        let texts = BTreeMap::from([
            (PathBuf::from("users.sql"), users.to_owned()),
            (PathBuf::from("blog/posts.sql"), posts.to_owned()),
            (PathBuf::from("notas.sql"), notes.to_owned()),
        ]);
        let m = merge(texts.iter().map(|(p, t)| (p.clone(), parse(t))).collect());
        let rename = SchemaEdit::RenameTable {
            from: "users".into(),
            to: "usuarios".into(),
        };
        let changed = changes(&m, &texts, &rename).unwrap();
        let files: Vec<_> = changed.iter().map(|(p, _)| p.to_str().unwrap()).collect();
        assert_eq!(
            files,
            ["users.sql", "blog/posts.sql"],
            "notas.sql no cambia"
        );
        assert_eq!(parse(&changed[0].1).tables[0].name, "usuarios");
        let r = &parse(&changed[1].1).relations[0];
        assert_eq!(r.to, ("usuarios".into(), "id".into()));
    }

    #[test]
    fn edits_go_to_the_file_that_defines_the_table() {
        let users = "CREATE TABLE users (id int PRIMARY KEY);";
        let posts = "CREATE TABLE posts (id int, autor int);";
        let m = merged(&[("users.sql", users), ("blog/posts.sql", posts)]);
        let column = SchemaEdit::DropColumn {
            table: "posts".into(),
            name: "autor".into(),
        };
        assert_eq!(target(&m, &column), Some(PathBuf::from("blog/posts.sql")));
        let relate = SchemaEdit::AddRelation {
            from_table: "posts".into(),
            from_column: "autor".into(),
            to_table: "users".into(),
            to_column: "id".into(),
        };
        assert_eq!(target(&m, &relate), Some(PathBuf::from("blog/posts.sql")));
        let new = apply_in(posts, &relate, &m).unwrap();
        let r = &parse(&new).relations[0];
        assert_eq!(r.to, ("users".into(), "id".into()));
        assert_eq!(&new[..posts.len()], posts, "el resto del archivo no cambia");
        let missing = SchemaEdit::DropTable { name: "x".into() };
        assert_eq!(target(&m, &missing), None);
    }

    #[test]
    fn tables_from_plugins_are_drawn_but_not_edited() {
        let value = serde_json::json!({
            "tables": [
                { "name": "users", "file": "database/migrations/users.php",
                  "columns": [{ "name": "id", "type": "bigint", "primary": true, "nullable": false }] },
                { "name": "posts", "file": "database/migrations/posts.php",
                  "columns": [{ "name": "user_id", "type": "bigint" }] }
            ],
            "relations": [{ "from": "posts.user_id", "to": "users.id" }]
        });
        let files = from_plugin(&value, Path::new("x.php"));
        assert_eq!(files.len(), 2);
        let m = merge(files);
        assert_eq!(m.schema.relations.len(), 1);
        assert_eq!(
            m.owner("users"),
            Some(Path::new("database/migrations/users.php"))
        );
        assert!(m.schema.tables[1].columns[0].primary);
        let texts = BTreeMap::new();
        let edit = SchemaEdit::DropTable {
            name: "users".into(),
        };
        let error = changes(&m, &texts, &edit).unwrap_err().to_string();
        assert!(error.contains("plugin"), "{error}");
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("db")).unwrap();
        fs::write(root.path().join("db/a.php"), "<?php").unwrap();
        fs::write(root.path().join("db/b.md"), "").unwrap();
        let found = find(root.path(), &["PHP".to_owned()]);
        assert_eq!(found, vec![PathBuf::from("db/a.php")]);
    }
}

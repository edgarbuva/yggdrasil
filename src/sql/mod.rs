//! SQL básico: lee el DDL de los archivos `.sql` y lo representa como un esquema
//! de tablas y relaciones. Es puro (sin interfaz) y solo se carga si la bóveda
//! tiene archivos SQL.

// Se quita cuando la vista de diagrama (tarea 5) use el módulo.
#![allow(dead_code)]

pub mod edit;
pub mod layout;
pub mod parse;

#[allow(unused_imports)]
pub use parse::parse;

use std::ops::Range;
use std::path::Path;

/// Extensiones que se tratan como archivos SQL.
pub const EXTENSIONS: [&str; 5] = ["sql", "ddl", "pgsql", "psql", "mysql"];

/// Dice si la ruta es un archivo SQL por su extensión (sin distinguir mayúsculas).
pub fn is_sql(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Tablas y relaciones leídas de un texto SQL.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Schema {
    pub tables: Vec<Table>,
    pub relations: Vec<Relation>,
}

/// Una tabla. `span` es el rango en bytes de la sentencia entera, con su `;`.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub name: String,
    pub columns: Vec<Column>,
    pub span: Range<usize>,
}

/// Una columna con lo que el diagrama necesita mostrar.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub name: String,
    pub ty: String,
    pub primary: bool,
    pub nullable: bool,
    pub unique: bool,
    pub default: Option<String>,
}

/// Una clave foránea `(tabla, columna)` → `(tabla, columna)`.
/// `span` es el `ALTER TABLE` propio; `None` si va en línea dentro del `CREATE TABLE`.
#[derive(Clone, Debug, PartialEq)]
pub struct Relation {
    pub from: (String, String),
    pub to: (String, String),
    pub span: Option<Range<usize>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_sql_extensions() {
        assert!(is_sql(Path::new("a/esquema.SQL")));
        assert!(is_sql(Path::new("x.mysql")));
        assert!(!is_sql(Path::new("nota.md")));
        assert!(!is_sql(Path::new("sql")));
    }
}

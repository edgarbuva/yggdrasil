//! Cambios sobre el esquema de un archivo SQL. Cada cambio reescribe solo las
//! sentencias afectadas; el resto del archivo queda byte a byte igual.

use super::{Column, Relation, Schema, Table, layout, parse};
use std::ops::Range;

/// Un cambio pedido desde el diagrama o desde el servidor MCP.
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SchemaEdit {
    AddTable {
        name: String,
    },
    DropTable {
        name: String,
    },
    RenameTable {
        from: String,
        to: String,
    },
    AddColumn {
        table: String,
        column: ColumnSpec,
    },
    AlterColumn {
        table: String,
        name: String,
        column: ColumnSpec,
    },
    DropColumn {
        table: String,
        name: String,
    },
    AddRelation {
        from_table: String,
        from_column: String,
        to_table: String,
        to_column: String,
    },
    DropRelation {
        from_table: String,
        from_column: String,
    },
    Move {
        table: String,
        x: f32,
        y: f32,
    },
}

/// Lo que se puede decir de una columna al crearla o cambiarla.
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct ColumnSpec {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub primary: bool,
    #[serde(default = "yes")]
    pub nullable: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, thiserror::Error)]
pub enum SqlError {
    #[error("No existe la tabla «{0}».")]
    NoTable(String),
    #[error("No existe la columna «{0}».")]
    NoColumn(String),
    #[error("Ya existe «{0}».")]
    Exists(String),
}

/// Aplica un cambio y devuelve el texto nuevo.
pub fn apply(text: &str, edit: &SchemaEdit) -> Result<String, SqlError> {
    let schema = parse(text);
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut next = schema.clone();
    let mut positions = layout::read(text);
    let had_layout = layout::find_line(text).is_some();
    let mut moved = false;
    match edit {
        SchemaEdit::AddTable { name } => {
            if find(&schema, name).is_some() {
                return Err(SqlError::Exists(name.clone()));
            }
            let body = format!(
                "CREATE TABLE {} ({eol}    id INTEGER PRIMARY KEY{eol});{eol}",
                quote(name)
            );
            return Ok(insert(text, &body, eol, true));
        }
        SchemaEdit::AddRelation {
            from_table,
            from_column,
            to_table,
            to_column,
        } => {
            let from = column_of(&schema, from_table, from_column)?;
            let to = column_of(&schema, to_table, to_column)?;
            let line = format!(
                "{}{eol}",
                render_alter(&Relation {
                    from,
                    to,
                    span: None
                })
            );
            return Ok(insert(text, &line, eol, false));
        }
        SchemaEdit::Move { table, x, y } => {
            let i = find(&schema, table).ok_or_else(|| SqlError::NoTable(table.clone()))?;
            positions.insert(schema.tables[i].name.clone(), (*x, *y));
            return Ok(layout::write(text, &positions));
        }
        SchemaEdit::DropTable { name } => {
            let i = find(&schema, name).ok_or_else(|| SqlError::NoTable(name.clone()))?;
            let real = next.tables.remove(i).name;
            next.relations
                .retain(|r| r.from.0 != real && r.to.0 != real);
            moved = positions.remove(&real).is_some();
        }
        SchemaEdit::RenameTable { from, to } => {
            let i = find(&schema, from).ok_or_else(|| SqlError::NoTable(from.clone()))?;
            if find(&schema, to).is_some_and(|j| j != i) {
                return Err(SqlError::Exists(to.clone()));
            }
            let real = schema.tables[i].name.clone();
            next.tables[i].name = to.clone();
            for r in &mut next.relations {
                for end in [&mut r.from, &mut r.to] {
                    if end.0 == real {
                        end.0 = to.clone();
                    }
                }
            }
            if let Some(p) = positions.remove(&real) {
                positions.insert(to.clone(), p);
                moved = true;
            }
        }
        SchemaEdit::AddColumn { table, column } => {
            let i = find(&schema, table).ok_or_else(|| SqlError::NoTable(table.clone()))?;
            if find_column(&schema.tables[i], &column.name).is_some() {
                return Err(SqlError::Exists(column.name.clone()));
            }
            next.tables[i].columns.push(Column {
                name: column.name.clone(),
                ty: column.ty.clone(),
                primary: column.primary,
                nullable: column.nullable && !column.primary,
                unique: false,
                default: None,
            });
        }
        SchemaEdit::AlterColumn {
            table,
            name,
            column,
        } => {
            let i = find(&schema, table).ok_or_else(|| SqlError::NoTable(table.clone()))?;
            let t = &schema.tables[i];
            let j = find_column(t, name).ok_or_else(|| SqlError::NoColumn(name.clone()))?;
            if find_column(t, &column.name).is_some_and(|k| k != j) {
                return Err(SqlError::Exists(column.name.clone()));
            }
            let old = t.columns[j].name.clone();
            let c = &mut next.tables[i].columns[j];
            c.name = column.name.clone();
            c.ty = column.ty.clone();
            c.primary = column.primary;
            c.nullable = column.nullable && !column.primary;
            for r in &mut next.relations {
                for end in [&mut r.from, &mut r.to] {
                    if end.0 == t.name && end.1 == old {
                        end.1 = column.name.clone();
                    }
                }
            }
        }
        SchemaEdit::DropColumn { table, name } => {
            let i = find(&schema, table).ok_or_else(|| SqlError::NoTable(table.clone()))?;
            let t = &schema.tables[i];
            let j = find_column(t, name).ok_or_else(|| SqlError::NoColumn(name.clone()))?;
            let old = next.tables[i].columns.remove(j).name;
            let end = (t.name.clone(), old);
            next.relations.retain(|r| r.from != end && r.to != end);
        }
        SchemaEdit::DropRelation {
            from_table,
            from_column,
        } => {
            let (t, c) = column_of(&schema, from_table, from_column)?;
            let before = next.relations.len();
            next.relations.retain(|r| r.from != (t.clone(), c.clone()));
            if next.relations.len() == before {
                return Err(SqlError::NoColumn(from_column.clone()));
            }
        }
    }
    let mut out = splice(text, diff(&schema, &next, eol));
    if moved && had_layout {
        out = layout::write(&out, &positions);
    }
    Ok(out)
}

/// Cambia, en un archivo que no define la tabla `from`, las claves foráneas que
/// apuntan a ella. Devuelve el texto tal cual si no hay ninguna.
pub fn rename_references(text: &str, from: &str, to: &str) -> String {
    let schema = parse(text);
    if find(&schema, from).is_some() {
        return text.to_owned();
    }
    let mut next = schema.clone();
    for r in &mut next.relations {
        for end in [&mut r.from, &mut r.to] {
            if same(&end.0, from) {
                end.0 = to.to_owned();
            }
        }
    }
    if next == schema {
        return text.to_owned();
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    splice(text, diff(&schema, &next, eol))
}

/// Añade una clave foránea hacia una tabla de otro archivo: solo se comprueba el
/// origen, que vive en `text`; el destino lo ha comprobado quien llama.
pub fn relate_across(
    text: &str,
    from_table: &str,
    from_column: &str,
    to: (&str, &str),
) -> Result<String, SqlError> {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let from = column_of(&parse(text), from_table, from_column)?;
    let line = format!(
        "{}{eol}",
        render_alter(&Relation {
            from,
            to: (to.0.to_owned(), to.1.to_owned()),
            span: None
        })
    );
    Ok(insert(text, &line, eol, false))
}

/// El `CREATE TABLE` de una tabla, con 4 espacios de sangría y sus FK en línea.
// Fuera de las pruebas aún no la llama nadie: el MCP (tarea 7) la usa.
#[cfg_attr(not(test), allow(dead_code))]
pub fn render_table(table: &Table, relations: &[Relation]) -> String {
    render_table_with(table, relations, "\n")
}

fn render_table_with(table: &Table, relations: &[Relation], eol: &str) -> String {
    let primaries = table.columns.iter().filter(|c| c.primary).count();
    let mut lines: Vec<String> = table
        .columns
        .iter()
        .map(|c| {
            let mut line = format!("    {}", quote(&c.name));
            if !c.ty.is_empty() {
                line.push(' ');
                line.push_str(&c.ty);
            }
            if c.primary && primaries == 1 {
                line.push_str(" PRIMARY KEY");
            } else if !c.nullable {
                line.push_str(" NOT NULL");
            }
            if c.unique {
                line.push_str(" UNIQUE");
            }
            if let Some(d) = &c.default {
                line.push_str(" DEFAULT ");
                line.push_str(d);
            }
            for r in relations {
                if r.span.is_none() && r.from.0 == table.name && r.from.1 == c.name {
                    line.push_str(&format!(
                        " REFERENCES {}({})",
                        quote(&r.to.0),
                        quote(&r.to.1)
                    ));
                }
            }
            line
        })
        .collect();
    if primaries > 1 {
        let cols: Vec<String> = table
            .columns
            .iter()
            .filter(|c| c.primary)
            .map(|c| quote(&c.name))
            .collect();
        lines.push(format!("    PRIMARY KEY ({})", cols.join(", ")));
    }
    format!(
        "CREATE TABLE {} ({eol}{}{eol});",
        quote(&table.name),
        lines.join(&format!(",{eol}"))
    )
}

/// Un `ALTER TABLE` que añade una clave foránea.
fn render_alter(r: &Relation) -> String {
    format!(
        "ALTER TABLE {} ADD CONSTRAINT {} FOREIGN KEY ({}) REFERENCES {}({});",
        quote(&r.from.0),
        quote(&format!("fk_{}_{}", r.from.0, r.from.1)),
        quote(&r.from.1),
        quote(&r.to.0),
        quote(&r.to.1)
    )
}

/// Las sustituciones que llevan del esquema `old` a `new`: cada tabla o
/// `ALTER TABLE` que cambió se reescribe en su rango; las que ya no están se quitan.
fn diff(old: &Schema, new: &Schema, eol: &str) -> Vec<(Range<usize>, String)> {
    let mut out = Vec::new();
    for t in &old.tables {
        match new.tables.iter().find(|n| n.span == t.span) {
            None => out.push((and_line_end(t.span.clone()), String::new())),
            Some(n) => {
                let before = render_table_with(t, &old.relations, eol);
                let after = render_table_with(n, &new.relations, eol);
                if before != after {
                    out.push((t.span.clone(), after));
                }
            }
        }
    }
    let mut spans: Vec<Range<usize>> = old
        .relations
        .iter()
        .filter_map(|r| r.span.clone())
        .collect();
    spans.sort_by_key(|s| s.start);
    spans.dedup();
    for span in spans {
        let of = |s: &Schema| -> Vec<Relation> {
            s.relations
                .iter()
                .filter(|r| r.span.as_ref() == Some(&span))
                .cloned()
                .collect()
        };
        let (before, after) = (of(old), of(new));
        if before == after {
            continue;
        }
        if after.is_empty() {
            out.push((and_line_end(span), String::new()));
        } else {
            let text: Vec<String> = after.iter().map(render_alter).collect();
            out.push((span, text.join(eol)));
        }
    }
    out
}

/// Pide a `splice` que quite también el salto de línea que sigue a la sentencia.
fn and_line_end(span: Range<usize>) -> Range<usize> {
    span.start..span.end + LINE_END
}

/// Bandera en el final de un rango: «y su salto de línea, si lo hay».
const LINE_END: usize = 1 << 40;

fn splice(text: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
    let mut out = text.to_string();
    for (range, with) in edits {
        let mut end = range.end;
        if end >= LINE_END {
            end -= LINE_END;
            let rest = &text[end..];
            if rest.starts_with("\r\n") {
                end += 2;
            } else if rest.starts_with('\n') {
                end += 1;
            }
        }
        out.replace_range(range.start..end, &with);
    }
    out
}

/// Inserta texto al final, antes del comentario de posiciones si lo hay.
/// `blank` deja una línea en blanco delante.
fn insert(text: &str, body: &str, eol: &str, blank: bool) -> String {
    let at = layout::find_line(text).map_or(text.len(), |r| r.start);
    let (head, tail) = text.split_at(at);
    let mut out = String::with_capacity(text.len() + body.len() + 4);
    out.push_str(head);
    if !head.is_empty() && !head.ends_with('\n') {
        out.push_str(eol);
    }
    if blank && !head.is_empty() && !head.ends_with(&format!("{eol}{eol}")) {
        out.push_str(eol);
    }
    out.push_str(body);
    out.push_str(tail);
    out
}

fn same(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase() == b.to_lowercase()
}

fn find(schema: &Schema, name: &str) -> Option<usize> {
    schema.tables.iter().position(|t| same(&t.name, name))
}

fn find_column(table: &Table, name: &str) -> Option<usize> {
    table.columns.iter().position(|c| same(&c.name, name))
}

/// `(tabla, columna)` con la ortografía del archivo, o el error de lo que falta.
fn column_of(schema: &Schema, table: &str, column: &str) -> Result<(String, String), SqlError> {
    let t = &schema.tables[find(schema, table).ok_or_else(|| SqlError::NoTable(table.into()))?];
    let c = find_column(t, column).ok_or_else(|| SqlError::NoColumn(column.into()))?;
    Ok((t.name.clone(), t.columns[c].name.clone()))
}

/// Palabras reservadas habituales que obligan a citar un nombre.
const RESERVED: [&str; 40] = [
    "all",
    "and",
    "as",
    "asc",
    "between",
    "by",
    "case",
    "check",
    "column",
    "constraint",
    "create",
    "default",
    "delete",
    "desc",
    "distinct",
    "drop",
    "else",
    "end",
    "foreign",
    "from",
    "group",
    "having",
    "in",
    "index",
    "insert",
    "into",
    "is",
    "join",
    "key",
    "not",
    "null",
    "or",
    "order",
    "primary",
    "references",
    "select",
    "table",
    "update",
    "user",
    "where",
];

/// Cita el nombre con `"` solo si lo necesita.
fn quote(name: &str) -> String {
    let plain = !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c == '_' || c.is_ascii_digit() || (c.is_alphabetic() && !c.is_uppercase()))
        && !RESERVED.contains(&name);
    if plain {
        name.to_string()
    } else {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::parse::tests::SHOP;
    use crate::sql::{Column, Schema, layout, parse};

    type Rel = ((String, String), (String, String));

    /// El esquema sin rangos, para comparar antes y después de un cambio.
    fn shape(s: &Schema) -> (Vec<(String, Vec<Column>)>, Vec<Rel>) {
        let tables = s
            .tables
            .iter()
            .map(|t| (t.name.clone(), t.columns.clone()))
            .collect();
        let mut rels: Vec<Rel> = s
            .relations
            .iter()
            .map(|r| (r.from.clone(), r.to.clone()))
            .collect();
        rels.sort();
        (tables, rels)
    }

    fn rel(a: &str, b: &str, c: &str, d: &str) -> Rel {
        ((a.into(), b.into()), (c.into(), d.into()))
    }

    fn spec(name: &str, ty: &str) -> ColumnSpec {
        ColumnSpec {
            name: name.into(),
            ty: ty.into(),
            primary: false,
            nullable: true,
        }
    }

    fn table<'a>(s: &'a Schema, name: &str) -> &'a crate::sql::Table {
        s.tables.iter().find(|t| t.name == name).unwrap()
    }

    #[test]
    fn adding_a_column_rewrites_only_that_table() {
        let text = format!("{SHOP}INSERT INTO clientes VALUES (1, 'Ana; y más');\n");
        let before = parse(&text);
        let span = table(&before, "pedidos").span.clone();
        let out = apply(
            &text,
            &SchemaEdit::AddColumn {
                table: "pedidos".into(),
                column: spec("notas", "text"),
            },
        )
        .unwrap();
        assert_eq!(out[..span.start], text[..span.start]);
        let tail = &text[span.end..];
        assert!(out.ends_with(tail), "lo que sigue a la tabla queda igual");
        let after = parse(&out);
        let mut expected = shape(&before);
        expected.0[1].1.push(Column {
            name: "notas".into(),
            ty: "text".into(),
            primary: false,
            nullable: true,
            unique: false,
            default: None,
        });
        assert_eq!(shape(&after), expected);
    }

    #[test]
    fn add_and_drop_relation_round_trip() {
        let before = parse(SHOP);
        let added = apply(
            SHOP,
            &SchemaEdit::AddRelation {
                from_table: "direcciones".into(),
                from_column: "ciudad".into(),
                to_table: "categorias".into(),
                to_column: "id".into(),
            },
        )
        .unwrap();
        assert!(added.starts_with(SHOP));
        assert!(added.contains(
            "ALTER TABLE direcciones ADD CONSTRAINT fk_direcciones_ciudad FOREIGN KEY (ciudad) REFERENCES categorias(id);"
        ));
        let mid = parse(&added);
        assert!(
            shape(&mid)
                .1
                .contains(&rel("direcciones", "ciudad", "categorias", "id"))
        );
        let dropped = apply(
            &added,
            &SchemaEdit::DropRelation {
                from_table: "direcciones".into(),
                from_column: "ciudad".into(),
            },
        )
        .unwrap();
        assert_eq!(shape(&parse(&dropped)), shape(&before));
        assert!(!dropped.contains("ALTER TABLE"));
    }

    #[test]
    fn dropping_one_fk_of_a_shared_alter_keeps_the_rest() {
        let text = "CREATE TABLE a (id int PRIMARY KEY);\nCREATE TABLE b (id int PRIMARY KEY);\n\
CREATE TABLE c (id int, a_id int, b_id int);\n\
ALTER TABLE c ADD CONSTRAINT x FOREIGN KEY (a_id) REFERENCES a(id), ADD CONSTRAINT y FOREIGN KEY (b_id) REFERENCES b(id);\n";
        let out = apply(
            text,
            &SchemaEdit::DropRelation {
                from_table: "c".into(),
                from_column: "a_id".into(),
            },
        )
        .unwrap();
        assert_eq!(shape(&parse(&out)).1, vec![rel("c", "b_id", "b", "id")]);
        assert!(out.starts_with("CREATE TABLE a (id int PRIMARY KEY);\n"));
    }

    #[test]
    fn dropping_a_table_removes_its_relations() {
        let out = apply(
            SHOP,
            &SchemaEdit::DropTable {
                name: "clientes".into(),
            },
        )
        .unwrap();
        let after = parse(&out);
        assert!(after.tables.iter().all(|t| t.name != "clientes"));
        assert_eq!(after.tables.len(), 5);
        assert!(
            after
                .relations
                .iter()
                .all(|r| r.from.0 != "clientes" && r.to.0 != "clientes")
        );
        assert_eq!(after.relations.len(), 3);
        // Las columnas que apuntaban a ella siguen ahí, sin la FK.
        assert!(
            table(&after, "pedidos")
                .columns
                .iter()
                .any(|c| c.name == "cliente_id")
        );
    }

    #[test]
    fn renaming_updates_references_and_layout() {
        let text = format!(
            "{SHOP}{}clientes\":[10,20]}}}}\n",
            r#"-- yggdrasil:layout {"tables":{""#
        );
        assert_eq!(layout::read(&text).len(), 1);
        let out = apply(
            &text,
            &SchemaEdit::RenameTable {
                from: "clientes".into(),
                to: "Clientes Vip".into(),
            },
        )
        .unwrap();
        let after = parse(&out);
        assert!(after.tables.iter().any(|t| t.name == "Clientes Vip"));
        assert!(out.contains("CREATE TABLE \"Clientes Vip\""));
        let to_vip = after
            .relations
            .iter()
            .filter(|r| r.to.0 == "Clientes Vip")
            .count();
        assert_eq!(to_vip, 2);
        let pos = layout::read(&out);
        assert_eq!(pos.get("Clientes Vip"), Some(&(10.0, 20.0)));
        assert!(!pos.contains_key("clientes"));
    }

    #[test]
    fn quoted_names_survive_a_round_trip() {
        let text = "CREATE TABLE \"Order Items\" (\n  \"Item Id\" int PRIMARY KEY,\n  qty int NOT NULL DEFAULT 1\n);\n";
        let before = parse(text);
        let out = apply(
            text,
            &SchemaEdit::AddColumn {
                table: "Order Items".into(),
                column: spec("order", "int"),
            },
        )
        .unwrap();
        assert!(out.contains("\"Order Items\""));
        assert!(out.contains("\"order\" int"));
        let after = parse(&out);
        let mut expected = shape(&before);
        expected.0[0].1.push(Column {
            name: "order".into(),
            ty: "int".into(),
            primary: false,
            nullable: true,
            unique: false,
            default: None,
        });
        assert_eq!(shape(&after), expected);
    }

    #[test]
    fn edits_keep_the_layout_comment() {
        let text = format!(
            "{SHOP}{}clientes\":[1,2]}}}}\r\n",
            r#"-- yggdrasil:layout {"tables":{""#
        );
        let out = apply(
            &text,
            &SchemaEdit::AddTable {
                name: "notas".into(),
            },
        )
        .unwrap();
        assert!(
            out.trim_end()
                .lines()
                .last()
                .unwrap()
                .starts_with(layout::MARK)
        );
        assert_eq!(layout::read(&out).len(), 1);
        assert!(table(&parse(&out), "notas").columns[0].primary);
        let moved = apply(
            &out,
            &SchemaEdit::Move {
                table: "notas".into(),
                x: 5.0,
                y: 6.0,
            },
        )
        .unwrap();
        assert_eq!(layout::read(&moved).get("notas"), Some(&(5.0, 6.0)));
        assert_eq!(moved.matches(layout::MARK).count(), 1);
        assert_eq!(shape(&parse(&moved)), shape(&parse(&out)));
    }

    #[test]
    fn errors_name_what_is_missing() {
        let e = apply(SHOP, &SchemaEdit::DropTable { name: "x".into() }).unwrap_err();
        assert!(matches!(&e, SqlError::NoTable(n) if n == "x"));
        assert_eq!(e.to_string(), "No existe la tabla «x».");
        let e = apply(
            SHOP,
            &SchemaEdit::DropColumn {
                table: "pedidos".into(),
                name: "nada".into(),
            },
        )
        .unwrap_err();
        assert!(matches!(e, SqlError::NoColumn(n) if n == "nada"));
        let e = apply(
            SHOP,
            &SchemaEdit::AddTable {
                name: "Clientes".into(),
            },
        )
        .unwrap_err();
        assert!(matches!(e, SqlError::Exists(_)));
    }

    #[test]
    fn altering_a_column_renames_it_in_relations() {
        let out = apply(
            SHOP,
            &SchemaEdit::AlterColumn {
                table: "clientes".into(),
                name: "id".into(),
                column: ColumnSpec {
                    name: "cliente".into(),
                    ty: "bigint".into(),
                    primary: true,
                    nullable: false,
                },
            },
        )
        .unwrap();
        let after = parse(&out);
        let c = &table(&after, "clientes").columns[0];
        assert_eq!(
            (c.name.as_str(), c.ty.as_str(), c.primary),
            ("cliente", "bigint", true)
        );
        assert!(
            shape(&after)
                .1
                .contains(&rel("pedidos", "cliente_id", "clientes", "cliente"))
        );
    }

    #[test]
    fn render_table_indents_and_keeps_inline_keys() {
        let s = parse(SHOP);
        let out = render_table(table(&s, "pedidos"), &s.relations);
        assert_eq!(
            out,
            "CREATE TABLE pedidos (\n    id int PRIMARY KEY,\n    cliente_id int REFERENCES clientes(id),\n    fecha date,\n    estado varchar(30),\n    total decimal(10,2)\n);"
        );
    }

    #[test]
    fn edits_deserialize_from_json() {
        let e: SchemaEdit = serde_json::from_str(
            r#"{"op":"add_column","table":"t","column":{"name":"c","type":"int"}}"#,
        )
        .unwrap();
        assert_eq!(
            e,
            SchemaEdit::AddColumn {
                table: "t".into(),
                column: spec("c", "int"),
            }
        );
    }
}

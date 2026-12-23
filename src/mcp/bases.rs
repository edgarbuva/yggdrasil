//! Bases desde el MCP: consultar una vista (guardada o al vuelo) y crear un `.base`.
//! Cambiar una celda es `set_property` sobre esa nota.
use super::{Session, arg, directory, ensure, fail, inside, read_note, split};
use crate::{
    bases::{Base, query},
    history::Action,
    workspace::{controls::file_name, outside},
};
use serde_json::{Map, Value, json};
use std::io;

/// Filas por página si no se pide otra cosa.
const PAGE: usize = 50;
const MAX_PAGE: usize = 500;

/// Carpetas y nombre (con `.base`) de una ruta de Base.
fn place(path: &str) -> io::Result<(Vec<&str>, String)> {
    let mut parts = split(path)?;
    let name = parts
        .pop()
        .ok_or_else(|| io::Error::other("Falta la ruta de la Base."))?;
    Ok((parts, file_name(name, "base")?))
}

impl Session {
    pub(super) fn query_base(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        // Una definición se lee como un bloque `consulta`: así se prueba antes de escribirlo.
        let base = match (args["path"].as_str(), args["definition"].as_str()) {
            (Some(path), _) => {
                let (dirs, name) = place(path)?;
                Base::parse(&read_note(&directory(&vault.root, &dirs)?.join(name))?)
            }
            (None, Some(definition)) => crate::bases::inline(definition),
            (None, None) => return fail("Da path (una Base guardada) o definition (YAML)."),
        }
        .map_err(io::Error::other)?;
        let table =
            query::query(&vault.root, &base, args["view"].as_str()).map_err(io::Error::other)?;
        let limit = args["limit"]
            .as_u64()
            .map_or(PAGE, |n| (n as usize).clamp(1, MAX_PAGE));
        let from = match &args["cursor"] {
            Value::Null => 0,
            Value::String(s) => s
                .parse()
                .map_err(|_| io::Error::other("cursor no válido."))?,
            Value::Number(n) => n.as_u64().unwrap_or(0) as usize,
            _ => return fail("cursor no válido."),
        };
        let shown = table.rows.len();
        let rows: Vec<Value> = table
            .rows
            .iter()
            .skip(from)
            .take(limit)
            .map(|row| {
                let values: Map<String, Value> = table
                    .columns
                    .iter()
                    .zip(&row.cells)
                    .map(|(c, v)| (c.key.clone(), json!(v)))
                    .collect();
                let mut out = json!({ "path": inside(&vault.root, &row.path), "values": values });
                if table.kind == "kanban" || table.kind == "calendar" {
                    out["group"] = json!(row.group);
                }
                out
            })
            .collect();
        let columns: Vec<Value> = table
            .columns
            .iter()
            .map(|c| {
                json!({ "key": c.key, "title": c.title, "editable": c.editable, "type": c.kind.name() })
            })
            .collect();
        let mut out = json!({
            "view": table.view,
            "type": table.kind,
            "views": table.views,
            "columns": columns,
            "rows": rows,
            "total": table.total,
            "warnings": table.warnings,
        });
        if let Some(group) = &table.group {
            let counts: Vec<Value> = group
                .values
                .iter()
                .map(|v| {
                    let n = table
                        .rows
                        .iter()
                        .filter(|r| r.group.as_deref().unwrap_or("").eq_ignore_ascii_case(v))
                        .count();
                    json!({ "value": v, "count": n })
                })
                .collect();
            out["group_by"] =
                json!({ "key": group.key, "movable": group.movable, "columns": counts });
        }
        // Los resúmenes son de toda la vista, no de esta página.
        let sums: Map<String, Value> = table
            .columns
            .iter()
            .zip(&table.sums)
            .filter_map(|(c, s)| {
                let s = s.as_ref()?;
                Some((c.key.clone(), json!({ "summary": s.key, "value": s.value })))
            })
            .collect();
        if !sums.is_empty() {
            out["summaries"] = Value::Object(sums);
        }
        if from + limit < shown {
            out["next_cursor"] = json!((from + limit).to_string());
        }
        Ok(out.to_string())
    }

    pub(super) fn create_base(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, true)?;
        let (dirs, name) = place(arg(args, "path")?)?;
        let text = match &args["definition"] {
            Value::String(yaml) => {
                Base::parse(yaml).map_err(io::Error::other)?;
                let mut yaml = yaml.replace("\r\n", "\n");
                if !yaml.ends_with('\n') {
                    yaml.push('\n');
                }
                yaml
            }
            Value::Object(_) => {
                crate::bases::query::to_yaml(&args["definition"]).map_err(io::Error::other)?
            }
            _ => return fail("definition es el YAML de la Base o un objeto con sus claves."),
        };
        let path = ensure(&vault.root, &dirs)?.join(name);
        let mut change = self.change(&vault, &path, Action::Create);
        change.after = Some(text.clone());
        let (id, _) = change
            .run(&self.data, |_| outside::restore(&vault.root, &path, &text))
            .map_err(|e| match e.kind() {
                io::ErrorKind::AlreadyExists => io::Error::other("Ya existe una Base ahí."),
                _ => e,
            })?;
        Ok(format!(
            "Creada «{}». Cambio {id}.",
            inside(&vault.root, &path)
        ))
    }
}

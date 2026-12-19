//! Etiquetas desde la IA: listarlas en árbol, ponerlas o quitarlas de una nota y renombrarlas
//! en toda la bóveda. Usan las mismas reglas que el editor (`crate::tags`).
use super::{Session, arg, fail, inside, read_note};
use crate::{links, tags};
use serde_json::{Value, json};
use std::io;

/// Etiquetas de una lista escrita con comas o como arreglo JSON.
fn names(value: &Value) -> Vec<String> {
    let parts: Vec<String> = match value {
        Value::Array(items) => items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        Value::String(text) => text.split(',').map(str::to_owned).collect(),
        _ => Vec::new(),
    };
    parts
        .into_iter()
        .map(|p| p.trim().trim_start_matches('#').to_owned())
        .filter(|p| !p.is_empty())
        .collect()
}

fn node_json(node: &tags::Node) -> Value {
    let mut out = json!({ "tag": node.path, "notes": node.count });
    if !node.children.is_empty() {
        out["children"] = node.children.iter().map(node_json).collect();
    }
    out
}

impl Session {
    pub(super) fn list_tags(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let prefix = args["prefix"]
            .as_str()
            .map(|p| p.trim().trim_start_matches('#').to_owned())
            .filter(|p| !p.is_empty());
        let tree = self.graph(&vault).tag_tree();
        // Con prefijo, la rama que lo nombra, con sus subetiquetas.
        fn find<'a>(level: &'a [tags::Node], path: &str) -> Option<&'a tags::Node> {
            level.iter().find_map(|node| {
                if node.path.eq_ignore_ascii_case(path) {
                    Some(node)
                } else if tags::within(path, &node.path) {
                    find(&node.children, path)
                } else {
                    None
                }
            })
        }
        let shown: Vec<Value> = match &prefix {
            Some(prefix) => find(&tree, prefix).map(node_json).into_iter().collect(),
            None => tree.iter().map(node_json).collect(),
        };
        Ok(json!({ "tags": shown }).to_string())
    }

    pub(super) fn tag_note(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, true)?;
        let path = self.note(&vault, args, "path")?;
        let (add, remove) = (names(&args["add"]), names(&args["remove"]));
        if add.is_empty() && remove.is_empty() {
            return fail("Di qué etiquetas añadir (add) o quitar (remove).");
        }
        let disk = read_note(&path)?;
        let new = match tags::change(&disk, &add, &remove) {
            Ok(Some(new)) => new,
            Ok(None) => return Ok("La nota ya tenía esas etiquetas.".into()),
            Err(why) => return fail(why),
        };
        let saved = self.save(&vault, &path, &disk, new.clone())?;
        Ok(format!(
            "Etiquetas: {}. {saved}",
            tags::property(&new).join(", ")
        ))
    }

    pub(super) fn rename_tag(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, true)?;
        let from = arg(args, "from")?.trim().trim_start_matches('#').to_owned();
        let to = arg(args, "to")?.trim().trim_start_matches('#').to_owned();
        for name in [&from, &to] {
            if !tags::valid(name) {
                return fail(format!("«{name}» no es una etiqueta válida."));
            }
        }
        if from == to {
            return fail("El nombre nuevo es igual al actual.");
        }
        let ids = self.graph(&vault).tagged(&from);
        if ids.is_empty() {
            return fail(format!("Ninguna nota lleva #{from}."));
        }
        // Primero se calcula todo: si una nota no se puede leer, no se toca ninguna.
        let mut plan = Vec::new();
        for id in &ids {
            let path = links::path(&vault.root, id);
            let disk = read_note(&path)?;
            if let Some(new) = tags::rename(&disk, &from, &to) {
                plan.push((path, disk, new));
            }
        }
        let group = crate::history::new_group();
        self.group = Some(group);
        let mut done = Vec::new();
        let mut first = None;
        for (path, disk, new) in plan {
            let saved = self.save(&vault, &path, &disk, new);
            match saved {
                Ok(message) => {
                    if first.is_none() {
                        first = message
                            .split_once("Cambio ")
                            .and_then(|(_, rest)| rest.split('.').next())
                            .map(str::to_owned);
                    }
                    done.push(inside(&vault.root, &path));
                }
                Err(e) => {
                    self.group = None;
                    return fail(format!(
                        "Se paró tras cambiar {} notas: {e}. Deshazlo con undo_change si hace falta.",
                        done.len()
                    ));
                }
            }
        }
        self.group = None;
        Ok(format!(
            "#{from} pasa a #{to} en {} notas: {}. Cambio {}.",
            done.len(),
            done.join(", "),
            first.unwrap_or_default()
        ))
    }
}

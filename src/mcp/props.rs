//! Propiedades desde la IA: leerlas ya interpretadas, cambiar una sin tocar el resto del
//! principio, listarlas en la bóveda y renombrar una clave en todas las notas.
use super::{Session, arg, fail, inside, read_note};
use crate::properties::{self, Kind, Value as Prop, head, notes};
use serde_json::{Map, Value, json};
use std::io;

pub(super) fn json_of(text: &str) -> Value {
    let mut map = Map::new();
    for prop in properties::parse(text) {
        map.insert(prop.key, prop.value.json());
    }
    Value::Object(map)
}

/// Un valor JSON leído como propiedad. Con `kind`, se valida contra ese tipo.
pub(super) fn value_of(value: &Value, kind: Option<Kind>) -> Result<Prop, String> {
    let text = match value {
        Value::Bool(on) => return check(Prop::Check(*on), kind),
        Value::Number(n) => return check(Prop::Number(n.to_string()), kind),
        Value::Array(items) => {
            let items: Vec<String> = items
                .iter()
                .map(|i| match i {
                    Value::String(s) => s.trim().to_owned(),
                    other => other.to_string(),
                })
                .filter(|s| !s.is_empty())
                .collect();
            return check(Prop::List(items), kind);
        }
        Value::String(s) => s.clone(),
        _ => return Err("value tiene que ser texto, número, casilla o lista.".into()),
    };
    match kind {
        Some(kind) => properties::read(kind, &text),
        None => Ok(match properties::infer(&text) {
            // Una lista se pide como arreglo JSON; «[a, b]» escrito como texto es texto.
            Prop::List(_) => Prop::Text(text.trim().to_owned()),
            other => other,
        }),
    }
}

fn check(value: Prop, kind: Option<Kind>) -> Result<Prop, String> {
    match kind {
        Some(kind) if kind != value.kind() => properties::read(kind, &value.plain())
            .map_err(|e| format!("{e} (type {})", kind.name())),
        _ => Ok(value),
    }
}

pub(super) const NOT_A_STATUS: &str =
    "El estado es activa, en espera, completada o descartada (vacío lo quita).";

impl Session {
    /// El estado de una nota, en la propiedad `estado`, como lo pone la app.
    pub(super) fn set_status(&mut self, args: &Value) -> io::Result<String> {
        use crate::status::{self, Status};
        let vault = self.vault(args, true)?;
        let path = self.note(&vault, args, "path")?;
        let wanted = match args["status"].as_str().map(str::trim) {
            None | Some("") => None,
            Some(word) => match Status::parse(word) {
                Some(status) => Some(status),
                None => return fail(NOT_A_STATUS),
            },
        };
        let disk = read_note(&path)?;
        let new = status::set(&disk, wanted).map_err(io::Error::other)?;
        if new == disk {
            return Ok("La nota ya estaba así.".into());
        }
        let saved = self.save(&vault, &path, &disk, new)?;
        Ok(match wanted {
            Some(status) => format!("Estado: {}. {saved}", status.word()),
            None => format!("Se quitó el estado. {saved}"),
        })
    }

    pub(super) fn set_property(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, true)?;
        let path = self.note(&vault, args, "path")?;
        let key = arg(args, "key")?.trim().to_owned();
        let kind = match args["type"].as_str().filter(|t| !t.trim().is_empty()) {
            Some(name) => match Kind::parse(name.trim()) {
                Some(kind) => Some(kind),
                None => {
                    return fail(format!(
                        "«{name}» no es un tipo. Usa texto, número, fecha, casilla, lista o enlace."
                    ));
                }
            },
            None => None,
        };
        let disk = read_note(&path)?;
        // Sin tipo, se respeta el que ya tenía la propiedad.
        let kind = kind.or_else(|| properties::get(&disk, &key).map(|v| v.kind()));
        let value = match &args["value"] {
            Value::Null => None,
            value => Some(value_of(value, kind).map_err(io::Error::other)?),
        };
        // Un enlace tiene que llevar a una nota que exista: las Bases lo siguen.
        if let Some(value) = &value {
            let missing = self.missing_links(&vault, &path, value)?;
            if !missing.is_empty() {
                return fail(format!(
                    "No existe ninguna nota {} en la bóveda. Créala antes o escribe el valor \
                     como texto, sin [[ ]].",
                    missing
                        .iter()
                        .map(|m| format!("«{m}»"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
        }
        let new = properties::set(&disk, &key, value.as_ref()).map_err(io::Error::other)?;
        if new == disk {
            return Ok("La nota ya estaba así.".into());
        }
        let saved = self.save(&vault, &path, &disk, new)?;
        Ok(match value {
            Some(v) => format!("{key} = {} ({}). {saved}", v.json(), v.kind().name()),
            None => format!("Se quitó {key}. {saved}"),
        })
    }

    /// Los destinos de los enlaces de un valor que no llevan a ninguna nota.
    pub(super) fn missing_links(
        &mut self,
        vault: &super::Vault,
        path: &std::path::Path,
        value: &Prop,
    ) -> io::Result<Vec<String>> {
        let wanted = crate::bases::expr::targets(value);
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let from = crate::links::id(&vault.root, path).unwrap_or_default();
        let names = self.graph(vault).names.clone();
        Ok(wanted
            .into_iter()
            .filter(|t| names.resolve(t, &from).is_none())
            .collect())
    }

    pub(super) fn list_properties(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let list: Vec<Value> = properties::summary(&vault.root)
            .into_iter()
            .map(|k| {
                let mut out = json!({ "key": k.key, "notes": k.notes, "type": k.kind.name() });
                if k.kinds.len() > 1 {
                    out["mixed"] = json!(k.kinds);
                }
                out
            })
            .collect();
        Ok(json!({ "properties": list }).to_string())
    }

    pub(super) fn rename_property(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, true)?;
        let from = arg(args, "from")?.trim().to_owned();
        let to = arg(args, "to")?.trim().to_owned();
        if from == to {
            return fail("El nombre nuevo es igual al actual.");
        }
        // Primero se calcula todo: si una nota no se puede leer, no se toca ninguna.
        let mut plan = Vec::new();
        let mut clashes = Vec::new();
        for path in notes(&vault.root) {
            let head = head(&path);
            let props = properties::parse(&head);
            if !props.iter().any(|p| p.key == from) {
                continue;
            }
            if props.iter().any(|p| p.key == to) {
                clashes.push(inside(&vault.root, &path));
                continue;
            }
            let disk = read_note(&path)?;
            if let Some(new) = properties::rename(&disk, &from, &to) {
                plan.push((path, disk, new));
            }
        }
        if plan.is_empty() && clashes.is_empty() {
            return fail(format!("Ninguna nota tiene la propiedad {from}."));
        }
        self.group = Some(crate::history::new_group());
        let mut done = Vec::new();
        for (path, disk, new) in plan {
            if let Err(e) = self.save(&vault, &path, &disk, new) {
                self.group = None;
                return fail(format!(
                    "Se paró tras cambiar {} notas: {e}. Deshazlo con undo_change si hace falta.",
                    done.len()
                ));
            }
            done.push(inside(&vault.root, &path));
        }
        self.group = None;
        let mut out = format!(
            "{from} pasa a {to} en {} notas: {}.",
            done.len(),
            done.join(", ")
        );
        if !clashes.is_empty() {
            out.push_str(&format!(
                " No se tocaron, porque ya tenían {to}: {}.",
                clashes.join(", ")
            ));
        }
        out.push_str(" Se deshace de una vez con undo_change.");
        Ok(out)
    }
}

/// Las condiciones de `where`: un texto o una lista de textos.
pub(super) fn filters(args: &Value) -> io::Result<Vec<properties::Filter>> {
    let parts: Vec<&str> = match &args["where"] {
        Value::String(s) => vec![s.as_str()],
        Value::Array(items) => items.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    parts
        .into_iter()
        .filter(|p| !p.trim().is_empty())
        .map(|p| properties::Filter::parse(p).map_err(io::Error::other))
        .collect()
}

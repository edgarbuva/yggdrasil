//! Marcadores: notas, títulos y búsquedas que la persona quiere tener a mano.
//!
//! Se guardan en la carpeta de datos, por bóveda, nunca dentro de la bóveda. Los lee y
//! escribe tanto la app como el servidor MCP.
use std::{io, path::Path};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Clave de los marcadores en la configuración.
const KEY: &str = "bookmarks";
/// Más que esto ya no es tener algo a mano.
pub const MAX: usize = 200;

/// Un marcador. `path` va desde la raíz de la bóveda, con «/».
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
}

impl Mark {
    /// Lo que se lee en la lista.
    pub fn label(&self) -> String {
        if let Some(query) = &self.query {
            return format!("Buscar «{query}»");
        }
        let name = self.path.rsplit('/').next().unwrap_or(&self.path);
        let name = name.strip_suffix(".md").unwrap_or(name);
        match &self.heading {
            Some(heading) => format!("{name} › {heading}"),
            None => name.to_owned(),
        }
    }
}

fn key(root: &Path) -> String {
    root.to_string_lossy().into_owned()
}

fn parse(all: &Value, root: &Path) -> Vec<Mark> {
    all.get(key(root))
        .and_then(|marks| serde_json::from_value(marks.clone()).ok())
        .unwrap_or_default()
}

/// Los marcadores de la bóveda `root`.
pub fn load(data: &Path, root: &Path) -> Vec<Mark> {
    crate::storage::setting_in(data, KEY)
        .map(|all| parse(&all, root))
        .unwrap_or_default()
}

/// Cambia los marcadores de `root` sin pisar los de otras bóvedas ni los de otro proceso.
fn change(
    data: &Path,
    root: &Path,
    edit: impl FnOnce(&mut Vec<Mark>) -> io::Result<()>,
) -> io::Result<Vec<Mark>> {
    let mut result = Ok(Vec::new());
    crate::storage::revise(data, KEY, |mut all| {
        let mut marks = parse(&all, root);
        result = edit(&mut marks).map(|()| marks.clone());
        if result.is_ok() {
            if !all.is_object() {
                all = Value::Object(Default::default());
            }
            all[key(root)] = serde_json::to_value(&marks).unwrap_or_default();
        }
        all
    })?;
    result
}

/// Añade un marcador. Si ya estaba, no lo repite.
pub fn add(data: &Path, root: &Path, mark: Mark) -> io::Result<Vec<Mark>> {
    if mark.path.is_empty() && mark.query.is_none() {
        return Err(io::Error::other(
            "Un marcador necesita una nota o una búsqueda.",
        ));
    }
    change(data, root, |marks| {
        if marks.contains(&mark) {
            return Ok(());
        }
        if marks.len() >= MAX {
            return Err(io::Error::other(format!(
                "Ya hay {MAX} marcadores en esta bóveda. Quita alguno antes."
            )));
        }
        marks.push(mark);
        Ok(())
    })
}

/// Quita un marcador, si estaba.
pub fn remove(data: &Path, root: &Path, mark: &Mark) -> io::Result<Vec<Mark>> {
    change(data, root, |marks| {
        marks.retain(|m| m != mark);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_kept_per_vault_without_repeats() -> io::Result<()> {
        let data = tempfile::tempdir()?;
        let (a, b) = (Path::new("/bóvedas/A"), Path::new("/bóvedas/B"));
        let note = Mark {
            path: "Diario/Lunes.md".into(),
            ..Mark::default()
        };
        add(data.path(), a, note.clone())?;
        add(data.path(), a, note.clone())?;
        let heading = Mark {
            heading: Some("Ideas".into()),
            ..note.clone()
        };
        add(data.path(), a, heading.clone())?;
        add(
            data.path(),
            b,
            Mark {
                query: Some("receta".into()),
                ..Mark::default()
            },
        )?;
        assert_eq!(load(data.path(), a), [note.clone(), heading.clone()]);
        assert_eq!(heading.label(), "Lunes › Ideas");
        assert_eq!(load(data.path(), b)[0].label(), "Buscar «receta»");
        remove(data.path(), a, &note)?;
        assert_eq!(load(data.path(), a), [heading]);
        assert!(add(data.path(), a, Mark::default()).is_err());
        Ok(())
    }
}

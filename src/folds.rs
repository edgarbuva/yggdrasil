//! Viñetas plegadas de cada nota. Es cosa de la vista: se guarda en la carpeta de datos, por
//! bóveda y nota, nunca dentro del archivo.
use serde_json::{Value, json};
use std::{io, path::Path};

const KEY: &str = "folds";
/// Plegadas por nota y notas por bóveda: más que esto ya no se recuerda.
const PER_NOTE: usize = 500;
const PER_VAULT: usize = 2000;

/// Las viñetas plegadas de la nota `note` (desde la raíz, con «/»).
pub fn load(data: &Path, root: &Path, note: &str) -> Vec<String> {
    crate::storage::setting_in(data, KEY)
        .and_then(|all| {
            let lines = all.get(root.to_string_lossy().as_ref())?.get(note)?.clone();
            serde_json::from_value(lines).ok()
        })
        .unwrap_or_default()
}

/// Guarda las plegadas de una nota. Sin ninguna, la nota sale de la lista.
pub fn save(data: &Path, root: &Path, note: &str, lines: &[String]) -> io::Result<()> {
    let vault = root.to_string_lossy().into_owned();
    let lines: Vec<Value> = lines
        .iter()
        .take(PER_NOTE)
        .map(|l| Value::from(l.as_str()))
        .collect();
    crate::storage::revise(data, KEY, |mut all| {
        if !all.is_object() {
            all = json!({});
        }
        let notes = all
            .as_object_mut()
            .unwrap()
            .entry(vault)
            .or_insert_with(|| json!({}));
        if !notes.is_object() {
            *notes = json!({});
        }
        let notes = notes.as_object_mut().unwrap();
        if lines.is_empty() {
            notes.remove(note);
        } else {
            if !notes.contains_key(note) && notes.len() >= PER_VAULT {
                // Sin sitio, se olvida la primera por orden.
                if let Some(old) = notes.keys().next().cloned() {
                    notes.remove(&old);
                }
            }
            notes.insert(note.to_owned(), Value::Array(lines.clone()));
        }
        all
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_are_kept_per_vault_and_note() -> io::Result<()> {
        let data = tempfile::tempdir()?;
        let (a, b) = (Path::new("/bóveda/a"), Path::new("/bóveda/b"));
        save(
            data.path(),
            a,
            "Diario/día.md",
            &["Cocina".into(), "Ñu".into()],
        )?;
        save(data.path(), b, "Diario/día.md", &["Otra".into()])?;
        assert_eq!(load(data.path(), a, "Diario/día.md"), ["Cocina", "Ñu"]);
        assert_eq!(load(data.path(), b, "Diario/día.md"), ["Otra"]);
        save(data.path(), a, "Diario/día.md", &[])?;
        assert!(load(data.path(), a, "Diario/día.md").is_empty());
        assert_eq!(load(data.path(), b, "Diario/día.md"), ["Otra"]);
        Ok(())
    }
}

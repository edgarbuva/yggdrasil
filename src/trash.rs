//! La papelera de Drasil: una copia de cada hoja que la app manda a la papelera del sistema,
//! para poder devolverla a su sitio desde la barra lateral. Solo guarda lo que borra Drasil
//! (tú, o una IA conectada); lo que se borra con otro programa no aparece aquí.
//!
//! Cada hoja ocupa dos archivos en la carpeta de datos: `papelera/<id>.md`, su texto, y
//! `papelera/<id>.json`, de dónde venía y cuándo se borró. Pasados 30 días se olvida sola.
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

/// Cuánto se guarda una hoja borrada.
const DAYS: u64 = 30;
/// Hojas más grandes no se copian: la papelera del sistema sigue teniéndolas.
const MAX_SIZE: u64 = 4 * 1024 * 1024;
/// Hojas que se copian como mucho al borrar una carpeta entera.
const MAX_IN_FOLDER: usize = 500;

/// Una hoja de la papelera.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    /// Dónde estaba.
    pub path: PathBuf,
    /// Segundos desde 1970 del momento en que se borró.
    pub when: u64,
}

#[derive(Serialize, Deserialize)]
struct Meta {
    path: PathBuf,
    when: u64,
}

fn folder(data: &Path) -> PathBuf {
    data.join("papelera")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn new_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    format!("{millis}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

fn is_note(path: &Path) -> bool {
    path.extension().is_some_and(|x| x == "md")
}

/// Guarda una copia de lo que se va a borrar: la hoja, o las hojas de una carpeta. Lo que no
/// es una hoja no se guarda. Si falla, el borrado sigue: la papelera del sistema lo tiene.
pub fn keep(data: &Path, path: &Path) -> io::Result<Vec<String>> {
    let meta = fs::symlink_metadata(path)?;
    let mut kept = Vec::new();
    if meta.is_dir() {
        let mut pending = vec![path.to_owned()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(&dir)?.flatten() {
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                let inner = entry.path();
                if kind.is_dir() {
                    pending.push(inner);
                } else if kind.is_file() && is_note(&inner) {
                    if kept.len() >= MAX_IN_FOLDER {
                        return Ok(kept);
                    }
                    kept.extend(keep_note(data, &inner)?);
                }
            }
        }
    } else if meta.is_file() && is_note(path) {
        kept.extend(keep_note(data, path)?);
    }
    Ok(kept)
}

/// Manda algo a la papelera del sistema y guarda antes una copia de sus hojas en la de
/// Drasil. Si el sistema no lo acepta, la copia se descarta: la hoja sigue en su sitio.
pub fn discard(path: &Path) -> io::Result<()> {
    let data = crate::storage::data().ok();
    let kept = data
        .as_deref()
        .and_then(|data| keep(data, path).ok())
        .unwrap_or_default();
    let result = crate::storage::recycle(path);
    if result.is_err()
        && let Some(data) = data.as_deref()
    {
        for id in kept {
            forget(data, &id).ok();
        }
    }
    result
}

fn keep_note(data: &Path, path: &Path) -> io::Result<Option<String>> {
    if fs::metadata(path)?.len() > MAX_SIZE {
        return Ok(None);
    }
    let dir = folder(data);
    fs::create_dir_all(&dir)?;
    let id = new_id();
    fs::copy(path, dir.join(format!("{id}.md")))?;
    let meta = Meta {
        path: path.to_owned(),
        when: now(),
    };
    let json = serde_json::to_vec(&meta).map_err(io::Error::other)?;
    if let Err(e) = fs::write(dir.join(format!("{id}.json")), json) {
        fs::remove_file(dir.join(format!("{id}.md"))).ok();
        return Err(e);
    }
    Ok(Some(id))
}

/// Lo que hay en la papelera de una rama (o de todas), de lo más reciente a lo más antiguo.
/// Lo que lleva más de 30 días se borra de paso.
pub fn list(data: &Path, root: Option<&Path>) -> Vec<Item> {
    let dir = folder(data);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let limit = now().saturating_sub(DAYS * 86_400);
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let file = entry.path();
        if file.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let Some(id) = file.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
            continue;
        };
        let meta = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Meta>(&bytes).ok());
        let Some(meta) = meta else {
            continue;
        };
        if meta.when < limit || !dir.join(format!("{id}.md")).is_file() {
            forget(data, &id).ok();
            continue;
        }
        if root.is_some_and(|root| !meta.path.starts_with(root)) {
            continue;
        }
        items.push(Item {
            id,
            path: meta.path,
            when: meta.when,
        });
    }
    items.sort_by(|a, b| b.when.cmp(&a.when).then_with(|| b.id.cmp(&a.id)));
    items
}

/// Devuelve una hoja a su sitio. Si ahí ya hay otra con su nombre, vuelve como «Nombre
/// (restaurada)». Devuelve dónde quedó.
pub fn restore(data: &Path, id: &str) -> io::Result<PathBuf> {
    let dir = folder(data);
    let bytes = fs::read(dir.join(format!("{id}.json")))?;
    let meta: Meta = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    let target = free_name(&meta.path);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let source = dir.join(format!("{id}.md"));
    // Sin pisar nada: si otra hoja aparece en ese momento con ese nombre, falla.
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)?;
    io::copy(&mut fs::File::open(&source)?, &mut out)?;
    drop(out);
    forget(data, id)?;
    Ok(target)
}

/// Quita una hoja de la papelera de Drasil, sin devolverla.
pub fn forget(data: &Path, id: &str) -> io::Result<()> {
    let dir = folder(data);
    for ext in ["json", "md"] {
        match fs::remove_file(dir.join(format!("{id}.{ext}"))) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// El nombre libre más cercano al original: él mismo, «X (restaurada)», «X (restaurada 2)»…
fn free_name(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_owned();
    }
    let stem = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let parent = path.parent().unwrap_or(Path::new(""));
    (1..)
        .map(|n| match n {
            1 => parent.join(format!("{stem} (restaurada).md")),
            n => parent.join(format!("{stem} (restaurada {n}).md")),
        })
        .find(|candidate| !candidate.exists())
        .unwrap_or_else(|| path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{forget, keep, list, restore};
    use std::fs;

    #[test]
    fn a_kept_note_comes_back_where_it_was() -> std::io::Result<()> {
        let data = tempfile::tempdir()?;
        let vault = tempfile::tempdir()?;
        let root = vault.path();
        fs::create_dir_all(root.join("Proyectos"))?;
        let note = root.join("Proyectos/Año ñandú.md");
        fs::write(&note, "# Hola\nTexto con ñ y émojis 🌳\n")?;
        fs::write(root.join("foto.png"), [0u8; 4])?;
        keep(data.path(), &note)?;
        keep(data.path(), &root.join("foto.png"))?;
        fs::remove_file(&note)?;
        let items = list(data.path(), Some(root));
        assert_eq!(items.len(), 1, "solo las hojas");
        assert_eq!(items[0].path, note);
        // Otra rama no ve lo de esta.
        assert!(list(data.path(), Some(&root.join("otra"))).is_empty());
        let back = restore(data.path(), &items[0].id)?;
        assert_eq!(back, note);
        assert_eq!(
            fs::read_to_string(&note)?,
            "# Hola\nTexto con ñ y émojis 🌳\n"
        );
        assert!(list(data.path(), None).is_empty());
        Ok(())
    }

    #[test]
    fn restoring_never_overwrites_a_note_with_the_same_name() -> std::io::Result<()> {
        let data = tempfile::tempdir()?;
        let vault = tempfile::tempdir()?;
        let note = vault.path().join("Plan.md");
        fs::write(&note, "vieja")?;
        keep(data.path(), &note)?;
        fs::write(&note, "nueva")?;
        keep(data.path(), &note)?;
        let items = list(data.path(), None);
        assert_eq!(items.len(), 2);
        let first = restore(data.path(), &items[0].id)?;
        let second = restore(data.path(), &items[1].id)?;
        assert_eq!(first, vault.path().join("Plan (restaurada).md"));
        assert_eq!(second, vault.path().join("Plan (restaurada 2).md"));
        assert_eq!(fs::read_to_string(&note)?, "nueva");
        Ok(())
    }

    #[test]
    fn a_folder_keeps_its_notes_and_forgetting_removes_them() -> std::io::Result<()> {
        let data = tempfile::tempdir()?;
        let vault = tempfile::tempdir()?;
        let dir = vault.path().join("Viaje");
        fs::create_dir_all(dir.join("Días"))?;
        fs::write(dir.join("Lista.md"), "a")?;
        fs::write(dir.join("Días/Uno.md"), "b")?;
        fs::write(dir.join("mapa.ycanvas"), "{}")?;
        keep(data.path(), &dir)?;
        let items = list(data.path(), Some(vault.path()));
        assert_eq!(items.len(), 2);
        for item in &items {
            forget(data.path(), &item.id)?;
        }
        assert!(list(data.path(), None).is_empty());
        // Olvidar dos veces no es un error.
        forget(data.path(), &items[0].id)?;
        Ok(())
    }

    #[test]
    fn broken_or_lonely_entries_are_cleaned_up() -> std::io::Result<()> {
        let data = tempfile::tempdir()?;
        let dir = data.path().join("papelera");
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("1-0.json"), "no es json")?;
        fs::write(dir.join("2-0.json"), r#"{"path":"/x/a.md","when":1}"#)?;
        fs::write(dir.join("2-0.md"), "vieja de 1970")?;
        fs::write(
            dir.join("3-0.json"),
            format!(r#"{{"path":"/x/b.md","when":{}}}"#, super::now()),
        )?;
        assert!(list(data.path(), None).is_empty());
        assert!(!dir.join("2-0.md").exists(), "la caducada se borra");
        assert!(!dir.join("3-0.json").exists(), "sin su texto no sirve");
        Ok(())
    }
}

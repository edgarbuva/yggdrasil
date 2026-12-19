//! Instantáneas: cómo estaba cada nota antes de editarla. Se guardan en la carpeta de datos,
//! como mucho una cada pocos minutos por nota, y caducan por días y por espacio. No usa GPUI:
//! el servidor MCP las lee igual que la app.
use crate::storage;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const DAYS: &str = "snapshot_days";
const MEGABYTES: &str = "snapshot_megabytes";
/// Lo que se guarda si no se elige otra cosa.
const DEFAULT: Limits = Limits { days: 30, mb: 100 };
const DAY: u64 = 24 * 3600 * 1000;
/// Milisegundos entre dos copias de la misma nota.
const GAP: u64 = 5 * 60 * 1000;
/// Una nota mayor que esto no se copia.
const MAX: usize = 4 * 1024 * 1024;
/// De qué nota son las copias de una carpeta.
const OWNER: &str = "nota.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Días que dura cada copia; 0, no se hacen copias nuevas.
    pub days: u64,
    /// Espacio para todas, en megas.
    pub mb: u64,
}

pub fn limits(data: &Path) -> Limits {
    let number = |key| storage::setting_in(data, key).and_then(|v| v.as_u64());
    Limits {
        days: number(DAYS).unwrap_or(DEFAULT.days),
        mb: number(MEGABYTES).unwrap_or(DEFAULT.mb),
    }
}

pub fn set_limits(data: &Path, limits: Limits) -> io::Result<()> {
    storage::revise(data, DAYS, |_| json!(limits.days))?;
    storage::revise(data, MEGABYTES, |_| json!(limits.mb))?;
    prune(data);
    Ok(())
}

/// Una copia guardada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Copy {
    /// Cuándo se hizo, en milisegundos desde 1970. También la identifica.
    pub at: u64,
    pub size: u64,
}

impl Copy {
    /// Cuándo se hizo, en la hora de este equipo y con este formato.
    pub fn when(&self, format: &str) -> String {
        jiff::Timestamp::from_millisecond(self.at as i64)
            .map(|at| {
                at.to_zoned(jiff::tz::TimeZone::system())
                    .strftime(format)
                    .to_string()
            })
            .unwrap_or_default()
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn folder(data: &Path) -> PathBuf {
    data.join("instantaneas")
}

fn shelf(data: &Path, note: &Path) -> PathBuf {
    // Por tramos: en Windows la misma ruta puede llegar con «/» o con «\».
    let parts: Vec<_> = note
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    let hash = Sha256::digest(parts.join("/").as_bytes());
    let name: String = hash[..16].iter().map(|b| format!("{b:02x}")).collect();
    folder(data).join(name)
}

fn file(shelf: &Path, at: u64) -> PathBuf {
    shelf.join(format!("{at:013}.md"))
}

fn copies(shelf: &Path) -> Vec<Copy> {
    let mut all: Vec<Copy> = fs::read_dir(shelf)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|item| {
            let name = item.file_name().into_string().ok()?;
            Some(Copy {
                at: name.strip_suffix(".md")?.parse().ok()?,
                size: item.metadata().ok()?.len(),
            })
        })
        .collect();
    all.sort_by_key(|copy| std::cmp::Reverse(copy.at));
    all
}

/// Las copias de una nota, de la más nueva a la más vieja.
pub fn list(data: &Path, note: &Path) -> Vec<Copy> {
    copies(&shelf(data, note))
}

pub fn read(data: &Path, note: &Path, at: u64) -> io::Result<String> {
    fs::read_to_string(file(&shelf(data, note), at)).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => io::Error::other("Esa copia ya no está guardada."),
        _ => e,
    })
}

/// Guarda cómo estaba la nota antes de escribir en ella. Si no se puede, la nota se guarda
/// igual: una copia nunca impide editar.
pub fn keep(data: &Path, note: &Path, text: &str) {
    if let Err(error) = keep_at(data, note, text, now()) {
        eprintln!("No se pudo guardar una copia de la nota. {error}");
    }
}

/// Como `keep`, sin esperar a que pase un rato desde la última: antes de volver a una copia.
pub fn keep_now(data: &Path, note: &Path, text: &str) -> io::Result<()> {
    write(data, note, text, now())
}

fn keep_at(data: &Path, note: &Path, text: &str, at: u64) -> io::Result<()> {
    let last = copies(&shelf(data, note)).first().copied();
    if last.is_some_and(|copy| at.saturating_sub(copy.at) < GAP) {
        return Ok(());
    }
    write(data, note, text, at)
}

fn write(data: &Path, note: &Path, text: &str, at: u64) -> io::Result<()> {
    let shelf = shelf(data, note);
    let last = copies(&shelf).first().copied();
    if text.trim().is_empty()
        || text.len() > MAX
        || limits(data).days == 0
        || last.is_some_and(|c| read(data, note, c.at).is_ok_and(|old| old == text))
    {
        return Ok(());
    }
    fs::create_dir_all(&shelf)?;
    let owner = shelf.join(OWNER);
    if !owner.exists() {
        storage::prepare(&owner, &json!({ "path": note }))?.persist(&owner)?;
    }
    let mut temp = tempfile::NamedTempFile::new_in(&shelf)?;
    io::Write::write_all(&mut temp, text.as_bytes())?;
    temp.persist(file(&shelf, at))?;
    prune_at(data, at);
    Ok(())
}

/// La nota o la carpeta `from` pasó a ser `to`: sus copias van con ella.
pub fn moved(data: &Path, from: &Path, to: &Path) {
    for item in fs::read_dir(folder(data)).into_iter().flatten().flatten() {
        let shelf_now = item.path();
        let owner = fs::read(shelf_now.join(OWNER))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .and_then(|value| value["path"].as_str().map(PathBuf::from));
        let Some(rest) = owner.as_deref().and_then(|p| p.strip_prefix(from).ok()) else {
            continue;
        };
        // `join("")` añadiría una barra al final.
        let note = if rest.as_os_str().is_empty() {
            to.to_owned()
        } else {
            to.join(rest)
        };
        let dest = shelf(data, &note);
        // Si ahí hubo otra nota con ese nombre, sus copias no son de esta.
        if dest != shelf_now && dest.exists() {
            fs::remove_dir_all(&dest).ok();
        }
        if fs::rename(&shelf_now, &dest).is_ok()
            && let Ok(temp) = storage::prepare(&dest.join(OWNER), &json!({ "path": note }))
        {
            temp.persist(dest.join(OWNER)).ok();
        }
    }
}

/// Quita lo que caducó o no cabe.
pub fn prune(data: &Path) {
    prune_at(data, now());
}

fn prune_at(data: &Path, now: u64) {
    let limits = limits(data);
    // Sin copias nuevas, las que hay duran lo de siempre.
    let days = if limits.days == 0 {
        DEFAULT.days
    } else {
        limits.days
    };
    let oldest = now.saturating_sub(days * DAY);
    let mut room = limits.mb * 1024 * 1024;
    let shelves: Vec<PathBuf> = fs::read_dir(folder(data))
        .into_iter()
        .flatten()
        .flatten()
        .map(|item| item.path())
        .collect();
    let mut all: Vec<(Copy, &PathBuf)> = shelves
        .iter()
        .flat_map(|shelf| copies(shelf).into_iter().map(move |copy| (copy, shelf)))
        .collect();
    all.sort_by_key(|(copy, _)| std::cmp::Reverse(copy.at));
    let mut full = false;
    for (copy, shelf) in all {
        full = full || copy.size > room;
        if full || copy.at < oldest {
            fs::remove_file(file(shelf, copy.at)).ok();
        } else {
            room -= copy.size;
        }
    }
    for shelf in shelves {
        if copies(&shelf).is_empty() {
            fs::remove_dir_all(shelf).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u64 = 1_800_000_000_000;

    #[test]
    fn copies_are_spaced_listed_and_expire() -> io::Result<()> {
        let data = tempfile::tempdir()?;
        let note = Path::new("/bóveda/Añil.md");
        keep_at(data.path(), note, "uno", START)?;
        // Demasiado pronto, o igual que la última: no se repite.
        keep_at(data.path(), note, "dos", START + GAP - 1)?;
        keep_at(data.path(), note, "uno", START + GAP)?;
        keep_at(data.path(), note, "tres", START + 2 * GAP)?;
        let all = list(data.path(), note);
        assert_eq!(
            all.iter().map(|c| c.at).collect::<Vec<_>>(),
            [START + 2 * GAP, START]
        );
        assert_eq!(read(data.path(), note, START)?, "uno");
        assert!(read(data.path(), note, 7).is_err());
        prune_at(data.path(), START + 30 * DAY + GAP);
        assert_eq!(list(data.path(), note).len(), 1);
        prune_at(data.path(), START + 31 * DAY);
        assert!(list(data.path(), note).is_empty());
        assert_eq!(fs::read_dir(folder(data.path()))?.count(), 0);
        Ok(())
    }

    #[test]
    fn the_oldest_leave_when_there_is_no_room_and_zero_days_stops() -> io::Result<()> {
        let data = tempfile::tempdir()?;
        storage::revise(data.path(), MEGABYTES, |_| json!(1))?;
        let big = "x".repeat(600 * 1024);
        keep_at(data.path(), Path::new("/b/a.md"), &big, START)?;
        keep_at(data.path(), Path::new("/b/b.md"), &big, START + 1)?;
        assert!(list(data.path(), Path::new("/b/a.md")).is_empty());
        assert_eq!(list(data.path(), Path::new("/b/b.md")).len(), 1);
        storage::revise(data.path(), DAYS, |_| json!(0))?;
        keep_at(data.path(), Path::new("/b/c.md"), "c", START + 2)?;
        assert!(list(data.path(), Path::new("/b/c.md")).is_empty());
        Ok(())
    }

    #[test]
    fn copies_follow_the_note_and_its_folder() -> io::Result<()> {
        let data = tempfile::tempdir()?;
        let (a, b) = (Path::new("/b/dir/a.md"), Path::new("/b/dir/b.md"));
        keep_at(data.path(), a, "a", START)?;
        keep_at(data.path(), b, "ajena", START)?;
        moved(data.path(), a, b);
        assert!(list(data.path(), a).is_empty());
        assert_eq!(read(data.path(), b, START)?, "a");
        moved(data.path(), Path::new("/b/dir"), Path::new("/b/otra"));
        assert_eq!(read(data.path(), Path::new("/b/otra/b.md"), START)?, "a");
        Ok(())
    }
}

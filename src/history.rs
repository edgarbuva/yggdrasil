//! Lo que cambió la IA y cómo estaba antes. Se guarda fuera de las bóvedas.
use crate::{
    merge::merge,
    storage,
    workspace::{explorer, outside},
};
use serde_json::{Value, json};
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const KEEP: Duration = Duration::from_secs(90 * 24 * 3600);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Create,
    Edit,
    Move,
    Delete,
    Folder,
    Image,
    Vault,
}

const ACTIONS: [(Action, &str, &str); 7] = [
    (Action::Create, "create", "Creó"),
    (Action::Edit, "edit", "Editó"),
    (Action::Move, "move", "Movió"),
    (Action::Delete, "delete", "Borró"),
    (Action::Folder, "folder", "Creó la carpeta"),
    (Action::Image, "image", "Añadió la imagen"),
    (Action::Vault, "vault", "Creó la bóveda"),
];

impl Action {
    fn key(self) -> &'static str {
        ACTIONS.iter().find(|(a, ..)| *a == self).unwrap().1
    }
    pub fn label(self) -> &'static str {
        ACTIONS.iter().find(|(a, ..)| *a == self).unwrap().2
    }
    /// Las carpetas, imágenes y bóvedas creadas no pisan nada: quitarlas es cosa de la persona.
    pub fn reversible(self) -> bool {
        !matches!(self, Self::Folder | Self::Image | Self::Vault)
    }
}

#[derive(Clone, Debug)]
pub struct Change {
    pub id: String,
    /// Milisegundos desde 1970.
    pub when: u64,
    pub vault: PathBuf,
    /// Desde la raíz de la bóveda, con `/`.
    pub path: String,
    pub to: Option<String>,
    pub action: Action,
    pub who: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub undone: bool,
    /// Cambios hechos de una vez (renombrar una etiqueta en toda la bóveda, fusionar dos
    /// notas): comparten grupo y se deshacen juntos.
    pub group: Option<String>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn folder(data: &Path) -> PathBuf {
    data.join("historial")
}

impl Change {
    pub fn new(vault: &Path, path: &str, action: Action, who: &str) -> Self {
        Self {
            id: String::new(),
            when: now(),
            vault: vault.to_owned(),
            path: path.to_owned(),
            to: None,
            action,
            who: who.to_owned(),
            before: None,
            after: None,
            undone: false,
            group: None,
        }
    }

    fn parse(id: &str, value: &Value) -> Option<Self> {
        let text = |key: &str| value[key].as_str().map(String::from);
        Some(Self {
            id: id.to_owned(),
            when: value["when"].as_u64()?,
            vault: text("vault")?.into(),
            path: text("path")?,
            to: text("to"),
            action: ACTIONS
                .iter()
                .find(|(_, key, _)| value["action"].as_str() == Some(key))?
                .0,
            who: text("who").unwrap_or_default(),
            before: text("before"),
            after: text("after"),
            undone: value["undone"].as_bool().unwrap_or_default(),
            group: text("group"),
        })
    }

    fn write(&self, data: &Path) -> io::Result<()> {
        let file = folder(data).join(format!("{}.json", self.id));
        let value = json!({
            "when": self.when, "vault": self.vault, "path": self.path, "to": self.to,
            "action": self.action.key(), "who": self.who,
            "before": self.before, "after": self.after, "undone": self.undone,
            "group": self.group,
        });
        storage::prepare(&file, &value)?.persist(file)?;
        Ok(())
    }

    /// Apunta el cambio antes de hacerlo. Si no se puede apuntar, no se hace; si falla al
    /// hacerlo, se borra el apunte. `run` devuelve cómo quedó la nota.
    pub fn run<T>(
        mut self,
        data: &Path,
        run: impl FnOnce(&mut Self) -> io::Result<T>,
    ) -> io::Result<(String, T)> {
        let dir = folder(data);
        fs::create_dir_all(&dir)?;
        prune(&dir);
        for n in 0.. {
            self.id = format!("{:013}-{n}", self.when);
            match fs::File::create_new(dir.join(format!("{}.json", self.id))) {
                Ok(_) => break,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        let file = dir.join(format!("{}.json", self.id));
        let result = self.write(data).and_then(|()| {
            let planned = (self.before.clone(), self.after.clone());
            let value = run(&mut self)?;
            // El cambio ya está hecho: si esto fallara, queda el apunte previo.
            if planned != (self.before.clone(), self.after.clone()) {
                self.write(data).ok();
            }
            Ok(value)
        });
        match result {
            Ok(value) => Ok((self.id, value)),
            Err(e) => {
                fs::remove_file(file).ok();
                Err(e)
            }
        }
    }
}

fn prune(dir: &Path) {
    let limit = now().saturating_sub(KEEP.as_millis() as u64);
    for item in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = item.file_name();
        let name = name.to_string_lossy();
        let when = name
            .strip_suffix(".json")
            .and_then(|id| id.split('-').next()?.parse::<u64>().ok());
        if when.is_some_and(|when| when < limit) {
            fs::remove_file(item.path()).ok();
        }
    }
}

/// Los últimos cambios, del más nuevo al más viejo.
pub fn list(data: &Path, max: usize) -> Vec<Change> {
    let mut ids: Vec<String> = fs::read_dir(folder(data))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|item| {
            let name = item.file_name().into_string().ok()?;
            Some(name.strip_suffix(".json")?.to_owned())
        })
        .collect();
    ids.sort_by(|a, b| b.cmp(a));
    ids.iter()
        .filter_map(|id| get(data, id).ok())
        .take(max)
        .collect()
}

pub fn get(data: &Path, id: &str) -> io::Result<Change> {
    let missing = || io::Error::other("Ese cambio ya no está en el historial.");
    if !id.chars().all(|c| c.is_ascii_digit() || c == '-') {
        return Err(missing());
    }
    let bytes = fs::read(folder(data).join(format!("{id}.json"))).map_err(|_| missing())?;
    Change::parse(id, &serde_json::from_slice(&bytes)?).ok_or_else(missing)
}

/// Ruta apuntada en el historial, que nunca puede salir de su bóveda.
fn place(vault: &Path, path: &str) -> io::Result<PathBuf> {
    let parts = Path::new(path).components();
    if path.is_empty() || !parts.clone().all(|p| matches!(p, Component::Normal(_))) {
        return Err(io::Error::other("Ruta inválida en el historial."));
    }
    Ok(vault.join(parts))
}

/// Un identificador para los cambios que se harán juntos.
pub fn new_group() -> String {
    format!("{:013}-{}", now(), uuid::Uuid::new_v4().simple())
}

/// Deshace un cambio y conserva lo que se haya escrito después. Devuelve qué pasó. Si el
/// cambio es de un grupo, se deshacen todos los del grupo, o ninguno si alguno no puede.
pub fn undo(
    data: &Path,
    id: &str,
    recycle: impl Fn(&Path) -> io::Result<()>,
) -> io::Result<String> {
    let change = get(data, id)?;
    let Some(group) = change.group.clone() else {
        return undo_one(data, change, &recycle).map(String::from);
    };
    let mut all: Vec<Change> = list(data, usize::MAX)
        .into_iter()
        .filter(|c| c.group.as_deref() == Some(&group) && !c.undone)
        .collect();
    if all.is_empty() {
        return Err(io::Error::other("Ese cambio no se puede deshacer."));
    }
    // Antes de tocar nada, que todos se puedan deshacer.
    for change in &all {
        check(change)?;
    }
    let count = all.len();
    // `list` da del más nuevo al más viejo: se deshacen en ese orden.
    for change in all.drain(..) {
        undo_one(data, change, &recycle)?;
    }
    Ok(format!(
        "Deshechos los {count} cambios que se hicieron juntos."
    ))
}

/// Comprueba sin tocar nada que un cambio se puede deshacer.
fn check(change: &Change) -> io::Result<()> {
    if change.undone || !change.action.reversible() {
        return Err(io::Error::other("Ese cambio no se puede deshacer."));
    }
    let path = place(&change.vault, &change.path)?;
    if change.action == Action::Edit {
        let now = outside::read(&path)
            .map_err(|_| io::Error::other(format!("«{}» ya no está en ese sitio.", change.path)))?;
        let (before, after) = (
            change.before.clone().unwrap_or_default(),
            change.after.clone().unwrap_or_default(),
        );
        if merge(&after, &before, &now).is_none() {
            return Err(io::Error::other(format!(
                "«{}» se volvió a editar después. Corrígelo a mano.",
                change.path
            )));
        }
    }
    Ok(())
}

fn undo_one(
    data: &Path,
    mut change: Change,
    recycle: &impl Fn(&Path) -> io::Result<()>,
) -> io::Result<&'static str> {
    if change.undone || !change.action.reversible() {
        return Err(io::Error::other("Ese cambio no se puede deshacer."));
    }
    let path = place(&change.vault, &change.path)?;
    // La carpeta pudo cambiarse por un enlace desde entonces. Al recuperar una nota borrada
    // se comprueba mientras se crea.
    if change.action != Action::Delete {
        explorer::check_directory(&change.vault, path.parent().unwrap())?;
    }
    let (before, after) = (
        change.before.clone().unwrap_or_default(),
        change.after.clone().unwrap_or_default(),
    );
    let message = match change.action {
        Action::Edit => {
            let now = outside::read(&path)
                .map_err(|_| io::Error::other("La nota ya no está en ese sitio."))?;
            if merge(&after, &before, &now).is_none() {
                return Err(io::Error::other(
                    "Lo que cambió la IA se volvió a editar después. Corrígelo a mano.",
                ));
            }
            outside::save(Some(&storage::registry_in(data)), &path, &after, &before)?;
            "La nota volvió a como estaba, con lo que se escribió después."
        }
        Action::Create => {
            if outside::read(&path)
                .map_err(|_| io::Error::other("La nota ya no está en ese sitio."))?
                != after
            {
                return Err(io::Error::other(
                    "La nota se editó después de crearla. Bórrala a mano si ya no la quieres.",
                ));
            }
            recycle(&path)?;
            "La nota está en la papelera."
        }
        Action::Move => {
            let from = place(&change.vault, change.to.as_deref().unwrap_or_default())?;
            explorer::check_directory(&change.vault, from.parent().unwrap())?;
            if !fs::symlink_metadata(&from)?.is_file() {
                return Err(io::Error::other("La nota ya no está en ese sitio."));
            }
            storage::move_exclusive(&from, &path)?;
            crate::snapshots::moved(data, &from, &path);
            "Volvió a su sitio."
        }
        Action::Delete => {
            outside::restore(&change.vault, &path, &before)?;
            "La nota volvió a la bóveda."
        }
        _ => unreachable!(),
    };
    change.undone = true;
    change.write(data)?;
    Ok(message)
}

/// Un cambio sin el texto de antes ni el de después: lo que enseña la barra lateral.
#[derive(Clone, Debug, PartialEq)]
pub struct Brief {
    pub id: String,
    /// Milisegundos desde 1970.
    pub when: u64,
    /// Desde la raíz de la bóveda, con `/`.
    pub path: String,
    pub to: Option<String>,
    pub action: Action,
    pub who: String,
    pub undone: bool,
}

/// Archivos del historial que se miran como mucho para buscar los de una bóveda.
const LOOK: usize = 300;

/// Los últimos cambios en una bóveda, del más nuevo al más viejo, sin sus textos.
pub fn recent(data: &Path, vault: &Path, max: usize) -> Vec<Brief> {
    let mut ids: Vec<String> = fs::read_dir(folder(data))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|item| {
            Some(
                item.file_name()
                    .into_string()
                    .ok()?
                    .strip_suffix(".json")?
                    .to_owned(),
            )
        })
        .collect();
    ids.sort_by(|a, b| b.cmp(a));
    ids.truncate(LOOK);
    let mut found: Vec<Brief> = ids
        .iter()
        .filter_map(|id| get(data, id).ok())
        .filter(|change| change.vault == vault)
        .take(max)
        .map(|change| Brief {
            id: change.id,
            when: change.when,
            path: change.path,
            to: change.to,
            action: change.action,
            who: change.who,
            undone: change.undone,
        })
        .collect();
    found.shrink_to_fit();
    found
}

/// Cuándo cambió por última vez la carpeta del historial: si no cambió, no hay que releerla.
pub fn stamp(data: &Path) -> Option<SystemTime> {
    fs::metadata(folder(data)).and_then(|m| m.modified()).ok()
}

/// La primera línea con texto que cambió, tal como quedó, para llevar a ella. Nada si la
/// nota se creó o se borró entera, o si el cambio solo quitó texto.
pub fn changed_line(before: Option<&str>, after: Option<&str>) -> Option<String> {
    let (before, after) = (before?, after?);
    if before == after {
        return None;
    }
    let prefix = before
        .char_indices()
        .zip(after.chars())
        .find(|((_, a), b)| a != b)
        .map_or(before.len().min(after.len()), |((i, _), _)| i);
    // Lo común del final, sin solaparse con lo común del principio.
    let room = before.len().min(after.len()) - prefix;
    let suffix = before
        .chars()
        .rev()
        .zip(after.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .scan(0, |sum, n| {
            *sum += n;
            Some(*sum)
        })
        .take_while(|sum| *sum <= room)
        .last()
        .unwrap_or(0);
    let end = after.len() - suffix;
    let mut at = after[..prefix].rfind('\n').map_or(0, |i| i + 1);
    // La primera línea con texto dentro de lo que cambió; si no hay, la del cambio.
    let mut first = None;
    while at <= end && at < after.len() {
        let stop = after[at..].find('\n').map_or(after.len(), |i| at + i);
        let line = after[at..stop].trim();
        if !line.is_empty() {
            first = Some(line);
            break;
        }
        at = stop + 1;
    }
    first.map(|line| line.chars().take(200).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_changed_line_is_the_one_to_go_to() {
        let before = "# Plan\n\nUno.\nDos.\n";
        let after = "# Plan\n\nUno.\nDos y tres.\n";
        assert_eq!(
            changed_line(Some(before), Some(after)).as_deref(),
            Some("Dos y tres.")
        );
        assert_eq!(
            changed_line(Some("a\n"), Some("a\nb\n")).as_deref(),
            Some("b")
        );
        assert_eq!(changed_line(None, Some("nueva")), None);
        assert_eq!(changed_line(Some("x"), None), None);
        assert_eq!(changed_line(Some("igual"), Some("igual")), None);
        assert_eq!(
            changed_line(Some("á\né"), Some("á\nb")).as_deref(),
            Some("b")
        );
    }

    fn edit(data: &Path, vault: &Path, after: &str) -> io::Result<String> {
        let path = vault.join("a.md");
        let mut change = Change::new(vault, "a.md", Action::Edit, "prueba");
        change.before = Some(fs::read_to_string(&path)?);
        change.after = Some(after.into());
        Ok(change.run(data, |_| fs::write(&path, after))?.0)
    }

    #[test]
    fn undoing_an_edit_keeps_later_writing() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a.md");
        fs::write(&path, "uno\n\ndos\n\ntres\n")?;
        let id = edit(dir.path(), dir.path(), "uno\n\nIA\n\ntres\n")?;
        fs::write(&path, "uno\n\nIA\n\ntres mío\n")?;
        undo(dir.path(), &id, |_| unreachable!())?;
        assert_eq!(fs::read_to_string(&path)?, "uno\n\ndos\n\ntres mío\n");
        assert!(undo(dir.path(), &id, |_| Ok(())).is_err());
        // Si se tocó lo mismo, no adivina ni escribe.
        let id = edit(dir.path(), dir.path(), "uno\n\nIA\n\ntres mío\n")?;
        fs::write(&path, "uno\n\nIA corregida\n\ntres mío\n")?;
        assert!(undo(dir.path(), &id, |_| Ok(())).is_err());
        assert_eq!(
            fs::read_to_string(&path)?,
            "uno\n\nIA corregida\n\ntres mío\n"
        );
        assert!(!get(dir.path(), &id)?.undone);
        Ok(())
    }

    #[test]
    fn failed_changes_leave_no_trace() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let change = Change::new(dir.path(), "a.md", Action::Create, "prueba");
        let failed: io::Result<(String, ())> =
            change.run(dir.path(), |_| Err(io::Error::other("no")));
        assert!(failed.is_err());
        assert!(list(dir.path(), 10).is_empty());
        assert!(get(dir.path(), "../settings").is_err());
        Ok(())
    }

    #[test]
    fn newest_first_and_old_ones_expire() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        fs::write(dir.path().join("a.md"), "0")?;
        fs::create_dir(folder(dir.path()))?;
        fs::write(folder(dir.path()).join("0000000000001-0.json"), "{}")?;
        for text in ["1", "2", "3"] {
            edit(dir.path(), dir.path(), text)?;
        }
        let all = list(dir.path(), 10);
        let after: Vec<_> = all.iter().map(|c| c.after.as_deref().unwrap()).collect();
        assert_eq!(after, ["3", "2", "1"]);
        assert_eq!(fs::read_dir(folder(dir.path()))?.count(), 3);
        Ok(())
    }
}

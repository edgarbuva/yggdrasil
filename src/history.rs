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
    (Action::Vault, "vault", "Creó la rama"),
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

/// Carpeta aparte para lo que hizo la persona desde la app y se puede deshacer de una vez
/// (fusionar dos hojas): no es un cambio de la IA y no sale en su historial.
pub fn own(data: &Path) -> PathBuf {
    data.join("propio")
}

/// Apunta varios cambios que se hacen juntos. O quedan todos apuntados o ninguno.
pub fn record(data: &Path, changes: Vec<Change>) -> io::Result<()> {
    let group = new_group();
    let mut done = Vec::new();
    for mut change in changes {
        change.group = Some(group.clone());
        match change.run(data, |_| Ok(())) {
            Ok((id, ())) => done.push(id),
            Err(e) => {
                for id in done {
                    fs::remove_file(folder(data).join(format!("{id}.json"))).ok();
                }
                return Err(e);
            }
        }
    }
    Ok(())
}

/// Los cambios del último grupo de esta bóveda que aún no se deshizo, del más nuevo al más
/// viejo.
pub fn last_group(data: &Path, vault: &Path) -> Vec<Change> {
    let mut all = list(data, usize::MAX);
    all.retain(|c| c.vault == vault && !c.undone && c.group.is_some());
    let group = all.first().and_then(|c| c.group.clone());
    all.retain(|c| c.group == group);
    all
}

/// Lo que hay que escribir para deshacer un grupo, sin escribir nada: cada nota editada con
/// su texto de ahora y el de vuelta, conservando lo escrito después. `now` lee la nota como
/// se ve. Falla entero si alguna no se puede.
pub fn plan(
    group: &[Change],
    now: impl Fn(&Path) -> io::Result<String>,
) -> io::Result<Vec<(PathBuf, Option<String>, String)>> {
    let mut out = Vec::new();
    for change in group {
        let path = place(&change.vault, &change.path)?;
        let before = change.before.clone().unwrap_or_default();
        match change.action {
            Action::Edit => {
                let text = now(&path).map_err(|_| {
                    io::Error::other(format!("«{}» ya no está en ese sitio.", change.path))
                })?;
                let after = change.after.clone().unwrap_or_default();
                let back = merge(&after, &before, &text).ok_or_else(|| {
                    io::Error::other(format!(
                        "«{}» se volvió a editar después en el mismo sitio. Corrígela a mano.",
                        change.path
                    ))
                })?;
                out.push((path, Some(text), back));
            }
            Action::Delete => {
                if fs::symlink_metadata(&path).is_ok() {
                    return Err(io::Error::other(format!(
                        "Ya hay otra hoja en «{}».",
                        change.path
                    )));
                }
                out.push((path, None, before));
            }
            _ => return Err(io::Error::other("Ese cambio no se puede deshacer.")),
        }
    }
    Ok(out)
}

/// Marca como deshechos los cambios de un grupo.
pub fn close(data: &Path, group: Vec<Change>) -> io::Result<()> {
    for mut change in group {
        change.undone = true;
        // Ya no hace falta para nada: no se guardan dos copias de cada nota.
        change.before = None;
        change.after = None;
        change.write(data)?;
    }
    Ok(())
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
                .map_err(|_| io::Error::other("La hoja ya no está en ese sitio."))?;
            if merge(&after, &before, &now).is_none() {
                return Err(io::Error::other(
                    "Lo que cambió la IA se volvió a editar después. Corrígelo a mano.",
                ));
            }
            outside::save(Some(&storage::registry_in(data)), &path, &after, &before)?;
            "La hoja volvió a como estaba, con lo que se escribió después."
        }
        Action::Create => {
            if outside::read(&path)
                .map_err(|_| io::Error::other("La hoja ya no está en ese sitio."))?
                != after
            {
                return Err(io::Error::other(
                    "La hoja se editó después de crearla. Bórrala a mano si ya no la quieres.",
                ));
            }
            recycle(&path)?;
            "La hoja está en la papelera."
        }
        Action::Move => {
            let from = place(&change.vault, change.to.as_deref().unwrap_or_default())?;
            explorer::check_directory(&change.vault, from.parent().unwrap())?;
            if !fs::symlink_metadata(&from)?.is_file() {
                return Err(io::Error::other("La hoja ya no está en ese sitio."));
            }
            storage::move_exclusive(&from, &path)?;
            crate::snapshots::moved(data, &from, &path);
            "Volvió a su sitio."
        }
        Action::Delete => {
            outside::restore(&change.vault, &path, &before)?;
            "La hoja volvió a la rama."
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

/// Cómo quedó cada línea al comparar dos textos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Same,
    Added,
    Removed,
    /// Líneas iguales que no se enseñan, para no llenar la vista de contexto.
    Skipped,
}

/// Las líneas de antes y de después, marcadas: lo que se quitó, lo que se añadió y, alrededor,
/// unas pocas iguales de contexto. Los textos enormes se comparan solo en su parte distinta y
/// esa parte se corta en `max` líneas por lado, para no gastar memoria ni tiempo.
pub fn line_diff(before: &str, after: &str, max: usize) -> Vec<(Mark, String)> {
    const CONTEXT: usize = 2;
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (a, b) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
    let (a, b) = (&a[..a.len().min(max)], &b[..b.len().min(max)]);
    // La subsecuencia común más larga de la parte distinta, de abajo arriba.
    let width = b.len() + 1;
    let mut table = vec![0u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            table[i * width + j] = if a[i] == b[j] {
                table[(i + 1) * width + j + 1] + 1
            } else {
                table[(i + 1) * width + j].max(table[i * width + j + 1])
            };
        }
    }
    let mut middle = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            middle.push((Mark::Same, a[i]));
            i += 1;
            j += 1;
        } else if i < a.len()
            && (j == b.len() || table[(i + 1) * width + j] >= table[i * width + j + 1])
        {
            // Lo que se quitó va antes que lo que lo sustituye.
            middle.push((Mark::Removed, a[i]));
            i += 1;
        } else {
            middle.push((Mark::Added, b[j]));
            j += 1;
        }
    }
    drop(table);
    let mut all: Vec<(Mark, &str)> = Vec::new();
    all.extend(old[..head].iter().map(|l| (Mark::Same, *l)));
    all.extend(middle);
    all.extend(old[old.len() - tail..].iter().map(|l| (Mark::Same, *l)));
    // Solo el contexto cerca de un cambio; el resto se resume en una línea.
    let near: Vec<bool> = (0..all.len())
        .map(|k| {
            let from = k.saturating_sub(CONTEXT);
            let to = (k + CONTEXT + 1).min(all.len());
            all[from..to].iter().any(|(m, _)| *m != Mark::Same)
        })
        .collect();
    let mut out: Vec<(Mark, String)> = Vec::new();
    for (k, (mark, line)) in all.into_iter().enumerate() {
        if mark == Mark::Same && !near[k] {
            match out.last_mut() {
                Some((Mark::Skipped, count)) => {
                    let n: usize = count.parse().unwrap_or(0) + 1;
                    *count = n.to_string();
                }
                _ => out.push((Mark::Skipped, "1".into())),
            }
        } else {
            out.push((mark, line.to_owned()));
        }
    }
    out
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
    fn a_group_is_planned_whole_and_keeps_later_writing() -> io::Result<()> {
        let (data, vault) = (tempfile::tempdir()?, tempfile::tempdir()?);
        let root = vault.path();
        let mut edit = Change::new(root, "a.md", Action::Edit, "Tú");
        edit.before = Some("Uno\n\nDos\n".into());
        edit.after = Some("Uno\n\nDos\n\nTres\n".into());
        let mut gone = Change::new(root, "b.md", Action::Delete, "Tú");
        gone.before = Some("Tres\n".into());
        record(data.path(), vec![edit, gone])?;
        let group = last_group(data.path(), root);
        assert_eq!(group.len(), 2);
        let now = |_: &Path| Ok("Cero\n\nUno\n\nDos\n\nTres\n".to_owned());
        let plan = super::plan(&group, now)?;
        assert_eq!(plan[0], (root.join("b.md"), None, "Tres\n".into()));
        assert_eq!(plan[1].2, "Cero\n\nUno\n\nDos\n");
        // Si la nota borrada ya existe otra vez, no se toca nada.
        fs::write(root.join("b.md"), "otra")?;
        assert!(super::plan(&group, now).is_err());
        close(data.path(), group)?;
        assert!(last_group(data.path(), root).is_empty());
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

    #[test]
    fn the_diff_marks_what_changed_with_a_little_context() {
        use super::{Mark, line_diff};
        let before = "uno\ndos\ntres\ncuatro\ncinco\nseis\nsiete\nocho\n";
        let after = "uno\ndos\ntres\ncuatro\nCINCO ñ\nseis\nsiete\nocho\nnueve\n";
        let diff = line_diff(before, after, 400);
        let marks: Vec<(Mark, &str)> = diff.iter().map(|(m, l)| (*m, l.as_str())).collect();
        assert_eq!(
            marks,
            [
                (Mark::Skipped, "2"),
                (Mark::Same, "tres"),
                (Mark::Same, "cuatro"),
                (Mark::Removed, "cinco"),
                (Mark::Added, "CINCO ñ"),
                (Mark::Same, "seis"),
                (Mark::Same, "siete"),
                (Mark::Same, "ocho"),
                (Mark::Added, "nueve"),
            ]
        );
        // Igual, vacío o todo nuevo.
        assert!(
            line_diff("a\nb", "a\nb", 400)
                .iter()
                .all(|(m, _)| *m == Mark::Skipped)
        );
        assert_eq!(line_diff("", "", 400), []);
        assert_eq!(
            line_diff("", "hola", 400),
            [(Mark::Added, "hola".to_owned())]
        );
        assert_eq!(
            line_diff("adiós", "", 400),
            [(Mark::Removed, "adiós".to_owned())]
        );
        // Un texto enorme se corta en `max` líneas distintas por lado.
        let big: String = (0..5000).map(|n| format!("{n}\n")).collect();
        let cut = line_diff("", &big, 100);
        assert_eq!(cut.len(), 100);
    }
}

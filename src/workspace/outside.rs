//! Convive con lo que otros programas cambian en la bóveda: recarga, reúne y, si dos ediciones
//! chocan, conserva las dos.
use super::*;
use crate::merge::merge;
use std::{io::Write, time::SystemTime};

const EVERY: Duration = Duration::from_secs(2);
pub(super) const GONE: &str = "La hoja ya no está en la rama. Se conserva lo que ves.";

type Stamp = (SystemTime, u64);

/// Lo último que se vio en el disco.
#[derive(Default)]
pub(super) struct Seen {
    notes: HashMap<PathBuf, Stamp>,
    dirs: HashMap<PathBuf, SystemTime>,
    missing: HashMap<PathBuf, u8>,
}

pub(crate) struct Saved {
    pub text: String,
    /// Copia de la otra versión, cuando no se pudieron reunir.
    pub copy: Option<PathBuf>,
}

pub(crate) fn read(path: &Path) -> io::Result<String> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::Error::other("Hoja no disponible."));
    }
    fs::read_to_string(path)
}

/// Espera a que el otro programa termine: a medio escribir, la nota parecería recortada.
fn settled(path: &Path, mut last: String) -> io::Result<String> {
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(250));
        let text = read(path)?;
        if text == last {
            return Ok(text);
        }
        last = text;
    }
    Err(io::Error::other("Otro programa está escribiendo la hoja."))
}

/// Deja la otra versión junto a la nota, sin pisar nada.
fn keep(path: &Path, text: &str, enabled: bool) -> io::Result<PathBuf> {
    let dir = path.parent().unwrap();
    let extension = if enabled { "md" } else { "md.bak" };
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(text.as_bytes())?;
    temp.as_file().sync_all()?;
    for n in 1.. {
        let number = if n == 1 {
            String::new()
        } else {
            format!(" {n}")
        };
        let copy = dir.join(format!("{stem} (otra versión{number}).{extension}"));
        match temp.persist_noclobber(&copy) {
            Ok(_) => return Ok(copy),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
                if read(&copy).is_ok_and(|old| old == text) {
                    return Ok(copy);
                }
                temp = e.file;
            }
            Err(e) => return Err(e.error),
        }
    }
    unreachable!()
}

/// Guarda `text`, escrito a partir de `base`, contando con que el archivo pudo cambiar.
pub(crate) fn save(
    registry: Option<&Path>,
    path: &Path,
    base: &str,
    text: &str,
) -> io::Result<Saved> {
    let mut copy = None;
    for _ in 0..5 {
        let mut disk = read(path)?;
        let mut target = text.to_owned();
        if disk != base && disk != text {
            disk = settled(path, disk)?;
            match merge(base, text, &disk) {
                Some(both) => target = both,
                None => {
                    let saved = match registry {
                        Some(file) => yggdrasil::memory::conflict_copy(file, path, |enabled| {
                            keep(path, &disk, enabled)
                        })?,
                        None => keep(path, &disk, false)?,
                    };
                    if saved.extension().is_some_and(|e| e == "md") {
                        confirmed(Change::Saved(saved.clone()));
                    }
                    copy = Some(saved);
                }
            }
        }
        if target == disk {
            return Ok(Saved { text: target, copy });
        }
        if let Some(data) = registry.and_then(Path::parent) {
            crate::snapshots::keep(data, path, &disk);
        }
        match editing::persist(path, &disk, &target) {
            Ok(()) => return Ok(Saved { text: target, copy }),
            // Cambió justo ahora: se vuelve a empezar con lo nuevo.
            Err(_) if read(path).is_ok_and(|now| now != disk) => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("Otro programa está escribiendo la hoja."))
}

/// Vuelve a crear una nota que desapareció de la bóveda.
pub(crate) fn restore(root: &Path, path: &Path, text: &str) -> io::Result<Saved> {
    let dir = path.parent().unwrap();
    explorer::ensure_directory(root, dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(text.as_bytes())?;
    temp.as_file().sync_all()?;
    let _mutation = yggdrasil::memory::note_mutation();
    temp.persist_noclobber(path).map_err(|e| e.error)?;
    confirmed(Change::Saved(path.to_owned()));
    Ok(Saved {
        text: text.into(),
        copy: None,
    })
}

enum State {
    Same(Stamp),
    Changed(Stamp, String),
    Gone,
}

enum Listing {
    Same,
    Changed(Vec<Entry>),
    Gone,
}

/// Lo que hay que mirar, y después lo que se encontró.
struct Survey {
    epoch: u64,
    notes: Vec<(PathBuf, SharedString, Option<Stamp>)>,
    dirs: Vec<(PathBuf, Vec<PathBuf>, Option<SystemTime>)>,
}

struct Found {
    epoch: u64,
    notes: Vec<(PathBuf, SharedString, State)>,
    dirs: Vec<(PathBuf, Vec<PathBuf>, Option<SystemTime>, Listing)>,
}

fn look(path: &Path, base: &str, seen: Option<Stamp>) -> io::Result<State> {
    let meta = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(State::Gone),
        other => other?,
    };
    let stamp = (meta.modified()?, meta.len());
    // Lo que solo está en la nube no se descarga por mirarlo.
    if seen == Some(stamp) || storage::remote(&meta) {
        return Ok(State::Same(stamp));
    }
    let text = read(path)?;
    if text == base {
        return Ok(State::Same(stamp));
    }
    Ok(State::Changed(stamp, settled(path, text)?))
}

fn names(entries: &[Entry]) -> Vec<PathBuf> {
    let mut names: Vec<_> = entries.iter().map(|entry| entry.path.clone()).collect();
    names.sort();
    names
}

/// Comparar los nombres es barato; los iconos solo se leen si la carpeta cambió de verdad.
fn relist(
    dir: &Path,
    known: &[PathBuf],
    seen: Option<SystemTime>,
) -> (Option<SystemTime>, Listing) {
    let time = match fs::symlink_metadata(dir) {
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return (None, Listing::Gone);
        }
        meta => meta.and_then(|meta| meta.modified()).ok(),
    };
    if time.is_some() && time == seen {
        return (time, Listing::Same);
    }
    match list(dir) {
        Ok(entries) if names(&entries) == known => (time, Listing::Same),
        Ok(_) => browse(dir).map_or((None, Listing::Same), |entries| {
            (time, Listing::Changed(entries))
        }),
        Err(_) => (None, Listing::Same),
    }
}

impl Survey {
    fn run(self) -> Found {
        Found {
            epoch: self.epoch,
            notes: self
                .notes
                .into_iter()
                .filter_map(|(path, base, seen)| {
                    let state = look(&path, &base, seen).ok()?;
                    Some((path, base, state))
                })
                .collect(),
            dirs: self
                .dirs
                .into_iter()
                .map(|(dir, known, seen)| {
                    let (time, listing) = relist(&dir, &known, seen);
                    (dir, known, time, listing)
                })
                .collect(),
        }
    }
}

impl Workspace {
    /// Mira la bóveda cada poco mientras la ventana exista. Preguntar, en lugar de esperar
    /// avisos del sistema, también sirve en unidades de red y carpetas de la nube.
    pub(super) fn follow(&self, window: &mut Window, cx: &mut Context<Self>) {
        // Al volver de otro programa pudo cambiar cualquier nota, también las que no se ven.
        cx.observe_window_activation(window, |view, window, cx| {
            if window.is_window_active() {
                view.survey_links(cx);
            } else {
                // Mientras se usa otro programa, la memoria que sobra vuelve al sistema.
                view.trim_soon(window, cx);
            }
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(EVERY).await;
                let Ok(survey) = this.update(cx, |view, _| view.survey()) else {
                    return;
                };
                let Some(survey) = survey else { continue };
                let found = cx
                    .background_executor()
                    .spawn(async move { survey.run() })
                    .await;
                if this
                    .update_in(cx, |view, w, cx| view.catch_up(found, w, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
    }

    fn survey(&self) -> Option<Survey> {
        if self.blocked() || self.explorer.drag.is_some() || !self.explorer.leaving.is_empty() {
            return None;
        }
        let seen = &self.explorer.seen;
        let mut notes: Vec<(PathBuf, SharedString, Option<Stamp>)> = Vec::new();
        for (path, base) in self.panes.tabs().filter_map(|tab| tab.note.as_ref()) {
            if !self.editing.saving.contains(path) && !notes.iter().any(|(p, ..)| p == path) {
                notes.push((path.clone(), base.clone(), seen.notes.get(path).copied()));
            }
        }
        let open = self
            .branches
            .iter()
            .filter_map(|(dir, branch)| match branch {
                Branch::Open(entries) => Some((dir, entries)),
                _ => None,
            });
        let dirs = std::iter::once((&self.vault.path, &self.entries))
            .chain(open)
            .map(|(dir, entries)| (dir.clone(), names(entries), seen.dirs.get(dir).copied()))
            .collect();
        Some(Survey {
            epoch: self.explorer.epoch,
            notes,
            dirs,
        })
    }

    fn catch_up(&mut self, found: Found, window: &mut Window, cx: &mut Context<Self>) {
        if self.blocked() || self.explorer.drag.is_some() || self.explorer.epoch != found.epoch {
            return;
        }
        for (dir, known, time, listing) in found.dirs {
            let Some(entries) = self.visible_entries(Some(&dir)) else {
                continue;
            };
            // Yggdrasil la cambió mientras tanto: se mirará en la próxima vuelta.
            if names(entries) != known {
                continue;
            }
            match listing {
                Listing::Same => {}
                Listing::Changed(new) => {
                    *entries = new;
                    self.forget_sql();
                    self.reload_tables(cx);
                    self.survey_links(cx);
                    cx.notify();
                }
                Listing::Gone if dir != self.vault.path => {
                    self.branches.remove(&dir);
                    self.motion.folds.remove(&dir);
                    self.forget_sql();
                    self.survey_links(cx);
                    cx.notify();
                }
                Listing::Gone => {}
            }
            match time {
                Some(time) => self.explorer.seen.dirs.insert(dir, time),
                None => self.explorer.seen.dirs.remove(&dir),
            };
        }
        for (path, base, state) in found.notes {
            let current = self
                .panes
                .tabs()
                .filter_map(|tab| tab.note.as_ref())
                .any(|(p, b)| *p == path && *b == base);
            if !current || self.editing.saving.contains(&path) {
                continue;
            }
            if matches!(state, State::Gone) {
                let times = self.explorer.seen.missing.entry(path.clone()).or_default();
                *times = times.saturating_add(1);
                // Muchos programas guardan borrando y creando: una sola ausencia no cuenta.
                if *times >= 2 && !self.editing.gone(&path) {
                    self.editing.timers.remove(&path);
                    self.editing.errors.insert(path, GONE.into());
                    cx.notify();
                }
                continue;
            }
            self.explorer.seen.missing.remove(&path);
            let returned = self.editing.gone(&path);
            if returned {
                self.editing.errors.remove(&path);
                cx.notify();
            }
            let (stamp, handled) = match state {
                State::Same(stamp) => (stamp, true),
                State::Changed(stamp, disk) => {
                    let draft = self.dirty(&path, cx);
                    let handled = self.adopt(&path, &base, disk.into(), cx);
                    if handled && draft {
                        self.announce("Se añadieron los cambios hechos fuera", cx);
                    }
                    // Sin reunir, el propio guardado conservará las dos versiones.
                    (stamp, handled)
                }
                State::Gone => unreachable!(),
            };
            if handled {
                self.explorer.seen.notes.insert(path.clone(), stamp);
            }
            if (returned || !self.editing.timers.contains_key(&path)) && self.dirty(&path, cx) {
                self.schedule(path, window, cx);
            }
        }
    }

    fn dirty(&self, path: &Path, cx: &App) -> bool {
        self.panes
            .tabs()
            .any(|tab| tab.path() == Some(path) && tab.dirty(cx))
    }

    /// Lleva a las pestañas lo que hay en el disco sin perder lo que se está escribiendo.
    /// `base` es el texto del que parten los dos. Si no se pueden reunir, se queda como
    /// referencia para que el siguiente guardado lo resuelva.
    pub(super) fn adopt(
        &mut self,
        path: &Path,
        base: &str,
        disk: SharedString,
        cx: &mut Context<Self>,
    ) -> bool {
        self.learn(path, &disk, cx);
        let Some(editor) = self
            .panes
            .tabs()
            .find(|tab| tab.path() == Some(path))
            .and_then(|tab| tab.editor.clone())
        else {
            return false;
        };
        let field = editor.read(cx);
        let mine = field.content.clone();
        let both = if disk.as_ref() == base {
            Some(mine.to_string())
        } else if field.engaged() {
            None
        } else {
            merge(base, &mine, &disk)
        };
        let reference = if both.is_some() {
            disk
        } else {
            base.to_owned().into()
        };
        for tab in self.panes.tabs_mut().filter(|t| t.path() == Some(path)) {
            tab.note = Some((path.to_owned(), reference.clone()));
        }
        let Some(both) = both.map(SharedString::from) else {
            return false;
        };
        if both != mine {
            for tab in self.panes.tabs().filter(|t| t.path() == Some(path)) {
                if let Some(editor) = &tab.editor {
                    editor.update(cx, |field, cx| field.absorb(both.clone(), cx));
                }
            }
            self.sync_icon(path, &both);
            cx.notify();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    // Con `*` entraría también la macro `test` de GPUI.
    use super::{
        Duration, Listing, PathBuf, State, fs, io, label, list, look, names, relist, restore, save,
    };

    const BASE: &str = "uno\n\ndos\n\ntres\n";

    fn note(text: &str) -> io::Result<(tempfile::TempDir, PathBuf)> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Nota.md");
        fs::write(&path, text)?;
        Ok((dir, path))
    }

    #[test]
    fn saving_joins_what_others_wrote() -> io::Result<()> {
        let (dir, path) = note("uno ajeno\n\ndos\n\ntres\n")?;
        let saved = save(None, &path, BASE, "uno\n\ndos\n\ntres mío\n")?;
        assert_eq!(saved.text, "uno ajeno\n\ndos\n\ntres mío\n");
        assert_eq!(fs::read_to_string(&path)?, saved.text);
        assert!(saved.copy.is_none());
        assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        Ok(())
    }

    #[test]
    fn a_clash_keeps_both_versions() -> io::Result<()> {
        let (dir, path) = note("uno\n\ndos ajeno\n\ntres\n")?;
        let data = tempfile::tempdir()?;
        let registry = data.path().join("vaults.json");
        let vault = super::Vault::new(dir.path().to_owned(), super::Scope::Global);
        super::storage::register(&registry, &vault)?;
        let mine = "uno\n\ndos mío\n\ntres\n";
        let saved = save(Some(&registry), &path, BASE, mine)?;
        assert_eq!(fs::read_to_string(&path)?, mine);
        let copy = saved.copy.unwrap();
        assert_eq!(label(&copy), "Nota (otra versión).md");
        assert_eq!(fs::read_to_string(&copy)?, "uno\n\ndos ajeno\n\ntres\n");
        // Otro choque no pisa la primera copia; el mismo no la repite.
        fs::write(&path, "uno\n\ndos tercero\n\ntres\n")?;
        let other = save(Some(&registry), &path, BASE, mine)?.copy.unwrap();
        assert_eq!(label(&other), "Nota (otra versión 2).md");
        fs::write(&path, "uno\n\ndos ajeno\n\ntres\n")?;
        assert_eq!(save(Some(&registry), &path, BASE, mine)?.copy, Some(copy));
        assert_eq!(fs::read_dir(dir.path())?.count(), 3);
        let (engine, _) = yggdrasil::memory::Engine::start(registry.clone())?;
        engine
            .exclude(vault.id, "Nota.md".into(), true)
            .wait()
            .unwrap();
        fs::write(&path, "uno\n\ndos confidencial\n\ntres\n")?;
        let backup = save(Some(&registry), &path, BASE, mine)?.copy.unwrap();
        assert_eq!(backup.extension().unwrap(), "bak");
        assert!(fs::read_to_string(backup)?.contains("confidencial"));
        engine.refresh(vault.id).wait().unwrap();
        assert!(
            engine
                .activate(vault.id)
                .search("confidencial".into(), 10)
                .wait()
                .unwrap()
                .hits
                .is_empty()
        );
        Ok(())
    }

    #[test]
    fn a_missing_note_returns_only_on_request() -> io::Result<()> {
        let (dir, path) = note(BASE)?;
        fs::remove_file(&path)?;
        assert!(save(None, &path, BASE, "mío").is_err());
        assert!(matches!(look(&path, BASE, None)?, State::Gone));
        assert!(!path.exists());
        restore(dir.path(), &path, "mío")?;
        assert_eq!(fs::read_to_string(&path)?, "mío");
        // Si volvió por su cuenta, no se pisa.
        assert!(restore(dir.path(), &path, "otro").is_err());
        assert_eq!(fs::read_to_string(&path)?, "mío");
        Ok(())
    }

    #[test]
    fn waits_for_a_half_written_note() -> io::Result<()> {
        let (_dir, path) = note("uno")?;
        let target = path.clone();
        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            fs::write(target, "uno ajeno\n\ndos\n\ntres\n")
        });
        let saved = save(None, &path, BASE, "uno\n\ndos\n\ntres mío\n")?;
        writer.join().unwrap()?;
        assert_eq!(saved.text, "uno ajeno\n\ndos\n\ntres mío\n");
        Ok(())
    }

    #[test]
    fn notices_changes_in_a_folder() -> io::Result<()> {
        let (dir, path) = note(BASE)?;
        let known = names(&list(dir.path())?);
        assert!(matches!(relist(dir.path(), &known, None).1, Listing::Same));
        fs::write(dir.path().join("Otra.md"), "")?;
        let (_, listing) = relist(dir.path(), &known, None);
        assert!(matches!(listing, Listing::Changed(new) if new.len() == 2));
        assert!(matches!(
            relist(&path.join("no"), &[], None).1,
            Listing::Gone
        ));
        Ok(())
    }
}

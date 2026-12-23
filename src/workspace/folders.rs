//! Lo que se hace con una carpeta entera (borrarla, renombrarla, moverla) y lo que se quita de
//! la pantalla en cuanto se pide borrar algo, sin esperar a la papelera del sistema.
use super::*;

/// La ruta nueva de algo que estaba en `old` o dentro, ahora que está en `new`.
pub(super) fn repath(path: &Path, old: &Path, new: &Path) -> Option<PathBuf> {
    let rest = path.strip_prefix(old).ok()?;
    // `join("")` añadiría una barra al final.
    Some(if rest.as_os_str().is_empty() {
        new.to_owned()
    } else {
        new.join(rest)
    })
}

/// Una carpeta abierta por otro programa no se deja mover ni borrar, y Windows solo dice
/// «acceso denegado».
fn explain(e: io::Error) -> io::Error {
    match e.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ResourceBusy => io::Error::new(
            e.kind(),
            "Otro programa está usando algo de la carpeta. Ciérralo y vuelve a probar.",
        ),
        io::ErrorKind::AlreadyExists => {
            io::Error::new(e.kind(), "Ya existe una carpeta con ese nombre ahí.")
        }
        _ => e,
    }
}

/// Mueve la carpeta, o la envía a la papelera si no hay `new`.
pub(super) fn change_on_disk(
    root: &Path,
    old: &Path,
    new: Option<&Path>,
    discard: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    if old == root {
        return Err(io::Error::other("Esa carpeta es la rama entera."));
    }
    explorer::check_directory(root, old)?;
    let Some(new) = new else {
        discard(old).map_err(explain)?;
        return match old.try_exists()? {
            true => Err(io::Error::other("La carpeta sigue en su sitio.")),
            false => Ok(()),
        };
    };
    if new != old && new.starts_with(old) {
        return Err(io::Error::other(
            "Una carpeta no se puede mover dentro de sí misma.",
        ));
    }
    let parent = new
        .parent()
        .ok_or_else(|| io::Error::other("Destino inválido."))?;
    explorer::check_directory(root, parent)?;
    storage::move_exclusive(old, new).map_err(explain)?;
    if let Ok(data) = storage::data() {
        crate::snapshots::moved(&data, old, new);
    }
    Ok(())
}

impl Workspace {
    /// Si se está borrando y ya no se enseña.
    pub(super) fn leaving(&self, path: &Path) -> bool {
        self.explorer.leaving.iter().any(|p| path.starts_with(p))
    }

    /// Quita `path` de la pantalla ya. Si al final no se puede borrar, `unhide` lo devuelve.
    pub(super) fn hide(&mut self, path: &Path) {
        self.explorer.leaving.push(path.to_owned());
        self.editing.timers.retain(|p, _| !p.starts_with(path));
        self.editing.errors.retain(|p, _| !p.starts_with(path));
        self.apply_change(path, None);
    }

    /// Lo que se iba a borrar sigue ahí: vuelve a la lista.
    pub(super) fn unhide(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.explorer.leaving.retain(|p| p != path);
        let Some(dir) = path.parent().map(Path::to_owned) else {
            return;
        };
        let epoch = self.explorer.branch_id;
        let job = cx.background_executor().spawn(async move {
            let entries = browse(&dir);
            (dir, entries)
        });
        cx.spawn(async move |this, cx| {
            let (dir, entries) = job.await;
            this.update(cx, |v, cx| {
                if epoch != v.explorer.branch_id {
                    return;
                }
                let gone = std::mem::take(&mut v.explorer.leaving);
                if let (Ok(mut new), Some(old)) = (entries, v.visible_entries(Some(&dir))) {
                    new.retain(|e| !gone.contains(&e.path));
                    *old = new;
                }
                v.explorer.leaving = gone;
                v.survey_links(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Cuántas hojas hay en una carpeta, si ya se leyó la rama.
    pub(super) fn notes_in(&self, folder: &Path) -> Option<usize> {
        let id = folder_id(&self.vault.path, folder)?;
        Some(self.links.graph()?.count_in(&id))
    }

    /// Mueve o borra una carpeta. Llega aquí con todo lo de dentro ya guardado.
    pub(super) fn change_folder(
        &mut self,
        path: PathBuf,
        new: Option<PathBuf>,
        consent: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Un canvas abierto tiene su propio servidor escribiendo en el archivo.
        let boards: Vec<PathBuf> = self
            .panes
            .tabs()
            .filter_map(|t| t.board.as_ref().map(|b| b.path.clone()))
            .filter(|p| p.starts_with(&path))
            .collect();
        for board in boards {
            self.panes.close_path(&board);
        }
        if new.is_none() {
            self.hide(&path);
        } else {
            self.explorer.busy = true;
        }
        let root = self.vault.path.clone();
        let vault = self.vault.id;
        let registry = self.registry_file();
        let relink = self.relink();
        let job = cx.background_executor().spawn(async move {
            let mut relinked = None;
            let result = registry().and_then(|file| {
                let moved = yggdrasil::memory::guarded_folder(
                    &file,
                    &path,
                    new.as_deref(),
                    consent,
                    || change_on_disk(&root, &path, new.as_deref(), crate::trash::discard),
                )?;
                if moved.is_some() {
                    confirmed(Change::Opened(vault));
                    if let Some(new) = &new {
                        relinked = relink.run_folder(Some(&file), &path, new);
                    }
                }
                let vaults = storage::load(&file).unwrap_or_default();
                Ok((moved, vaults.into_iter().find(|v| v.id == vault)))
            });
            (root, path, new, result, relinked)
        });
        cx.spawn_in(w, async move |this, cx| {
            let (root, path, new, result, relinked) = job.await;
            this.update_in(cx, |v, w, cx| {
                v.explorer.busy = false;
                if v.vault.path != root {
                    // Se cambió de rama mientras tanto: allí ya no hay nada que poner al día.
                    if let Err(e) = result {
                        v.explorer.error = Some(format!("{}: {e}", label(&path)));
                    }
                    return cx.notify();
                }
                let done = matches!(result, Ok((Some(()), _)));
                match (result, new) {
                    (Ok((None, _)), Some(new)) => {
                        v.explorer.privacy.dialog = Some(privacy::Dialog::Move(path, new));
                    }
                    (Ok((_, vault)), new) => {
                        // Las exclusiones de memoria viajaron con la carpeta.
                        if let Some(vault) = vault.filter(|x| x.path == root) {
                            v.vault = vault;
                        }
                        if let Some(new) = new {
                            v.apply_change(&path, Some(&new));
                            v.announce(format!("«{}» movida", label(&new)), cx);
                            if let Some(relinked) = relinked {
                                v.relinked(relinked, w, cx);
                            }
                            v.survey_notes(cx);
                        } else {
                            v.explorer.leaving.retain(|p| *p != path);
                            v.forget_folder(&path, cx);
                            v.read_trash(cx);
                            v.announce(format!("«{}» en la papelera", label(&path)), cx);
                        }
                    }
                    (Err(e), new) => {
                        let verb = if new.is_some() {
                            "mover"
                        } else {
                            v.unhide(&path, cx);
                            "enviar a la papelera"
                        };
                        v.explorer.error =
                            Some(format!("No se pudo {verb} «{}». {e}", label(&path)));
                    }
                }
                match v.explorer.queue.pop_front() {
                    Some((next, dest)) if done => {
                        v.navigate(Navigation::Change(next, Some(dest), false), w, cx)
                    }
                    _ => v.explorer.queue.clear(),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Saca algo de su carpeta y lo deja en la de arriba.
    pub(super) fn move_up(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        let dest = path
            .parent()
            .filter(|dir| *dir != self.vault.path)
            .and_then(Path::parent)
            .zip(path.file_name())
            .map(|(dir, name)| dir.join(name));
        if let Some(dest) = dest {
            self.explorer.error = None;
            self.navigate(Navigation::Change(path, Some(dest), false), w, cx);
        }
    }
}

/// Una carpeta como la nombran los enlaces: desde la raíz y con «/».
pub(super) fn folder_id(root: &Path, folder: &Path) -> Option<crate::links::Id> {
    let parts: Option<Vec<_>> = folder
        .strip_prefix(root)
        .ok()?
        .iter()
        .map(|part| part.to_str())
        .collect();
    Some(parts?.join("/").into()).filter(|id: &crate::links::Id| !id.is_empty())
}

#[cfg(test)]
mod tests {
    use super::{Path, PathBuf, change_on_disk, fs, io, repath};

    #[test]
    fn folders_move_out_of_others_and_go_to_the_trash() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let (outer, inner) = (root.join("Fuera"), root.join("Fuera/Dentro"));
        fs::create_dir_all(inner.join("Más"))?;
        fs::write(inner.join("Más/A.md"), "texto")?;
        let never = |_: &Path| -> io::Result<()> { unreachable!() };
        // Ni dentro de sí misma, ni la rama entera, ni fuera de ella.
        assert!(change_on_disk(root, &outer, Some(&inner.join("Fuera")), never).is_err());
        assert!(change_on_disk(root, root, None, never).is_err());
        assert!(change_on_disk(&outer, &inner, Some(&root.join("Dentro")), never).is_err());
        change_on_disk(root, &inner, Some(&root.join("Dentro")), never)?;
        assert_eq!(fs::read_to_string(root.join("Dentro/Más/A.md"))?, "texto");
        // No pisa otra con el mismo nombre.
        fs::create_dir(&inner)?;
        assert!(change_on_disk(root, &inner, Some(&root.join("Dentro")), never).is_err());
        // Si la papelera falla o no la quita, se dice.
        let dir = root.join("Dentro");
        assert!(change_on_disk(root, &dir, None, |_| Err(io::Error::other("no"))).is_err());
        assert!(change_on_disk(root, &dir, None, |_| Ok(())).is_err());
        change_on_disk(root, &dir, None, |p| fs::remove_dir_all(p))?;
        assert!(!dir.exists());
        Ok(())
    }

    #[test]
    fn paths_follow_their_folder() {
        let (old, new) = (Path::new("a/b"), Path::new("c"));
        assert_eq!(
            repath(Path::new("a/b/x.md"), old, new),
            Some("c/x.md".into())
        );
        assert_eq!(repath(old, old, new), Some(PathBuf::from("c")));
        assert_eq!(repath(Path::new("a/bc/x.md"), old, new), None);
    }
}

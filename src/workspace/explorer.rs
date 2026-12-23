use super::*;

#[derive(Default)]
pub(super) struct Explorer {
    pub privacy: privacy::Privacy,
    pub maintenance: Option<maintenance::Panel>,
    /// Confirmación breve que se retira sola.
    notice: Option<(u64, SharedString)>,
    pub context: Option<NoteMenu>,
    pub(super) vaults: Option<Vec<Vault>>,
    manager: Option<WindowHandle<Home>>,
    pub form: Option<Form>,
    pub busy: bool,
    pub error: Option<String>,
    pub epoch: u64,
    pub drag: Option<WeakEntity<note_drag::Preview>>,
    /// Movimientos que quedan de un arrastre de varias notas.
    pub queue: std::collections::VecDeque<(PathBuf, PathBuf)>,
    pub branch_id: u64,
    pub seen: outside::Seen,
    pub selection: selection::Selection,
    pub batch: Option<selection::Dialog>,
    /// Lo que se señala en el listado durante unos segundos.
    pub flash: Option<shelf::Flash>,
    /// Lo que se está borrando: ya no se enseña, aunque el sistema siga en ello.
    pub leaving: Vec<PathBuf>,
    /// La importación en marcha, para contarla y poder pararla.
    pub importing: Option<std::sync::Arc<crate::import::Progress>>,
}

impl Explorer {
    pub fn dismiss(&mut self) {
        self.context = None;
        self.vaults = None;
    }
}

pub(super) struct NoteMenu {
    pub path: PathBuf,
    pos: Point<Pixels>,
    folder: bool,
    /// Las notas elegidas, si el menú es para varias.
    many: Vec<PathBuf>,
}
pub(super) struct Form {
    path: PathBuf,
    folder: bool,
    name: Option<Entity<input::TextInput>>,
    error: Option<String>,
}
#[derive(Clone, Copy)]
enum Action {
    Tab,
    NewNote,
    FromTemplate,
    NewCanvas,
    NewBase,
    NewFolder,
    Relative,
    Absolute,
    Reveal,
    Rename,
    Template,
    Delete,
    MoveVault,
    /// A la carpeta que contiene a la suya.
    Up,
    Export(crate::export::Format),
}

pub(super) fn regular(path: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::Error::other("La hoja ya no está disponible."));
    }
    Ok(())
}

// Revalidate the tree path on disk, including parents that may have been
// replaced by links since the tree was expanded.
pub(crate) fn check_directory(root: &Path, dir: &Path) -> io::Result<()> {
    for ancestor in dir.ancestors() {
        if !ancestor.starts_with(root) || !fs::symlink_metadata(ancestor)?.is_dir() {
            return Err(io::Error::other(
                "La carpeta ya no está disponible en la rama.",
            ));
        }
        if ancestor == root {
            return Ok(());
        }
    }
    Err(io::Error::other("Destino fuera de la rama."))
}

/// Crea las carpetas que falten hasta `dir`, comprobando cada tramo: ninguno puede ser un enlace.
pub(crate) fn ensure_directory(root: &Path, dir: &Path) -> io::Result<()> {
    let rest = dir.strip_prefix(root).map_err(io::Error::other)?;
    let mut at = root.to_owned();
    check_directory(root, &at)?;
    for part in rest.components() {
        if !matches!(part, std::path::Component::Normal(_)) {
            return Err(io::Error::other("Destino fuera de la rama."));
        }
        at.push(part);
        match fs::create_dir(&at) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => check_directory(root, &at)?,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// El nombre nuevo de una hoja o de una Base, que conserva su extensión.
fn new_name(path: &Path, name: &str) -> io::Result<String> {
    if path.extension().is_some_and(|x| x == "base") {
        controls::file_name(name, "base")
    } else {
        controls::note_name(name)
    }
}

fn relocate_on_disk(
    root: &Path,
    src: &Path,
    dest: &Path,
    base: Option<&str>,
) -> io::Result<Vec<Entry>> {
    let dir = dest
        .parent()
        .ok_or_else(|| io::Error::other("Destino inválido."))?;
    check_directory(root, dir)?;
    check_directory(
        root,
        src.parent()
            .ok_or_else(|| io::Error::other("Origen inválido."))?,
    )?;
    // Read first so a directory that cannot be displayed never receives the note.
    let entries = browse(dir)?;
    change_on_disk(src, Some(dest), base, storage::recycle).map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            io::Error::new(
                e.kind(),
                format!("Ya existe una hoja con ese nombre en «{}».", label(dir)),
            )
        } else {
            e
        }
    })?;
    Ok(entries)
}

pub(super) fn insert_entry(entries: &mut Vec<Entry>, path: &Path, folder: bool) {
    entries.retain(|e| e.path != path);
    let place = super::rank(path, folder);
    let index = entries.partition_point(|e| super::rank(&e.path, e.folder) < place);
    entries.insert(
        index,
        Entry {
            path: path.to_owned(),
            folder,
            icon: None,
        },
    );
}

/// Cuenta que una nota cambió de sitio: el índice la sigue y sus copias van con ella.
pub(super) fn renamed(from: &Path, to: &Path) {
    if let Ok(data) = storage::data() {
        crate::snapshots::moved(&data, from, to);
    }
    confirmed(Change::Moved(from.to_owned(), to.to_owned()));
}

// Recheck the file after the final save, before mutating a possibly stale tree entry.
pub(super) fn change_on_disk(
    path: &Path,
    new: Option<&Path>,
    base: Option<&str>,
    recycle: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    match regular(path) {
        // Ya no estaba: es justo lo que se quería.
        Err(e) if new.is_none() && e.kind() == io::ErrorKind::NotFound => {
            confirmed(Change::Removed(path.to_owned()));
            return Ok(());
        }
        other => other?,
    }
    if let Some(base) = base {
        editing::verify(path, base)?;
    }
    if let Some(dest) = new {
        return storage::move_exclusive(path, dest).inspect(|_| renamed(path, dest));
    }
    recycle(path)?;
    if path.try_exists()? {
        return Err(io::Error::other("La hoja sigue en su carpeta."));
    }
    confirmed(Change::Removed(path.to_owned()));
    Ok(())
}

fn copy_path(root: &Path, path: &Path, relative: bool) -> io::Result<String> {
    regular(path)?;
    let local = path.strip_prefix(root).map_err(io::Error::other)?;
    let target = if relative { local } else { path };
    target
        .to_str()
        .map(String::from)
        .ok_or_else(|| io::Error::other("Ruta no representable como texto."))
}

impl Workspace {
    pub(super) fn show_context(
        &mut self,
        path: PathBuf,
        folder: bool,
        pos: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;
        self.explorer.vaults = None;
        self.explorer.error = None;
        let selection = &self.explorer.selection.notes;
        if !folder && selection.len() > 1 && selection.contains(&path) {
            let many = selection.clone();
            self.show_many(path, many, pos, w, cx);
            return;
        }
        self.clear_selection(cx);
        if folder || !is_canvas(&path) {
            self.inspect_source(path.clone(), cx);
        }
        self.explorer.context = Some(NoteMenu {
            path,
            pos,
            folder,
            many: vec![],
        });
        w.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn show_many(
        &mut self,
        path: PathBuf,
        many: Vec<PathBuf>,
        pos: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;
        self.explorer.vaults = None;
        self.explorer.error = None;
        self.explorer.context = Some(NoteMenu {
            path,
            pos,
            folder: false,
            many,
        });
        w.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn explorer_key(
        &mut self,
        key: &Keystroke,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.explorer.maintenance.is_some() {
            if key.key == "escape" {
                self.close_maintenance(w, cx);
            }
            return !matches!(key.key.as_str(), "tab" | "enter" | "space");
        }
        if self.explorer.privacy.dialog.is_some() {
            if key.key == "escape" {
                self.explorer.privacy.dialog = None;
                cx.notify();
            }
            return !matches!(key.key.as_str(), "tab" | "enter" | "space");
        }
        if self.batch_key(key, w, cx) {
            return true;
        }
        if self.explorer.batch.is_some() {
            return false;
        }
        if self.explorer.busy {
            return true;
        }
        if key.key == "escape"
            && (self.explorer.context.is_some()
                || self.explorer.vaults.is_some()
                || self.explorer.form.is_some())
        {
            self.explorer.context = None;
            self.explorer.vaults = None;
            self.explorer.form = None;
            w.focus(&self.focus, cx);
            cx.notify();
            return true;
        }
        if key.key == "escape" && !self.explorer.selection.notes.is_empty() {
            self.clear_selection(cx);
            return true;
        }
        if key.key == "enter"
            && let Some(form) = &self.explorer.form
        {
            // Con un botón enfocado, Intro pulsa ese botón.
            let confirm = match &form.name {
                Some(field) => field.read(cx).focus_handle(cx).is_focused(w),
                None => self.focus.is_focused(w),
            };
            if confirm {
                self.confirm_change(w, cx);
            }
            return confirm;
        }
        false
    }

    fn act(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.explorer.context.take() else {
            return;
        };
        cx.notify();
        if !m.many.is_empty() {
            match action {
                Action::Export(format) => self.export_many(m.many, format, w, cx),
                Action::Delete => self.ask_trash(m.many, w, cx),
                Action::MoveVault => self.ask_move(m.many, w, cx),
                _ => {}
            }
            return;
        }
        let (path, folder) = (m.path, m.folder);
        if matches!(action, Action::MoveVault) {
            self.ask_move(vec![path], w, cx);
            return;
        }
        if let Action::Export(format) = action {
            self.export(path, format, cx);
            return;
        }
        if matches!(action, Action::Template) {
            self.save_as_template(path, w, cx);
            return;
        }
        if matches!(action, Action::Tab) {
            self.panes.add(self.panes.active);
            self.select(path, w, cx);
            return;
        }
        if matches!(action, Action::FromTemplate) {
            self.choose_template(path, w, cx);
            return;
        }
        if matches!(action, Action::NewCanvas) {
            self.new_canvas(path, w, cx);
            return;
        }
        if matches!(action, Action::NewBase) {
            self.new_base(path, w, cx);
            return;
        }
        if matches!(action, Action::NewNote | Action::NewFolder) {
            let folder = matches!(action, Action::NewFolder);
            self.start_create(self.panes.active, path, folder, w, cx);
            return;
        }
        if matches!(action, Action::Up) {
            self.move_up(path, w, cx);
            return;
        }
        if matches!(action, Action::Rename | Action::Delete) {
            let name = matches!(action, Action::Rename).then(|| {
                let name = if folder {
                    label(&path)
                } else {
                    note_drag::name(&path)
                };
                let field = cx.new(|cx| input::with_name(cx, name));
                w.focus(&field.read(cx).focus_handle(cx), cx);
                field
            });
            self.explorer.form = Some(Form {
                path,
                folder,
                name,
                error: None,
            });
            return;
        }
        let root = self.vault.path.clone();
        let epoch = self.explorer.epoch;
        let job = cx.background_executor().spawn(async move {
            let result = match action {
                Action::Relative | Action::Absolute => {
                    copy_path(&root, &path, matches!(action, Action::Relative))
                }
                Action::Reveal if folder => storage::explore(&path).map(|_| String::new()),
                Action::Reveal => regular(&path)
                    .and_then(|_| storage::reveal_note(&path))
                    .map(|_| String::new()),
                _ => unreachable!(),
            };
            (path, result)
        });
        cx.spawn_in(w, async move |this, cx| {
            let (path, result) = job.await;
            this.update_in(cx, |v, _, cx| {
                if epoch != v.explorer.epoch {
                    return;
                }
                match result {
                    Err(e) => {
                        let verb = match action {
                            Action::Reveal => "mostrar en carpeta",
                            _ => "copiar la ruta de",
                        };
                        v.explorer.error =
                            Some(format!("No se pudo {verb} {}. {e}", path.display()));
                    }
                    Ok(text) => match action {
                        Action::Relative | Action::Absolute => {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                            if cx.read_from_clipboard().and_then(|i| i.text()).as_deref()
                                != Some(&text)
                            {
                                v.explorer.error =
                                    Some("No se pudo copiar la ruta al portapapeles.".into());
                            } else {
                                v.announce("Ruta copiada", cx);
                            }
                        }
                        _ => {}
                    },
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// F2 en el árbol: renombrar la nota o la carpeta elegida.
    pub(super) fn rename_entry(
        &mut self,
        path: PathBuf,
        folder: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.act_on(path, folder, Action::Rename, w, cx);
    }

    /// Supr en el árbol: preguntar si enviar a la papelera lo elegido.
    pub(super) fn trash_entry(
        &mut self,
        path: PathBuf,
        folder: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.act_on(path, folder, Action::Delete, w, cx);
    }

    fn act_on(
        &mut self,
        path: PathBuf,
        folder: bool,
        action: Action,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.explorer.context = Some(NoteMenu {
            path,
            folder,
            pos: Default::default(),
            many: vec![],
        });
        self.act(action, w, cx);
    }

    pub(super) fn open_in_tab(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        self.explorer.context = Some(NoteMenu {
            path,
            folder: false,
            pos: Default::default(),
            many: vec![],
        });
        self.act(Action::Tab, w, cx);
    }

    pub(super) fn announce(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let notice = self.explorer.notice.as_ref();
        let id = notice.map_or(0, |(id, _)| id + 1);
        self.explorer.notice = Some((id, text.into()));
        let timer = cx
            .background_executor()
            .timer(std::time::Duration::from_millis(2200));
        cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |v, cx| {
                if v.explorer.notice.as_ref().is_some_and(|n| n.0 == id) {
                    v.explorer.notice = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn confirm_change(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.explorer.form.as_mut() else {
            return;
        };
        let new = if let Some(field) = &form.name {
            let content = &field.read(cx).content;
            match if form.folder {
                let name = content.trim();
                if storage::valid(name) {
                    Ok(name.to_owned())
                } else {
                    Err(io::Error::other(
                        "Escribe un nombre de carpeta válido, sin incluir una ruta.",
                    ))
                }
            } else if is_canvas(&form.path) {
                // Un .canvas sigue siendo .canvas al renombrarlo.
                let ext = form.path.extension().unwrap_or_default().to_string_lossy();
                canvases::filename(content, &ext)
            } else {
                new_name(&form.path, content)
            } {
                Ok(name) => Some(form.path.with_file_name(name)),
                Err(e) => {
                    form.error = Some(e.to_string());
                    cx.notify();
                    return;
                }
            }
        } else {
            None
        };
        let old = self.explorer.form.take().unwrap().path;
        w.focus(&self.focus, cx);
        if new.as_ref() != Some(&old) {
            self.navigate(Navigation::Change(old, new, false), w, cx);
        }
        cx.notify();
    }

    pub(super) fn change_note(
        &mut self,
        path: PathBuf,
        new: Option<PathBuf>,
        consent: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if path.is_dir() {
            self.change_folder(path, new, consent, w, cx);
            return;
        }
        if new
            .as_ref()
            .is_some_and(|p| self.panes.tabs().any(|t| t.path() == Some(p)))
        {
            self.explorer.error = Some("Ya hay una hoja abierta con ese nombre.".into());
            return;
        }
        if is_canvas(&path) {
            if new
                .as_ref()
                .is_some_and(|dest| fs::symlink_metadata(dest).is_ok())
            {
                self.explorer.error = Some("Ese nombre ya existe. Elige otro.".into());
                cx.notify();
                return;
            }
            if self
                .panes
                .tabs()
                .any(|t| t.board.as_ref().is_some_and(|b| b.path == path))
            {
                self.panes.close_path(&path);
                self.announce("Sesión de canvas cerrada para modificar el archivo", cx);
            }
        }
        let base = self
            .panes
            .tabs()
            .find(|t| t.path() == Some(&path))
            .and_then(|t| t.note.as_ref().map(|n| n.1.clone()));
        let deleting = new.is_none();
        if deleting {
            self.hide(&path);
        } else {
            self.explorer.busy = true;
        }
        let root = self.vault.path.clone();
        let moving = new.as_ref().is_some_and(|n| n.parent() != path.parent());
        let focus = if moving {
            let previous = w.focused(cx);
            w.focus(&self.focus, cx);
            previous
        } else {
            None
        };
        let registry = self.registry_file();
        let relink = self.relink();
        let job = cx.background_executor().spawn(async move {
            let mut relinked = None;
            let result = if is_canvas(&path) {
                canvases::change(&root, &path, new.as_deref()).map(Some)
            } else if let Some(dest) = &new {
                registry().and_then(|file| {
                    let moved =
                        yggdrasil::memory::guarded_move(&file, &path, dest, consent, || {
                            if moving {
                                relocate_on_disk(&root, &path, dest, base.as_deref()).map(Some)
                            } else {
                                change_on_disk(&path, Some(dest), base.as_deref(), storage::recycle)
                                    .map(|_| None)
                            }
                        })?;
                    if moved.is_some() {
                        relinked = relink.run(Some(&file), &path, dest);
                    }
                    Ok(moved)
                })
            } else {
                let _mutation = yggdrasil::memory::note_mutation();
                change_on_disk(&path, None, base.as_deref(), crate::trash::discard)
                    .map(|_| Some(None))
            };
            (path, new, result, relinked)
        });
        cx.spawn_in(w, async move |this, cx| {
            let (path, new, result, relinked) = job.await;
            this.update_in(cx, |v, w, cx| {
                if let Some(handle) = focus
                    && v.focus.is_focused(w)
                {
                    w.focus(&handle, cx);
                }
                if deleting {
                    v.explorer.leaving.retain(|p| *p != path);
                } else {
                    v.explorer.busy = false;
                }
                let moved = matches!(result, Ok(Some(_)));
                match result {
                    Ok(None) => {
                        if let Some(dest) = new {
                            v.explorer.privacy.dialog = Some(privacy::Dialog::Move(path, dest));
                        }
                    }
                    Ok(Some(listing)) => {
                        if let Some(entries) = listing
                            && let Some(dir) = new.as_deref().and_then(Path::parent)
                        {
                            if dir == v.vault.path {
                                v.entries = entries;
                            } else {
                                v.branches.insert(dir.to_owned(), Branch::Open(entries));
                            }
                        }
                        if deleting {
                            // Sale ya en la Papelera, sin esperar a que se relea la rama.
                            v.read_trash(cx);
                            v.announce(format!("«{}» en la papelera", note_drag::name(&path)), cx);
                        } else {
                            v.apply_change(&path, new.as_deref());
                        }
                        if new.is_none() && !is_canvas(&path) {
                            v.forget(&path, cx);
                        } else if let Some(done) = relinked {
                            v.relinked(done, w, cx);
                        }
                    }
                    Err(e) => {
                        if deleting {
                            v.unhide(&path, cx);
                        }
                        v.explorer.error = Some(format!(
                            "No se pudo {} {}. {e}",
                            if moving {
                                "mover"
                            } else if new.is_some() {
                                "renombrar"
                            } else {
                                "enviar a la papelera"
                            },
                            label(&path)
                        ))
                    }
                }
                // Un arrastre de varias notas sigue con la siguiente; si una falla, se detiene.
                match v.explorer.queue.pop_front() {
                    Some((next, dest)) if moved => {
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

    /// Pone al día la ventana cuando una hoja o una carpeta cambió de sitio o se borró.
    pub(super) fn apply_change(&mut self, old: &Path, new: Option<&Path>) {
        self.explorer.epoch += 1;
        let moved = |p: &mut PathBuf| {
            if let Some(path) = new.and_then(|new| folders::repath(p, old, new)) {
                *p = path;
            }
        };
        let selection = &mut self.explorer.selection.notes;
        match new {
            Some(_) => selection.iter_mut().for_each(moved),
            None => selection.retain(|p| !p.starts_with(old)),
        }
        if let Some(cursor) = &mut self.keys.cursor {
            moved(cursor);
        }
        if new.is_some() {
            for tab in self.panes.tabs_mut() {
                if let Some((path, _)) = &mut tab.note {
                    moved(path);
                }
            }
        } else {
            self.panes.close_path(old);
        }
        // Las carpetas abiertas de dentro siguen abiertas en su sitio nuevo.
        let inside: Vec<PathBuf> = (self.branches.keys())
            .filter(|dir| dir.starts_with(old))
            .cloned()
            .collect();
        for dir in inside {
            let branch = self.branches.remove(&dir);
            self.motion.folds.remove(&dir);
            if let (Some(to), Some(Branch::Open(mut entries))) =
                (new.and_then(|new| folders::repath(&dir, old, new)), branch)
            {
                entries.iter_mut().for_each(|e| moved(&mut e.path));
                self.branches.insert(to, Branch::Open(entries));
            }
        }
        let mut found = None;
        if let Some(entries) = self.visible_entries(old.parent())
            && let Some(at) = entries.iter().position(|entry| entry.path == old)
        {
            found = Some(entries.remove(at));
        }
        if let Some(new) = new {
            let folder = found.as_ref().map_or_else(|| new.is_dir(), |e| e.folder);
            if let Some(entries) = self.visible_entries(new.parent()) {
                insert_entry(entries, new, folder);
                if let Some(entry) = entries.iter_mut().find(|entry| entry.path == new) {
                    entry.icon = found.and_then(|entry| entry.icon);
                }
            }
        }
        let graph = self.links.graph().map(|g| &**g);
        self.advanced.moved(old, new, graph, &self.vault.path);
    }

    pub(super) fn visible_entries(&mut self, dir: Option<&Path>) -> Option<&mut Vec<Entry>> {
        self.explorer.privacy.invalidate();
        let dir = dir?;
        if dir == self.vault.path {
            return Some(&mut self.entries);
        }
        match self.branches.get_mut(dir)? {
            Branch::Open(entries) => Some(entries),
            _ => None,
        }
    }

    fn vault_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.explorer.context = None;
        self.explorer.error = None;
        self.explorer.vaults = Some(vec![]);
        w.focus(&self.focus, cx);
        cx.notify();
        let job = cx
            .background_executor()
            .spawn(async { storage::load(&storage::registry()?) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |v, cx| {
                if v.explorer.vaults.is_none() {
                    return;
                }
                match result {
                    Ok(paths) => v.explorer.vaults = Some(paths),
                    Err(e) => v.explorer.error = Some(format!("No se pudo cargar el listado. {e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn switch(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        self.explorer.vaults = None;
        self.advanced.after = None;
        cx.notify();
        if self.vault.path == path {
            self.prompt = memory_scope::Prompt::for_vault(&self.vault);
            return;
        }
        if self.explorer.busy
            || self.prompt.is_some()
            || self.draft.is_some()
            || self.editing.pending.is_some()
            || self.editing.leaving.is_some()
            || self.editing.renaming
            || self.explorer.form.is_some()
            || self.explorer.maintenance.is_some()
            || self.explorer.privacy.dialog.is_some()
        {
            self.explorer.error =
                Some("Termina la operación actual antes de cambiar de rama.".into());
            return;
        }
        self.explorer.busy = true;
        w.focus(&self.focus, cx);
        let job = cx.background_executor().spawn(async move {
            let entries = open_registered(&path);
            (path, entries)
        });
        cx.spawn_in(w, async move |this, cx| {
            let (root, result) = job.await;
            this.update_in(cx, |v, w, cx| {
                v.explorer.busy = false;
                match result {
                    Ok((vault, entries)) => {
                        v.navigate(Navigation::Switch(Box::new(vault), entries), w, cx)
                    }
                    Err(e) => {
                        v.explorer.error = Some(format!("No se pudo abrir {}. {e}", root.display()))
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn replace_session(
        &mut self,
        vault: Vault,
        entries: Vec<Entry>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        w.set_window_title(&format!("{} · Drasil", label(&vault.path)));
        self.explorer = Explorer {
            epoch: self.explorer.epoch + 1,
            branch_id: self.explorer.branch_id + 1,
            manager: self.explorer.manager,
            ..Default::default()
        };
        prefetch(vault.path.clone());
        self.motion = Motion::new(self.collapsed);
        self.prompt = memory_scope::Prompt::for_vault(&vault);
        confirmed(Change::Opened(vault.id));
        self.lookup = None;
        self.dress = None;
        self.covers = Pictures::default();
        self.vault = vault;
        self.entries = entries;
        self.panes = Default::default();
        self.branches.clear();
        self.editing = Default::default();
        self.menu = None;
        self.advanced.reset();
        self.agents.forget_vault();
        self.reset_links(cx);
        w.focus(&self.focus, cx);
    }

    pub(super) fn manage(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.explorer.vaults = None;
        cx.notify();
        if let Some(handle) = self.explorer.manager
            && handle
                .update(cx, |home, w, cx| {
                    if !home.busy && home.rename.is_none() && home.name.is_none() {
                        home.load(cx);
                    }
                    w.activate_window()
                })
                .is_ok()
        {
            return;
        }
        let owner = w.window_handle().downcast::<Workspace>();
        let options = home_options(cx);
        let opening = cx.open_window(options, move |window, cx| {
            new_home(window, cx, owner, false)
        });
        cx.spawn(async move |this, cx| {
            let result = opening.await;
            this.update(cx, |v, cx| {
                match result {
                    Ok(handle) => v.explorer.manager = Some(handle),
                    Err(e) => {
                        v.explorer.error = Some(format!("No se pudo abrir el administrador. {e}"))
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Workspace {
    /// Cabecera de la barra lateral: bóveda activa, buscador y botón para plegarla.
    pub(super) fn search_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        let t = theme::of(cx);
        div()
            .id("search")
            .role(Role::Button)
            .aria_label("Buscar")
            .mx(px(8.))
            .flex()
            .items_center()
            .gap(px(9.))
            .h(px(32.))
            .px(px(8.))
            .rounded(t.round(6.))
            .bg(t.hover)
            .text_color(t.muted)
            .cursor_pointer()
            .child(motion::hover(t.hover, 6.))
            .child(ui::icon("search", 16., t.muted))
            .child(div().flex_1().child("Buscar"))
            .child(div().text_xs().child(ui::keys("K")))
            .on_click(cx.listener(|v, _, w, cx| v.open_palette(w, cx)))
    }

    pub(super) fn memory_row(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let memory = div()
            .id("consult-memory")
            .flex_1()
            .min_w_0()
            .role(Role::Button)
            .aria_label("Consultar memorias")
            .mx(px(8.))
            .px(px(8.))
            .h(px(32.))
            .rounded(t.round(6.))
            .flex()
            .items_center()
            .gap(px(9.))
            .cursor_pointer()
            .hover(|s| s.bg(t.hover))
            .child(ui::icon("tree", 16., t.accent_text))
            .child(div().flex_1().min_w_0().truncate().child("Memorias"))
            .child(
                div()
                    .text_xs()
                    .text_color(t.muted)
                    .child(ui::keys("Mayús+F")),
            )
            .on_mouse_down(MouseButton::Left, |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(|v, _, w, cx| v.open_lookup(w, cx)));
        div().flex().items_center().pr_2().child(memory).child(
            ui::icon_button("memory-status", "more", "Estado de memoria", None, t)
                .on_click(cx.listener(|v, _, w, cx| v.open_maintenance(w, cx))),
        )
    }

    pub(super) fn vault_header(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let hover = t.hover;
        let fold = ui::icon_button(
            "hide-sidebar",
            "sidebar",
            "Ocultar la barra lateral",
            Some(ui::keys("\\")),
            t,
        )
        .on_click(cx.listener(|v, _, w, cx| v.run(palette::Command::Sidebar, w, cx)));
        let picker = div()
            // En Windows deja libre el resto de la fila para arrastrar la ventana.
            .when(!cfg!(windows), |d| d.flex_1())
            .min_w_0()
            .child(
                div()
                    .id("vault-picker")
                    .role(Role::Button)
                    .aria_label("Cambiar de rama")
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .h(px(34.))
                    .px(px(8.))
                    .rounded(t.round(6.))
                    .cursor_pointer()
                    .child(motion::hover(hover, 6.))
                    .when(self.explorer.vaults.is_some(), |d| d.bg(t.hover))
                    .child(ui::icon("vault", 18., t.accent_text))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label(&self.vault.path)),
                    )
                    .child(scope::badge(&self.vault, t))
                    .child(ui::icon("chevrons", 15., t.muted))
                    .on_click(cx.listener(|v, _, w, cx| {
                        if v.explorer.vaults.is_none() {
                            v.vault_menu(w, cx)
                        }
                    })),
            )
            .when_some(self.explorer.vaults.as_ref(), |d, paths| {
                d.child(deferred(
                    anchored()
                        .offset(point(px(0.), px(4.)))
                        .snap_to_window_with_margin(px(6.))
                        .child(motion::enter("vault-list", self.picker(paths, cx))),
                ))
            });
        let search = self.search_button(cx);
        let memory = self.memory_row(cx);
        let header = div().flex_none().flex().flex_col().gap(px(6.));
        if cfg!(target_os = "macos") {
            header
                .child(
                    ui::drag_region(div())
                        .h(px(ui::BAR))
                        .flex()
                        .items_center()
                        .justify_end()
                        .px(px(8.))
                        .child(fold),
                )
                .child(div().flex().px(px(8.)).child(picker))
                .child(search)
                .child(memory)
        } else {
            header
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .px(px(8.))
                        .h(px(ui::BAR))
                        .child(picker)
                        .when(cfg!(windows), |d| {
                            d.child(ui::drag_region(div().flex_1().h_full()))
                        })
                        .child(fold),
                )
                .child(search)
                .child(memory)
        }
    }

    pub(super) fn toolbar(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .h(px(44.))
            .pt(px(8.))
            .pl(px(16.))
            .pr(px(8.))
            .child(
                div()
                    .flex_1()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.muted)
                    .child("Hojas"),
            )
            .child(
                ui::icon_button("new-canvas", "pencil", "Nuevo canvas", None, t)
                    .on_click(cx.listener(|v, _, w, cx| v.new_canvas(v.focus_dir(cx), w, cx))),
            )
            .child(
                ui::icon_button("rules", "tree", "Exclusiones de memoria", None, t)
                    .on_click(cx.listener(|v, _, w, cx| v.open_rules(w, cx))),
            )
            .child(
                ui::icon_button(
                    "new-note",
                    "note-plus",
                    "Nueva hoja",
                    Some(ui::keys("N")),
                    t,
                )
                .on_click(cx.listener(|v, _, w, cx| v.run(palette::Command::NewNote, w, cx))),
            )
            .child(
                ui::icon_button(
                    "new-folder",
                    "folder-plus",
                    "Nueva carpeta",
                    Some(ui::keys("Mayús+N")),
                    t,
                )
                .on_click(cx.listener(|v, _, w, cx| v.run(palette::Command::NewFolder, w, cx))),
            )
            .when(!self.branches.is_empty(), |d| {
                d.child(
                    ui::icon_button("collapse", "collapse", "Plegar todo", None, t).on_click(
                        cx.listener(|v, _, _, cx| {
                            v.explorer.branch_id += 1;
                            v.branches.clear();
                            v.motion.folds.clear();
                            cx.notify();
                        }),
                    ),
                )
            })
    }

    /// Avisos flotantes. Los errores se quedan hasta que alguien los cierra.
    pub(super) fn toast(&self, cx: &Context<Self>) -> Option<Div> {
        let t = theme::of(cx);
        let card = ui::surface(t)
            .occlude()
            .flex()
            .items_center()
            .gap(px(10.))
            .max_w(px(560.))
            .px(px(14.))
            .py(px(9.))
            .rounded(t.round(8.));
        let card = if let Some(error) = &self.explorer.error {
            card.child(ui::problem(error.clone(), t).min_w_0()).child(
                ui::icon_button("dismiss-error", "close", "Cerrar aviso", None, t).on_click(
                    cx.listener(|v, _, _, cx| {
                        v.explorer.error = None;
                        cx.notify();
                    }),
                ),
            )
        } else {
            let (_, text) = self.explorer.notice.clone()?;
            card.child(ui::icon("check", 15., t.accent_text))
                .child(text)
        };
        Some(
            div()
                .absolute()
                .bottom(px(24.))
                .left_0()
                .w_full()
                .flex()
                .justify_center()
                .px_4()
                .child(motion::enter("toast", card)),
        )
    }

    fn picker(&self, paths: &[Vault], cx: &Context<Self>) -> Stateful<Div> {
        let t = theme::of(cx);
        let mut list = div().id("registered").max_h(px(320.)).overflow_y_scroll();
        for (i, vault) in paths.iter().enumerate() {
            let path = &vault.path;
            let target = path.clone();
            let duplicate = paths
                .iter()
                .any(|p| p.path != *path && p.path.file_name() == path.file_name());
            let name = match (&vault.title, duplicate) {
                (Some(_), _) => vault.name(),
                (None, true) => ui::short_path(path),
                (None, false) => label(path),
            };
            let name = match &vault.icon {
                Some(icon) => format!("{icon}  {name}"),
                None => name,
            };
            list = list.child(
                ui::menu_item(("vault", i), "vault", name, t)
                    .child(scope::badge(vault, t))
                    .when(path == &self.vault.path, |d| {
                        d.child(ui::icon("check", 15., t.accent_text))
                    })
                    .on_click(cx.listener(move |v, _, w, cx| v.switch(target.clone(), w, cx))),
            );
        }
        ui::keyboard_menu("vault-picker", self.keys.menu.as_ref(), t)
            .w(px((self.sidebar - 16.).max(240.)))
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.explorer.vaults = None;
                cx.notify();
            }))
            .child(list)
            .child(ui::separator(t))
            .child(
                ui::menu_item("manage", "more", "Administrar ramas…", t)
                    .on_click(cx.listener(|v, _, w, cx| v.manage(w, cx))),
            )
    }

    fn context_menu(&self, m: &NoteMenu, cx: &Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let option = |icon, name: &'static str, action| {
            ui::menu_item(name, icon, name, t)
                .on_click(cx.listener(move |v, _, w, cx| v.act(action, w, cx)))
        };
        if !m.many.is_empty() {
            return self.many_menu(m, cx).into_any_element();
        }
        let up = m.path.parent() != Some(self.vault.path.as_path());
        let menu = ui::keyboard_menu("note-menu", self.keys.menu.as_ref(), t)
            .w(px(262.))
            .when(m.folder || !is_canvas(&m.path), |d| {
                d.child(self.source_actions(&m.path, cx))
            })
            .child(ui::separator(t))
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.explorer.context = None;
                cx.notify();
            }));
        anchored()
            .position(m.pos)
            .snap_to_window_with_margin(px(6.))
            .child(motion::enter(
                "context",
                if m.folder {
                    menu.child(option("note-plus", "Nueva hoja aquí", Action::NewNote))
                        .child(option(
                            "note-plus",
                            "Nueva hoja desde plantilla",
                            Action::FromTemplate,
                        ))
                        .child(option("pencil", "Nuevo canvas aquí", Action::NewCanvas))
                        .child(option("table", "Nueva Base aquí", Action::NewBase))
                        .child(option(
                            "folder-plus",
                            "Nueva carpeta aquí",
                            Action::NewFolder,
                        ))
                        .child(ui::separator(t))
                        .child(option("pencil", "Renombrar carpeta", Action::Rename))
                        .children(
                            up.then(|| {
                                option("folder", "Sacar a la carpeta de arriba", Action::Up)
                            }),
                        )
                        .child(option("reveal", "Mostrar en la carpeta", Action::Reveal))
                        .child(ui::separator(t))
                        .child(
                            option("trash", "Eliminar carpeta", Action::Delete)
                                .text_color(t.danger),
                        )
                } else {
                    menu.child(option("plus", "Abrir en pestaña nueva", Action::Tab))
                        .child(option("pencil", "Renombrar", Action::Rename))
                        .children(
                            up.then(|| {
                                option("folder", "Sacar a la carpeta de arriba", Action::Up)
                            }),
                        )
                        .when(m.path.extension().is_some_and(|e| e == "md"), |d| {
                            d.child(option("copy", "Convertir en plantilla", Action::Template))
                        })
                        .child(ui::separator(t))
                        .child(option("copy", "Copiar ruta relativa", Action::Relative))
                        .child(option("copy", "Copiar ruta completa", Action::Absolute))
                        .child(option("reveal", "Mostrar en la carpeta", Action::Reveal))
                        .children(self.plugin_note_items(&m.path, cx))
                        .child(ui::separator(t))
                        .when(!is_canvas(&m.path), |d| {
                            d.child(option("vault", "Mover a otra rama…", Action::MoveVault))
                                .children(crate::export::Format::ALL.map(|format| {
                                    let label = match format {
                                        crate::export::Format::Pdf => "Exportar a PDF…",
                                        crate::export::Format::Word => "Exportar a Word…",
                                        crate::export::Format::Html => "Exportar a HTML…",
                                    };
                                    option("export", label, Action::Export(format))
                                }))
                        })
                        .child(ui::separator(t))
                        .child(
                            option("trash", "Enviar a la papelera", Action::Delete)
                                .text_color(t.danger),
                        )
                },
            ))
            .into_any_element()
    }

    /// El menú para varias notas a la vez.
    fn many_menu(&self, m: &NoteMenu, cx: &Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let n = selection::count(m.many.len());
        let option = |id: &'static str, icon, text: String, action| {
            ui::menu_item(id, icon, text, t)
                .on_click(cx.listener(move |v, _, w, cx| v.act(action, w, cx)))
        };
        let menu = ui::keyboard_menu("many-menu", self.keys.menu.as_ref(), t)
            .w(px(262.))
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.explorer.context = None;
                cx.notify();
            }))
            .child(
                div()
                    .px(px(9.))
                    .py(px(5.))
                    .text_size(px(12.5))
                    .text_color(t.muted)
                    .child(format!("{n} elegidas")),
            )
            .child(option(
                "many-move",
                "vault",
                "Mover a otra rama…".into(),
                Action::MoveVault,
            ))
            .child(ui::separator(t))
            .children(crate::export::Format::ALL.map(|format| {
                let (id, name) = match format {
                    crate::export::Format::Pdf => ("many-pdf", "PDF"),
                    crate::export::Format::Word => ("many-word", "Word"),
                    crate::export::Format::Html => ("many-html", "HTML"),
                };
                option(
                    id,
                    "export",
                    format!("Exportar a {name}…"),
                    Action::Export(format),
                )
            }))
            .child(ui::separator(t))
            .child(
                option(
                    "many-trash",
                    "trash",
                    "Enviar a la papelera".into(),
                    Action::Delete,
                )
                .text_color(t.danger),
            );
        anchored()
            .position(m.pos)
            .snap_to_window_with_margin(px(6.))
            .child(motion::enter("context", menu))
    }

    fn change_dialog(&self, f: &Form, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let rename = f.name.is_some();
        let (title, label) = if f.folder {
            if rename {
                ("Renombrar carpeta", "Renombrar")
            } else {
                ("¿Enviar la carpeta a la papelera?", "Enviar a la papelera")
            }
        } else if is_canvas(&f.path) {
            if rename {
                ("Renombrar canvas", "Renombrar")
            } else {
                ("¿Enviar el canvas a la papelera?", "Enviar a la papelera")
            }
        } else if f.path.extension().is_some_and(|x| x == "base") {
            if rename {
                ("Renombrar Base", "Renombrar")
            } else {
                ("¿Enviar la Base a la papelera?", "Enviar a la papelera")
            }
        } else if rename {
            ("Renombrar hoja", "Renombrar")
        } else {
            ("¿Enviar la hoja a la papelera?", "Enviar a la papelera")
        };
        let card = div()
            .child(ui::heading(title))
            .when(!rename, |d| {
                d.child(div().text_color(t.muted).child(if f.folder {
                    let name = super::label(&f.path);
                    match self.notes_in(&f.path) {
                        Some(0) => format!(
                            "«{name}» no tiene hojas. Se podrá recuperar desde la papelera \
                                 del sistema."
                        ),
                        inside => format!(
                            "Se va «{name}» con todo lo que tiene dentro{}. Las hojas se \
                                 podrán restaurar durante 30 días desde la Papelera de la vista \
                                 avanzada, y la carpeta entera desde la papelera del sistema.",
                            inside
                                .map(|n| format!(" ({})", selection::count(n)))
                                .unwrap_or_default()
                        ),
                    }
                } else if f.path.extension().is_some_and(|x| x == "md") {
                    format!(
                        "«{}» se podrá restaurar durante 30 días desde la Papelera de la \
                             vista avanzada, o desde la papelera del sistema.",
                        note_drag::name(&f.path)
                    )
                } else {
                    format!(
                        "«{}» se podrá recuperar desde la papelera del sistema.",
                        note_drag::name(&f.path)
                    )
                }))
            })
            .children(f.name.clone())
            .children(f.error.clone().map(|e| ui::problem(e, t)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        ui::button("cancel", "Cancelar", ui::Kind::Plain, true, t).on_click(
                            cx.listener(|v, _, w, cx| {
                                v.explorer.form = None;
                                w.focus(&v.focus, cx);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        ui::button(
                            "confirm",
                            label,
                            if rename {
                                ui::Kind::Primary
                            } else {
                                ui::Kind::Danger
                            },
                            true,
                            t,
                        )
                        .on_click(cx.listener(|v, _, w, cx| v.confirm_change(w, cx))),
                    ),
            );
        ui::modal("change-note", title, card, t)
    }

    pub(super) fn explorer_overlay(&self, cx: &Context<Self>) -> Div {
        div()
            .absolute()
            .inset_0()
            .when_some(self.explorer.context.as_ref(), |d, m| {
                // Diferido, como el asa de la barra lateral: si no, el asa queda encima.
                d.child(deferred(self.context_menu(m, cx)))
            })
            .when_some(self.explorer.form.as_ref(), |d, f| {
                d.child(self.change_dialog(f, cx))
            })
            .when_some(self.explorer.batch.as_ref(), |d, dialog| {
                d.child(self.batch_dialog(dialog, cx))
            })
            .when_some(self.explorer.privacy.dialog.as_ref(), |d, dialog| {
                d.child(self.privacy_dialog(dialog, cx))
            })
            .when_some(self.explorer.maintenance.as_ref(), |d, p| {
                d.child(self.maintenance_view(p, cx))
            })
            .when(self.explorer.busy, |d| d.occlude())
    }
}

#[cfg(test)]
mod tests {
    use super::{Panes, Path, copy_path, fs, io, panes};

    #[test]
    fn moving_between_nested_folders_and_root_preserves_markdown() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let parent = root.join("personal");
        let child = parent.join("Sub");
        fs::create_dir_all(&child)?;
        fs::create_dir(child.join("Archivo"))?;
        fs::write(child.join("Z.md"), "")?;
        let mut src = root.join("Personal.md");
        let text = "## Día 1\r\n\r\nÚltimo cambio";
        fs::write(&src, text)?;
        for dir in [&child, &parent, &root.to_owned()] {
            let dest = dir.join("Personal.md");
            let mut entries = super::relocate_on_disk(root, &src, &dest, Some(text))?;
            super::insert_entry(&mut entries, &dest, false);
            assert_eq!(entries.iter().filter(|e| e.path == dest).count(), 1);
            assert!(entries[0].folder);
            assert_eq!(entries[1].path, dest);
            assert!(!src.exists());
            assert_eq!(fs::read_to_string(&dest)?, text);
            src = dest;
        }
        Ok(())
    }

    #[test]
    fn move_rejects_conflicts_and_unavailable_targets() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("vault");
        let dir = root.join("personal");
        fs::create_dir_all(&dir)?;
        let src = root.join("A.md");
        let dest = dir.join("A.md");
        fs::write(&src, "externo")?;
        assert!(super::relocate_on_disk(&root, &src, &dest, Some("base")).is_err());
        assert!(!dest.exists());
        fs::write(&dest, "otra")?;
        assert!(super::relocate_on_disk(&root, &src, &dest, None).is_err());
        assert!(super::relocate_on_disk(&root, &src, &root.join("ausente/A.md"), None).is_err());
        assert!(super::relocate_on_disk(&root, &src, &temp.path().join("A.md"), None).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(temp.path(), root.join("enlace"))?;
            assert!(super::relocate_on_disk(&root, &src, &root.join("enlace/A.md"), None).is_err());
        }
        assert_eq!(fs::read_to_string(src)?, "externo");
        assert_eq!(fs::read_to_string(dest)?, "otra");
        Ok(())
    }

    #[test]
    fn failed_changes_keep_the_source_and_destination() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let src = dir.path().join("Plan.md");
        let dst = dir.path().join("Otro.md");
        fs::write(&src, "contenido")?;
        fs::write(&dst, "otro")?;
        assert!(super::change_on_disk(&src, Some(&dst), None, |_| unreachable!()).is_err());
        assert!(super::change_on_disk(&src, None, Some("anterior"), |_| unreachable!()).is_err());
        assert!(
            super::change_on_disk(&src, None, None, |_| Err(io::Error::other("sin papelera")))
                .is_err()
        );
        assert!(super::change_on_disk(&src, None, None, |_| Ok(())).is_err());
        assert_eq!(fs::read_to_string(&src)?, "contenido");
        assert_eq!(fs::read_to_string(&dst)?, "otro");
        let renamed = dir.path().join("Nuevo.md");
        super::change_on_disk(&src, Some(&renamed), Some("contenido"), |_| unreachable!())?;
        assert!(!src.exists());
        assert_eq!(fs::read_to_string(renamed)?, "contenido");
        Ok(())
    }

    #[test]
    fn copy_paths_use_the_selected_nested_file() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let sub = root.join("Día uno");
        fs::create_dir(&sub)?;
        let path = sub.join("Plan.md");
        fs::write(&path, "# Plan")?;
        assert_eq!(
            Path::new(&copy_path(root, &path, true)?),
            Path::new("Día uno").join("Plan.md")
        );
        assert_eq!(Path::new(&copy_path(root, &path, false)?), path);
        assert!(copy_path(root, &sub, true).is_err());
        fs::remove_file(&path)?;
        assert!(copy_path(root, &path, false).is_err());
        Ok(())
    }

    #[test]
    fn a_renamed_base_is_still_a_base() {
        let name = |path: &str, new: &str| super::new_name(Path::new(path), new).unwrap();
        assert_eq!(name("Viaje.base", "Ruta"), "Ruta.base");
        assert_eq!(name("Viaje.base", "Ruta.base"), "Ruta.base");
        assert_eq!(name("Viaje.md", "Ruta"), "Ruta.md");
    }

    #[test]
    fn a_new_entry_goes_where_the_list_would_put_it() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        for name in ["adjuntos", "Viajes", "Hoteles"] {
            fs::create_dir(dir.path().join(name))?;
        }
        fs::write(dir.path().join("ideas.md"), "")?;
        let listed = super::browse(dir.path())?;
        let mut entries = super::browse(dir.path())?;
        super::insert_entry(&mut entries, &dir.path().join("Hoteles"), true);
        let names = |all: &[super::Entry]| all.iter().map(|e| e.path.clone()).collect::<Vec<_>>();
        assert_eq!(names(&entries), names(&listed));
        assert!(entries[1].path.ends_with("Hoteles"));
        Ok(())
    }

    #[test]
    fn deleting_a_note_closes_only_its_views() {
        let mut p = Panes::default();
        let path = Path::new("Planes/A.md");
        p.current().finish_read(0, path.into(), Ok("A".into()));
        p.add(0);
        p.current()
            .finish_read(0, "Otra/A.md".into(), Ok("otra".into()));
        let keep = p.current().id;
        p.split(0, panes::Direction::Right);
        p.current().finish_read(0, path.into(), Ok("A".into()));
        p.close_path(path);
        assert_eq!(p.tabs().count(), 1);
        assert_eq!(p.current().id, keep);
        p.close_path(Path::new("Otra/A.md"));
        assert!(p.current().path().is_none());
    }
}

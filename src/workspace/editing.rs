use super::*;
use gpui::Task;
use panes::Tab;
use std::{
    collections::HashSet,
    io::Write,
    time::{Duration, Instant},
};

fn delay(elapsed: Duration) -> Duration {
    Duration::from_millis(700).min(Duration::from_secs(5).saturating_sub(elapsed))
}

pub(super) enum Navigation {
    Close(usize, usize),
    /// Cierra las pestañas de un panel menos una (por su id), o todas.
    CloseMany(usize, Option<usize>),
    Open(PathBuf),
    Exit,
    Fragment(Box<yggdrasil::memory::Reference>),
    Switch(Box<Vault>, Vec<Entry>),
    Change(PathBuf, Option<PathBuf>, bool),
    /// Varias notas a la papelera o a otra bóveda.
    Batch(super::selection::Batch),
    /// Cambiar a un espacio de trabajo guardado.
    Space(Box<crate::spaces::Shape>),
}

pub(super) struct Title {
    pub tab: usize,
    /// El de la cabecera de la nota, y no el de la barra.
    pub large: bool,
    submitted: bool,
    /// Se edita el título propio (`title`) y no el nombre del archivo.
    custom: bool,
    pub field: Entity<input::TextInput>,
    pub error: Option<String>,
}

#[derive(Default)]
pub(super) struct Editing {
    pub pending: Option<(PathBuf, Navigation)>,
    pub canvas_warning: Option<(String, Navigation)>,
    pub title: Option<Title>,
    /// La propiedad que se escribe bajo el título.
    pub prop: Option<super::props_view::PropEdit>,
    pub saving: HashSet<PathBuf>,
    pub timers: HashMap<PathBuf, (Instant, Task<()>)>,
    pub errors: HashMap<PathBuf, String>,
    exit_after_rename: bool,
    pub renaming: bool,
    pub leaving: Option<(PathBuf, Navigation)>,
    /// Devolver memoria en cuanto se calme lo que se acaba de cerrar.
    pub trim: Option<Task<()>>,
}

impl Editing {
    pub fn failed(&self, path: &Path) -> bool {
        self.errors.contains_key(path)
    }

    /// Otro programa la borró o la movió.
    pub fn gone(&self, path: &Path) -> bool {
        self.errors
            .get(path)
            .is_some_and(|error| error == outside::GONE)
    }
}

pub(super) fn verify(path: &Path, base: &str) -> io::Result<fs::Permissions> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || fs::read(path)? != base.as_bytes() {
        return Err(io::Error::other(
            "El archivo cambió fuera de Drasil. Se conserva tu borrador.",
        ));
    }
    Ok(meta.permissions())
}

pub(super) fn persist(path: &Path, base: &str, text: &str) -> io::Result<()> {
    let permissions = verify(path, base)?;
    if permissions.readonly() {
        return Err(io::Error::other("El archivo es de solo lectura."));
    }
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    temp.write_all(text.as_bytes())?;
    temp.as_file().set_permissions(permissions)?;
    temp.as_file().sync_all()?;
    verify(path, base)?;
    let _mutation = yggdrasil::memory::note_mutation();
    temp.persist(path)?;
    confirmed(Change::Saved(path.to_owned()));
    Ok(())
}

impl Workspace {
    pub(super) fn install(
        &mut self,
        target: usize,
        path: PathBuf,
        result: io::Result<String>,
        created: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let previous = self
            .panes
            .tabs()
            .find(|t| t.id != target && t.path() == Some(&path))
            .and_then(|t| {
                Some((
                    t.note.as_ref()?.1.clone(),
                    t.editor.as_ref()?.read(cx).content.clone(),
                ))
            });
        let raw = input::raw_default();
        let Some(tab) = self.panes.tabs_mut().find(|t| t.id == target) else {
            return;
        };
        tab.finish_read(tab.read_id, path, result);
        if tab.error.is_some() {
            cx.notify();
            return;
        }
        let (_, base) = tab.note.as_mut().unwrap();
        let content = if let Some((original, draft)) = previous {
            *base = original;
            draft
        } else {
            base.clone()
        };
        let folder = tab
            .path()
            .and_then(Path::parent)
            .unwrap_or(&self.vault.path)
            .to_owned();
        let code = tab.is_sql() || tab.is_base();
        let editor = cx.new(|cx| {
            if code {
                return input::TextInput::code(
                    content,
                    &folder,
                    &self.vault.path,
                    tab.scroll.clone(),
                    cx,
                );
            }
            let mut editor = input::TextInput::markdown(
                content,
                &folder,
                &self.vault.path,
                tab.scroll.clone(),
                cx,
            );
            editor.set_raw(raw, cx);
            editor
        });
        let focus = editor.read(cx).focus_handle(cx);
        self.listen(&editor, window, cx);
        let Some(tab) = self.panes.tabs_mut().find(|t| t.id == target) else {
            return;
        };
        tab.editor = Some(editor.clone());
        tab.preview = None;
        let path = tab.path().unwrap().to_owned();
        if !code {
            let lines = self.folds_of(&path);
            if !lines.is_empty() {
                editor.update(cx, |field, cx| field.set_folds(lines, cx));
            }
        }
        if created {
            window.focus(&focus, cx);
        }
        if raw && !code && input::preview_default() {
            self.open_preview(target, window, cx);
        }
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("base"))
        {
            self.show_base(target, true, window, cx);
        }
        self.relate(cx);
        self.center_maps(&path, cx);
        if self.panes.current().id == target {
            self.jump(&path, window, cx);
        }
        cx.notify();
    }

    /// Escucha a un editor de nota: guarda lo que se escribe y lo lleva a las demás vistas
    /// de la misma nota, inserta imágenes y sigue enlaces.
    /// La nota desde la raíz de la bóveda, con «/»: así se guarda lo plegado.
    fn note_key(&self, path: &Path) -> Option<String> {
        let inside = path.strip_prefix(&self.vault.path).ok()?;
        Some(inside.to_string_lossy().replace('\\', "/"))
    }

    /// Las viñetas plegadas que se recordaban de una nota.
    fn folds_of(&self, path: &Path) -> Vec<String> {
        match (self.note_key(path), storage::data()) {
            (Some(note), Ok(data)) => crate::folds::load(&data, &self.vault.path, &note),
            _ => Vec::new(),
        }
    }

    fn listen(
        &mut self,
        editor: &Entity<input::TextInput>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.subscribe_in(
            editor,
            window,
            |view, source, _: &input::Edited, window, cx| {
                let path = view
                    .panes
                    .tabs()
                    .find(|tab| tab.owns(source))
                    .and_then(Tab::path)
                    .map(Path::to_owned);
                if let Some(path) = path {
                    let text = source.read(cx).content.clone();
                    for tab in view.panes.tabs_mut().filter(|t| t.path() == Some(&path)) {
                        tab.read_id += 1;
                        for other in [&tab.editor, &tab.preview].into_iter().flatten() {
                            if other != source {
                                other.update(cx, |field, cx| field.sync(text.clone(), cx));
                            }
                        }
                        if let Some((schema, _)) = &tab.schema {
                            schema.update(cx, |map, cx| map.set_text(text.clone(), cx));
                        }
                        if let Some((base, _)) = &tab.base {
                            base.update(cx, |base, cx| base.set_text(text.clone(), cx));
                        }
                    }
                    view.sync_icon(&path, &text);
                    view.schedule(path, window, cx);
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe(editor, |view, source, folded: &input::Folded, _| {
            let path = view
                .panes
                .tabs()
                .find(|tab| tab.owns(&source))
                .and_then(Tab::path)
                .map(Path::to_owned);
            // Es solo la vista: si no se puede apuntar, la nota sigue igual.
            if let Some(path) = path
                && let Some(note) = view.note_key(&path)
                && let Ok(data) = storage::data()
            {
                crate::folds::save(&data, &view.vault.path, &note, &folded.0).ok();
            }
        })
        .detach();
        cx.subscribe_in(
            editor,
            window,
            |view, source, _: &input::PickImage, window, cx| {
                view.image_block(source.clone(), window, cx)
            },
        )
        .detach();
        cx.subscribe_in(
            editor,
            window,
            |view, source, media: &input::PasteMedia, window, cx| {
                view.paste_media(source.clone(), media, window, cx)
            },
        )
        .detach();
        cx.subscribe_in(
            editor,
            window,
            |view, _, link: &input::WebLink, window, cx| view.follow_web(&link.0, window, cx),
        )
        .detach();
        cx.subscribe_in(
            editor,
            window,
            |view, source, link: &input::FileLink, window, cx| {
                view.follow_file(source, &link.0, window, cx)
            },
        )
        .detach();
        cx.subscribe_in(
            editor,
            window,
            |view, source, _: &input::RecordHere, window, cx| {
                view.record_in(source.clone(), window, cx)
            },
        )
        .detach();
        cx.subscribe_in(
            editor,
            window,
            |view, _, tag: &input::TagClick, window, cx| {
                view.open_palette_with(&format!("#{}", tag.0), window, cx);
            },
        )
        .detach();
        cx.subscribe_in(
            editor,
            window,
            |view, source, link: &input::NoteLink, window, cx| {
                let tab = view.panes.tabs().find(|tab| tab.owns(source));
                if let Some(path) = tab.and_then(Tab::path).map(Path::to_owned) {
                    view.follow_link(path, link, window, cx);
                }
            },
        )
        .detach();
    }

    /// Abre en la pestaña `id` la vista previa con formato, junto al Markdown puro.
    fn open_preview(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.panes.tabs().find(|tab| tab.id == id) else {
            return;
        };
        let (Some(editor), Some(path)) = (tab.editor.clone(), tab.path()) else {
            return;
        };
        let folder = path.parent().unwrap_or(&self.vault.path).to_owned();
        let scroll = tab.preview_scroll.clone();
        let content = editor.read(cx).content.clone();
        let root = self.vault.path.clone();
        let preview = cx.new(|cx| input::TextInput::markdown(content, &folder, &root, scroll, cx));
        self.listen(&preview, window, cx);
        if let Some(tab) = self.panes.tabs_mut().find(|tab| tab.id == id) {
            tab.preview = Some(preview);
        }
        cx.notify();
    }

    pub(super) fn schedule(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let first = self
            .editing
            .timers
            .remove(&path)
            .map_or_else(Instant::now, |(first, _)| first);
        if !self
            .panes
            .tabs()
            .any(|t| t.path() == Some(&path) && t.dirty(cx))
        {
            self.editing.errors.remove(&path);
            return;
        }
        if self.editing.errors.contains_key(&path) || self.editing.saving.contains(&path) {
            return;
        }
        let wait = delay(first.elapsed());
        if wait.is_zero() {
            self.write_note(path, window, cx);
            return;
        }
        let timer = cx.background_executor().timer(wait);
        let target = path.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            timer.await;
            this.update_in(cx, |view, w, cx| view.write_note(target, w, cx))
                .ok();
        });
        self.editing.timers.insert(path, (first, task));
    }

    fn flush(
        &mut self,
        path: PathBuf,
        action: Navigation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(action, Navigation::Change(_, Some(_), _)) {
            window.focus(&self.focus, cx);
        }
        if self.editing.errors.contains_key(&path)
            && matches!(action, Navigation::Change(..) | Navigation::Batch(..))
        {
            self.explorer.error = self.editing.errors.get(&path).cloned();
            cx.notify();
            return;
        }
        if self.editing.errors.contains_key(&path) {
            self.editing.pending = Some((path, action));
        } else {
            self.editing.leaving = Some((path.clone(), action));
            self.write_note(path, window, cx);
        }
        cx.notify();
    }

    fn needs_flush(&self, action: &Navigation, cx: &App) -> Option<PathBuf> {
        let tab = match action {
            Navigation::Change(path, _, _) => {
                // De una carpeta, primero se guarda todo lo que tenga dentro.
                let inside = |p: &&PathBuf| p.starts_with(path);
                return self
                    .editing
                    .saving
                    .iter()
                    .find(inside)
                    .cloned()
                    .or_else(|| {
                        let mut tabs = self.panes.tabs().filter(|t| t.dirty(cx));
                        tabs.find_map(|t| t.path().filter(|p| p.starts_with(path)))
                            .map(Path::to_owned)
                    });
            }
            Navigation::Batch(batch) => {
                return batch
                    .paths
                    .iter()
                    .find(|path| {
                        self.editing.saving.contains(*path)
                            || self
                                .panes
                                .tabs()
                                .any(|t| t.path() == Some(path) && t.dirty(cx))
                    })
                    .cloned();
            }
            Navigation::Fragment(_)
            | Navigation::Switch(..)
            | Navigation::Space(_)
            | Navigation::Exit => {
                return self
                    .panes
                    .tabs()
                    .find(|t| {
                        t.dirty(cx) || t.path().is_some_and(|p| self.editing.saving.contains(p))
                    })?
                    .path()
                    .map(Path::to_owned);
            }
            Navigation::CloseMany(id, keep) => {
                let closing = |t: &&panes::Tab| Some(t.id) != *keep;
                let tabs = &self.panes.items[id].tabs;
                return tabs.iter().filter(closing).find_map(|tab| {
                    let path = tab.path()?;
                    ((tab.dirty(cx) || self.editing.saving.contains(path))
                        && !self.panes.tabs().any(|other| {
                            other.path() == Some(path)
                                && !tabs.iter().filter(closing).any(|t| t.id == other.id)
                        }))
                    .then(|| path.to_owned())
                });
            }
            Navigation::Close(id, index) => &self.panes.items[id].tabs[*index],
            Navigation::Open(_) => self.panes.items[&self.panes.active].tab(),
        };
        let path = tab.path()?;
        ((tab.dirty(cx) || self.editing.saving.contains(path))
            && !self
                .panes
                .tabs()
                .any(|other| other.id != tab.id && other.path() == Some(path)))
        .then(|| path.to_owned())
    }

    pub(super) fn allow_exit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.explorer.busy
            || !self.explorer.leaving.is_empty()
            || self.draft.as_ref().is_some_and(|d| d.saving)
        {
            return false;
        }
        if self.editing.renaming
            || self
                .editing
                .title
                .as_ref()
                .is_some_and(|title| title.submitted)
        {
            self.editing.exit_after_rename = true;
            return false;
        }
        if self.editing.canvas_warning.is_some()
            || self.editing.leaving.is_some()
            || self.editing.pending.is_some()
        {
            return false;
        }
        if let Some(path) = self.needs_flush(&Navigation::Exit, cx) {
            self.flush(path, Navigation::Exit, window, cx);
            return false;
        }
        if let Some(names) = self.pending_canvases(&Navigation::Exit) {
            self.editing.canvas_warning = Some((names, Navigation::Exit));
            window.focus(&self.focus, cx);
            cx.notify();
            return false;
        }
        true
    }

    pub(super) fn navigate(
        &mut self,
        action: Navigation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editing.canvas_warning.is_some()
            || self.editing.leaving.is_some()
            || self.editing.pending.is_some()
        {
            return;
        }
        if matches!(action, Navigation::Exit) {
            if self.allow_exit(window, cx) {
                window.remove_window();
            }
            return;
        }
        if self.editing.renaming {
            return;
        }
        self.editing.title = None;
        if let Navigation::Open(path) = &action
            && self.panes.current().path() == Some(path)
        {
            self.panes.current().read_id += 1;
            return;
        }
        if let Some(path) = self.needs_flush(&action, cx) {
            self.flush(path, action, window, cx);
            return;
        }
        if let Some(names) = self.pending_canvases(&action) {
            self.editing.canvas_warning = Some((names, action));
            window.focus(&self.focus, cx);
            cx.notify();
            return;
        }
        self.finish_navigation(action, window, cx);
    }

    pub(super) fn finish_navigation(
        &mut self,
        action: Navigation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            Navigation::Close(id, index) => {
                self.panes.close(id, index);
                self.trim_soon(window, cx);
            }
            Navigation::CloseMany(id, keep) => {
                self.panes.close_except(id, keep);
                self.trim_soon(window, cx);
            }
            Navigation::Open(path) => self.select(path, window, cx),
            Navigation::Fragment(r) => self.resolve_fragment(*r, window, cx),
            Navigation::Space(shape) => self.apply_space(*shape, window, cx),
            Navigation::Switch(root, entries) => {
                self.replace_session(*root, entries, window, cx);
                self.trim_soon(window, cx);
                // La hoja de otra rama por la que se cambió.
                let after = self.advanced.after.take();
                if let Some(path) = after.filter(|p| p.starts_with(&self.vault.path)) {
                    self.select(path, window, cx);
                }
            }
            Navigation::Change(path, new, consent) => {
                self.change_note(path, new, consent, window, cx)
            }
            Navigation::Batch(batch) => self.run_batch(batch, window, cx),
            Navigation::Exit => window.remove_window(),
        }
        cx.notify();
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((path, action)) = self.editing.pending.take() {
            self.editing.errors.remove(&path);
            self.editing.timers.remove(&path);
            for tab in self.panes.tabs_mut().filter(|t| t.path() == Some(&path)) {
                if let (Some(editor), Some((_, base))) = (&tab.editor, &tab.note) {
                    editor.update(cx, |e, cx| e.sync(base.clone(), cx));
                }
            }
            self.navigate(action, window, cx);
            cx.notify();
        }
    }

    fn write_note(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.editing.timers.remove(&path);
        if self.editing.saving.contains(&path)
            || self.editing.renaming
                && self.editing.title.as_ref().is_some_and(|edit| {
                    self.panes
                        .tabs()
                        .any(|t| t.id == edit.tab && t.path() == Some(&path))
                })
        {
            return;
        }
        let Some(tab) = self.panes.tabs().find(|t| t.path() == Some(&path)) else {
            return;
        };
        // Con la nota desaparecida solo se llega aquí al pedirlo: vuelve a crearse.
        let gone = self.editing.gone(&path);
        if !gone && !tab.dirty(cx) {
            return;
        }
        let base = tab.note.as_ref().unwrap().1.clone();
        let text = tab.editor.as_ref().unwrap().read(cx).content.clone();
        let root = self.vault.path.clone();
        let registry = self.registry_file();
        self.editing.saving.insert(path.clone());
        self.editing.errors.remove(&path);
        cx.notify();
        let job = cx.background_executor().spawn(async move {
            let result = if gone {
                outside::restore(&root, &path, &text)
            } else {
                outside::save(registry().ok().as_deref(), &path, &base, &text)
            };
            (path, text, result)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (path, text, result) = job.await;
            this.update_in(cx, |view, window, cx| {
                view.editing.saving.remove(&path);
                let leaving = if view
                    .editing
                    .leaving
                    .as_ref()
                    .is_some_and(|(p, _)| p == &path)
                {
                    view.editing.leaving.take()
                } else {
                    None
                };
                let saved = result.map_err(|e| {
                    view.editing.errors.insert(
                        path.clone(),
                        format!("No se pudo guardar {}. {e}", label(&path)),
                    );
                });
                if saved.is_err() {
                    if matches!(leaving, Some((_, Navigation::Change(..)))) {
                        view.explorer.error = view.editing.errors.get(&path).cloned();
                    } else if leaving.is_some() {
                        view.editing.pending = leaving;
                    }
                } else if let Ok(saved) = saved {
                    view.adopt(&path, &text, saved.text.into(), cx);
                    if let Some(copy) = saved.copy {
                        view.explorer.error = Some(format!(
                            "{} se editó en dos sitios a la vez. La otra versión quedó en «{}».",
                            label(&path),
                            label(&copy)
                        ));
                    }
                    if let Some((_, action)) = leaving {
                        view.navigate(action, window, cx);
                    } else if view
                        .panes
                        .tabs()
                        .any(|t| t.path() == Some(&path) && t.dirty(cx))
                    {
                        // A newer revision arrived while this snapshot was being written.
                        view.write_note(path.clone(), window, cx);
                    }
                }
                if let Some(title) = view.editing.title.as_mut()
                    && title.submitted
                    && view
                        .panes
                        .tabs()
                        .any(|t| t.id == title.tab && t.path() == Some(&path))
                {
                    title.submitted = false;
                    view.rename_note(window, cx);
                    if !view.editing.renaming && std::mem::take(&mut view.editing.exit_after_rename)
                    {
                        view.navigate(Navigation::Exit, window, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn edit_title(
        &mut self,
        tab: usize,
        large: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editing.renaming {
            return;
        }
        let Some(path) = self
            .panes
            .tabs()
            .find(|t| t.id == tab)
            .and_then(Tab::path)
            .map(Path::to_owned)
        else {
            return;
        };
        // Con título propio se cambia el título; si no, el nombre del archivo.
        let title = self
            .note_text(&path, cx)
            .ok()
            .and_then(|text| header::title_of(&text));
        let custom = title.is_some();
        let name = title.map_or_else(|| note_drag::name(&path), |t| t.to_string());
        let field = cx.new(|cx| {
            let mut field = input::with_name(cx, name);
            field.placeholder = if custom {
                "Título de la hoja (vacío: el nombre del archivo)"
            } else {
                "Nombre de la hoja"
            }
            .into();
            field.bare = large;
            field.large = large;
            field
        });
        window.focus(&field.read(cx).focus_handle(cx), cx);
        self.editing.title = Some(Title {
            tab,
            large,
            submitted: false,
            custom,
            field,
            error: None,
        });
        cx.notify();
    }

    pub(super) fn leave_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let submitted = self.editing.title.as_ref().is_some_and(|t| t.submitted);
        if !self.editing.renaming && !submitted {
            self.editing.title = None;
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    fn rename_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.editing.title.as_mut() else {
            return;
        };
        if self.editing.renaming {
            return;
        }
        let Some(old) = self
            .panes
            .tabs()
            .find(|t| t.id == edit.tab)
            .and_then(Tab::path)
            .map(Path::to_owned)
        else {
            return;
        };
        if edit.custom {
            let typed = edit.field.read(cx).content.trim().to_owned();
            self.editing.title = None;
            window.focus(&self.focus, cx);
            if let Err(error) = self.set_title(&old, &typed, window, cx) {
                self.announce(error, cx);
            }
            cx.notify();
            return;
        }
        if self.editing.saving.contains(&old) {
            edit.submitted = true;
            window.focus(&self.focus, cx);
            return;
        }
        // Un SQL sigue siendo SQL al cambiarle el nombre, y una Base, Base.
        let ext = Some(old.as_path())
            .filter(|p| crate::sql::is_sql(p) || crate::bases::is_base(p))
            .and_then(Path::extension)
            .and_then(|e| e.to_str())
            .unwrap_or("md");
        let file = match controls::file_name(&edit.field.read(cx).content, ext) {
            Ok(file) => file,
            Err(e) => {
                edit.error = Some(e.to_string());
                cx.notify();
                return;
            }
        };
        let new = old.with_file_name(file);
        if new != old && self.panes.tabs().any(|tab| tab.path() == Some(&new)) {
            edit.error = Some("Ya hay una hoja abierta con ese nombre.".into());
            cx.notify();
            return;
        }
        if old == new {
            self.editing.title = None;
            window.focus(&self.focus, cx);
            cx.notify();
            return;
        }
        self.editing.timers.remove(&old);
        self.editing.renaming = true;
        window.focus(&self.focus, cx);
        let registry = self.registry_file();
        let relink = self.relink();
        let job = cx.background_executor().spawn(async move {
            let mut relinked = None;
            let result = fs::symlink_metadata(&old).and_then(|meta| {
                if !meta.is_file() {
                    return Err(io::Error::other("Hoja no disponible."));
                }
                let file = registry()?;
                let moved = yggdrasil::memory::guarded_move(&file, &old, &new, false, || {
                    storage::move_exclusive(&old, &new).inspect(|_| explorer::renamed(&old, &new))
                })?;
                if moved.is_some() {
                    relinked = relink.run(Some(&file), &old, &new);
                }
                Ok(moved)
            });
            (old, new, result, relinked)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (old, new, result, relinked) = job.await;
            this.update_in(cx, |view, window, cx| {
                view.editing.renaming = false;
                let target = if matches!(result, Ok(Some(()))) {
                    if let Some(error) = view.editing.errors.remove(&old) {
                        view.editing.errors.insert(new.clone(), error);
                    }
                    new.clone()
                } else {
                    old.clone()
                };
                match result {
                    Ok(None) => {
                        view.editing.title = None;
                        view.explorer.privacy.dialog =
                            Some(privacy::Dialog::Move(old.clone(), new.clone()));
                    }
                    Ok(Some(())) => {
                        view.editing.title = None;
                        view.apply_change(&old, Some(&new));
                        if let Some(done) = relinked {
                            view.relinked(done, window, cx);
                        }
                    }
                    Err(e) => {
                        if let Some(title) = &mut view.editing.title {
                            title.error = Some(if e.kind() == io::ErrorKind::AlreadyExists {
                                "Ese nombre ya existe.".into()
                            } else {
                                e.to_string()
                            });
                            window.focus(&title.field.read(cx).focus_handle(cx), cx);
                        }
                    }
                }
                view.schedule(target, window, cx);
                if std::mem::take(&mut view.editing.exit_after_rename) {
                    view.navigate(Navigation::Exit, window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn retry_exit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((path, action)) = self.editing.pending.take() {
            // write_note needs the original error to restore a missing file.
            w.focus(&self.focus, cx);
            self.editing.leaving = Some((path.clone(), action));
            self.write_note(path, w, cx);
        }
    }

    fn cancel_exit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.editing.pending = None;
        self.restore_lookup_focus(w, cx);
    }

    pub(super) fn edit_key(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.editing.pending.is_some() {
            if key.key == "escape" {
                self.cancel_exit(window, cx);
                cx.notify();
                return true;
            }
            // Deja pasar lo que recorre y pulsa los botones del diálogo.
            return !matches!(key.key.as_str(), "tab" | "enter" | "space");
        }
        if self.editing.renaming || self.editing.leaving.is_some() {
            return true;
        }
        if self.editing.prop.is_some() && self.draft.is_none() {
            match key.key.as_str() {
                "enter" => self.commit_prop(window, cx),
                "escape" => self.leave_prop(window, cx),
                _ => return false,
            }
            return true;
        }
        if self.editing.title.is_some() && self.draft.is_none() {
            match key.key.as_str() {
                "enter" => self.rename_note(window, cx),
                "escape" => {
                    self.editing.title = None;
                    window.focus(&self.focus, cx);
                    cx.notify();
                }
                _ => return false,
            }
            return true;
        }
        if key.modifiers.secondary(cx) && key.key == "s" && self.draft.is_none() {
            if let Some(path) = self.panes.current().path().map(Path::to_owned) {
                self.write_note(path, window, cx);
            }
            return true;
        }
        false
    }

    pub(super) fn confirmation(&self, path: &Path, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let card = div()
            .child(ui::heading("Hay cambios sin guardar"))
            .child(ui::problem(self.editing.errors[path].clone(), t))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        ui::button("discard", "Descartar", ui::Kind::Danger, true, t)
                            .on_click(cx.listener(|v, _, w, cx| v.discard(w, cx))),
                    )
                    .child(div().flex_1())
                    .child(
                        ui::button("cancel", "Cancelar", ui::Kind::Plain, true, t).on_click(
                            cx.listener(|v, _, w, cx| {
                                v.cancel_exit(w, cx);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        ui::button("retry", "Reintentar", ui::Kind::Primary, true, t).on_click(
                            cx.listener(|v, _, w, cx| {
                                v.retry_exit(w, cx);
                            }),
                        ),
                    ),
            );
        ui::modal("unsaved", "Hay cambios sin guardar", card, t)
    }

    /// Ruta, nombre editable y estado del documento.
    fn document_bar(&self, tab: &Tab, path: &Path, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let id = tab.id;
        let title = self.shown_name(path);
        let bar = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(16.))
            .h(px(44.))
            .px(px(20.))
            .text_size(px(13.))
            .text_color(t.muted);
        let mut trail = div().flex_1().min_w_0().flex().items_center().gap(px(7.));
        // Una nota ya lleva su nombre en grande encima del texto, también para renombrarla:
        // aquí ese nombre solo lleva a la hoja en el listado.
        let big_title = tab.editor.is_some() && !tab.is_base() && !tab.is_sql();
        // Cada tramo se pulsa para verlo en el listado.
        trail = trail.children(self.trail(id, path, big_title.then(|| title.clone()), cx));
        if !big_title {
            trail = trail.child(div().flex_none().text_color(t.faint).child("/"));
        }
        trail = if big_title {
            trail
        } else if let Some(edit) = self
            .editing
            .title
            .as_ref()
            .filter(|e| e.tab == id && !e.large)
        {
            trail
                .child(
                    div()
                        .w(px(280.))
                        .flex_none()
                        .on_mouse_down_out(cx.listener(|v, _, w, cx| v.leave_title(w, cx)))
                        .child(edit.field.clone()),
                )
                .children(
                    edit.error
                        .clone()
                        .map(|e| ui::problem(e, t).flex_1().min_w_0()),
                )
        } else {
            let hover = t.hover;
            trail.child(
                div()
                    .id("title")
                    .role(Role::Button)
                    .aria_label("Renombrar la hoja")
                    .min_w_0()
                    .truncate()
                    .mx(px(-5.))
                    .px(px(5.))
                    .py(px(2.))
                    .rounded(t.round(6.))
                    .text_color(t.text)
                    .font_weight(FontWeight::MEDIUM)
                    .cursor(CursorStyle::IBeam)
                    .child(motion::hover(hover, 6.))
                    .tooltip(ui::hint("Renombrar", None))
                    .child(title.clone())
                    .on_click(cx.listener(move |v, _, w, cx| v.edit_title(id, false, w, cx))),
            )
        };
        let words = tab.editor.as_ref().map_or(0, |editor| {
            // Las etiquetas de los efectos no son palabras del texto.
            crate::input::visual::without_effects(editor.read(cx).words())
                .split_whitespace()
                .filter(|word| word.chars().any(char::is_alphanumeric))
                .count()
        });
        let count = match words {
            0 => String::new(),
            1 => "1 palabra".into(),
            _ => format!("{words} palabras"),
        };
        // «Guardado» es lo normal: solo el fallo merece llamar la atención.
        let state = if self.editing.failed(path) {
            div().text_color(t.danger).child("Sin guardar")
        } else if tab.dirty(cx) || self.editing.saving.contains(path) {
            div().child("Guardando…")
        } else {
            div().child("Guardado")
        };
        let raw = tab
            .editor
            .as_ref()
            .is_some_and(|editor| editor.read(cx).raw());
        let previewing = tab.preview.is_some();
        if tab.is_base() {
            let table = tab.base.is_some();
            let modes = div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(
                    ui::icon_button(("base-table", id), "table", "Tabla", None, t)
                        .aria_selected(table)
                        .when(table, |d| d.bg(t.active))
                        .on_click(cx.listener(move |v, _, w, cx| v.show_base(id, true, w, cx))),
                )
                .child(
                    ui::icon_button(("base-yaml", id), "code", "YAML", None, t)
                        .aria_selected(!table)
                        .when(!table, |d| d.bg(t.active))
                        .on_click(cx.listener(move |v, _, w, cx| v.show_base(id, false, w, cx))),
                );
            return bar.child(trail).child(state.flex_none()).child(modes);
        }
        if tab.is_sql() {
            let diagram = tab.schema.is_some();
            let modes = div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(
                    ui::icon_button(("sql-code", id), "code", "Código", None, t)
                        .aria_selected(!diagram)
                        .when(!diagram, |d| d.bg(t.active))
                        .on_click(cx.listener(move |v, _, w, cx| v.show_schema(id, false, w, cx))),
                )
                .child(
                    ui::icon_button(
                        ("sql-diagram", id),
                        "table",
                        "Diagrama",
                        Some(format!("{}+Mayús+G", input::shortcut("secondary"))),
                        t,
                    )
                    .aria_selected(diagram)
                    .when(diagram, |d| d.bg(t.active))
                    .on_click(cx.listener(move |v, _, w, cx| v.show_schema(id, true, w, cx))),
                )
                .children(self.plugin_tools(crate::plugins::manifest::Place::Sql, id, cx));
            return bar.child(trail).child(state.flex_none()).child(modes);
        }
        let modes = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(
                ui::icon_button(("raw", id), "code", "Markdown puro", None, t)
                    .aria_selected(raw)
                    .when(raw, |d| d.bg(t.active))
                    .on_click(cx.listener(move |v, _, w, cx| v.toggle_raw(id, w, cx))),
            )
            .when(raw, |d| {
                d.child(
                    ui::icon_button(("preview", id), "split-right", "Vista previa", None, t)
                        .aria_selected(previewing)
                        .when(previewing, |d| d.bg(t.active))
                        .on_click(cx.listener(move |v, _, w, cx| v.toggle_preview(id, w, cx))),
                )
            })
            .child(
                ui::icon_button(
                    ("outline", id),
                    "outline",
                    "Esquema de la hoja",
                    Some(ui::keys("Mayús+O")),
                    t,
                )
                .aria_selected(self.kit.outline)
                .when(self.kit.outline, |d| d.bg(t.active))
                .on_click(cx.listener(|v, _, _, cx| v.toggle_outline(cx))),
            )
            .child({
                let marked = self.is_marked(path);
                ui::icon_button(
                    ("bookmark", id),
                    "bookmark",
                    if marked {
                        "Quitar de marcadores"
                    } else {
                        "Añadir a marcadores"
                    },
                    Some(ui::keys("Mayús+B")),
                    t,
                )
                .aria_selected(marked)
                .when(marked, |d| d.bg(t.active))
                .on_click(cx.listener(|v, _, _, cx| v.bookmark_current(cx)))
            })
            .children(self.plugin_tools(crate::plugins::manifest::Place::Note, id, cx));
        bar.child(trail)
            .child(div().flex_none().child(count))
            .child(state.flex_none())
            .child(modes)
    }

    /// Cambia la nota de la pestaña `id` entre el editor por bloques y el Markdown puro.
    fn toggle_raw(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self
            .panes
            .tabs()
            .find(|tab| tab.id == id)
            .and_then(|tab| tab.editor.clone())
        else {
            return;
        };
        let on = !editor.read(cx).raw();
        editor.update(cx, |editor, cx| editor.set_raw(on, cx));
        if on && input::preview_default() {
            self.open_preview(id, window, cx);
        } else if let Some(tab) = self.panes.tabs_mut().find(|tab| tab.id == id) {
            tab.preview = None;
        }
        cx.notify();
    }

    /// Enseña la Base de la pestaña `id` como tabla (`on`) o como YAML. La tabla se
    /// suelta al volver al YAML.
    pub(super) fn show_base(
        &mut self,
        id: usize,
        on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.panes.tabs_mut().find(|tab| tab.id == id) else {
            return;
        };
        let Some(editor) = tab.editor.clone().filter(|_| tab.is_base()) else {
            return;
        };
        if !on {
            if tab.base.take().is_some() {
                self.trim_soon(window, cx);
            }
            window.focus(&editor.read(cx).focus_handle(cx), cx);
            cx.notify();
            return;
        }
        if tab.base.is_some() {
            return;
        }
        let (root, text) = (self.vault.path.clone(), editor.read(cx).content.clone());
        let view = cx.new(|cx| bases_view::BasesView::new(root, text, cx));
        let events = cx.subscribe_in(
            &view,
            window,
            move |view, base, event, window, cx| match event {
                bases_view::BaseEvent::Open(path) => view.open_in_tab(path.clone(), window, cx),
                bases_view::BaseEvent::Edit { path, key, value } => {
                    let result = view
                        .set_note_property(path, key, value.as_ref(), window, cx)
                        .map(|()| value.clone());
                    base.update(cx, |base, cx| base.edited(path, key, result, window, cx));
                }
                bases_view::BaseEvent::Rewrite(text) => {
                    editor.update(cx, |field, cx| field.replace_all(text.clone(), window, cx));
                }
                bases_view::BaseEvent::New { dir, name, props } => {
                    let result = view.new_note_with(dir, name, props, cx);
                    base.update(cx, |base, cx| base.created(result, cx));
                }
            },
        );
        let focus = view.read(cx).focus_handle().clone();
        let Some(tab) = self.panes.tabs_mut().find(|tab| tab.id == id) else {
            return;
        };
        tab.base = Some((view, events));
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Enseña el archivo SQL de la pestaña `id` como diagrama (`on`) o como código.
    /// La vista solo se crea al pedirla, y se suelta al volver al código.
    pub(super) fn show_schema(
        &mut self,
        id: usize,
        on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.panes.tabs_mut().find(|tab| tab.id == id) else {
            return;
        };
        let Some(editor) = tab.editor.clone().filter(|_| tab.is_sql()) else {
            return;
        };
        if !on {
            tab.schema = None;
            window.focus(&editor.read(cx).focus_handle(cx), cx);
            cx.notify();
            return;
        }
        if tab.schema.is_some() {
            return;
        }
        let file = tab.path().map(|p| crate::mcp::inside(&self.vault.path, p));
        let map = cx.new(schema_map::SchemaMap::new);
        let target = editor.clone();
        let events = cx.subscribe_in(
            &map,
            window,
            move |view, _, event, window, cx| match event {
                schema_map::SchemaEvent::Edit(edit) => {
                    let text = target.read(cx).content.to_string();
                    match crate::sql::edit::apply(&text, edit) {
                        Ok(new) => {
                            target.update(cx, |field, cx| field.replace_all(new, window, cx))
                        }
                        Err(e) => view.announce(e.to_string(), cx),
                    }
                }
                schema_map::SchemaEvent::Step(forward) => {
                    target.update(cx, |field, cx| field.step_back(*forward, window, cx))
                }
                schema_map::SchemaEvent::Plugin { plugin, id, value } => {
                    let mut value = value.clone();
                    value["path"] = file.clone().into();
                    view.run_plugin_command(plugin.clone(), id.clone(), value, window, cx)
                }
                // Solo lo emite el diagrama de la bóveda.
                schema_map::SchemaEvent::FileEdit(..) => {}
            },
        );
        let text = editor.read(cx).content.clone();
        map.update(cx, |map, cx| map.set_text(text, cx));
        let focus = map.read(cx).focus_handle().clone();
        window.focus(&focus, cx);
        tab.schema = Some((map, events));
        cx.notify();
    }

    /// Suelta memoria un momento después de cerrar algo: si se cierran varias cosas
    /// seguidas, se hace una sola vez al final.
    pub(super) fn trim_soon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing.trim = Some(cx.spawn_in(window, async move |_, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            cx.update(|window, _| crate::trim::release(window)).ok();
        }));
    }

    /// Muestra u oculta la vista previa de la pestaña `id`.
    fn toggle_preview(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.panes.tabs_mut().find(|tab| tab.id == id) else {
            return;
        };
        if tab.preview.take().is_none() {
            self.open_preview(id, window, cx);
        } else {
            self.trim_soon(window, cx);
        }
        cx.notify();
    }

    pub(super) fn document(&self, tab: &Tab, path: &Path, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        tab.sync_scroll();
        let id = tab.id;
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.document_bar(tab, path, cx))
            .when_some(self.editing.errors.get(path), |d, error| {
                let retry = path.to_owned();
                let action = if self.editing.gone(path) {
                    "Restaurar hoja"
                } else {
                    "Reintentar"
                };
                d.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .mx(px(20.))
                        .mb(px(8.))
                        .pl(px(14.))
                        .pr(px(6.))
                        .py(px(6.))
                        .rounded(t.round(8.))
                        .border_1()
                        .border_color(t.danger.opacity(0.5))
                        .child(ui::problem(error.clone(), t).flex_1().min_w_0())
                        .child(
                            ui::button("retry", action, ui::Kind::Plain, true, t).on_click(
                                cx.listener(move |v, _, w, cx| v.write_note(retry.clone(), w, cx)),
                            ),
                        ),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    // En un panel estrecho no caben la hoja y su esquema: el esquema pasa a otra
                    // fila, que no se ve, y la hoja conserva su ancho.
                    .when(self.kit.outline, |d| d.flex_wrap().overflow_hidden())
                    .when_some(tab.schema.as_ref(), |d, (schema, _)| {
                        d.child(div().flex_1().min_w_0().h_full().child(schema.clone()))
                    })
                    .when_some(tab.base.as_ref(), |d, (base, _)| {
                        d.child(div().flex_1().min_w_0().h_full().child(base.clone()))
                    })
                    .when(tab.schema.is_none() && tab.base.is_none(), |d| {
                        // La barra vertical solo se ve con el cursor encima del borde derecho.
                        d.child(
                            div()
                                .relative()
                                .flex()
                                .flex_1()
                                .when(self.kit.outline, |d| d.flex_basis(px(320.)))
                                .min_w_0()
                                .h_full()
                                .child(self.note_column(tab, path, cx))
                                .child(
                                    div()
                                        .absolute()
                                        .top(px(4.))
                                        .bottom(px(4.))
                                        .right(px(2.))
                                        .w(px(10.))
                                        .child(crate::scrollbar::bar(
                                            ("note-scrollbar", id),
                                            &tab.scroll,
                                            crate::scrollbar::Axis::Vertical,
                                            true,
                                            t,
                                        )),
                                ),
                        )
                    })
                    .children(
                        tab.preview
                            .clone()
                            .filter(|_| tab.schema.is_none() && tab.base.is_none())
                            .map(|preview| {
                                div()
                                    .id(("preview", id))
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&tab.preview_scroll)
                                    .border_l_1()
                                    .border_color(t.line)
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .pt(px(24.))
                                            .pb(px(120.))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .max_w(theme::column(cx))
                                                    .child(preview),
                                            ),
                                    )
                            }),
                    )
                    .when(tab.schema.is_none() && tab.base.is_none(), |d| {
                        d.children(self.outline_panel(tab, cx))
                    }),
            )
    }

    /// La nota que se edita, con su cabecera y las notas que la enlazan.
    fn note_column(&self, tab: &Tab, path: &Path, cx: &Context<Self>) -> Stateful<Div> {
        let id = tab.id;
        div()
            .id(("body", id))
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&tab.scroll)
            .child(motion::rise(
                ("opened", tab.opened),
                210,
                9.,
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .pb(px(120.))
                    .child(self.header(tab, path, cx))
                    .child(
                        div()
                            .w_full()
                            .max_w(theme::column(cx))
                            .children(tab.editor.clone()),
                    )
                    .children(self.backlinks(tab, path, cx)),
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, delay, fs, io, persist};

    #[test]
    fn autosave_caps_continuous_typing() {
        assert_eq!(delay(Duration::ZERO), Duration::from_millis(700));
        assert_eq!(
            delay(Duration::from_millis(4800)),
            Duration::from_millis(200)
        );
        assert_eq!(delay(Duration::from_secs(6)), Duration::ZERO);
    }

    #[test]
    fn old_snapshot_cannot_replace_new_revision() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Nota.md");
        fs::write(&path, "")?;
        persist(&path, "", "uno")?;
        persist(&path, "uno", "uno\ndos")?;
        assert!(persist(&path, "uno", "atrasado").is_err());
        assert_eq!(fs::read_to_string(path)?, "uno\ndos");
        Ok(())
    }

    #[test]
    fn preserves_markdown_and_detects_external_changes() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Plan.md");
        let source = "## Día  \r\n\r\n**Avances** y `código`\r\n";
        fs::write(&path, "base")?;
        persist(&path, "base", source)?;
        assert_eq!(fs::read_to_string(&path)?, source);
        fs::write(&path, "externo")?;
        assert!(persist(&path, source, "otro").is_err());
        assert_eq!(fs::read_to_string(&path)?, "externo");
        fs::remove_file(&path)?;
        assert!(persist(&path, source, "nuevo").is_err());
        assert!(!path.exists());
        Ok(())
    }

    #[test]
    fn global_navigation_conflict_keeps_origin_until_retry() -> yggdrasil::memory::Result<()> {
        use yggdrasil::{
            memory::Engine,
            storage::{self, Scope, Vault},
        };
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("vaults.json");
        let a = Vault::new(dir.path().join("A"), Scope::Global);
        let b = Vault::new(dir.path().join("B"), Scope::Global);
        for v in [&a, &b] {
            fs::create_dir(&v.path)?;
            storage::register(&file, v)?;
        }
        let path = a.path.join("Nota.md");
        fs::write(&path, "base")?;
        fs::write(b.path.join("Plan.md"), "pendiente")?;
        let (engine, _) = Engine::start(file)?;
        let session = engine.activate(a.id);
        let r = session
            .search("pendiente".into(), 1)
            .wait()?
            .hits
            .remove(0)
            .reference;
        fs::write(&path, "externo")?;
        assert!(persist(&path, "base", "borrador").is_err());
        assert_eq!(fs::read_to_string(&path)?, "externo");
        assert!(session.locate(r.clone())?.is_some());
        fs::write(&path, "base")?;
        persist(&path, "base", "borrador")?;
        let (_, dest) = session.destination(r)?.unwrap();
        assert!(session.preview_arrival(dest)?.is_some());
        assert_eq!(fs::read_to_string(&path)?, "borrador");
        Ok(())
    }
}

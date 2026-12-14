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
    Open(PathBuf),
    Exit,
    Switch(PathBuf, Vec<Entry>),
    Change(PathBuf, Option<PathBuf>),
}

struct Title {
    tab: usize,
    submitted: bool,
    field: Entity<input::TextInput>,
    error: Option<String>,
}

#[derive(Default)]
pub(super) struct Editing {
    pub pending: Option<(PathBuf, Navigation)>,
    title: Option<Title>,
    saving: HashSet<PathBuf>,
    timers: HashMap<PathBuf, (Instant, Task<()>)>,
    errors: HashMap<PathBuf, String>,
    exit_after_rename: bool,
    pub renaming: bool,
    pub leaving: Option<(PathBuf, Navigation)>,
}

pub(super) fn verify(path: &Path, base: &str) -> io::Result<fs::Permissions> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || fs::read(path)? != base.as_bytes() {
        return Err(io::Error::other(
            "El archivo cambió fuera de Yggdrasil. Se conserva tu borrador.",
        ));
    }
    Ok(meta.permissions())
}

fn persist(path: &Path, base: &str, text: &str) -> io::Result<()> {
    let permissions = verify(path, base)?;
    if permissions.readonly() {
        return Err(io::Error::other("El archivo es de solo lectura."));
    }
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    temp.write_all(text.as_bytes())?;
    temp.as_file().set_permissions(permissions)?;
    temp.as_file().sync_all()?;
    verify(path, base)?;
    temp.persist(path)?;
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
        let editor = cx.new(|cx| input::TextInput::markdown(content, tab.scroll.clone(), cx));
        let focus = editor.read(cx).focus_handle(cx);
        cx.subscribe_in(
            &editor,
            window,
            |view, source, _: &input::Edited, window, cx| {
                let path = view
                    .panes
                    .tabs()
                    .find(|tab| tab.editor.as_ref() == Some(source))
                    .and_then(Tab::path)
                    .map(Path::to_owned);
                if let Some(path) = path {
                    let text = source.read(cx).content.clone();
                    for tab in view.panes.tabs_mut().filter(|t| t.path() == Some(&path)) {
                        tab.read_id += 1;
                        if let Some(other) = &tab.editor
                            && other != source
                        {
                            other.update(cx, |field, cx| field.sync(text.clone(), cx));
                        }
                    }
                    view.schedule(path, window, cx);
                    cx.notify();
                }
            },
        )
        .detach();
        tab.editor = Some(editor);
        if created {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    fn schedule(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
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
        if !matches!(action, Navigation::Change(_, Some(_))) {
            window.focus(&self.focus, cx);
        }
        if self.editing.errors.contains_key(&path) && matches!(action, Navigation::Change(..)) {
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
            Navigation::Change(path, _) => {
                return (self.editing.saving.contains(path)
                    || self
                        .panes
                        .tabs()
                        .any(|t| t.path() == Some(path) && t.dirty(cx)))
                .then(|| path.clone());
            }
            Navigation::Switch(..) | Navigation::Exit => {
                return self
                    .panes
                    .tabs()
                    .find(|t| {
                        t.dirty(cx) || t.path().is_some_and(|p| self.editing.saving.contains(p))
                    })?
                    .path()
                    .map(Path::to_owned);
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
        if self.explorer.busy || self.draft.as_ref().is_some_and(|d| d.saving) {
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
        if self.editing.leaving.is_some() || self.editing.pending.is_some() {
            return false;
        }
        if let Some(path) = self.needs_flush(&Navigation::Exit, cx) {
            self.flush(path, Navigation::Exit, window, cx);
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
        if self.editing.leaving.is_some() || self.editing.pending.is_some() {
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
        match action {
            Navigation::Close(id, index) => self.panes.close(id, index),
            Navigation::Open(path) => self.select(path, window, cx),
            Navigation::Switch(root, entries) => self.replace_session(root, entries, window, cx),
            Navigation::Change(path, new) => self.change_note(path, new, window, cx),
            Navigation::Exit => unreachable!(),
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
        if !tab.dirty(cx) {
            return;
        }
        let base = tab.note.as_ref().unwrap().1.clone();
        let text = tab.editor.as_ref().unwrap().read(cx).content.clone();
        self.editing.saving.insert(path.clone());
        self.editing.errors.remove(&path);
        cx.notify();
        let job = cx.background_executor().spawn(async move {
            let result = persist(&path, &base, &text);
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
                if let Err(e) = result {
                    view.editing.errors.insert(
                        path.clone(),
                        format!("No se pudo guardar {}. {e}", label(&path)),
                    );
                    if matches!(leaving, Some((_, Navigation::Change(..)))) {
                        view.explorer.error = view.editing.errors.get(&path).cloned();
                    } else if leaving.is_some() {
                        view.editing.pending = leaving;
                    }
                } else {
                    for tab in view.panes.tabs_mut().filter(|t| t.path() == Some(&path)) {
                        tab.note = Some((path.clone(), text.clone()));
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
        if self.editing.saving.contains(&old) {
            edit.submitted = true;
            window.focus(&self.focus, cx);
            return;
        }
        let file = match controls::note_name(&edit.field.read(cx).content) {
            Ok(file) => file,
            Err(e) => {
                edit.error = Some(e.to_string());
                cx.notify();
                return;
            }
        };
        let new = old.with_file_name(file);
        if new != old && self.panes.tabs().any(|tab| tab.path() == Some(&new)) {
            edit.error = Some("Ya hay una nota abierta con ese nombre.".into());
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
        let job = cx.background_executor().spawn(async move {
            let result = fs::symlink_metadata(&old).and_then(|meta| {
                if !meta.is_file() {
                    return Err(io::Error::other("Nota no disponible."));
                }
                storage::move_exclusive(&old, &new)
            });
            (old, new, result)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (old, new, result) = job.await;
            this.update_in(cx, |view, window, cx| {
                view.editing.renaming = false;
                let target = if result.is_ok() {
                    if let Some(error) = view.editing.errors.remove(&old) {
                        view.editing.errors.insert(new.clone(), error);
                    }
                    new.clone()
                } else {
                    old.clone()
                };
                match result {
                    Ok(()) => {
                        view.editing.title = None;
                        view.apply_change(&old, Some(&new));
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

    pub(super) fn edit_key(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.editing.pending.is_some() {
            if key.key == "escape" {
                self.editing.pending = None;
                cx.notify();
            }
            return true;
        }
        if self.editing.renaming || self.editing.leaving.is_some() {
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
        if key.modifiers.control && key.key == "s" && self.draft.is_none() {
            if let Some(path) = self.panes.current().path().map(Path::to_owned) {
                self.write_note(path, window, cx);
            }
            return true;
        }
        false
    }

    pub(super) fn confirmation(&self, path: &Path, cx: &Context<Self>) -> Div {
        let button = |name: &'static str| {
            div()
                .id(name)
                .rounded_md()
                .bg(rgb(0x344748))
                .py_2()
                .px_3()
                .cursor_pointer()
                .hover(|s| s.opacity(0.8))
                .child(name)
        };
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000099))
            .child(
                div()
                    .rounded_xl()
                    .p_6()
                    .bg(rgb(0x233134))
                    .flex()
                    .flex_col()
                    .gap_4()
                    .max_w_full()
                    .child(self.editing.errors[path].clone())
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(0xb4c7c6))
                            .child(path.display().to_string()),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .text_sm()
                            .child(button("Cancelar").on_click(cx.listener(|v, _, _, cx| {
                                v.editing.pending = None;
                                cx.notify();
                            })))
                            .child(
                                button("Descartar")
                                    .on_click(cx.listener(|v, _, w, cx| v.discard(w, cx))),
                            )
                            .child(
                                button("Reintentar")
                                    .bg(rgb(0x92e3ba))
                                    .text_color(rgb(0x102a23))
                                    .on_click(cx.listener(|v, _, w, cx| {
                                        if let Some((path, action)) = v.editing.pending.take() {
                                            v.editing.errors.remove(&path);
                                            v.flush(path, action, w, cx);
                                        }
                                    })),
                            ),
                    ),
            )
    }

    pub(super) fn document(&self, tab: &Tab, path: &Path, cx: &Context<Self>) -> Div {
        let title = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let id = tab.id;
        let target = path.to_owned();
        let saving = self.editing.saving.contains(path);
        let mut header = div().flex().items_center().gap_3().mb_5();
        if let Some(edit) = self.editing.title.as_ref().filter(|t| t.tab == id) {
            header = header.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .on_mouse_down_out(cx.listener(|v, _, window, cx| {
                        if !v.editing.renaming
                            && !v
                                .editing
                                .title
                                .as_ref()
                                .is_some_and(|title| title.submitted)
                        {
                            v.editing.title = None;
                            window.focus(&v.focus, cx);
                            cx.notify();
                        }
                    }))
                    .child(edit.field.clone())
                    .when_some(edit.error.clone(), |d, e| {
                        d.child(div().text_sm().text_color(rgb(0xffb9a9)).child(e))
                    }),
            );
        } else {
            header = header.child(
                div()
                    .id("title")
                    .flex_1()
                    .min_w_0()
                    .text_2xl()
                    .font_weight(FontWeight::BOLD)
                    .cursor(CursorStyle::IBeam)
                    .child(title.clone())
                    .on_click(cx.listener(move |v, _, w, cx| {
                        if v.editing.renaming {
                            return;
                        }
                        let field = cx.new(|cx| input::with_name(cx, title.clone()));
                        w.focus(&field.read(cx).focus_handle(cx), cx);
                        v.editing.title = Some(Title {
                            tab: id,
                            submitted: false,
                            field,
                            error: None,
                        });
                        cx.notify();
                    })),
            );
        }
        header = header.child(
            div()
                .id("save")
                .rounded_md()
                .bg(rgb(0x273b3b))
                .text_sm()
                .px_3()
                .py_2()
                .child(if saving {
                    "Guardando…"
                } else if tab.dirty(cx) {
                    "Guardar"
                } else {
                    "Guardado"
                })
                .when(tab.dirty(cx) && !saving, |d| {
                    d.cursor_pointer().text_color(rgb(0x92e3ba)).on_click(
                        cx.listener(move |v, _, w, cx| v.write_note(target.clone(), w, cx)),
                    )
                })
                .when(!tab.dirty(cx), |d| d.opacity(0.6)),
        );
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id(("body", id))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&tab.scroll)
                    .p_6()
                    .child(header)
                    .children(tab.editor.clone()),
            )
            .when_some(self.editing.errors.get(path), |d, error| {
                let retry = path.to_owned();
                d.child(
                    div()
                        .id(("retry", id))
                        .flex_none()
                        .p_2()
                        .bg(rgb(0x34282a))
                        .text_sm()
                        .text_color(rgb(0xffb9a9))
                        .cursor_pointer()
                        .child(format!("{error}  ·  Reintentar"))
                        .on_click(
                            cx.listener(move |v, _, w, cx| v.write_note(retry.clone(), w, cx)),
                        ),
                )
            })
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
}

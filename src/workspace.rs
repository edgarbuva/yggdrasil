mod controls;
mod editing;
mod explorer;
mod note_drag;
mod panes;
use super::*;
use editing::Navigation;
use panes::Panes;
use std::{collections::HashMap, fs, io, path::Path};

struct Entry {
    path: PathBuf,
    folder: bool,
}

fn list(dir: &Path) -> io::Result<Vec<Entry>> {
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Err(io::Error::other("La ruta no es una carpeta disponible."));
    }
    let mut entries = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = item?;
        let kind = item.file_type()?;
        let path = item.path();
        if kind.is_dir() || (kind.is_file() && path.extension().is_some_and(|ext| ext == "md")) {
            entries.push(Entry {
                path,
                folder: kind.is_dir(),
            });
        }
    }
    entries.sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| a.path.cmp(&b.path)));
    Ok(entries)
}

fn label(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl Home {
    pub(super) fn open_vault(
        &mut self,
        path: PathBuf,
        initial: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) {
        if self.busy || self.rename.is_some() {
            return;
        }
        if let Some(owner) = self.owner {
            if owner
                .update(cx, |view, w, cx| {
                    w.activate_window();
                    view.switch(path.clone(), w, cx);
                })
                .is_ok()
            {
                self.menu = None;
                cx.defer(move |cx| {
                    initial
                        .update(cx, |_, window, _| window.remove_window())
                        .ok();
                });
                return;
            }
            self.owner = None;
        }
        self.busy = true;
        self.menu = None;
        self.retry_open = None;
        self.vault_error = None;
        cx.notify();
        let root = path.clone();
        let read = cx.background_executor().spawn(async move { list(&root) });
        cx.spawn(async move |this, cx| {
            let result = match read.await {
                Err(e) => Err(e.to_string()),
                Ok(entries) => {
                    if this.upgrade().is_none() {
                        return;
                    }
                    let root = path.clone();
                    let opening = cx.update(|cx| {
                        let bounds = Bounds::centered(None, size(px(1100.), px(720.)), cx);
                        cx.open_window(
                            WindowOptions {
                                #[cfg(target_os = "linux")]
                                window_decorations: Some(WindowDecorations::Client),
                                titlebar: Some(TitlebarOptions {
                                    title: Some(format!("{} · Yggdrasil", label(&root)).into()),
                                    ..Default::default()
                                }),
                                window_bounds: Some(WindowBounds::Windowed(bounds)),
                                ..Default::default()
                            },
                            move |window, cx| {
                                let focus = cx.focus_handle();
                                window.focus(&focus, cx);
                                let view = cx.new(|_| Workspace {
                                    editing: Default::default(),
                                    explorer: Default::default(),
                                    focus,
                                    root,
                                    entries,
                                    panes: Panes::default(),
                                    branches: HashMap::new(),
                                    menu: None,
                                    draft: None,
                                });
                                let weak = view.downgrade();
                                window.on_window_should_close(cx, move |window, cx| {
                                    weak.update(cx, |view, cx| view.allow_exit(window, cx))
                                        .unwrap_or(true)
                                });
                                view
                            },
                        )
                    });
                    match opening.await {
                        Ok(handle) => handle
                            .update(cx, |_, window, _| window.activate_window())
                            .map_err(|e| e.to_string()),
                        Err(error) => Err(error.to_string()),
                    }
                }
            };
            match result {
                Ok(()) => {
                    initial
                        .update(cx, |_, window, _| window.remove_window())
                        .ok();
                }
                Err(error) => {
                    this.update(cx, |home, cx| {
                        home.busy = false;
                        home.vault_error =
                            Some(format!("No se pudo abrir {}. {error}", path.display()));
                        home.retry_open = Some(path);
                        cx.notify();
                    })
                    .ok();
                }
            }
        })
        .detach();
    }
}

enum Branch {
    Loading,
    Open(Vec<Entry>),
    Failed(String),
}

pub(super) struct Workspace {
    explorer: explorer::Explorer,
    pub(super) root: PathBuf,
    entries: Vec<Entry>,
    branches: HashMap<PathBuf, Branch>,
    panes: Panes,
    focus: FocusHandle,
    menu: Option<usize>,
    draft: Option<controls::Draft>,
    editing: editing::Editing,
}

impl Workspace {
    fn toggle(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        match self.branches.get(&path) {
            Some(Branch::Loading) => return,
            Some(Branch::Open(_)) => {
                self.branches.remove(&path);
                cx.notify();
                return;
            }
            _ => {}
        }
        let epoch = self.explorer.branch_id;
        self.branches.insert(path.clone(), Branch::Loading);
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let result = list(&path);
            (path, result)
        });
        cx.spawn(async move |this, cx| {
            let (path, result) = task.await;
            this.update(cx, |view, cx| {
                if epoch != view.explorer.branch_id
                    || !matches!(view.branches.get(&path), Some(Branch::Loading))
                {
                    return;
                }
                let branch = match result {
                    Ok(entries) => Branch::Open(entries),
                    Err(e) => Branch::Failed(e.to_string()),
                };
                view.branches.insert(path, branch);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn select(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let epoch = self.explorer.epoch;
        let tab = self.panes.current();
        tab.read_id += 1;
        let id = tab.read_id;
        let target = tab.id;
        window.focus(&self.focus, cx);
        tab.error = None;
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let result = fs::symlink_metadata(&path).and_then(|meta| {
                if !meta.is_file() {
                    return Err(io::Error::other("Nota no disponible."));
                }
                fs::read_to_string(&path)
            });
            (path, result)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (path, result) = task.await;
            this.update_in(cx, |view, window, cx| {
                if view.explorer.epoch == epoch
                    && view.panes.tabs().any(|t| t.id == target && t.read_id == id)
                {
                    view.install(target, path, result, false, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }
}

impl Render for Workspace {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x121c20))
            .text_color(rgb(0xeef6f2));
        #[cfg(target_os = "linux")]
        let frame = frame.child(titlebar(
            true,
            _window,
            cx.listener(|view, _, window, cx| view.navigate(Navigation::Exit, window, cx)),
        ));
        let sidebar = div()
            .w(relative(0.25))
            .max_w(px(340.))
            .min_w(px(160.))
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(0x282829))
            .text_color(rgb(0xd4d4d8))
            .border_r_1()
            .border_color(rgb(0x344748))
            .child(self.tree_header(cx))
            .child(
                div()
                    .id("tree")
                    .overflow_y_scroll()
                    .min_h_0()
                    .flex_1()
                    .px(px(6.))
                    .py_1()
                    .text_sm()
                    .when(self.entries.is_empty(), |d| {
                        d.child(div().p_3().text_color(rgb(0xb4c7c6)).child("Bóveda vacía"))
                    })
                    .child(self.tree(&self.entries, cx)),
            )
            .child(self.footer(cx));
        frame
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(sidebar)
                    .child(self.layout(&self.panes.layout, cx)),
            )
            .child(self.explorer_overlay(cx))
            .when_some(self.draft.as_ref(), |d, draft| {
                d.child(self.dialog(draft, cx))
            })
            .when(self.editing.leaving.is_some(), |d| {
                d.child(div().absolute().inset_0().occlude())
            })
            .when_some(self.editing.pending.as_ref(), |d, pending| {
                d.child(self.confirmation(&pending.0, cx))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{Path, fs, io, list, panes::Tab};

    #[test]
    fn list_only_direct_folders_and_markdown() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path();
        assert!(list(dir)?.is_empty());
        fs::create_dir(dir.join("Plan"))?;
        fs::write(dir.join("Plan/Hoy.md"), "Hoy")?;
        fs::write(dir.join("A.md"), "A")?;
        fs::write(dir.join("foto.jpg"), "")?;
        fs::write(dir.join("B.MD"), "")?;
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir, dir.join("ciclo"))?;
            std::os::unix::fs::symlink(dir.join("A.md"), dir.join("enlace.md"))?;
        }
        let entries = list(dir)?;
        assert_eq!(entries.len(), 2);
        assert!(entries[0].folder);
        assert_eq!(list(&entries[0].path)?[0].path, dir.join("Plan/Hoy.md"));
        assert_eq!(entries[1].path, dir.join("A.md"));
        assert!(list(&dir.join("ausente")).is_err());
        Ok(())
    }

    #[test]
    fn latest_selection_wins_and_failure_preserves_note() {
        let mut view = Tab {
            read_id: 2,
            ..Default::default()
        };
        view.finish_read(2, "Actual.md".into(), Ok("texto".into()));
        view.finish_read(1, "Anterior.md".into(), Ok("viejo".into()));
        view.finish_read(1, "Anterior.md".into(), Err(io::Error::other("tarde")));
        assert!(view.error.is_none());
        view.read_id = 3;
        view.finish_read(3, "Falla.md".into(), Err(io::Error::other("ilegible")));
        assert!(view.error.unwrap().contains("Falla.md"));
        let (path, body) = view.note.unwrap();
        assert_eq!(path, Path::new("Actual.md"));
        assert_eq!(body.as_ref(), "texto");
    }
}

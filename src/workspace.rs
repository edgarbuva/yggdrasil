use super::*;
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
                            move |_, cx| {
                                cx.new(|_| Workspace {
                                    root,
                                    entries,
                                    ..Default::default()
                                })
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

#[derive(Default)]
struct Workspace {
    root: PathBuf,
    entries: Vec<Entry>,
    branches: HashMap<PathBuf, Branch>,
    note: Option<(PathBuf, SharedString)>,
    read_id: u64,
    error: Option<String>,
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
        self.branches.insert(path.clone(), Branch::Loading);
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let result = list(&path);
            (path, result)
        });
        cx.spawn(async move |this, cx| {
            let (path, result) = task.await;
            this.update(cx, |view, cx| {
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

    fn select(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.read_id += 1;
        let id = self.read_id;
        self.error = None;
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
        cx.spawn(async move |this, cx| {
            let (path, result) = task.await;
            this.update(cx, |view, cx| {
                view.finish_read(id, path, result);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn finish_read(&mut self, id: u64, path: PathBuf, result: io::Result<String>) {
        if id != self.read_id {
            return;
        }
        match result {
            Ok(text) => self.note = Some((path, text.into())),
            Err(e) => self.error = Some(format!("{} · {e}", path.display())),
        }
    }

    fn tree(&self, entries: &[Entry], depth: usize, cx: &Context<Self>) -> Div {
        let mut tree = div().flex_none();
        for (i, entry) in entries.iter().enumerate() {
            let path = entry.path.clone();
            let branch = self.branches.get(&path);
            let folder = entry.folder;
            let selected = self
                .note
                .as_ref()
                .is_some_and(|(active, _)| active == &path);
            let mark = match branch {
                Some(Branch::Loading) => "…",
                Some(Branch::Open(_)) => "⌄",
                Some(Branch::Failed(_)) => "!",
                None if folder => "›",
                None => "#",
            };
            let mut row = div()
                .id(("entry", i))
                .rounded_md()
                .py_2()
                .pr_2()
                .pl(px(10. + depth as f32 * 16.))
                .cursor_pointer()
                .flex()
                .gap_2()
                .items_center()
                .when(selected, |d| d.bg(rgb(0x304c47)).text_color(rgb(0xaff1d1)))
                .hover(|s| s.bg(rgb(0x314344)))
                .child(
                    div()
                        .w(px(14.))
                        .flex_none()
                        .text_color(rgb(0x92e3ba))
                        .child(mark),
                )
                .child(div().min_w_0().truncate().child(label(&path)));
            if let Some(Branch::Failed(reason)) = branch {
                row = row.child(
                    div()
                        .text_xs()
                        .text_color(rgb(0xffb9a9))
                        .child(format!("{reason} · Reintentar")),
                );
            }
            tree = tree.child(row.on_click(cx.listener(move |view, _, _, cx| {
                if folder {
                    view.toggle(path.clone(), cx)
                } else {
                    view.select(path.clone(), cx)
                }
            })));
            if let Some(Branch::Open(children)) = branch {
                tree = tree.child(div().id(("children", i)).child(self.tree(
                    children,
                    depth + 1,
                    cx,
                )));
            }
        }
        tree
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
        let frame = frame.child(titlebar(true, _window));
        let sidebar = div()
            .w(relative(0.25))
            .max_w(px(340.))
            .min_w(px(160.))
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(0x1d292c))
            .border_r_1()
            .border_color(rgb(0x344748))
            .child(
                div()
                    .p_5()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(0x92e3ba))
                    .child(label(&self.root)),
            )
            .child(
                div()
                    .id("tree")
                    .overflow_y_scroll()
                    .min_h_0()
                    .flex_1()
                    .px_2()
                    .text_sm()
                    .when(self.entries.is_empty(), |d| {
                        d.child(div().p_3().text_color(rgb(0xb4c7c6)).child("Bóveda vacía"))
                    })
                    .child(self.tree(&self.entries, 0, cx)),
            );
        let mut panel = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .when_some(self.error.clone(), |d, error| {
                d.child(div().p_4().text_color(rgb(0xffb9a9)).child(error))
            });
        if let Some((path, text)) = &self.note {
            panel = panel.child(
                div()
                    .id(SharedString::from(path.display().to_string()))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_8()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .mb_5()
                            .child(label(path)),
                    )
                    .child(div().line_height(px(26.)).child(text.clone())),
            );
        } else {
            panel = panel.items_center().justify_center().child(
                div()
                    .text_color(rgb(0xb4c7c6))
                    .child("Selecciona una nota en el explorador."),
            );
        }
        frame.child(div().flex().flex_1().min_h_0().child(sidebar).child(panel))
    }
}

#[cfg(test)]
mod tests {
    use super::{Path, Workspace, fs, io, list};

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
        let mut view = Workspace {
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

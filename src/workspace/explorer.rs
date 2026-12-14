use super::*;

#[derive(Default)]
pub(super) struct Explorer {
    pub context: Option<NoteMenu>,
    vaults: Option<Vec<PathBuf>>,
    manager: Option<WindowHandle<Home>>,
    pub form: Option<Form>,
    pub busy: bool,
    pub error: Option<String>,
    pub epoch: u64,
    pub drag: Option<WeakEntity<note_drag::Preview>>,
    pub hover: Option<&'static str>,
    pub branch_id: u64,
}

pub(super) struct NoteMenu {
    pub path: PathBuf,
    pos: Point<Pixels>,
    routes: bool,
}
pub(super) struct Form {
    path: PathBuf,
    name: Option<Entity<input::TextInput>>,
    error: Option<String>,
}
#[derive(Clone, Copy)]
enum Action {
    Tab,
    Paths,
    Relative,
    Absolute,
    Reveal,
    Rename,
    Delete,
}

fn regular(path: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::Error::other("La nota ya no está disponible."));
    }
    Ok(())
}

// Revalidate the tree path on disk, including parents that may have been
// replaced by links since the tree was expanded.
fn check_directory(root: &Path, dir: &Path) -> io::Result<()> {
    for ancestor in dir.ancestors() {
        if !ancestor.starts_with(root) || !fs::symlink_metadata(ancestor)?.is_dir() {
            return Err(io::Error::other(
                "La carpeta ya no está disponible en la bóveda.",
            ));
        }
        if ancestor == root {
            return Ok(());
        }
    }
    Err(io::Error::other("Destino fuera de la bóveda."))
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
    let entries = list(dir)?;
    change_on_disk(src, Some(dest), base, storage::recycle).map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            io::Error::new(
                e.kind(),
                format!("Ya existe una nota con ese nombre en «{}».", label(dir)),
            )
        } else {
            e
        }
    })?;
    Ok(entries)
}

fn insert_note(entries: &mut Vec<Entry>, path: &Path) {
    entries.retain(|e| e.path != path);
    let index = entries.partition_point(|e| e.folder || e.path.as_path() < path);
    entries.insert(
        index,
        Entry {
            path: path.to_owned(),
            folder: false,
        },
    );
}

// Recheck the file after the final save, before mutating a possibly stale tree entry.
fn change_on_disk(
    path: &Path,
    new: Option<&Path>,
    base: Option<&str>,
    recycle: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    regular(path)?;
    if let Some(base) = base {
        editing::verify(path, base)?;
    }
    if let Some(dest) = new {
        return storage::move_exclusive(path, dest);
    }
    recycle(path)?;
    if path.try_exists()? {
        return Err(io::Error::other("La nota sigue en su carpeta."));
    }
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
            routes: false,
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
        if key.key == "enter" && self.explorer.form.is_some() {
            self.confirm_change(w, cx);
            return true;
        }
        false
    }

    fn act(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        let Some(mut m) = self.explorer.context.take() else {
            return;
        };
        cx.notify();
        if matches!(action, Action::Paths) {
            m.routes = !m.routes;
            self.explorer.context = Some(m);
            return;
        }
        let path = m.path;
        if matches!(action, Action::Rename | Action::Delete) {
            let name = matches!(action, Action::Rename).then(|| {
                let field = cx.new(|cx| {
                    input::with_name(
                        cx,
                        path.file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                    )
                });
                w.focus(&field.read(cx).focus_handle(cx), cx);
                field
            });
            self.explorer.form = Some(Form {
                path,
                name,
                error: None,
            });
            return;
        }
        let root = self.root.clone();
        let epoch = self.explorer.epoch;
        let pane = self.panes.active;
        let job = cx.background_executor().spawn(async move {
            let result = match action {
                Action::Tab => regular(&path).and_then(|_| fs::read_to_string(&path)),
                Action::Relative | Action::Absolute => {
                    copy_path(&root, &path, matches!(action, Action::Relative))
                }
                Action::Reveal => regular(&path)
                    .and_then(|_| storage::reveal_note(&path))
                    .map(|_| String::new()),
                _ => unreachable!(),
            };
            (path, result)
        });
        cx.spawn_in(w, async move |this, cx| {
            let (path, result) = job.await;
            this.update_in(cx, |v, w, cx| {
                if epoch != v.explorer.epoch {
                    return;
                }
                match result {
                    Err(e) => {
                        let verb = match action {
                            Action::Tab => "abrir",
                            Action::Reveal => "mostrar en carpeta",
                            _ => "copiar la ruta de",
                        };
                        v.explorer.error =
                            Some(format!("No se pudo {verb} {}. {e}", path.display()));
                    }
                    Ok(text) => match action {
                        Action::Tab if v.panes.items.contains_key(&pane) => {
                            v.panes.add(pane);
                            let id = v.panes.current().id;
                            v.install(id, path, Ok(text), false, w, cx);
                        }
                        Action::Relative | Action::Absolute => {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                            if cx.read_from_clipboard().and_then(|i| i.text()).as_deref()
                                != Some(&text)
                            {
                                v.explorer.error =
                                    Some("No se pudo copiar la ruta al portapapeles.".into());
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

    fn confirm_change(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.explorer.form.as_mut() else {
            return;
        };
        let new = if let Some(field) = &form.name {
            match controls::note_name(&field.read(cx).content) {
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
            self.navigate(Navigation::Change(old, new), w, cx);
        }
        cx.notify();
    }

    pub(super) fn change_note(
        &mut self,
        path: PathBuf,
        new: Option<PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if new
            .as_ref()
            .is_some_and(|p| self.panes.tabs().any(|t| t.path() == Some(p)))
        {
            self.explorer.error = Some("Ya hay una nota abierta con ese nombre.".into());
            return;
        }
        let base = self
            .panes
            .tabs()
            .find(|t| t.path() == Some(&path))
            .and_then(|t| t.note.as_ref().map(|n| n.1.clone()));
        self.explorer.busy = true;
        let root = self.root.clone();
        let moving = new.as_ref().is_some_and(|n| n.parent() != path.parent());
        let focus = if moving {
            let previous = w.focused(cx);
            w.focus(&self.focus, cx);
            previous
        } else {
            None
        };
        let job = cx.background_executor().spawn(async move {
            let result = match new.as_deref() {
                Some(dest) if moving => {
                    relocate_on_disk(&root, &path, dest, base.as_deref()).map(Some)
                }
                _ => change_on_disk(&path, new.as_deref(), base.as_deref(), storage::recycle)
                    .map(|_| None),
            };
            (path, new, result)
        });
        cx.spawn_in(w, async move |this, cx| {
            let (path, new, result) = job.await;
            this.update_in(cx, |v, w, cx| {
                if let Some(handle) = focus
                    && v.focus.is_focused(w)
                {
                    w.focus(&handle, cx);
                }
                v.explorer.busy = false;
                match result {
                    Ok(listing) => {
                        if let Some(entries) = listing
                            && let Some(dir) = new.as_deref().and_then(Path::parent)
                        {
                            if dir == v.root {
                                v.entries = entries;
                            } else {
                                v.branches.insert(dir.to_owned(), Branch::Open(entries));
                            }
                        }
                        v.apply_change(&path, new.as_deref());
                    }
                    Err(e) => {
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
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn apply_change(&mut self, old: &Path, new: Option<&Path>) {
        self.explorer.epoch += 1;
        if let Some(new) = new {
            for tab in self.panes.tabs_mut() {
                if let Some((path, _)) = &mut tab.note
                    && path == old
                {
                    *path = new.to_owned();
                }
            }
        } else {
            self.panes.close_path(old);
        }
        if let Some(entries) = self.visible_entries(old.parent()) {
            entries.retain(|entry| entry.path != old);
        }
        if let Some(new) = new
            && let Some(entries) = self.visible_entries(new.parent())
        {
            insert_note(entries, new);
        }
    }

    fn visible_entries(&mut self, dir: Option<&Path>) -> Option<&mut Vec<Entry>> {
        let dir = dir?;
        if dir == self.root {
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
        cx.notify();
        if self.root == path {
            return;
        }
        if self.explorer.busy
            || self.draft.is_some()
            || self.editing.pending.is_some()
            || self.editing.leaving.is_some()
            || self.editing.renaming
            || self.explorer.form.is_some()
        {
            self.explorer.error =
                Some("Termina la operación actual antes de cambiar de bóveda.".into());
            return;
        }
        self.explorer.busy = true;
        w.focus(&self.focus, cx);
        let job = cx.background_executor().spawn(async move {
            let entries = list(&path);
            (path, entries)
        });
        cx.spawn_in(w, async move |this, cx| {
            let (root, result) = job.await;
            this.update_in(cx, |v, w, cx| {
                v.explorer.busy = false;
                match result {
                    Ok(entries) => v.navigate(Navigation::Switch(root, entries), w, cx),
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
        root: PathBuf,
        entries: Vec<Entry>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        w.set_window_title(&format!("{} · Yggdrasil", label(&root)));
        self.explorer = Explorer {
            epoch: self.explorer.epoch + 1,
            branch_id: self.explorer.branch_id + 1,
            manager: self.explorer.manager,
            ..Default::default()
        };
        self.root = root;
        self.entries = entries;
        self.panes = Default::default();
        self.branches.clear();
        self.editing = Default::default();
        self.menu = None;
        w.focus(&self.focus, cx);
    }

    fn manage(&mut self, w: &mut Window, cx: &mut Context<Self>) {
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
        let opening = cx.open_window(options, move |_, cx| {
            cx.new(|cx| {
                let mut home = Home {
                    owner,
                    ..Default::default()
                };
                home.load(cx);
                home
            })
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

fn icon(index: usize) -> impl IntoElement {
    // Line icons share a 20 px grid and use the application's foreground color.
    let lines: &[&[(f32, f32)]] = match index {
        0 => &[
            &[(10., 3.), (3., 3.), (3., 17.), (17., 17.), (17., 10.)],
            &[
                (8., 12.),
                (9., 9.),
                (16., 2.),
                (18., 4.),
                (11., 11.),
                (8., 12.),
            ],
        ],
        1 => &[
            &[
                (2., 16.),
                (2., 4.),
                (8., 4.),
                (10., 6.),
                (18., 6.),
                (18., 16.),
                (2., 16.),
            ],
            &[(10., 8.), (10., 14.)],
            &[(7., 11.), (13., 11.)],
        ],
        _ => &[
            &[(5., 3.), (10., 8.), (15., 3.)],
            &[(5., 17.), (10., 12.), (15., 17.)],
        ],
    };
    canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            let mut path = PathBuilder::stroke(px(1.5));
            for line in lines {
                let at = |(x, y)| bounds.origin + point(px(x), px(y));
                path.move_to(at(line[0]));
                for p in &line[1..] {
                    path.line_to(at(*p));
                }
            }
            if let Ok(path) = path.build() {
                w.paint_path(path, rgb(0xb4d7ce));
            }
        },
    )
    .size(px(20.))
}

fn card() -> Div {
    div()
        .occlude()
        .p_1()
        .rounded_lg()
        .bg(rgb(0x253538))
        .border_1()
        .border_color(rgb(0x465859))
        .shadow_lg()
        .text_sm()
}

fn item(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .rounded_md()
        .px_3()
        .py_2()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(0x405658)))
        .child(id)
}

impl Workspace {
    pub(super) fn toolbar(&self, cx: &Context<Self>) -> Div {
        let mut bar = div()
            .flex()
            .flex_none()
            .justify_center()
            .gap_2()
            .py_2()
            .border_b_1()
            .border_color(rgb(0x344748));
        for (i, name) in ["Nueva nota", "Nueva carpeta", "Colapsar todo"]
            .into_iter()
            .enumerate()
        {
            bar = bar.child(
                div()
                    .id(("tool", i))
                    .p_2()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0x344748)))
                    .child(icon(i))
                    .on_hover(cx.listener(move |v, on: &bool, _, cx| {
                        if *on {
                            v.explorer.hover = Some(name)
                        } else if v.explorer.hover == Some(name) {
                            v.explorer.hover = None
                        }
                        cx.notify();
                    }))
                    .when(self.explorer.hover == Some(name), |d| {
                        d.child(deferred(
                            anchored()
                                .offset(point(px(-12.), px(12.)))
                                .snap_to_window()
                                .child(
                                    div()
                                        .rounded_md()
                                        .bg(rgb(0x0c1518))
                                        .px_2()
                                        .py_1()
                                        .text_xs()
                                        .child(name),
                                ),
                        ))
                    })
                    .on_click(cx.listener(move |v, _, w, cx| {
                        v.explorer.hover = None;
                        if i == 2 {
                            v.explorer.branch_id += 1;
                            v.branches.clear();
                            cx.notify();
                        } else {
                            v.start_create(v.panes.active, i == 1, w, cx);
                        }
                    })),
            );
        }
        bar
    }

    pub(super) fn footer(&self, cx: &Context<Self>) -> Div {
        div()
            .flex_none()
            .p_2()
            .border_t_1()
            .border_color(rgb(0x344748))
            .when_some(self.explorer.error.clone(), |d, e| {
                d.child(
                    div()
                        .id("dismiss-error")
                        .p_2()
                        .text_xs()
                        .text_color(rgb(0xffb9a9))
                        .cursor_pointer()
                        .child(format!("×  {e}"))
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.explorer.error = None;
                            cx.notify();
                        })),
                )
            })
            .child(
                div()
                    .id("vault-picker")
                    .flex()
                    .items_center()
                    .gap_2()
                    .p_2()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0x344748)))
                    .child(div().text_color(rgb(0x92e3ba)).child("⌃"))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label(&self.root)),
                    )
                    .on_click(cx.listener(|v, _, w, cx| v.vault_menu(w, cx))),
            )
    }

    fn picker(&self, paths: &[PathBuf], cx: &Context<Self>) -> Div {
        let mut list = div()
            .id("registered")
            .max_h(relative(0.6))
            .overflow_y_scroll();
        for (i, path) in paths.iter().enumerate() {
            let target = path.clone();
            let duplicate = paths
                .iter()
                .any(|p| p != path && p.file_name() == path.file_name());
            list = list.child(
                div()
                    .id(("vault", i))
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0x405658)))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(label(path))
                            .when(path == &self.root, |d| {
                                d.child(div().text_color(rgb(0x92e3ba)).child("✓"))
                            }),
                    )
                    .when(duplicate, |d| {
                        d.child(
                            div()
                                .text_xs()
                                .text_color(rgb(0xb4c7c6))
                                .child(path.display().to_string()),
                        )
                    })
                    .on_click(cx.listener(move |v, _, w, cx| v.switch(target.clone(), w, cx))),
            );
        }
        card()
            .absolute()
            .bottom(px(54.))
            .left(px(10.))
            .w(px(290.))
            .max_w_full()
            .flex()
            .flex_col()
            .max_h(relative(0.8))
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.explorer.vaults = None;
                cx.notify();
            }))
            .child(list)
            .child(div().border_t_1().border_color(rgb(0x465859)).child(
                item("Administrar bóvedas…").on_click(cx.listener(|v, _, w, cx| v.manage(w, cx))),
            ))
    }

    fn context_menu(&self, m: &NoteMenu, cx: &Context<Self>) -> impl IntoElement {
        let option = |name, action| {
            item(name).on_click(cx.listener(move |v, _, w, cx| v.act(action, w, cx)))
        };
        anchored()
            .position(m.pos)
            .snap_to_window_with_margin(px(6.))
            .child(
                div()
                    .flex()
                    .items_start()
                    .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                        v.explorer.context = None;
                        cx.notify();
                    }))
                    .child(
                        card()
                            .w(px(226.))
                            .child(option("Abrir en pestaña nueva", Action::Tab))
                            .child(div().my_1().h(px(1.)).bg(rgb(0x465859)))
                            .child(
                                option("Copiar ruta", Action::Paths)
                                    .flex()
                                    .justify_between()
                                    .child("›"),
                            )
                            .child(option("Mostrar en carpeta", Action::Reveal))
                            .child(option("Renombrar", Action::Rename))
                            .child(option("Eliminar", Action::Delete).text_color(rgb(0xff9587))),
                    )
                    .when(m.routes, |d| {
                        d.child(
                            card()
                                .mt(px(46.))
                                .w(px(262.))
                                .child(option("Desde la carpeta de la bóveda", Action::Relative))
                                .child(option("Desde la raíz del sistema", Action::Absolute)),
                        )
                    }),
            )
    }

    fn change_dialog(&self, f: &Form, cx: &Context<Self>) -> Div {
        let rename = f.name.is_some();
        let path = f.path.strip_prefix(&self.root).unwrap_or(&f.path);
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x00000080))
            .flex()
            .items_center()
            .justify_center()
            .child(
                card()
                    .w(px(436.))
                    .max_w_full()
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(div().text_lg().child(if rename {
                        "Renombrar nota"
                    } else {
                        "¿Enviar la nota a la papelera?"
                    }))
                    .child(
                        div()
                            .text_color(rgb(0xb4c7c6))
                            .child(path.display().to_string()),
                    )
                    .children(f.name.clone())
                    .when_some(f.error.clone(), |d, e| {
                        d.child(div().text_color(rgb(0xffb9a9)).child(e))
                    })
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(item("Cancelar").on_click(cx.listener(|v, _, w, cx| {
                                v.explorer.form = None;
                                w.focus(&v.focus, cx);
                                cx.notify();
                            })))
                            .child(
                                item(if rename { "Renombrar" } else { "Eliminar" })
                                    .bg(rgb(if rename { 0x30604e } else { 0x923f3b }))
                                    .on_click(cx.listener(|v, _, w, cx| v.confirm_change(w, cx))),
                            ),
                    ),
            )
    }

    pub(super) fn explorer_overlay(&self, cx: &Context<Self>) -> Div {
        div()
            .absolute()
            .inset_0()
            .when_some(self.explorer.context.as_ref(), |d, m| {
                d.child(self.context_menu(m, cx))
            })
            .when_some(self.explorer.vaults.as_ref(), |d, paths| {
                d.child(self.picker(paths, cx))
            })
            .when_some(self.explorer.form.as_ref(), |d, f| {
                d.child(self.change_dialog(f, cx))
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
            super::insert_note(&mut entries, &dest);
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

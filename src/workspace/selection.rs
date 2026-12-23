//! Varias notas a la vez: se eligen en la barra lateral con ⌘ o Ctrl y Mayús, y se envían a
//! la papelera, se exportan o se mueven a otra bóveda. Mover a otra bóveda también vale para
//! una sola nota, y la bóveda de destino se puede crear o añadir sin salir del traslado.
use super::*;
use crate::storage::{Scope, Vault};

#[derive(Default)]
pub(super) struct Selection {
    pub notes: Vec<PathBuf>,
    anchor: Option<PathBuf>,
}

/// Cómo cambia la selección con un clic.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Pick {
    /// ⌘ o Ctrl: añade o quita una nota.
    Toggle,
    /// Mayús: todas las visibles entre la última elegida y esta.
    Range,
}

/// La selección tras un clic. `visible` son las notas en el orden en que se ven.
pub(super) fn pick(
    visible: &[PathBuf],
    current: &[PathBuf],
    anchor: Option<&Path>,
    path: &Path,
    how: Pick,
) -> Vec<PathBuf> {
    match how {
        Pick::Toggle => {
            let mut notes = current.to_vec();
            if let Some(at) = notes.iter().position(|p| p == path) {
                notes.remove(at);
            } else {
                notes.push(path.to_owned());
            }
            notes
        }
        Pick::Range => {
            let to = visible.iter().position(|p| p == path);
            let from = anchor.and_then(|a| visible.iter().position(|p| p == a));
            match (from, to) {
                (Some(a), Some(b)) => visible[a.min(b)..=a.max(b)].to_vec(),
                _ => vec![path.to_owned()],
            }
        }
    }
}

/// «1 nota», «3 notas».
pub(super) fn count(n: usize) -> String {
    if n == 1 {
        "1 hoja".into()
    } else {
        format!("{n} hojas")
    }
}

/// Un nombre libre en `dir`: «Plan.pdf», o «Plan (2).pdf» si ya existe.
pub(super) fn free_name(dir: &Path, stem: &str, extension: &str) -> PathBuf {
    let taken = |p: &Path| fs::symlink_metadata(p).is_ok();
    let first = dir.join(format!("{stem}.{extension}"));
    if !taken(&first) {
        return first;
    }
    (2..)
        .map(|i| dir.join(format!("{stem} ({i}).{extension}")))
        .find(|p| !taken(p))
        .unwrap()
}

/// Lleva la nota a otra bóveda sin pisar nada. Entre discos distintos la copia y manda el
/// original a la papelera; si algo falla, el original se queda donde estaba.
pub(super) fn transfer(src: &Path, dest: &Path, base: Option<&str>) -> io::Result<()> {
    explorer::regular(src)?;
    if let Some(base) = base {
        editing::verify(src, base)?;
    }
    let dir = dest
        .parent()
        .ok_or_else(|| io::Error::other("Destino inválido."))?;
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Err(io::Error::other("La rama de destino no está disponible."));
    }
    let moved = match storage::move_exclusive(src, dest) {
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => across(src, dest, storage::recycle),
        other => other,
    };
    moved.map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            io::Error::new(
                e.kind(),
                "Ya hay una hoja con ese nombre en la rama de destino.",
            )
        } else {
            e
        }
    })?;
    explorer::renamed(src, dest);
    Ok(())
}

fn across(
    src: &Path,
    dest: &Path,
    recycle: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    use std::io::Write;
    let bytes = fs::read(src)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)?;
    let written = file.write_all(&bytes).and_then(|_| file.sync_all());
    drop(file);
    if let Err(e) = written.and_then(|_| recycle(src)) {
        let _ = fs::remove_file(dest);
        return Err(e);
    }
    Ok(())
}

/// Lo que se hace con varias notas de una vez.
pub(super) struct Batch {
    pub paths: Vec<PathBuf>,
    pub op: Op,
}

#[derive(Clone)]
pub(super) enum Op {
    Trash,
    /// A la raíz de otra bóveda. Con `consent`, aunque aquí estén fuera de la memoria.
    Move {
        vault: PathBuf,
        consent: bool,
    },
}

pub(super) enum Dialog {
    /// Permiso para grabar. `denied` si es el sistema quien no deja.
    Mic {
        editor: Entity<input::TextInput>,
        denied: bool,
    },
    Trash(Vec<PathBuf>),
    Move(Mover),
    /// Notas excluidas de la memoria que la otra bóveda sí podría consultar.
    Consent {
        paths: Vec<PathBuf>,
        vault: PathBuf,
    },
}

pub(super) struct Mover {
    paths: Vec<PathBuf>,
    /// Las demás bóvedas registradas; `None` mientras se leen.
    vaults: Option<Vec<Vault>>,
    /// El nombre de una bóveda nueva, mientras se escribe.
    create: Option<Entity<input::TextInput>>,
    /// Dónde se crea la bóveda nueva.
    parent: Option<PathBuf>,
    error: Option<String>,
    busy: bool,
}

fn names(paths: &[PathBuf]) -> String {
    let mut text = paths
        .iter()
        .take(4)
        .map(|p| format!("«{}»", note_drag::name(p)))
        .collect::<Vec<_>>()
        .join(", ");
    if paths.len() > 4 {
        text.push_str(&format!(" y {} más", paths.len() - 4));
    }
    text
}

impl Workspace {
    /// Las notas en el orden en que se ven en la barra lateral.
    fn visible_notes(&self) -> Vec<PathBuf> {
        fn walk(v: &Workspace, entries: &[Entry], out: &mut Vec<PathBuf>) {
            for entry in entries {
                if !entry.folder && !is_canvas(&entry.path) {
                    out.push(entry.path.clone());
                } else if let Some(Branch::Open(children)) = v.branches.get(&entry.path) {
                    walk(v, children, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(self, &self.entries, &mut out);
        out
    }

    /// Un clic con ⌘/Ctrl o Mayús sobre una nota cambia la selección en vez de abrirla.
    pub(super) fn pick_note(
        &mut self,
        path: &Path,
        keys: Modifiers,
        cx: &mut Context<Self>,
    ) -> bool {
        let how = if keys.shift {
            Pick::Range
        } else if keys.secondary(cx) {
            Pick::Toggle
        } else {
            return false;
        };
        let visible = self.visible_notes();
        // La nota abierta cuenta como la primera elegida.
        let active = self.panes.items[&self.panes.active]
            .tab()
            .shown()
            .filter(|p| visible.iter().any(|v| v == p))
            .map(Path::to_owned);
        let selection = &self.explorer.selection;
        let current = if selection.notes.is_empty() {
            active.iter().cloned().collect()
        } else {
            selection.notes.clone()
        };
        let anchor = selection.anchor.clone().or(active);
        let notes = pick(&visible, &current, anchor.as_deref(), path, how);
        let anchor = match how {
            Pick::Toggle => Some(path.to_owned()),
            Pick::Range => anchor.or_else(|| Some(path.to_owned())),
        };
        self.explorer.selection = Selection { notes, anchor };
        self.explorer.context = None;
        cx.notify();
        true
    }

    pub(super) fn clear_selection(&mut self, cx: &mut Context<Self>) {
        if !self.explorer.selection.notes.is_empty() {
            self.explorer.selection = Selection::default();
            cx.notify();
        }
    }

    pub(super) fn ask_trash(
        &mut self,
        paths: Vec<PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.explorer.context = None;
        self.explorer.batch = Some(Dialog::Trash(paths));
        w.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn ask_move(&mut self, paths: Vec<PathBuf>, w: &mut Window, cx: &mut Context<Self>) {
        self.explorer.context = None;
        self.explorer.error = None;
        self.explorer.batch = Some(Dialog::Move(Mover {
            paths,
            vaults: None,
            create: None,
            parent: self.vault.path.parent().map(Path::to_owned),
            error: None,
            busy: false,
        }));
        w.focus(&self.focus, cx);
        cx.notify();
        let job = cx
            .background_executor()
            .spawn(async { storage::load(&storage::registry()?) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |v, cx| {
                let here = v.vault.path.clone();
                let Some(Dialog::Move(m)) = &mut v.explorer.batch else {
                    return;
                };
                match result {
                    // La bóveda abierta y las que viven dentro de ella no son otro sitio.
                    Ok(all) => {
                        m.vaults = Some(
                            all.into_iter()
                                .filter(|x| !x.path.starts_with(&here))
                                .collect(),
                        )
                    }
                    Err(e) => m.error = Some(format!("No se pudo leer el listado de ramas. {e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn close_batch(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.explorer.batch = None;
        w.focus(&self.focus, cx);
        cx.notify();
    }

    fn move_to(
        &mut self,
        paths: Vec<PathBuf>,
        vault: PathBuf,
        consent: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_batch(w, cx);
        self.navigate(
            Navigation::Batch(Batch {
                paths,
                op: Op::Move { vault, consent },
            }),
            w,
            cx,
        );
    }

    fn confirm_trash(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(Dialog::Trash(paths)) = self.explorer.batch.take() {
            self.close_batch(w, cx);
            self.navigate(
                Navigation::Batch(Batch {
                    paths,
                    op: Op::Trash,
                }),
                w,
                cx,
            );
        }
    }

    /// Lo ejecuta `navigate` cuando ya no queda nada por guardar en esas notas.
    pub(super) fn run_batch(&mut self, batch: Batch, w: &mut Window, cx: &mut Context<Self>) {
        if self.explorer.busy {
            self.explorer.error = Some("Termina la operación actual antes de empezar otra.".into());
            return;
        }
        let Batch { paths, op } = batch;
        let bases: Vec<Option<SharedString>> = paths
            .iter()
            .map(|p| {
                self.panes
                    .tabs()
                    .find(|t| t.path() == Some(p))
                    .and_then(|t| t.note.as_ref().map(|n| n.1.clone()))
            })
            .collect();
        let deleting = matches!(op, Op::Trash);
        if deleting {
            paths.iter().for_each(|path| self.hide(path));
        } else {
            self.explorer.busy = true;
        }
        let work = op.clone();
        let job = cx.background_executor().spawn(async move {
            let registry = matches!(work, Op::Move { .. }).then(storage::registry);
            let mut results = Vec::new();
            for (path, base) in paths.into_iter().zip(bases) {
                // `Ok(false)`: se queda a la espera de permiso.
                let result = match (&work, &registry) {
                    (Op::Trash, _) => {
                        let _mutation = yggdrasil::memory::note_mutation();
                        explorer::change_on_disk(
                            &path,
                            None,
                            base.as_deref(),
                            crate::trash::discard,
                        )
                        .map(|_| true)
                    }
                    (Op::Move { .. }, Some(Err(e))) => Err(io::Error::new(e.kind(), e.to_string())),
                    (Op::Move { vault, consent }, Some(Ok(file))) => {
                        let dest = vault.join(path.file_name().unwrap_or_default());
                        yggdrasil::memory::guarded_move(file, &path, &dest, *consent, || {
                            transfer(&path, &dest, base.as_deref())
                        })
                        .map(|done| done.is_some())
                    }
                    (Op::Move { .. }, None) => unreachable!(),
                };
                results.push((path, result));
            }
            results
        });
        cx.spawn_in(w, async move |this, cx| {
            let results = job.await;
            this.update_in(cx, |v, _, cx| {
                if !deleting {
                    v.explorer.busy = false;
                }
                let (mut done, mut held, mut failed) = (Vec::new(), Vec::new(), Vec::new());
                for (path, result) in results {
                    if deleting {
                        v.explorer.leaving.retain(|p| *p != path);
                    }
                    match result {
                        Ok(true) => {
                            if !deleting {
                                v.apply_change(&path, None);
                            }
                            v.forget(&path, cx);
                            done.push(path);
                        }
                        Ok(false) => held.push(path),
                        Err(e) => {
                            if deleting {
                                v.unhide(&path, cx);
                            }
                            failed.push(format!("«{}»: {e}", note_drag::name(&path)))
                        }
                    }
                }
                let verb = match &op {
                    Op::Trash => "enviar a la papelera",
                    Op::Move { .. } => "mover",
                };
                if !failed.is_empty() {
                    let more = failed.len().saturating_sub(3);
                    failed.truncate(3);
                    v.explorer.error = Some(format!(
                        "No se pudo {verb} {}. {}{}",
                        count(failed.len() + more),
                        failed.join(" · "),
                        if more > 0 {
                            format!(" y {more} más")
                        } else {
                            String::new()
                        }
                    ));
                }
                if !done.is_empty() {
                    if matches!(op, Op::Trash) {
                        // Salen ya en la Papelera, sin esperar a que se relea la rama.
                        v.read_trash(cx);
                    }
                    let what = if done.len() == 1 {
                        format!("«{}»", note_drag::name(&done[0]))
                    } else {
                        count(done.len())
                    };
                    let text = match &op {
                        Op::Trash => format!("{what} en la papelera"),
                        Op::Move { vault, .. } => format!("{what} en «{}»", label(vault)),
                    };
                    v.announce(text, cx);
                }
                if let (false, Op::Move { vault, .. }) = (held.is_empty(), op) {
                    v.explorer.batch = Some(Dialog::Consent { paths: held, vault });
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn start_new_vault(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Move(m)) = &mut self.explorer.batch else {
            return;
        };
        let field = cx.new(|cx| input::with_name(cx, String::new()));
        w.focus(&field.read(cx).focus_handle(cx), cx);
        m.create = Some(field);
        m.error = None;
        cx.notify();
    }

    /// Crea la bóveda, la registra y mueve las notas a ella.
    fn create_and_move(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Move(m)) = &mut self.explorer.batch else {
            return;
        };
        let Some(field) = &m.create else { return };
        if m.busy {
            return;
        }
        let name = field.read(cx).content.trim().to_string();
        if !storage::valid(&name) {
            m.error = Some("Escribe un nombre de carpeta válido, sin incluir una ruta.".into());
            cx.notify();
            return;
        }
        let Some(parent) = m.parent.clone() else {
            m.error = Some("Elige dónde crear la rama.".into());
            cx.notify();
            return;
        };
        m.busy = true;
        m.error = None;
        cx.notify();
        let job = cx.background_executor().spawn(async move {
            let path = storage::create(&parent, &name).map_err(|e| {
                if e.kind() == io::ErrorKind::AlreadyExists {
                    "Ya existe una carpeta con ese nombre ahí.".to_string()
                } else {
                    format!("No se pudo crear la rama. {e}")
                }
            })?;
            // La carpeta de sistema de las plantillas nace con la bóveda.
            crate::journal::ensure_template_dir(&path)
                .map_err(|e| format!("No se pudo crear la carpeta de plantillas. {e}"))?;
            let vault = Vault::new(path.clone(), Scope::Global);
            storage::registry()
                .and_then(|file| storage::register(&file, &vault))
                .map(|_| path.clone())
                .map_err(|e| {
                    format!(
                        "Se creó {}, pero no se pudo registrar. Elígela con «Elegir carpeta…». {e}",
                        path.display()
                    )
                })
        });
        cx.spawn_in(w, async move |this, cx| {
            let result = job.await;
            this.update_in(cx, |v, w, cx| v.after_target(result, w, cx))
                .ok();
        })
        .detach();
    }

    /// Una carpeta que ya existe: si aún no es una bóveda, se registra.
    fn choose_and_move(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Move(m)) = &mut self.explorer.batch else {
            return;
        };
        if m.busy {
            return;
        }
        m.busy = true;
        m.error = None;
        cx.notify();
        let here = self.vault.path.clone();
        let dialog = crate::picker::choose(cx);
        cx.spawn_in(w, async move |this, cx| {
            let chosen = match dialog.await {
                Ok(Some(path)) => path,
                Ok(None) => {
                    this.update(cx, |v, cx| {
                        if let Some(Dialog::Move(m)) = &mut v.explorer.batch {
                            m.busy = false;
                            cx.notify();
                        }
                    })
                    .ok();
                    return;
                }
                Err(e) => {
                    let e = format!("No se pudo abrir el selector de carpetas. {e}");
                    this.update_in(cx, |v, w, cx| v.after_target(Err(e), w, cx))
                        .ok();
                    return;
                }
            };
            let job = cx.background_executor().spawn(async move {
                let path = chosen.canonicalize().map_err(|e| e.to_string())?;
                let here = here.canonicalize().unwrap_or(here);
                if path.starts_with(&here) {
                    return Err("Esa carpeta está dentro de esta rama.".to_string());
                }
                storage::registry()
                    .and_then(|file| storage::register(&file, &Vault::pending_at(path.clone())))
                    .map(|_| path)
                    .map_err(|e| format!("No se pudo añadir la carpeta como rama. {e}"))
            });
            let result = job.await;
            this.update_in(cx, |v, w, cx| v.after_target(result, w, cx))
                .ok();
        })
        .detach();
    }

    fn after_target(
        &mut self,
        result: Result<PathBuf, String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Dialog::Move(m)) = &mut self.explorer.batch else {
            return;
        };
        m.busy = false;
        match result {
            Ok(vault) => {
                let paths = m.paths.clone();
                self.move_to(paths, vault, false, w, cx);
            }
            Err(e) => m.error = Some(e),
        }
        cx.notify();
    }

    fn choose_parent(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let dialog = crate::picker::choose(cx);
        cx.spawn_in(w, async move |this, cx| {
            let result = dialog.await;
            this.update(cx, |v, cx| {
                if let Some(Dialog::Move(m)) = &mut v.explorer.batch {
                    match result {
                        Ok(Some(path)) => m.parent = Some(path),
                        Ok(None) => {}
                        Err(e) => {
                            m.error = Some(format!("No se pudo abrir el selector de carpetas. {e}"))
                        }
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn batch_key(
        &mut self,
        key: &Keystroke,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(dialog) = &self.explorer.batch else {
            return false;
        };
        match key.key.as_str() {
            "escape" => {
                self.close_batch(w, cx);
                true
            }
            "enter" => {
                let typing = matches!(dialog, Dialog::Move(Mover { create: Some(field), .. })
                    if field.read(cx).focus_handle(cx).is_focused(w));
                if typing {
                    self.create_and_move(w, cx);
                }
                typing
            }
            _ => false,
        }
    }
}

// Vistas.
impl Workspace {
    /// Sustituye a la barra de «Notas» mientras hay notas elegidas.
    pub(super) fn notes_bar(&self, cx: &Context<Self>) -> Option<Div> {
        let n = self.explorer.selection.notes.len();
        if n == 0 {
            return None;
        }
        let t = theme::of(cx);
        let text = if n == 1 {
            "1 hoja elegida".to_string()
        } else {
            format!("{n} hojas elegidas")
        };
        Some(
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
                        .min_w_0()
                        .truncate()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.accent_text)
                        .child(text),
                )
                .child(
                    ui::icon_button("selection-move", "vault", "Mover a otra rama", None, t)
                        .on_click(cx.listener(|v, _, w, cx| {
                            v.ask_move(v.explorer.selection.notes.clone(), w, cx)
                        })),
                )
                .child(
                    ui::icon_button("selection-more", "more", "Más acciones", None, t).on_click(
                        cx.listener(|v, e: &ClickEvent, w, cx| {
                            let notes = v.explorer.selection.notes.clone();
                            if let Some(first) = notes.first().cloned() {
                                v.show_many(first, notes, e.position(), w, cx);
                            }
                        }),
                    ),
                )
                .child(
                    ui::icon_button("selection-trash", "trash", "Enviar a la papelera", None, t)
                        .on_click(cx.listener(|v, _, w, cx| {
                            v.ask_trash(v.explorer.selection.notes.clone(), w, cx)
                        })),
                )
                .child(
                    ui::icon_button("selection-clear", "close", "Quitar la selección", None, t)
                        .on_click(cx.listener(|v, _, _, cx| v.clear_selection(cx))),
                ),
        )
    }

    pub(super) fn batch_dialog(&self, dialog: &Dialog, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let cancel = ui::button("cancel-batch", "Cancelar", ui::Kind::Plain, true, t)
            .on_click(cx.listener(|v, _, w, cx| v.close_batch(w, cx)));
        if let Dialog::Mic { editor, denied } = dialog {
            return self.mic_dialog(editor, *denied, cancel, cx);
        }
        let actions = |confirm: Stateful<Div>| {
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(cancel)
                .child(confirm)
        };
        match dialog {
            Dialog::Trash(paths) => {
                let title = format!("¿Enviar {} a la papelera?", count(paths.len()));
                let confirm = ui::button(
                    "confirm-batch",
                    "Enviar a la papelera",
                    ui::Kind::Danger,
                    true,
                    t,
                )
                .on_click(cx.listener(|v, _, w, cx| v.confirm_trash(w, cx)));
                let card = div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(ui::heading(title))
                    .child(div().text_color(t.muted).child(format!(
                        "{}. Se podrán restaurar durante 30 días desde la Papelera de la vista avanzada, \
                         o desde la papelera del sistema.",
                        names(paths)
                    )))
                    .child(actions(confirm));
                ui::modal("batch-trash", "Enviar a la papelera", card, t)
            }
            Dialog::Consent { paths, vault } => {
                let confirm = ui::button(
                    "confirm-batch",
                    "Mover igualmente",
                    ui::Kind::Primary,
                    true,
                    t,
                )
                .on_click(cx.listener(|v, _, w, cx| {
                    if let Some(Dialog::Consent { paths, vault }) = v.explorer.batch.take() {
                        v.move_to(paths, vault, true, w, cx);
                    }
                }));
                let card = div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(ui::heading("¿Mover hojas excluidas de la memoria?"))
                    .child(div().text_color(t.muted).child(format!(
                        "{} {} excluidas de la memoria en esta rama. En «{}» la memoria podrá consultarlas.",
                        names(paths),
                        if paths.len() == 1 { "está" } else { "están" },
                        label(vault)
                    )))
                    .child(actions(confirm));
                ui::modal("batch-consent", "Mover hojas excluidas", card, t)
            }
            Dialog::Move(m) => self.mover_view(m, cx),
            Dialog::Mic { .. } => unreachable!(),
        }
    }

    fn mover_view(&self, m: &Mover, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let title = match m.paths.as_slice() {
            [one] => format!("Mover «{}» a otra rama", note_drag::name(one)),
            many => format!("Mover {} a otra rama", count(many.len())),
        };
        let mut list = div()
            .id("move-targets")
            .flex()
            .flex_col()
            .max_h(px(220.))
            .overflow_y_scroll();
        match &m.vaults {
            None => {
                list = list.child(
                    div()
                        .px(px(9.))
                        .py(px(6.))
                        .text_color(t.muted)
                        .child("Leyendo las ramas…"),
                )
            }
            Some(vaults) if vaults.is_empty() => {
                list = list.child(
                    div()
                        .px(px(9.))
                        .py(px(6.))
                        .text_color(t.muted)
                        .child("No hay otras ramas. Crea una o elige una carpeta."),
                )
            }
            Some(vaults) => {
                for (i, vault) in vaults.iter().enumerate() {
                    let duplicate = vaults.iter().any(|o| {
                        o.path != vault.path && o.path.file_name() == vault.path.file_name()
                    });
                    let name = if duplicate {
                        ui::short_path(&vault.path)
                    } else {
                        label(&vault.path)
                    };
                    let target = vault.path.clone();
                    let usable = !vault.blocked() && !m.busy;
                    list = list.child(
                        ui::menu_item(("target", i), "vault", name, t)
                            .child(scope::badge(vault, t))
                            .when(!usable, |d| d.opacity(0.5))
                            .when(usable, |d| {
                                d.on_click(cx.listener(move |v, _, w, cx| {
                                    let Some(Dialog::Move(m)) = &v.explorer.batch else {
                                        return;
                                    };
                                    let paths = m.paths.clone();
                                    v.move_to(paths, target.clone(), false, w, cx);
                                }))
                            }),
                    );
                }
            }
        }
        let footer = if let Some(field) = &m.create {
            let parent = m
                .parent
                .as_deref()
                .map_or_else(|| "Elige una carpeta".to_string(), ui::short_path);
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .child("Nueva rama"),
                )
                .child(field.clone())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_size(px(12.5))
                        .text_color(t.muted)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(format!("En {parent}")),
                        )
                        .child(
                            ui::button("vault-parent", "Cambiar…", ui::Kind::Plain, !m.busy, t)
                                .on_click(cx.listener(|v, _, w, cx| v.choose_parent(w, cx))),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            ui::button("back-batch", "Volver", ui::Kind::Plain, !m.busy, t)
                                .on_click(cx.listener(|v, _, w, cx| {
                                    if let Some(Dialog::Move(m)) = &mut v.explorer.batch
                                        && !m.busy
                                    {
                                        m.create = None;
                                        m.error = None;
                                        w.focus(&v.focus, cx);
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(
                            ui::button(
                                "create-vault",
                                "Crear y mover",
                                ui::Kind::Primary,
                                !m.busy,
                                t,
                            )
                            .on_click(cx.listener(|v, _, w, cx| v.create_and_move(w, cx))),
                        ),
                )
        } else {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    ui::button("new-vault", "Nueva rama…", ui::Kind::Plain, !m.busy, t)
                        .on_click(cx.listener(|v, _, w, cx| v.start_new_vault(w, cx))),
                )
                .child(
                    ui::button("pick-vault", "Elegir carpeta…", ui::Kind::Plain, !m.busy, t)
                        .on_click(cx.listener(|v, _, w, cx| v.choose_and_move(w, cx))),
                )
                .child(div().flex_1())
                .child(
                    ui::button("cancel-batch", "Cancelar", ui::Kind::Plain, true, t)
                        .on_click(cx.listener(|v, _, w, cx| v.close_batch(w, cx))),
                )
        };
        let card = div()
            .flex()
            .flex_col()
            .gap_3()
            .w(px(480.))
            .child(ui::heading(title))
            .child(div().text_size(px(13.)).text_color(t.muted).child(
                "Van a la raíz de la rama elegida. Los enlaces que apunten a ellas desde esta rama dejarán de funcionar.",
            ))
            .child(list)
            .children(m.error.clone().map(|e| ui::problem(e, t)))
            .child(ui::separator(t))
            .child(footer);
        ui::modal("move-vault", "Mover a otra rama", card, t)
    }
}

#[cfg(test)]
mod tests {
    use super::{Path, PathBuf, Pick, across, count, free_name, fs, io, pick, transfer};

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn picking_toggles_and_ranges_follow_the_visible_order() {
        let visible = paths(&["a.md", "b/c.md", "b/d.md", "e.md"]);
        let p = |s: &str| PathBuf::from(s);
        let one = pick(&visible, &[], None, &p("a.md"), Pick::Toggle);
        assert_eq!(one, paths(&["a.md"]));
        let two = pick(&visible, &one, None, &p("e.md"), Pick::Toggle);
        assert_eq!(two, paths(&["a.md", "e.md"]));
        assert_eq!(
            pick(&visible, &two, None, &p("a.md"), Pick::Toggle),
            paths(&["e.md"])
        );
        // Hacia atrás también, y siempre en el orden de la barra.
        let range = pick(
            &visible,
            &two,
            Some(Path::new("e.md")),
            &p("b/c.md"),
            Pick::Range,
        );
        assert_eq!(range, paths(&["b/c.md", "b/d.md", "e.md"]));
        // Sin punto de partida visible, solo la pulsada.
        let lone = pick(
            &visible,
            &[],
            Some(Path::new("oculta.md")),
            &p("b/d.md"),
            Pick::Range,
        );
        assert_eq!(lone, paths(&["b/d.md"]));
    }

    #[test]
    fn exports_never_overwrite() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let first = free_name(dir.path(), "Plan", "pdf");
        assert_eq!(first, dir.path().join("Plan.pdf"));
        fs::write(&first, "")?;
        let second = free_name(dir.path(), "Plan", "pdf");
        assert_eq!(second, dir.path().join("Plan (2).pdf"));
        fs::write(&second, "")?;
        assert_eq!(
            free_name(dir.path(), "Plan", "pdf"),
            dir.path().join("Plan (3).pdf")
        );
        assert_eq!(count(1), "1 hoja");
        assert_eq!(count(3), "3 hojas");
        Ok(())
    }

    #[test]
    fn notes_move_between_vaults_without_overwriting() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let (a, b) = (dir.path().join("A"), dir.path().join("B"));
        fs::create_dir_all(&a)?;
        fs::create_dir_all(&b)?;
        let src = a.join("Plan.md");
        fs::write(&src, "# Plan")?;
        // Lo abierto debe coincidir con el disco.
        assert!(transfer(&src, &b.join("Plan.md"), Some("otra cosa")).is_err());
        // No pisa una nota con el mismo nombre.
        fs::write(b.join("Plan.md"), "ya estaba")?;
        let clash = transfer(&src, &b.join("Plan.md"), None).unwrap_err();
        assert_eq!(clash.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(b.join("Plan.md"))?, "ya estaba");
        // Ni a una bóveda que ya no existe.
        assert!(transfer(&src, &dir.path().join("C/Plan.md"), None).is_err());
        assert_eq!(fs::read_to_string(&src)?, "# Plan");
        fs::remove_file(b.join("Plan.md"))?;
        transfer(&src, &b.join("Plan.md"), Some("# Plan"))?;
        assert!(!src.exists());
        assert_eq!(fs::read_to_string(b.join("Plan.md"))?, "# Plan");
        Ok(())
    }

    #[test]
    fn copying_across_disks_keeps_the_original_if_anything_fails() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let src = dir.path().join("Plan.md");
        let dest = dir.path().join("Copia.md");
        fs::write(&src, "texto")?;
        let failed = across(&src, &dest, |_| Err(io::Error::other("sin papelera")));
        assert!(failed.is_err());
        assert!(!dest.exists());
        assert_eq!(fs::read_to_string(&src)?, "texto");
        fs::write(&dest, "otra")?;
        assert!(across(&src, &dest, |_| unreachable!()).is_err());
        assert_eq!(fs::read_to_string(&dest)?, "otra");
        fs::remove_file(&dest)?;
        across(&src, &dest, |p| fs::remove_file(p))?;
        assert!(!src.exists());
        assert_eq!(fs::read_to_string(&dest)?, "texto");
        Ok(())
    }
}

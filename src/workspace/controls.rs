use super::palette::Command;
use super::panes::{Direction, Layout};
use super::*;

#[derive(Clone)]
struct DragTab {
    id: usize,
    title: String,
}

impl Render for DragTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        ui::surface(t)
            .px(px(12.))
            .py(px(6.))
            .rounded(t.round(6.))
            .text_size(px(13.))
            .text_color(t.text)
            .child(self.title.clone())
    }
}

pub(super) struct Draft {
    pane: usize,
    dir: PathBuf,
    /// Plantilla con la que nace la nota.
    pub template: Option<PathBuf>,
    pub name: Entity<input::TextInput>,
    pub saving: bool,
    folder: bool,
    board: bool,
    error: Option<String>,
    /// La lista para elegir otra carpeta está abierta.
    choosing: bool,
    /// Las carpetas de la rama, con su profundidad. Se leen al abrir la lista y se sueltan
    /// con el diálogo.
    folders: Option<Vec<(PathBuf, usize)>>,
}

/// Carpetas que se listan como mucho al elegir dónde crear.
const MAX_FOLDERS: usize = 500;

/// Las carpetas de `root`, la raíz incluida, en orden de árbol y con su profundidad. Salta las
/// ocultas y los enlaces, como el explorador, y se corta en `MAX_FOLDERS`.
fn folder_tree(root: &Path) -> Vec<(PathBuf, usize)> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<(PathBuf, usize)>) {
        if out.len() >= MAX_FOLDERS {
            return;
        }
        out.push((dir.to_owned(), depth));
        for entry in list(dir).unwrap_or_default() {
            if entry.folder {
                walk(&entry.path, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, 0, &mut out);
    out
}

pub(crate) fn note_name(name: &str) -> io::Result<String> {
    file_name(name, "md")
}
/// Nombre de archivo con la extensión dada, que se añade si no se escribió.
pub(crate) fn file_name(name: &str, ext: &str) -> io::Result<String> {
    let name = name.trim();
    let base = name.trim_end_matches(&format!(".{ext}"));
    let file = format!("{base}.{ext}");
    if !storage::valid(base) || !storage::valid(&file) {
        return Err(io::Error::other(
            "Escribe un nombre válido sin incluir una ruta.",
        ));
    }
    Ok(file)
}
pub(super) fn create_note(root: &Path, name: &str) -> io::Result<PathBuf> {
    let path = root.join(note_name(name)?);
    write_new(&path, "")?;
    Ok(path)
}

/// Crea la nota `path` con `text`, sin pisar una que ya exista.
pub(super) fn write_new(path: &Path, text: &str) -> io::Result<()> {
    use std::io::Write;
    let _mutation = yggdrasil::memory::note_mutation();
    let mut file = fs::File::create_new(path)?;
    file.write_all(text.as_bytes())?;
    confirmed(Change::Saved(path.to_owned()));
    Ok(())
}

impl Workspace {
    /// Crea la hoja `name` en `dir` con esas propiedades, sin abrirla ni pisar otra.
    pub(super) fn new_note_with(
        &mut self,
        dir: &Path,
        name: &str,
        props: &[(String, crate::properties::Value)],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        explorer::check_directory(&self.vault.path, dir).map_err(|e| e.to_string())?;
        let path = dir.join(note_name(name).map_err(|e| e.to_string())?);
        let mut text = String::new();
        for (key, value) in props {
            text = crate::properties::set(&text, key, Some(value))?;
        }
        write_new(&path, &text).map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                format!("Ya hay una hoja «{}» en esa carpeta.", name.trim())
            } else {
                e.to_string()
            }
        })?;
        self.learn(&path, &text, cx);
        if let Some(entries) = self.visible_entries(Some(dir)) {
            explorer::insert_entry(entries, &path, false);
        }
        cx.notify();
        Ok(())
    }

    /// Crea una nota en la raíz sin pasar por el diálogo, salvo que algo falle.
    pub(super) fn create_named(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_create(
            self.panes.active,
            self.vault.path.clone(),
            false,
            window,
            cx,
        );
        if let Some(draft) = &self.draft {
            draft
                .name
                .update(cx, |field, cx| field.sync(name.into(), cx));
            self.save(window, cx);
        }
    }
    pub(super) fn new_canvas(&mut self, dir: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        if self.draft.is_none() {
            self.start_create(self.panes.active, dir, false, w, cx);
            if let Some(draft) = &mut self.draft {
                draft.board = true;
                draft.name.update(cx, |field, _| {
                    field.placeholder = "Nombre del canvas".into()
                });
            }
        }
    }

    /// Crea «Sin título.base» (o «Sin título 2.base»…) en `dir`, con una tabla de las
    /// notas de esa carpeta, y la abre.
    pub(super) fn new_base(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        let root = self.vault.path.clone();
        let target = dir.clone();
        let pane = self.panes.active;
        let task = cx.background_executor().spawn(async move {
            explorer::check_directory(&root, &dir)?;
            let folder = dir.strip_prefix(&root).unwrap_or(Path::new(""));
            let folder = folder.to_string_lossy().replace('\\', "/");
            let text = crate::bases::new_base_yaml(&folder);
            for n in 1..1000 {
                let name = match n {
                    1 => "Sin título.base".to_owned(),
                    n => format!("Sin título {n}.base"),
                };
                let path = dir.join(name);
                match write_new(&path, &text) {
                    Ok(()) => return Ok((path, text)),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e),
                }
            }
            Err(io::Error::other(
                "Ya hay demasiadas Bases sin título en esa carpeta.",
            ))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok((path, text)) => {
                        match view.visible_entries(Some(&target)) {
                            Some(entries) => explorer::insert_entry(entries, &path, false),
                            None => view.toggle(target, cx),
                        }
                        view.panes.active = pane;
                        if !view.panes.current().blank() {
                            view.panes.add(pane);
                        }
                        let tab = view.panes.current();
                        tab.read_id += 1;
                        let id = tab.id;
                        view.install(id, path, Ok(text), true, window, cx);
                        view.survey_notes(cx);
                    }
                    Err(error) => view.announce(format!("No se pudo crear la Base: {error}"), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn start_create(
        &mut self,
        pane: usize,
        dir: PathBuf,
        folder: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.draft.is_some()
            || self.editing.pending.is_some()
            || self.explorer.busy
            || self.explorer.form.is_some()
        {
            return;
        }
        self.menu = None;
        self.panes.active = pane;
        let name = cx.new(|cx| {
            let mut field = input::new(cx);
            field.placeholder = if folder {
                "Nombre de la carpeta"
            } else {
                "Nombre de la hoja"
            }
            .into();
            field
        });
        window.focus(&name.read(cx).focus_handle(cx), cx);
        self.draft = Some(Draft {
            pane,
            dir,
            template: None,
            folder,
            board: false,
            name,
            saving: false,
            error: None,
            choosing: false,
            folders: None,
        });
        cx.notify();
    }

    /// La carpeta en la que se está: la elegida en la vista avanzada o, en la simple, la fila
    /// del árbol que se pulsó por última vez (o la carpeta de esa hoja). Si no hay ninguna, o
    /// ya no existe, la raíz de la rama.
    pub(super) fn focus_dir(&self, cx: &App) -> PathBuf {
        let root = &self.vault.path;
        let chosen = if theme::advanced(cx) {
            Some(self.new_note_dir())
        } else {
            self.keys.cursor.as_ref().and_then(|path| {
                if path.is_dir() {
                    Some(path.clone())
                } else {
                    path.parent().map(Path::to_owned)
                }
            })
        };
        chosen
            .filter(|dir| dir.starts_with(root) && dir.is_dir())
            .unwrap_or_else(|| root.clone())
    }

    /// Abre o cierra la lista de carpetas del diálogo de crear. La primera vez la lee en
    /// segundo plano.
    fn choose_dir(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        draft.choosing = !draft.choosing;
        if draft.choosing && draft.folders.is_none() {
            let root = self.vault.path.clone();
            let job = cx
                .background_executor()
                .spawn(async move { folder_tree(&root) });
            cx.spawn(async move |this, cx| {
                let folders = job.await;
                this.update(cx, |view, cx| {
                    if let Some(draft) = view.draft.as_mut() {
                        draft.folders = Some(folders);
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    fn pick_dir(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(draft) = self.draft.as_mut() {
            draft.dir = dir;
            draft.choosing = false;
            draft.error = None;
            window.focus(&draft.name.read(cx).focus_handle(cx), cx);
            cx.notify();
        }
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.draft.as_ref().is_some_and(|d| d.saving) {
            return;
        }
        self.draft = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        if draft.saving {
            return;
        }
        draft.saving = true;
        draft.error = None;
        let pane = draft.pane;
        let folder = draft.folder;
        let board = draft.board;
        let template = draft.template.clone();
        let name = draft.name.read(cx).content.clone();
        let root = self.vault.path.clone();
        let dir = draft.dir.clone();
        let target = dir.clone();
        let focus = self.focus.clone();
        window.focus(&focus, cx);
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            explorer::check_directory(&root, &dir)?;
            if folder {
                storage::create(&dir, name.trim()).map(|_| (dir.join(name.trim()), String::new()))
            } else if board {
                let path = dir.join(canvases::filename(&name, "ycanvas")?);
                yggdrasil::canvas_server::create(&path).map_err(io::Error::other)?;
                Ok((path, String::new()))
            } else if let Some(template) = template {
                let path = dir.join(note_name(&name)?);
                let title = path.file_stem().unwrap_or_default().to_string_lossy();
                let now = jiff::Zoned::now();
                // Un tipo da su etiqueta, sus valores por defecto y su plantilla.
                let text = if crate::types::is_type_file(&root, &template) {
                    let name = template.file_stem().unwrap_or_default().to_string_lossy();
                    let ty = crate::types::get(&root, &name)?;
                    crate::types::note_text(&ty, &title, &now, Vec::new())
                        .map_err(io::Error::other)?
                } else {
                    crate::journal::starting_text(Some(&template), &title, &now)?
                };
                write_new(&path, &text)?;
                Ok((path, text))
            } else {
                create_note(&dir, &name).map(|path| (path, String::new()))
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok((path, text)) => {
                        view.draft = None;
                        match view.visible_entries(Some(&target)) {
                            Some(entries) => explorer::insert_entry(entries, &path, folder),
                            // La carpeta estaba plegada: al abrirla se lee ya con lo nuevo.
                            None => view.toggle(target, cx),
                        }
                        if folder {
                            view.survey_notes(cx);
                            cx.notify();
                            return;
                        }

                        view.panes.active = pane;
                        if !view.panes.current().blank() {
                            view.panes.add(pane);
                        }
                        if board {
                            view.survey_notes(cx);
                            return view.open_canvas(path, window, cx);
                        }
                        view.learn(&path, &text, cx);
                        let tab = view.panes.current();
                        tab.read_id += 1;
                        let target = tab.id;
                        view.install(target, path, Ok(text), true, window, cx);
                    }
                    Err(error) => {
                        if let Some(draft) = view.draft.as_mut() {
                            draft.saving = false;
                            draft.error = Some(if error.kind() == io::ErrorKind::AlreadyExists {
                                "Ese nombre ya existe. Elige otro.".into()
                            } else {
                                error.to_string()
                            });
                            window.focus(&draft.name.read(cx).focus_handle(cx), cx);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        if self.editing.canvas_warning.is_some() {
            if key.key == "escape" {
                self.editing.canvas_warning = None;
                cx.notify();
            }
            if !matches!(key.key.as_str(), "tab" | "enter" | "space") {
                cx.stop_propagation();
                window.prevent_default();
            }
            return;
        }
        if self.lookup.is_some() && self.editing.pending.is_none() && self.editing.leaving.is_none()
        {
            if self.lookup_key(key, window, cx) {
                cx.stop_propagation();
                window.prevent_default();
            }
            return;
        }
        if self.scope_key(key, window, cx)
            || self.palette_key(key, window, cx)
            || self.keyboard_key(key, window, cx)
            || self.look_key(key, window, cx)
            || self.review_key(key, window, cx)
            || self.trash_key(key, window, cx)
            || self.ask_key(key, window, cx)
            || self.dress_key(key, window, cx)
            || self.explorer_key(key, window, cx)
            || self.edit_key(key, window, cx)
        {
            cx.stop_propagation();
            window.prevent_default();
            return;
        }
        match key.key.as_str() {
            "escape" if cx.stop_active_drag(window) => {}
            "escape" if self.menu.is_some() => {
                self.menu = None;
                cx.notify();
            }
            "escape" if self.draft.is_some() => self.cancel(window, cx),
            "escape" if self.kit.focus.is_some() && !self.blocked() => {
                self.toggle_focus(window, cx)
            }
            "enter"
                if self
                    .draft
                    .as_ref()
                    .is_some_and(|d| d.name.read(cx).focus_handle(cx).is_focused(window)) =>
            {
                self.save(window, cx)
            }
            // Fuera de la nota y de los campos de texto, Tab recorre los botones.
            "tab" if !key.modifiers.control && !key.modifiers.secondary(cx) => {
                if self.keys.region != keyboard::Region::None {
                    self.keys.region = keyboard::Region::None;
                }
                if key.modifiers.shift {
                    window.focus_prev(cx)
                } else {
                    window.focus_next(cx)
                }
            }
            "tab" if key.modifiers.control => self.cycle_tab(key.modifiers.shift, window, cx),
            name if key.modifiers.secondary(cx)
                && !key.modifiers.alt
                && !event.is_held
                && !self.blocked() =>
            {
                match (name, key.modifiers.shift) {
                    ("n", false) => self.run(Command::NewNote, window, cx),
                    ("n", true) => self.run(Command::NewFolder, window, cx),
                    ("t", false) => self.run(Command::NewTab, window, cx),
                    ("g", false) => self.run(Command::Map, window, cx),
                    ("g", true) => self.run(Command::Schema, window, cx),
                    ("d", true) => self.run(Command::Today, window, cx),
                    ("j", true) => self.run(Command::Journal, window, cx),
                    ("m", true) => self.run(Command::Focus, window, cx),
                    ("o", true) => self.run(Command::Outline, window, cx),
                    ("e", true) => self.run(Command::Extract, window, cx),
                    ("b", true) => self.run(Command::Bookmark, window, cx),
                    ("\\", false) => self.run(Command::Sidebar, window, cx),
                    ("f", true) => self.open_lookup(window, cx),
                    ("k" | "p", false) => self.open_palette(window, cx),
                    ("w", false) => {
                        let pane = self.panes.active;
                        let tab = self.panes.items[&pane].current;
                        self.navigate(Navigation::Close(pane, tab), window, cx)
                    }
                    (digit, false)
                        if matches!(digit, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9") =>
                    {
                        let index = digit.parse::<usize>().unwrap() - 1;
                        self.show_tab(index, window, cx)
                    }
                    _ => return,
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        window.prevent_default();
    }

    pub(super) fn show_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.panes.items.get_mut(&self.panes.active).unwrap();
        if index < pane.tabs.len() {
            pane.activate(index);
            self.focus_editor(window, cx);
            cx.notify();
        }
    }

    fn cycle_tab(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let pane = &self.panes.items[&self.panes.active];
        let count = pane.tabs.len();
        let step = if back { count - 1 } else { 1 };
        self.show_tab((pane.current + step) % count, window, cx);
    }

    /// El teclado sigue a la pestaña visible, nunca a una que quedó oculta.
    pub(super) fn focus_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = match &self.panes.current().editor {
            Some(editor) => editor.read(cx).focus_handle(cx),
            None => self.focus.clone(),
        };
        window.focus(&focus, cx);
    }

    pub(super) fn dialog(&self, draft: &Draft, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let free = !draft.saving;
        let title = if draft.board {
            "Nuevo canvas"
        } else if draft.folder {
            "Nueva carpeta"
        } else {
            "Nueva hoja"
        };
        let mut place = vec![label(&self.vault.path)];
        place.extend(crumbs(&self.vault.path, &draft.dir.join("_")));
        let choosing = draft.choosing;
        let card = div()
            .child(ui::heading(title))
            .child(draft.name.clone())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(13.))
                    .text_color(t.muted)
                    .child(ui::icon("folder", 15., t.muted))
                    .child(div().flex_1().min_w_0().truncate().child(place.join(" / ")))
                    .child(
                        ui::button(
                            "choose-dir",
                            if choosing { "Listo" } else { "Cambiar" },
                            ui::Kind::Plain,
                            free,
                            t,
                        )
                        .on_click(cx.listener(|v, _, _, cx| v.choose_dir(cx))),
                    ),
            )
            .when(choosing, |d| d.child(self.folder_choices(draft, cx)))
            .children(draft.error.clone().map(|e| ui::problem(e, t)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        ui::button("cancel", "Cancelar", ui::Kind::Plain, free, t)
                            .on_click(cx.listener(|v, _, w, cx| v.cancel(w, cx))),
                    )
                    .child(
                        ui::button("create", "Crear", ui::Kind::Primary, free, t)
                            .on_click(cx.listener(|v, _, w, cx| v.save(w, cx))),
                    ),
            );
        ui::modal("create-entry", title, card, t)
    }

    /// La lista de carpetas del diálogo de crear: la raíz arriba y cada carpeta bajo la suya.
    fn folder_choices(&self, draft: &Draft, cx: &Context<Self>) -> Stateful<Div> {
        let t = theme::of(cx);
        let list = div()
            .id("dir-choices")
            .role(Role::ListBox)
            .aria_label("Carpetas de la rama")
            .max_h(px(220.))
            .overflow_y_scroll()
            .p(px(4.))
            .rounded(t.round(8.))
            .border_1()
            .border_color(t.line)
            .bg(t.raised)
            .text_size(px(13.));
        let Some(folders) = draft.folders.as_deref() else {
            return list.child(
                div()
                    .px(px(8.))
                    .py(px(6.))
                    .text_color(t.faint)
                    .child("Leyendo…"),
            );
        };
        let root = &self.vault.path;
        list.children(folders.iter().enumerate().map(|(i, (dir, depth))| {
            let on = *dir == draft.dir;
            let name = if dir == root {
                label(root)
            } else {
                dir.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            };
            let dir = dir.clone();
            div()
                .id(("dir-choice", i))
                .role(Role::ListBoxOption)
                .aria_label(name.clone())
                .aria_selected(on)
                .flex()
                .items_center()
                .gap(px(7.))
                .h(px(28.))
                .pl(px(8. + 14. * *depth as f32))
                .pr(px(8.))
                .rounded(t.round(6.))
                .cursor_pointer()
                .text_color(if on { t.text } else { t.muted })
                .when(on, |d| d.bg(t.accent_soft))
                .when(!on, |d| d.hover(|s| s.bg(t.hover)))
                .child(ui::icon(
                    if *depth == 0 { "vault" } else { "folder" },
                    14.,
                    if on { t.accent_text } else { t.faint },
                ))
                .child(div().min_w_0().truncate().child(name))
                .on_click(cx.listener(move |v, _, w, cx| v.pick_dir(dir.clone(), w, cx)))
        }))
    }

    fn split_menu(&self, id: usize, cx: &Context<Self>) -> Stateful<Div> {
        let t = theme::of(cx);
        let option = |icon, name: &'static str, direction| {
            ui::menu_item(name, icon, name, t).on_click(cx.listener(move |v, _, _, cx| {
                v.menu = None;
                v.split(id, direction);
                cx.notify();
            }))
        };
        ui::keyboard_menu("split-menu", self.keys.menu.as_ref(), t)
            .w(px(210.))
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.menu = None;
                cx.notify();
            }))
            .child(option(
                "split-right",
                "Dividir a la derecha",
                Direction::Right,
            ))
            .child(option("split-down", "Dividir abajo", Direction::Down))
    }

    /// `top` y `corner` dicen si el panel toca la barra de la ventana y su esquina izquierda.
    /// `corner` y `edge` marcan el panel que toca la esquina superior izquierda y la derecha.
    pub(super) fn layout(
        &self,
        node: &Layout,
        top: bool,
        corner: bool,
        edge: bool,
        cx: &Context<Self>,
    ) -> Div {
        let frame = div().flex().flex_1().min_w_0().min_h_0().overflow_hidden();
        match node {
            Layout::Split(direction, a, b) => {
                let down = matches!(direction, Direction::Down);
                frame
                    .when(down, |d| d.flex_col())
                    .child(self.layout(a, top, corner, edge && down, cx))
                    // Una línea entre los paneles. Pintar todo el marco con su color y dejar
                    // un hueco de 1 px la hacía asomar por los paneles translúcidos.
                    .child(
                        div()
                            .flex_none()
                            .when(down, |d| d.h(px(1.)).w_full())
                            .when(!down, |d| d.w(px(1.)).h_full())
                            .bg(theme::of(cx).line_strong),
                    )
                    .child(match **b {
                        // El panel nuevo se abre paso desde el borde de la división.
                        Layout::Leaf(id) if self.motion.split(id) < 1. => {
                            let p = self.motion.split(id);
                            // El fondo es opaco: solo el contenido se funde.
                            div()
                                .flex()
                                .flex_grow(p)
                                .flex_shrink_1()
                                .flex_basis(px(0.))
                                .min_w_0()
                                .min_h_0()
                                .overflow_hidden()
                                .bg(theme::pane(cx))
                                .child(
                                    self.layout(b, top && !down, false, edge && !down, cx)
                                        .opacity(p),
                                )
                        }
                        _ => self.layout(b, top && !down, false, edge && !down, cx),
                    })
            }
            Layout::Leaf(id) => frame.child(self.panel(*id, top, corner, edge, cx)),
        }
    }

    fn tab_strip(&self, id: usize, top: bool, cx: &Context<Self>) -> Stateful<Div> {
        let t = theme::of(cx);
        let pane = &self.panes.items[&id];
        let focused = id == self.panes.active;
        let (accent, hover) = (t.accent, t.hover);
        let mut strip = div()
            .id("tabs")
            .role(Role::TabList)
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap(px(2.))
            .overflow_x_scroll()
            .track_scroll(&pane.strip);
        for (index, item) in pane.tabs.iter().enumerate() {
            let title = match item.shown() {
                Some(path) => self.shown_name(path),
                None if item.map.is_some() => "Mapa de hojas".into(),
                None if item.journal.is_some() => "Diario".into(),
                #[cfg(any(windows, target_os = "macos"))]
                None if let Some(web) = &item.web => web.title.to_string(),
                None if item.tables.is_some() => "Diagrama SQL".into(),
                None if let Some(plugin) = &item.plugin => plugin.title.clone(),
                None => "Nueva pestaña".into(),
            };
            let failed = item.path().is_some_and(|path| self.editing.failed(path));
            let current = index == pane.current;
            let keyed =
                current && id == self.panes.active && self.keys.lit == keyboard::Region::Tabs;
            let icon = item
                .editor
                .as_ref()
                .and_then(|editor| header::icon_of(&editor.read(cx).content));
            let group = SharedString::from(format!("tab-{}", item.id));
            let tab_id = item.id;
            strip = strip.child(
                div()
                    .id(("tab", item.id))
                    .group(group.clone())
                    .role(Role::Tab)
                    .aria_label(title.clone())
                    .aria_selected(current)
                    .on_drag(
                        DragTab {
                            id: item.id,
                            title: title.clone(),
                        },
                        |drag, _, _, cx| cx.new(|_| drag.clone()),
                    )
                    .drag_over::<DragTab>(move |s, _, _, _| s.border_color(accent))
                    .on_drop(cx.listener(move |view, drag: &DragTab, _, cx| {
                        view.panes.relocate(drag.id, id, index);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |v, _, window, cx| {
                        v.panes.active = id;
                        v.show_tab(index, window, cx);
                    }))
                    .on_aux_click(cx.listener(move |v, event: &ClickEvent, window, cx| {
                        if event.is_middle_click() {
                            v.navigate(Navigation::Close(id, index), window, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                            v.tab_menu = Some((id, tab_id, e.position));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .flex_none()
                    .h(px(30.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .pl(px(11.))
                    .pr(px(4.))
                    .rounded(t.round(8.))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .text_color(if current && focused { t.text } else { t.muted })
                    .when(current, |d| {
                        d.border_color(t.line).font_weight(FontWeight::MEDIUM)
                    })
                    // Elegida con el teclado (F6): se marca como el resto de lo enfocado.
                    .when(keyed, |d| d.border_color(t.text))
                    .child(motion::glow("current", t.raised, 7., current))
                    .when(!current, |d| {
                        d.child(motion::hover(hover, 7.))
                            .active(move |s| s.bg(hover))
                    })
                    .when(failed, |d| d.child(ui::icon("alert", 14., t.danger)))
                    .when_some(icon, |d, icon| {
                        d.gap(px(6.))
                            .child(header::badge(Some(&icon), 14., t.muted))
                    })
                    .child(div().max_w(px(180.)).truncate().child(title))
                    .child(
                        ui::icon_button("close", "close", "Cerrar pestaña", Some(ui::keys("W")), t)
                            .size(px(20.))
                            .when(!current, |d| {
                                d.opacity(0.)
                                    .group_hover(group, |s| s.opacity(1.))
                                    .tab_stop(false)
                            })
                            .on_click(cx.listener(move |v, _, window, cx| {
                                cx.stop_propagation();
                                v.navigate(Navigation::Close(id, index), window, cx);
                                cx.notify();
                            })),
                    ),
            );
        }
        let rest = div()
            .id("append")
            .min_w(px(14.))
            .flex_1()
            .h_full()
            .border_l_1()
            .border_color(transparent_black())
            .drag_over::<DragTab>(move |s, _, _, _| s.border_color(accent))
            .on_drop(cx.listener(move |view, drag: &DragTab, _, cx| {
                view.panes.relocate(drag.id, id, usize::MAX);
                cx.stop_propagation();
                cx.notify();
            }));
        strip
            .child(if top { ui::drag_region(rest) } else { rest })
            .children(self.tab_menu(id, cx))
    }

    /// Clic derecho en una pestaña: cerrarla, cerrar las demás o cerrarlas todas.
    fn tab_menu(&self, pane: usize, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (owner, tab, pos) = self.tab_menu?;
        if owner != pane {
            return None;
        }
        let tabs = &self.panes.items.get(&pane)?.tabs;
        let index = tabs.iter().position(|t| t.id == tab)?;
        let t = theme::of(cx);
        let option = |name: &'static str, action: fn(usize, usize, usize) -> Navigation| {
            ui::menu_item(name, "close", name, t).on_click(cx.listener(move |v, _, w, cx| {
                v.tab_menu = None;
                v.navigate(action(pane, index, tab), w, cx);
                cx.notify();
            }))
        };
        let alone = tabs.len() == 1;
        let menu = ui::keyboard_menu("tab-menu", self.keys.menu.as_ref(), t)
            .w(px(230.))
            .child(option("Cerrar", |pane, index, _| {
                Navigation::Close(pane, index)
            }))
            .when(!alone, |d| {
                d.child(option("Cerrar las demás", |pane, _, tab| {
                    Navigation::CloseMany(pane, Some(tab))
                }))
            })
            .child(option("Cerrar todas", |pane, _, _| {
                Navigation::CloseMany(pane, None)
            }))
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.tab_menu = None;
                cx.notify();
            }));
        Some(deferred(
            anchored()
                .position(pos)
                .snap_to_window_with_margin(px(6.))
                .child(motion::enter("tab-menu", menu)),
        ))
    }

    /// Silueta de la nota mientras llega, con el nombre de lo que se pidió.
    fn waiting(&self, loading: &panes::Loading, cx: &Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let line = |width: f32, height: f32| {
            div()
                .h(px(height))
                .w(relative(width))
                .rounded(t.round(6.))
                .bg(t.active)
        };
        let reason = if loading.cloud {
            "Descargando la hoja de iCloud…"
        } else {
            "Abriendo la hoja…"
        };
        let body = div()
            .w_full()
            .max_w(theme::column(cx))
            .px(px(40.))
            .pt(px(72.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(div().text_color(t.muted).child(reason))
            .child(motion::pulse(
                "lines",
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(line(0.42, 26.).mb(px(8.)))
                    .children([0.96, 0.9, 0.98, 0.55].map(|width| line(width, 12.))),
            ));
        div()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .justify_center()
            .child(motion::rise(("waiting", loading.read_id), 200, 0., body))
    }

    fn panel(
        &self,
        id: usize,
        top: bool,
        corner: bool,
        edge: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let t = theme::of(cx);
        let pane = &self.panes.items[&id];
        let tab = pane.tab();
        // Los botones de la ventana quedan libres al ritmo al que se retira la barra.
        let free = 1. - self.motion.side();
        let focus = self.kit.focus.is_some();
        let corner = corner && free > 0. && !focus;
        let soft = t.accent_soft;
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(ui::BAR))
            .px(px(8.))
            .gap(px(4.))
            .bg(t.side)
            .border_b_1()
            .border_color(t.line)
            .when(corner, |d| {
                d.pl(px(8. + (ui::LIGHTS.max(8.) - 8.) * free)).child(
                    ui::icon_button(
                        "show-sidebar",
                        "sidebar",
                        "Mostrar la barra lateral",
                        Some(ui::keys("\\")),
                        t,
                    )
                    .opacity(free)
                    .on_click(cx.listener(|v, _, w, cx| v.run(Command::Sidebar, w, cx))),
                )
            })
            .when(focus, |d| d.child(self.focus_strip(cx)))
            .when(!focus, |d| d.child(self.tab_strip(id, top, cx)))
            .when(!focus, |d| {
                d.child(
                    ui::icon_button("plus", "plus", "Nueva pestaña", Some(ui::keys("T")), t)
                        .on_click(cx.listener(move |v, _, w, cx| {
                            v.panes.active = id;
                            v.run(Command::NewTab, w, cx);
                        })),
                )
            })
            .when(!focus, |d| {
                d.child(
                    div()
                        .child(
                            ui::icon_button("split", "split-right", "Dividir el panel", None, t)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.panes.active = id;
                                    v.menu = Some(id);
                                    cx.notify();
                                })),
                        )
                        .when(self.menu == Some(id), |d| {
                            d.child(deferred(
                                anchored()
                                    .anchor(Anchor::TopRight)
                                    .offset(point(px(28.), px(4.)))
                                    .snap_to_window_with_margin(px(6.))
                                    .child(motion::enter("split-menu", self.split_menu(id, cx))),
                            ))
                        }),
                )
            })
            .when(cfg!(windows) && edge, |d| {
                d.pr_0().child(ui::controls_room())
            });
        let panel = div()
            .id(("panel", id))
            .drag_over::<DragTab>(move |s, _, _, _| s.bg(soft))
            .on_drop(cx.listener(move |view, drag: &DragTab, _, cx| {
                if view.panes.items[&id]
                    .tabs
                    .iter()
                    .all(|tab| tab.id != drag.id)
                {
                    view.panes.relocate(drag.id, id, usize::MAX);
                    cx.notify();
                }
            }))
            // Una hoja de la lista de la vista avanzada se abre en el panel donde se suelta.
            .drag_over::<note_drag::ListDrag>(move |s, _, _, _| s.bg(soft))
            .on_drop(
                cx.listener(move |view, drag: &note_drag::ListDrag, window, cx| {
                    view.panes.active = id;
                    view.navigate(Navigation::Open(drag.0.clone()), window, cx);
                }),
            )
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::pane(cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, _, _, cx| {
                    if v.panes.active != id {
                        v.panes.active = id;
                        cx.notify();
                    }
                }),
            )
            .child(bar)
            .children(
                tab.error
                    .clone()
                    .map(|e| ui::problem(e, t).flex_none().px(px(24.)).py(px(12.))),
            );
        // Con varios paneles, un velo leve deja claro cuál recibe el teclado.
        let veil = motion::glow("veil", t.canvas.opacity(0.28), 0., id != self.panes.active);
        if let Some(loading) = tab.loading().filter(|loading| loading.slow) {
            return panel.child(self.waiting(loading, cx));
        }
        if let Some(board) = &tab.board {
            #[cfg(any(windows, target_os = "macos"))]
            return panel.child(self.embedded_canvas(tab, board, cx));
            #[cfg(not(any(windows, target_os = "macos")))]
            return panel.child(self.canvas_panel(board, true, cx));
        }
        if let Some((path, _)) = &tab.note {
            return panel.child(self.document(tab, path, cx).child(veil));
        }
        if let Some(view) = self.plugin_tab_view(tab, cx) {
            return panel.child(view.child(veil));
        }
        if let Some(tables) = &tab.tables {
            return panel.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(tables.map.clone())
                    .child(veil),
            );
        }
        if let Some((map, _)) = &tab.map {
            return panel.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(map.clone())
                    .child(veil),
            );
        }
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(web) = &tab.web {
            return panel.child(self.web_view(tab, web, cx));
        }
        if let Some((journal, _)) = &tab.journal {
            return panel.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(journal.clone())
                    .child(veil),
            );
        }
        let row = |name: &'static str, icon, key| {
            let hover = t.hover;
            div()
                .id(name)
                .role(Role::Button)
                .aria_label(name)
                .flex()
                .items_center()
                .gap(px(12.))
                .h(px(40.))
                .px(px(12.))
                .rounded(t.round(8.))
                .cursor_pointer()
                .child(motion::hover(hover, 8.))
                .child(ui::icon(icon, 18., t.muted))
                .child(div().flex_1().child(name))
                .child(ui::kbd(ui::keys(key), t))
        };
        panel.child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .child(motion::rise(
                    ("empty", tab.id),
                    260,
                    10.,
                    div()
                        .w(px(320.))
                        .max_w_full()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .text_size(px(14.))
                        .child(row("Buscar una hoja", "search", "K").on_click(cx.listener(
                            move |v, _, w, cx| {
                                v.panes.active = id;
                                v.open_palette(w, cx)
                            },
                        )))
                        .child(row("Nueva hoja", "note-plus", "N").on_click(cx.listener(
                            move |v, _, w, cx| {
                                v.panes.active = id;
                                v.run(Command::NewNote, w, cx)
                            },
                        )))
                        .child(row("Nueva carpeta", "folder-plus", "Mayús+N").on_click(
                            cx.listener(move |v, _, w, cx| {
                                v.panes.active = id;
                                v.run(Command::NewFolder, w, cx)
                            }),
                        ))
                        .child(row("Mapa de hojas", "graph", "G").on_click(cx.listener(
                            move |v, _, w, cx| {
                                v.panes.active = id;
                                v.run(Command::Map, w, cx)
                            },
                        ))),
                )),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{create_note, fs, io};

    #[test]
    fn new_note_validates_and_never_overwrites() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        for invalid in ["", "  ", ".md", "..", "../otras", "a/b", "a\\b"] {
            assert!(create_note(root, invalid).is_err());
        }
        assert_eq!(super::note_name("Plan.md.md")?, "Plan.md");
        assert_eq!(fs::read_dir(root)?.count(), 0);
        let path = create_note(root, "  Reunión  ")?;
        assert_eq!(path, root.join("Reunión.md"));
        assert_eq!(fs::metadata(&path)?.len(), 0);
        fs::write(&path, "texto")?;
        assert_eq!(
            create_note(root, "Reunión.md").unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read_to_string(path)?, "texto");
        Ok(())
    }
}

#[cfg(test)]
mod folder_tests {
    use super::folder_tree;
    use std::{fs, io};

    #[::core::prelude::v1::test]
    fn folders_come_in_tree_order_without_hidden_ones() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path();
        fs::create_dir_all(dir.join("Proyectos/Casa"))?;
        fs::create_dir_all(dir.join("Archivo"))?;
        fs::create_dir_all(dir.join(".yggdrasil/templates"))?;
        fs::write(dir.join("Proyectos/Plan.md"), "plan")?;
        let got: Vec<_> = folder_tree(dir)
            .into_iter()
            .map(|(path, depth)| {
                let name = path
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                (name, depth)
            })
            .collect();
        assert_eq!(
            got,
            vec![
                (String::new(), 0),
                ("Archivo".to_owned(), 1),
                ("Proyectos".to_owned(), 1),
                ("Proyectos/Casa".to_owned(), 2),
            ]
        );
        // Una carpeta que no existe solo devuelve ella misma, sin fallar.
        assert_eq!(folder_tree(&dir.join("ausente")).len(), 1);
        Ok(())
    }
}

//! Ayudas para escribir: la nota de hoy, las notas únicas y de plantilla, una nota al azar,
//! el modo foco, el esquema de la nota y los marcadores.
use super::*;
use crate::{bookmarks, journal};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::{cell::RefCell, ops::Range, rc::Rc};

/// Notas de más que esto no se cuentan para elegir una al azar.
const MAX_RANDOM: usize = 50_000;

#[derive(Default)]
pub(super) struct Kit {
    /// Modo foco. Guarda si la barra lateral estaba plegada, para dejarla igual al salir.
    pub focus: Option<bool>,
    /// El esquema de la nota está abierto.
    pub outline: bool,
    /// Marcadores de la bóveda que se lee. Se cargan la primera vez que se pintan.
    marks: Option<(PathBuf, Vec<bookmarks::Mark>)>,
    /// Los títulos de la última nota que se pintó en el esquema, para no releerla en cada cuadro.
    headings: RefCell<Option<(SharedString, Rc<Vec<Heading>>)>>,
}

/// Un título de la nota: nivel, texto y dónde está.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Heading {
    pub level: u8,
    pub text: String,
    pub range: Range<usize>,
}

/// Los títulos de un texto Markdown, sin contar las propiedades del principio.
pub(crate) fn headings(text: &str) -> Vec<Heading> {
    let mut found = Vec::new();
    let mut open: Option<Heading> = None;
    let options = Options::ENABLE_YAML_STYLE_METADATA_BLOCKS | Options::ENABLE_TABLES;
    for (event, span) in Parser::new_ext(text, options).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                open = Some(Heading {
                    level: level as u8,
                    text: String::new(),
                    range: span,
                });
            }
            Event::Text(part) | Event::Code(part) => {
                if let Some(heading) = &mut open {
                    heading.text.push_str(&part);
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some(mut heading) = open.take() {
                    heading.text = heading.text.trim().to_owned();
                    if !heading.text.is_empty() {
                        found.push(heading);
                    }
                }
            }
            _ => {}
        }
    }
    found
}

/// Una nota cualquiera de la bóveda que no sea `skip`.
fn pick(root: &Path, skip: Option<&Path>) -> Option<PathBuf> {
    let (mut notes, mut pending) = (Vec::new(), vec![root.to_owned()]);
    while let Some(dir) = pending.pop() {
        for (path, folder) in children(&dir).unwrap_or_default() {
            if folder {
                pending.push(path);
            } else if path.extension().is_some_and(|x| x == "md") && Some(path.as_path()) != skip {
                notes.push(path);
                if notes.len() == MAX_RANDOM {
                    pending.clear();
                    break;
                }
            }
        }
    }
    if notes.is_empty() {
        return None;
    }
    let at = (uuid::Uuid::new_v4().as_u128() % notes.len() as u128) as usize;
    Some(notes.swap_remove(at))
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Crea `path` con `text`. Si otro la creó un momento antes, se abre esa.
fn create(root: &Path, path: &Path, text: String) -> io::Result<(PathBuf, Option<String>)> {
    journal::ensure_parent(root, path)?;
    match controls::write_new(path, &text) {
        Ok(()) => Ok((path.to_owned(), Some(text))),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok((path.to_owned(), None)),
        Err(e) => Err(e),
    }
}

type Born = Task<io::Result<(PathBuf, Option<String>)>>;

impl Workspace {
    /// Abre la nota de hoy, creándola con su plantilla si aún no existe.
    pub(super) fn open_today(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.vault.path.clone();
        let task = cx.background_executor().spawn(async move {
            let kit = journal::Kit::current();
            let now = jiff::Zoned::now();
            let path = journal::daily_path(&root, &kit, now.date())?;
            if path.exists() {
                return Ok((path, None));
            }
            let text = journal::daily_text(&root, &kit, &stem(&path), &now)?;
            create(&root, &path, text)
        });
        self.born(task, window, cx);
    }

    /// Crea una nota titulada con la fecha y la hora, y la abre para escribir.
    pub(super) fn new_unique(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.vault.path.clone();
        let task = cx.background_executor().spawn(async move {
            let kit = journal::Kit::current();
            let path = journal::unique_path(&root, &kit, &jiff::Zoned::now())?;
            create(&root, &path, String::new())
        });
        self.born(task, window, cx);
    }

    /// Pide el nombre de una nota que nacerá en `dir` con el texto de `template`.
    pub(super) fn create_from(
        &mut self,
        dir: PathBuf,
        template: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_create(self.panes.active, dir, false, window, cx);
        if let Some(draft) = &mut self.draft {
            draft.name.update(cx, |field, _| {
                field.placeholder = format!("Nombre de la hoja ({})", stem(&template)).into()
            });
            draft.template = Some(template);
        }
    }

    /// «Nueva plantilla»: la crea vacía en la carpeta de sistema y la abre para escribirla.
    pub(super) fn new_template(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.vault.path.clone();
        let job = cx
            .background_executor()
            .spawn(async move { journal::save_template(&root, &name, "") });
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            this.update_in(cx, |view, window, cx| match result {
                Ok(path) => view.open_in_tab(path, window, cx),
                Err(error) => view.announce(error.to_string(), cx),
            })
            .ok();
        })
        .detach();
    }

    /// «Convertir en plantilla»: guarda una copia de la nota (con lo aún no guardado) en la
    /// carpeta de sistema. La nota se queda donde estaba.
    pub(super) fn save_as_template(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if path.extension().is_none_or(|e| e != "md") {
            self.announce("Solo una hoja puede ser una plantilla.", cx);
            return;
        }
        let text = match self.note_text(&path, cx) {
            Ok(text) => text,
            Err(error) => {
                self.announce(error.to_string(), cx);
                return;
            }
        };
        let root = self.vault.path.clone();
        let base = stem(&path);
        let job = cx.background_executor().spawn(async move {
            let name = journal::free_template_name(&root, &base);
            journal::save_template(&root, &name, &text).map(|_| name)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            this.update_in(cx, |view, _, cx| match result {
                Ok(name) => view.announce(format!("Guardada como plantilla «{name}»."), cx),
                Err(error) => view.announce(error.to_string(), cx),
            })
            .ok();
        })
        .detach();
    }

    /// Abre una nota cualquiera, para volver a lo que se escribió hace tiempo.
    pub(super) fn open_random(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.vault.path.clone();
        let current = self.panes.current().path().map(Path::to_owned);
        let task = cx.background_executor().spawn(async move {
            pick(&root, current.as_deref())
                .map(|path| (path, None))
                .ok_or_else(|| io::Error::other("No hay otras hojas en la rama."))
        });
        self.born(task, window, cx);
    }

    /// Abre la nota que dejó `task`. Si es nueva, aparece en el árbol y en los enlaces.
    fn born(&mut self, task: Born, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok((path, made)) => {
                        if let Some(text) = made {
                            view.show_born(&path);
                            view.learn(&path, &text, cx);
                        }
                        view.navigate(Navigation::Open(path), window, cx);
                    }
                    Err(error) => view.explorer.error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Pone en el árbol una nota recién creada y las carpetas nuevas que la contienen,
    /// allí donde su carpeta esté abierta.
    fn show_born(&mut self, path: &Path) {
        let root = self.vault.path.clone();
        let Ok(inner) = path.strip_prefix(&root) else {
            return;
        };
        let parts: Vec<_> = inner.components().collect();
        let mut parent = root;
        for (i, part) in parts.iter().enumerate() {
            let child = parent.join(part);
            let folder = i + 1 < parts.len();
            if let Some(entries) = self.visible_entries(Some(&parent))
                && (!folder || !entries.iter().any(|entry| entry.path == child))
            {
                explorer::insert_entry(entries, &child, folder);
            }
            parent = child;
        }
    }

    /// Entra o sale del modo foco: solo la nota, con el renglón que se escribe en el centro.
    pub(super) fn toggle_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on = match self.kit.focus.take() {
            Some(was_collapsed) => {
                if !was_collapsed {
                    self.motion.side.go(1., 260);
                }
                false
            }
            None => {
                self.kit.focus = Some(self.collapsed);
                self.menu = None;
                self.motion.side.go(0., 190);
                true
            }
        };
        let editors: Vec<_> = self.panes.tabs().filter_map(|t| t.editor.clone()).collect();
        for editor in editors {
            editor.update(cx, |editor, cx| {
                editor.typewriter = on;
                cx.notify();
            });
        }
        self.focus_editor(window, cx);
        cx.notify();
    }

    /// Lo que se ve en lugar de las pestañas en modo foco.
    pub(super) fn focus_strip(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .text_size(px(12.))
            .text_color(t.faint)
            .child(ui::icon("focus", 14., t.faint))
            .child("Modo foco · Esc para salir")
    }

    pub(super) fn toggle_outline(&mut self, cx: &mut Context<Self>) {
        self.kit.outline = !self.kit.outline;
        cx.notify();
    }

    /// Los títulos de la nota de la pestaña, guardados mientras su texto no cambie.
    fn outline_of(&self, content: &SharedString) -> Rc<Vec<Heading>> {
        let mut cache = self.kit.headings.borrow_mut();
        if let Some((text, found)) = cache.as_ref()
            && text.as_ptr() == content.as_ptr()
            && text.len() == content.len()
        {
            return found.clone();
        }
        let found = Rc::new(headings(content));
        *cache = Some((content.clone(), found.clone()));
        found
    }

    /// El esquema de la nota: sus títulos, sangrados por nivel. Al pulsar uno, se va a él.
    pub(super) fn outline_panel(&self, tab: &panes::Tab, cx: &Context<Self>) -> Option<Div> {
        if !self.kit.outline {
            return None;
        }
        let editor = tab.editor.clone()?;
        let t = theme::of(cx);
        let (content, caret) = {
            let editor = editor.read(cx);
            (editor.content.clone(), editor.caret())
        };
        let found = self.outline_of(&content);
        let here = found.iter().rposition(|h| h.range.start <= caret);
        let top = found.iter().map(|h| h.level).min().unwrap_or(1);
        let mut list = div()
            .id(("outline", tab.id))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(8.))
            .pb(px(16.))
            .flex()
            .flex_col()
            .gap(px(1.));
        if found.is_empty() {
            list = list.child(
                div()
                    .px(px(8.))
                    .py(px(6.))
                    .text_color(t.muted)
                    .line_height(px(20.))
                    .child("Esta hoja aún no tiene títulos."),
            );
        }
        let hover = t.hover;
        for (i, heading) in found.iter().enumerate() {
            let on = here == Some(i);
            let range = heading.range.clone();
            let editor = editor.clone();
            list = list.child(
                div()
                    .id(("outline-item", i))
                    .role(Role::Button)
                    .aria_label(heading.text.clone())
                    .flex_none()
                    .py(px(4.))
                    .pr(px(8.))
                    .pl(px(8. + 12. * f32::from(heading.level.saturating_sub(top))))
                    .rounded(t.round(6.))
                    .cursor_pointer()
                    .truncate()
                    .text_size(px(12.5))
                    .text_color(if on { t.text } else { t.muted })
                    .when(on, |d| d.bg(t.accent_soft).font_weight(FontWeight::MEDIUM))
                    .when(!on, |d| d.child(motion::hover(hover, 6.)))
                    .child(heading.text.clone())
                    .on_click(cx.listener(move |_, _, window, cx| {
                        editor.update(cx, |editor, cx| {
                            editor.highlight_fragment(range.clone(), window, cx)
                        });
                        window.focus(&editor.read(cx).focus_handle(cx), cx);
                    })),
            );
        }
        Some(
            div()
                .flex_none()
                .w(px(232.))
                .h_full()
                .flex()
                .flex_col()
                .border_l_1()
                .border_color(t.line)
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .px(px(16.))
                        .py(px(10.))
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.muted)
                        .child(ui::icon("outline", 14., t.muted))
                        .child(div().flex_1().child("Esquema"))
                        .child(
                            ui::icon_button(
                                ("outline-close", tab.id),
                                "close",
                                "Cerrar el esquema",
                                Some(ui::keys("Mayús+O")),
                                t,
                            )
                            .on_click(cx.listener(|v, _, _, cx| v.toggle_outline(cx))),
                        ),
                )
                .child(list),
        )
    }

    /// Los marcadores de la bóveda abierta, leídos de la carpeta de datos la primera vez.
    pub(super) fn marks(&mut self) -> &[bookmarks::Mark] {
        let root = &self.vault.path;
        if self.kit.marks.as_ref().is_none_or(|(at, _)| at != root) {
            let marks = storage::data()
                .map(|data| bookmarks::load(&data, root))
                .unwrap_or_default();
            self.kit.marks = Some((root.clone(), marks));
        }
        self.kit.marks.as_ref().map_or(&[], |(_, marks)| marks)
    }

    /// El marcador de la nota de la pestaña actual, si es una nota de la bóveda.
    fn current_mark(&self) -> Option<bookmarks::Mark> {
        let path = self.panes.items[&self.panes.active].tab().path()?;
        let inner = path.strip_prefix(&self.vault.path).ok()?;
        let parts: Vec<_> = inner
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        Some(bookmarks::Mark {
            path: parts.join("/"),
            ..bookmarks::Mark::default()
        })
    }

    pub(super) fn is_marked(&self, path: &Path) -> bool {
        let Ok(inner) = path.strip_prefix(&self.vault.path) else {
            return false;
        };
        let inner = inner.to_string_lossy().replace('\\', "/");
        self.kit
            .marks
            .as_ref()
            .is_some_and(|(_, marks)| marks.iter().any(|m| m.heading.is_none() && m.path == inner))
    }

    /// Añade la nota actual a los marcadores, o la quita si ya estaba.
    pub(super) fn bookmark_current(&mut self, cx: &mut Context<Self>) {
        let Some(mark) = self.current_mark() else {
            return;
        };
        self.marks();
        let marked = self
            .kit
            .marks
            .as_ref()
            .is_some_and(|(_, marks)| marks.contains(&mark));
        self.change_marks(mark, !marked, cx);
    }

    fn change_marks(&mut self, mark: bookmarks::Mark, add: bool, cx: &mut Context<Self>) {
        let root = self.vault.path.clone();
        let result = storage::data().and_then(|data| {
            if add {
                bookmarks::add(&data, &root, mark)
            } else {
                bookmarks::remove(&data, &root, &mark)
            }
        });
        match result {
            Ok(marks) => self.kit.marks = Some((root, marks)),
            Err(error) => self.explorer.error = Some(error.to_string()),
        }
        cx.notify();
    }

    /// Abre lo que guarda un marcador: la nota (y su título) o la búsqueda.
    fn open_mark(&mut self, mark: bookmarks::Mark, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(query) = &mark.query {
            return self.open_palette_with(query, window, cx);
        }
        let path = mark
            .path
            .split('/')
            .fold(self.vault.path.clone(), |path, part| path.join(part));
        if !path.is_file() {
            self.explorer.error = Some(format!(
                "«{}» ya no está en la rama. Quita el marcador con su botón.",
                mark.label()
            ));
            cx.notify();
            return;
        }
        self.open_at(path, mark.heading, window, cx);
    }

    /// Los marcadores en la barra lateral, encima de las hojas. Sin marcadores, no se ve.
    pub(super) fn bookmark_section(&self, cx: &Context<Self>) -> Option<Div> {
        let rows = self.bookmark_rows(cx)?;
        let t = theme::of(cx);
        Some(
            div()
                .flex()
                .flex_col()
                .pb(px(8.))
                .mb(px(4.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .px(px(8.))
                        .pt(px(4.))
                        .pb(px(4.))
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.muted)
                        .child(ui::icon("bookmark", 13., t.muted))
                        .child("Marcadores"),
                )
                .children(rows),
        )
    }

    /// Una fila por marcador. Sin marcadores, nada.
    pub(super) fn bookmark_rows(&self, cx: &Context<Self>) -> Option<Vec<AnyElement>> {
        let (_, marks) = self.kit.marks.as_ref()?;
        if marks.is_empty() {
            return None;
        }
        let t = theme::of(cx);
        let hover = t.hover;
        let mut rows = Vec::new();
        for (i, mark) in marks.iter().enumerate() {
            let group = SharedString::from(format!("mark-{i}"));
            let (open, remove) = (mark.clone(), mark.clone());
            let icon = if mark.query.is_some() {
                "search"
            } else {
                "note"
            };
            rows.push(
                div()
                    .id(("mark", i))
                    .group(group.clone())
                    .role(Role::Button)
                    .aria_label(mark.label())
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(28.))
                    .pl(px(8.))
                    .pr(px(2.))
                    .rounded(t.round(6.))
                    .cursor_pointer()
                    .child(motion::hover(hover, 6.))
                    .child(ui::icon(icon, 15., t.muted))
                    .child(div().flex_1().min_w_0().truncate().child(mark.label()))
                    .child(
                        div().invisible().group_hover(group, |s| s.visible()).child(
                            ui::icon_button(("unmark", i), "close", "Quitar el marcador", None, t)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    cx.stop_propagation();
                                    v.change_marks(remove.clone(), false, cx);
                                })),
                        ),
                    )
                    .on_click(cx.listener(move |v, _, w, cx| v.open_mark(open.clone(), w, cx)))
                    .into_any_element(),
            );
        }
        Some(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::headings;

    #[test]
    fn the_outline_lists_headings_but_not_the_properties() {
        let text = "---\nicon: 🌳\n---\n# Uno\n\ntexto\n\n## Dos `código`\n\n### \n\nTres\n----\n";
        let found = headings(text);
        let names: Vec<_> = found.iter().map(|h| (h.level, h.text.as_str())).collect();
        assert_eq!(names, [(1, "Uno"), (2, "Dos código"), (2, "Tres")]);
        assert_eq!(&text[found[0].range.clone()], "# Uno\n");
    }
}

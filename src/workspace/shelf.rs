//! El orden de las hojas de la vista avanzada: por carpetas que se pliegan, con las hojas
//! sueltas al final, o todas seguidas por fecha; el árbol de carpetas de la barra lateral, y
//! cómo se llega a una hoja o a una carpeta desde la ruta que lleva encima.
use super::advanced::{Place, Row};
use super::*;
use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

/// La preferencia de ver la lista por fecha en vez de por carpetas.
pub(super) const BY_DATE: &str = "list_by_date";
/// Alto de la cabecera de una carpeta en la lista.
const HEAD: f32 = 36.;
/// Cuánto dura el aviso de «está aquí».
const FLASH: Duration = Duration::from_millis(2600);

/// Una fila de la lista de hojas.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Item {
    /// Una carpeta que se pliega, con cuántas hojas tiene en total.
    Head {
        dir: PathBuf,
        depth: usize,
        count: u32,
        open: bool,
    },
    /// El título de las hojas que no están en ninguna subcarpeta.
    Loose(u32),
    /// Una hoja, por su posición en el índice.
    Note { at: u32, depth: usize },
}

/// Reparte las hojas `shown` por carpetas a partir de `base`: primero las carpetas, plegadas
/// salvo las de `open`, y después las hojas que están justo en `base`.
pub(super) fn group(
    rows: &[Row],
    shown: &[u32],
    base: &Path,
    open: &HashSet<PathBuf>,
) -> Vec<Item> {
    let mut notes: BTreeMap<&Path, Vec<u32>> = BTreeMap::new();
    let mut totals: BTreeMap<&Path, u32> = BTreeMap::new();
    for &at in shown {
        let Some(dir) = rows.get(at as usize).and_then(|row| row.path.parent()) else {
            continue;
        };
        notes.entry(dir).or_default().push(at);
        for up in dir.ancestors().take_while(|up| *up != base) {
            *totals.entry(up).or_default() += 1;
        }
    }
    let mut items = Vec::new();
    // De una carpeta plegada no se enseña nada de lo que lleva dentro.
    let mut skip: Option<&Path> = None;
    // Las hojas de cada carpeta abierta salen al terminar sus subcarpetas.
    let mut pending: Vec<(&Path, usize)> = Vec::new();
    let flush = |items: &mut Vec<Item>, (dir, depth): (&Path, usize)| {
        let inside = notes.get(dir).into_iter().flatten();
        items.extend(inside.map(|&at| Item::Note { at, depth }));
    };
    let mut totals: Vec<(&Path, u32)> = totals.into_iter().collect();
    totals.sort_by_cached_key(|(dir, _)| in_order(dir));
    for (dir, count) in totals {
        if skip.is_some_and(|closed| dir.starts_with(closed)) {
            continue;
        }
        while let Some(last) = pending.pop_if(|(up, _)| !dir.starts_with(up)) {
            flush(&mut items, last);
        }
        let depth = pending.len();
        let open = open.contains(dir);
        items.push(Item::Head {
            dir: dir.to_owned(),
            depth,
            count,
            open,
        });
        if open {
            pending.push((dir, depth + 1));
        } else {
            skip = Some(dir);
        }
    }
    while let Some(last) = pending.pop() {
        flush(&mut items, last);
    }
    let loose = notes.get(base).map_or(0, Vec::len) as u32;
    if loose > 0 && !items.is_empty() {
        items.push(Item::Loose(loose));
    }
    flush(&mut items, (base, 0));
    items
}

/// Si `text` tiene todas las palabras de `query`, sin mirar tildes ni mayúsculas. `query` ya
/// viene plegada.
pub(super) fn matches(text: &str, query: &str) -> bool {
    let text: String = text.chars().map(palette::fold).collect();
    query.split_whitespace().all(|word| text.contains(word))
}

/// Una carpeta del árbol de la barra lateral.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Dir {
    pub path: PathBuf,
    pub count: u32,
}

/// Las carpetas en el orden del árbol, cada una con las hojas que tiene en total.
pub(super) fn tree(mut dirs: Vec<PathBuf>, rows: &[Row], root: &Path) -> Vec<Dir> {
    dirs.sort();
    dirs.dedup();
    let mut dirs: Vec<Dir> = dirs
        .into_iter()
        .map(|path| Dir { path, count: 0 })
        .collect();
    for row in rows.iter().filter(|r| r.kind.listed()) {
        let ups = row.path.ancestors().skip(1);
        for up in ups.take_while(|up| *up != root) {
            if let Ok(at) = dirs.binary_search_by(|dir| dir.path.as_path().cmp(up)) {
                dirs[at].count += 1;
            }
        }
    }
    dirs.shrink_to_fit();
    dirs.sort_by_cached_key(|dir| in_order(&dir.path));
    dirs
}

/// El orden de diccionario de una ruta, carpeta a carpeta: cada una va seguida de las suyas.
fn in_order(path: &Path) -> Vec<(Vec<(char, bool)>, String)> {
    path.components()
        .map(|part| {
            let name = part.as_os_str().to_string_lossy();
            (super::alphabetical(&name), name.into_owned())
        })
        .collect()
}

/// La hoja o la carpeta que se acaba de señalar, mientras se ve resaltada.
pub(super) struct Flash {
    path: PathBuf,
    id: usize,
    /// Falta llevarla a la vista: lo hace su fila en cuanto se pinta.
    pending: Rc<Cell<bool>>,
}

impl Workspace {
    /// Señala en el listado una hoja o una carpeta: abre las carpetas que la contienen, la lleva
    /// a la vista y la resalta unos segundos.
    pub(super) fn locate(
        &mut self,
        path: PathBuf,
        folder: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.collapsed {
            self.run(palette::Command::Sidebar, window, cx);
        }
        let id = self.explorer.flash.as_ref().map_or(0, |f| f.id + 1);
        self.explorer.flash = Some(Flash {
            path: path.clone(),
            id,
            pending: Rc::new(Cell::new(true)),
        });
        if theme::advanced(cx) {
            self.locate_listed(&path, folder, cx);
        } else {
            self.unfold_to(path, cx);
        }
        cx.notify();
        let timer = cx.background_executor().timer(FLASH);
        cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |v, cx| {
                if v.explorer.flash.as_ref().is_some_and(|f| f.id == id) {
                    v.explorer.flash = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// En el árbol: lee las carpetas de camino que falten y las deja abiertas.
    fn unfold_to(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let root = self.vault.path.clone();
        if path == root {
            self.keys.scroll.set_offset(Default::default());
            return;
        }
        let missing: Vec<PathBuf> = path
            .ancestors()
            .skip(1)
            .take_while(|dir| *dir != root && dir.starts_with(&root))
            .filter(|dir| {
                !matches!(self.branches.get(*dir), Some(Branch::Open(_))) || self.closing(dir)
            })
            .map(Path::to_owned)
            .collect();
        self.keys.cursor = Some(path);
        if missing.is_empty() {
            return;
        }
        let epoch = self.explorer.branch_id;
        let job = cx.background_executor().spawn(async move {
            missing
                .into_iter()
                .map(|dir| (browse(&dir), dir))
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let read = job.await;
            this.update(cx, |v, cx| {
                if epoch != v.explorer.branch_id {
                    return;
                }
                for (entries, dir) in read {
                    v.motion.folds.remove(&dir);
                    let branch = match entries {
                        Ok(entries) => Branch::Open(entries),
                        Err(e) => Branch::Failed(e.to_string()),
                    };
                    v.branches.insert(dir, branch);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// En la vista avanzada: la carpeta se elige en la barra; la hoja se busca en la lista.
    fn locate_listed(&mut self, path: &Path, folder: bool, cx: &mut Context<Self>) {
        let root = self.vault.path.clone();
        self.advanced.folded.remove(&sections::Section::Branches);
        self.advanced.open_to(path, &root);
        self.clear_search(cx);
        self.show_filter(Default::default());
        if folder {
            let place = match path == root {
                true => Place::All,
                false => Place::Folder(path.to_owned()),
            };
            self.show_place(place, cx);
            return;
        }
        let place = self.advanced.place_for(path, &root);
        self.show_place(place, cx);
        let graph = self.links.graph().map(|g| &**g);
        self.advanced.reveal_path(path, graph, &root);
    }

    /// Lo que resalta una fila mientras se señala, y la lleva a la vista de `scroll`.
    pub(super) fn flash(
        &self,
        path: &Path,
        scroll: Option<&ScrollHandle>,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let flash = self.explorer.flash.as_ref().filter(|f| f.path == path)?;
        let t = theme::of(cx);
        let mark = div()
            .absolute()
            .inset_0()
            .rounded(t.round(6.))
            .border_2()
            .border_color(t.accent)
            .bg(t.accent.opacity(0.16));
        let mark = if cx.reduce_motion() {
            mark.into_any_element()
        } else {
            mark.with_animation(("flash", flash.id), Animation::new(FLASH), |mark, p| {
                // Tres latidos y se apaga.
                let beat = 0.72 + 0.28 * (p * 6. * std::f32::consts::PI).cos();
                mark.opacity(beat * ((1. - p) / 0.25).min(1.))
            })
            .into_any_element()
        };
        let aim = scroll.cloned().map(|scroll| {
            let pending = flash.pending.clone();
            canvas(
                move |bounds, window, _| {
                    if !pending.take() {
                        return;
                    }
                    let view = scroll.bounds();
                    if bounds.top() >= view.top() && bounds.bottom() <= view.bottom() {
                        return;
                    }
                    let offset = scroll.offset();
                    let y = offset.y - (bounds.center().y - view.center().y);
                    scroll.set_offset(point(offset.x, y.min(px(0.))));
                    window.refresh();
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        });
        Some(div().absolute().inset_0().child(mark).children(aim))
    }

    // ------------------------------------------------------------------ La ruta de la hoja

    /// Los tramos de la ruta de una hoja: la rama, sus carpetas y, si `name`, la propia hoja.
    /// Pulsar uno lo señala en el listado.
    pub(super) fn trail(
        &self,
        tab: usize,
        path: &Path,
        name: Option<String>,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let t = theme::of(cx);
        let mut steps: Vec<(String, PathBuf, bool)> =
            vec![(label(&self.vault.path), self.vault.path.clone(), true)];
        let mut dir = self.vault.path.clone();
        for part in crumbs(&self.vault.path, path) {
            dir.push(&part);
            steps.push((part, dir.clone(), true));
        }
        if let Some(name) = name {
            steps.push((name, path.to_owned(), false));
        }
        let mut trail = Vec::new();
        for (i, (text, target, folder)) in steps.into_iter().enumerate() {
            if i > 0 {
                trail.push(
                    div()
                        .flex_none()
                        .text_color(t.faint)
                        .child("/")
                        .into_any_element(),
                );
            }
            trail.push(
                div()
                    .id(("crumb", tab * 64 + i.min(63)))
                    .role(Role::Button)
                    .aria_label(format!("Mostrar «{text}» en el listado"))
                    .min_w_0()
                    .truncate()
                    .mx(px(-4.))
                    .px(px(4.))
                    .py(px(2.))
                    .rounded(t.round(6.))
                    .cursor_pointer()
                    .child(motion::hover(t.hover, 6.))
                    .tooltip(ui::hint("Mostrar en el listado", None))
                    .child(text)
                    .on_click(cx.listener(move |v, _, w, cx| {
                        v.locate(target.clone(), folder, w, cx);
                    }))
                    .into_any_element(),
            );
        }
        trail
    }

    // ------------------------------------------------------------------ La lista

    /// El buscador de la lista y el botón que la ordena por carpetas o por fecha.
    pub(super) fn list_tools(&self, cx: &Context<Self>) -> Option<Div> {
        let t = theme::of(cx);
        let field = self.advanced.search.clone()?;
        let written = !field.read(cx).content.is_empty();
        let by_date = self.advanced.by_date;
        Some(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(10.))
                .py(px(7.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(px(30.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .rounded(t.round(7.))
                        .bg(t.hover)
                        .child(ui::icon("search", 13., t.muted))
                        .child(div().flex_1().min_w_0().child(field))
                        .when(written, |d| {
                            d.child(
                                ui::icon_button("clear-search", "close", "Borrar", None, t)
                                    .size(px(20.))
                                    .on_click(cx.listener(|v, _, _, cx| {
                                        v.clear_search(cx);
                                        cx.notify();
                                    })),
                            )
                        }),
                )
                .child(
                    ui::icon_button(
                        "list-order",
                        if by_date { "clock" } else { "folder" },
                        if by_date {
                            "Por fecha. Pulsa para ordenar por carpetas"
                        } else {
                            "Por carpetas. Pulsa para ordenar por fecha"
                        },
                        None,
                        t,
                    )
                    .on_click(cx.listener(|v, _, _, cx| {
                        let on = !v.advanced.by_date;
                        v.advanced.by_date = on;
                        storage::remember(cx, BY_DATE, on.into());
                        let graph = v.links.graph().map(|g| &**g);
                        v.advanced.refilter(graph, &v.vault.path);
                        v.advanced.to_top();
                        cx.notify();
                    })),
                ),
        )
    }

    /// Lo que se escribió en el buscador ya se aplica a la lista.
    pub(super) fn search_list(&mut self, cx: &mut Context<Self>) {
        let Some(field) = &self.advanced.search else {
            return;
        };
        let query: String = (field.read(cx).content.trim().chars())
            .map(palette::fold)
            .collect();
        if query != self.advanced.query {
            self.advanced.query = query;
            let graph = self.links.graph().map(|g| &**g);
            self.advanced.refilter(graph, &self.vault.path);
            self.advanced.to_top();
            cx.notify();
        }
    }

    pub(super) fn clear_search(&mut self, cx: &mut Context<Self>) {
        if let Some(field) = self.advanced.search.clone() {
            field.update(cx, |field, cx| field.sync("".into(), cx));
        }
        self.search_list(cx);
    }

    /// Intro abre el primer resultado, la flecha abajo pasa a la lista y Escape borra.
    pub(super) fn search_key(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let writing = (self.advanced.search.as_ref())
            .is_some_and(|field| field.read(cx).focus_handle(cx).is_focused(window));
        if !writing {
            return false;
        }
        match key.key.as_str() {
            "enter" => {
                let first = self.listed_rows().into_iter().find(|(_, folder)| !folder);
                if let Some((path, _)) = first {
                    self.open_listed(path, window, cx);
                }
            }
            "down" => self.focus_tree(window, cx),
            "escape" if self.advanced.query.is_empty() => {
                window.focus(&self.focus, cx);
                cx.notify();
            }
            "escape" => self.clear_search(cx),
            _ => return false,
        }
        true
    }

    pub(super) fn fold_group(&mut self, dir: &Path, cx: &mut Context<Self>) {
        self.advanced.flip(dir);
        let graph = self.links.graph().map(|g| &**g);
        self.advanced.arrange(graph, &self.vault.path);
        cx.notify();
    }

    /// La cabecera de una carpeta dentro de la lista.
    pub(super) fn group_head(
        &self,
        i: usize,
        dir: &Path,
        depth: usize,
        count: u32,
        open: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let t = theme::of(cx);
        let name = label(dir);
        let lit =
            self.keys.lit == keyboard::Region::List && self.keys.cursor.as_deref() == Some(dir);
        let own = dir.to_owned();
        let menu = dir.to_owned();
        let head = div()
            .id(("group", i))
            .role(Role::Button)
            .aria_label(format!("{name}, {}", selection::count(count as usize)))
            .aria_expanded(open)
            .relative()
            .w_full()
            .h(px(HEAD))
            .pl(px(12. + 14. * depth as f32))
            .pr(px(12.))
            .flex()
            .items_center()
            .gap(px(7.))
            .border_b_1()
            .border_color(t.line)
            .bg(t.text.opacity(0.025))
            .cursor_pointer()
            .child(motion::hover(t.hover, 0.))
            .child(ui::icon(chevron(open), 13., t.muted))
            .child(ui::icon(folder_icon(open), 15., t.accent_text))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(name),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(t.faint)
                    .child(count.to_string()),
            )
            .when(lit, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset(px(2.))
                        .rounded(t.round(6.))
                        .border_2()
                        .border_color(t.text),
                )
            })
            .children(self.flash(dir, None, cx))
            .on_click(cx.listener(move |v, _, _, cx| v.fold_group(&own, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                    v.show_context(menu.clone(), true, e.position, w, cx);
                    cx.stop_propagation();
                }),
            );
        self.takes_drops(self.folder_drag(head, dir), dir, cx)
    }

    /// El título de las hojas sueltas, debajo de las carpetas.
    pub(super) fn loose_head(&self, count: u32, cx: &Context<Self>) -> Stateful<Div> {
        let t = theme::of(cx);
        let text = match &self.advanced.place {
            Place::Folder(dir) => format!("Sueltas en «{}»", label(dir)),
            _ => "Sin carpeta".to_owned(),
        };
        let row = div()
            .id("loose")
            .w_full()
            .h(px(30.))
            .px(px(14.))
            .flex()
            .items_center()
            .gap(px(8.))
            .border_b_1()
            .border_color(t.line)
            .text_size(px(12.))
            .text_color(t.muted)
            .child(div().flex_1().min_w_0().truncate().child(text))
            .child(div().text_color(t.faint).child(count.to_string()));
        self.takes_drops(row, &self.new_note_dir(), cx)
    }

    // ------------------------------------------------------------------ El árbol de carpetas

    /// Las carpetas de la rama abierta, con sus subcarpetas plegables.
    pub(super) fn folder_rows(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = theme::of(cx);
        let state = &self.advanced;
        let mut rows = Vec::new();
        let mut skip: Option<&Path> = None;
        for (i, Dir { path, count }) in state.dirs.iter().enumerate() {
            if skip.is_some_and(|closed| path.starts_with(closed)) {
                continue;
            }
            let parent = (state.dirs.get(i + 1)).is_some_and(|next| next.path.starts_with(path));
            let open = parent && state.open_dirs.contains(path);
            if !open {
                skip = Some(path);
            }
            let depth = crumbs(&self.vault.path, path).len();
            let on = state.place == Place::Folder(path.clone());
            let name = label(path);
            let (go, fold, menu) = (path.clone(), path.clone(), path.clone());
            let arrow = div()
                .id(("dir-fold", i))
                .flex_none()
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .when(parent, |d| {
                    d.role(Role::Button)
                        .aria_label(format!(
                            "{} «{name}»",
                            if open { "Plegar" } else { "Desplegar" }
                        ))
                        .aria_expanded(open)
                        .rounded(t.round(4.))
                        .hover(|s| s.bg(t.line_strong))
                        .child(ui::icon(chevron(open), 12., t.muted))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            cx.stop_propagation();
                            v.advanced.flip_dir(&fold);
                            cx.notify();
                        }))
                });
            let row = div()
                .id(("folder", i))
                .role(Role::Button)
                .aria_label(format!("{name}, {}", selection::count(*count as usize)))
                .aria_selected(on)
                .relative()
                .flex_none()
                .h(px(30.))
                .pl(px(8. + 14. * depth as f32))
                .pr(px(8.))
                .flex()
                .items_center()
                .gap(px(5.))
                .rounded(t.round(6.))
                .cursor_pointer()
                .when(on, |d| d.bg(t.accent_soft))
                .hover(|s| s.bg(t.hover))
                .child(arrow)
                .child(ui::icon(folder_icon(open), 15., t.muted))
                .child(div().flex_1().min_w_0().truncate().child(name))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(t.faint)
                        .child(count.to_string()),
                )
                .children(self.flash(path, Some(&state.nav), cx))
                // Pulsar una carpeta la enseña en la lista y abre lo que tenga dentro.
                .on_click(cx.listener(move |v, _, _, cx| {
                    let place = Place::Folder(go.clone());
                    if v.advanced.place == place || !v.advanced.open_dirs.contains(&go) {
                        v.advanced.flip_dir(&go);
                    }
                    v.show_place(place, cx)
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                        v.show_context(menu.clone(), true, e.position, w, cx);
                        cx.stop_propagation();
                    }),
                );
            rows.push(
                self.takes_drops(self.folder_drag(row, path), path, cx)
                    .into_any_element(),
            );
        }
        rows
    }

    /// Una fila de carpeta que se puede arrastrar a otra.
    fn folder_drag(&self, row: Stateful<Div>, dir: &Path) -> Stateful<Div> {
        row.on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_drag(
                note_drag::ListDrag(dir.to_owned()),
                |drag, offset, _, cx| {
                    let name = label(&drag.0);
                    cx.new(|_| note_drag::Leaving::new(name, offset, "folder"))
                },
            )
    }

    /// Una fila en la que se sueltan hojas y carpetas para llevarlas a `dir`.
    pub(super) fn takes_drops(
        &self,
        row: Stateful<Div>,
        dir: &Path,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let t = theme::of(cx);
        let (soft, strong) = (t.accent_soft, t.accent_text);
        let (over, target) = (dir.to_owned(), dir.to_owned());
        row.drag_over::<note_drag::ListDrag>(move |s, drag, _, _| {
            if note_drag::moves(&drag.0, &over) {
                s.bg(soft).text_color(strong)
            } else {
                s
            }
        })
        .on_drop(cx.listener(move |v, drag: &note_drag::ListDrag, w, cx| {
            v.move_listed(&drag.0, &target, w, cx)
        }))
    }
}

fn chevron(open: bool) -> &'static str {
    if open {
        "chevron-down"
    } else {
        "chevron-right"
    }
}

fn folder_icon(open: bool) -> &'static str {
    if open { "folder-open" } else { "folder" }
}

#[cfg(test)]
mod tests {
    use super::{Dir, HashSet, Item, Path, PathBuf, Row, group, matches, tree};

    fn rows(paths: &[&str]) -> Vec<Row> {
        paths
            .iter()
            .map(|p| Row {
                path: Path::new(p).into(),
                modified: 0,
                kind: super::advanced::Kind::Note,
            })
            .collect()
    }

    fn drawn(rows: &[Row], base: &str, open: &[&str]) -> Vec<String> {
        let shown: Vec<u32> = (0..rows.len() as u32).collect();
        let open: HashSet<PathBuf> = open.iter().map(PathBuf::from).collect();
        group(rows, &shown, Path::new(base), &open)
            .into_iter()
            .map(|item| match item {
                Item::Head {
                    dir,
                    depth,
                    count,
                    open,
                } => format!(
                    "{}{}{} {count}",
                    " ".repeat(depth),
                    if open { "-" } else { "+" },
                    dir.file_name().unwrap().to_str().unwrap()
                ),
                Item::Loose(n) => format!("sueltas {n}"),
                Item::Note { at, depth } => format!(
                    "{}{}",
                    " ".repeat(depth),
                    rows[at as usize]
                        .path
                        .file_name()
                        .unwrap()
                        .to_str()
                        .unwrap()
                ),
            })
            .collect()
    }

    #[test]
    fn folders_go_first_and_only_open_ones_show_their_notes() {
        let all = rows(&[
            "/v/z.md",
            "/v/a/x.md",
            "/v/a/b/y.md",
            "/v/c/w.md",
            "/v/a/v.md",
        ]);
        assert_eq!(
            drawn(&all, "/v", &[]),
            ["+a 3", "+c 1", "sueltas 1", "z.md"]
        );
        assert_eq!(
            drawn(&all, "/v", &["/v/a"]),
            [
                "-a 3",
                " +b 1",
                " x.md",
                " v.md",
                "+c 1",
                "sueltas 1",
                "z.md"
            ]
        );
        assert_eq!(
            drawn(&all, "/v", &["/v/a", "/v/a/b", "/v/c"]),
            [
                "-a 3",
                " -b 1",
                "  y.md",
                " x.md",
                " v.md",
                "-c 1",
                " w.md",
                "sueltas 1",
                "z.md"
            ]
        );
        // Una subcarpeta abierta dentro de una plegada no asoma.
        assert_eq!(drawn(&all, "/v", &["/v/a/b"])[0..2], ["+a 3", "+c 1"]);
        // Sin subcarpetas no hace falta ningún título.
        let flat = rows(&["/v/c/w.md"]);
        assert_eq!(drawn(&flat, "/v/c", &[]), ["w.md"]);
    }

    #[test]
    fn a_folder_with_only_subfolders_still_shows() {
        let all = rows(&["/v/a/b/c/y.md"]);
        assert_eq!(
            drawn(&all, "/v", &["/v/a", "/v/a/b"]),
            ["-a 1", " -b 1", "  +c 1"]
        );
    }

    #[test]
    fn the_tree_counts_notes_of_every_level() {
        let all = rows(&["/v/z.md", "/v/a/x.md", "/v/a/b/y.md"]);
        let dirs = ["/v/a/b", "/v/vacía", "/v/a"].map(PathBuf::from).to_vec();
        let dir = |path: &str, count| Dir {
            path: path.into(),
            count,
        };
        assert_eq!(
            tree(dirs, &all, Path::new("/v")),
            [dir("/v/a", 2), dir("/v/a/b", 1), dir("/v/vacía", 0)]
        );
    }

    #[test]
    fn folders_go_in_dictionary_order_with_theirs_behind() {
        let dirs = [
            "/v/adjuntos",
            "/v/Viajes",
            "/v/Ñandú",
            "/v/viajes/b",
            "/v/Viajes/a",
            "/v/Oca",
        ];
        let dirs = tree(dirs.map(PathBuf::from).to_vec(), &[], Path::new("/v"));
        let names: Vec<_> = dirs.iter().map(|d| d.path.to_str().unwrap()).collect();
        assert_eq!(
            names,
            [
                "/v/adjuntos",
                "/v/Ñandú",
                "/v/Oca",
                "/v/Viajes",
                "/v/Viajes/a",
                "/v/viajes/b"
            ]
        );
    }

    #[test]
    fn searching_ignores_accents_and_word_order() {
        assert!(matches("Proyectos / Reunión de Año", "año reunion"));
        assert!(!matches("Reunión", "reunion casa"));
        assert!(matches("lo que sea", ""));
    }
}

//! La vista avanzada: todas las bóvedas en la barra lateral y, al lado, la lista de notas de
//! la bóveda, de una carpeta o de las plantillas, de la más reciente a la más antigua.
//!
//! La lista sale de un índice ligero (ruta y fecha de cada nota, sin leer ninguna) que se hace
//! en segundo plano y se suelta al volver a la vista simple.
use super::*;
use crate::links::Graph;
use crate::status::Status;
use std::cell::Cell;
use std::time::{SystemTime, UNIX_EPOCH};

/// Ancho de la columna de la lista de notas.
pub(super) const LIST: f32 = 300.;
/// Más notas que estas no entran en el índice: la memoria queda acotada en bóvedas enormes.
const MAX_NOTES: usize = 50_000;
/// Alto de cada fila de la lista.
const ROW: f32 = 54.;

/// Qué notas enseña la lista.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Place {
    /// Todas las de la bóveda.
    #[default]
    All,
    /// Las de una carpeta y sus subcarpetas.
    Folder(PathBuf),
    /// Las plantillas de la bóveda.
    Templates,
}

/// Lo que acota la lista además del sitio. Los dos filtros se suman: «activas con #viaje».
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Filter {
    pub status: Option<Status>,
    /// Una etiqueta entera; vale también para sus subetiquetas.
    pub tag: Option<String>,
}

impl Filter {
    fn any(&self) -> bool {
        self.status.is_some() || self.tag.is_some()
    }
}

/// Una nota del índice. El título sale del nombre del archivo al pintarla.
#[derive(Debug)]
pub(super) struct Row {
    pub path: Box<Path>,
    /// Segundos desde 1970 de la última edición.
    pub modified: u64,
    pub template: bool,
}

#[derive(Default)]
pub(super) struct Advanced {
    /// Las bóvedas registradas, con su nombre e icono.
    vaults: Option<Vec<Vault>>,
    place: Place,
    filter: Filter,
    /// Versión del grafo con la que se filtró: si cambia, el estado de alguna nota pudo cambiar.
    seen: u64,
    /// Cuántas notas hay en cada estado, por versión del grafo, para no contarlas en cada cuadro.
    counts: Cell<Option<(u64, [usize; 4])>>,
    rows: Option<Vec<Row>>,
    /// Las filas de `rows` que caben en `place`, en orden.
    shown: Vec<u32>,
    scanning: bool,
    again: bool,
    /// Ya se pidió el índice para el próximo momento libre.
    waking: bool,
    /// Cambia con la bóveda: lo que llegue de la anterior se tira.
    epoch: u64,
    scroll: UniformListScrollHandle,
    pub look: Option<Look>,
    /// La pestaña con el menú de estados abierto.
    status_menu: Option<usize>,
    /// Las plantillas del menú de «Nueva», mientras está abierto.
    new_menu: Option<Vec<crate::journal::Template>>,
}

/// El diálogo para poner nombre e icono a una bóveda.
pub(super) struct Look {
    path: PathBuf,
    name: Entity<input::TextInput>,
    search: Entity<input::TextInput>,
    icon: Option<String>,
    error: Option<String>,
    saving: bool,
}

/// Todas las notas Markdown de la bóveda y sus plantillas, de la más reciente a la más antigua.
pub(super) fn survey(root: &Path) -> Vec<Row> {
    let mut rows = Vec::new();
    let walk = |start: PathBuf, template: bool, rows: &mut Vec<Row>| {
        let mut pending = vec![start];
        while let Some(dir) = pending.pop() {
            for entry in list(&dir).unwrap_or_default() {
                if rows.len() >= MAX_NOTES {
                    return;
                }
                if entry.folder {
                    pending.push(entry.path);
                } else if entry.path.extension().is_some_and(|x| x == "md") {
                    let modified = fs::metadata(&entry.path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map_or(0, |d| d.as_secs());
                    rows.push(Row {
                        path: entry.path.into_boxed_path(),
                        modified,
                        template,
                    });
                }
            }
        }
    };
    walk(root.to_owned(), false, &mut rows);
    let templates = crate::journal::TEMPLATES_DIR
        .iter()
        .fold(root.to_owned(), |dir, part| dir.join(part));
    walk(templates, true, &mut rows);
    rows.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.path.cmp(&b.path))
    });
    rows.shrink_to_fit();
    rows
}

/// Las filas que caben en un sitio y en el filtro, por su posición en `rows`. El estado y las
/// etiquetas salen del grafo; sin él, ninguna nota pasa un filtro.
fn select(
    rows: &[Row],
    place: &Place,
    filter: &Filter,
    graph: Option<&Graph>,
    root: &Path,
) -> Vec<u32> {
    let fits = |row: &Row| {
        if !filter.any() {
            return true;
        }
        let (Some(graph), Some(id)) = (graph, crate::links::id(root, &row.path)) else {
            return false;
        };
        filter
            .status
            .is_none_or(|status| graph.status_of(&id) == Some(status))
            && filter.tag.as_deref().is_none_or(|tag| {
                graph
                    .tags_of(&id)
                    .iter()
                    .any(|t| crate::tags::within(t, tag))
            })
    };
    rows.iter()
        .enumerate()
        .filter(|(_, row)| match place {
            Place::All => !row.template,
            Place::Templates => row.template,
            Place::Folder(dir) => !row.template && row.path.starts_with(dir),
        })
        .filter(|(_, row)| fits(row))
        .map(|(i, _)| i as u32)
        .collect()
}

/// Hace cuánto: «hace 5 min», «ayer», «hace 3 semanas»…
/// La capa de los menús que se abren sobre la nota: por encima de todo lo demás.
const MENU_LAYER: usize = 3;

pub(super) fn ago(now: u64, then: u64) -> String {
    let secs = now.saturating_sub(then);
    let (min, hour, day) = (60, 3600, 86_400);
    match secs {
        _ if then == 0 => String::new(),
        s if s < min => "ahora".into(),
        s if s < hour => format!("hace {} min", s / min),
        s if s < day => format!("hace {} h", s / hour),
        s if s < 2 * day => "ayer".into(),
        s if s < 14 * day => format!("hace {} días", s / day),
        s if s < 60 * day => format!("hace {} semanas", s / (7 * day)),
        s if s < 365 * day => format!("hace {} meses", s / (30 * day)),
        s => match s / (365 * day) {
            1 => "hace 1 año".into(),
            n => format!("hace {n} años"),
        },
    }
}

/// El círculo de tareas de una fila: la parte hecha, en octavos, sobre un aro tenue. «2 de 5
/// tareas» al pasar el ratón.
fn ring(id: (&'static str, usize), done: u16, total: u16, cx: &App) -> Stateful<Div> {
    let t = theme::of(cx);
    let eighths = (u32::from(done) * 8 / u32::from(total.max(1))) as usize;
    let arc = match eighths {
        1 => Some("ring-1"),
        2 => Some("ring-2"),
        3 => Some("ring-3"),
        4 => Some("ring-4"),
        5 => Some("ring-5"),
        6 => Some("ring-6"),
        7 => Some("ring-7"),
        _ => None,
    };
    let finished = done >= total;
    let label = format!("{done} de {total} tareas");
    div()
        .id(id)
        .flex_none()
        .relative()
        .size(px(12.))
        .aria_label(label.clone())
        .tooltip(ui::hint(label, None))
        .child(ui::icon(
            "ring",
            12.,
            if finished {
                Status::Done.color(theme::dark(cx))
            } else {
                t.line_strong
            },
        ))
        .children((!finished).then_some(arc).flatten().map(|arc| {
            div()
                .absolute()
                .inset_0()
                .child(ui::icon(arc, 12., t.accent))
        }))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Advanced {
    /// Vuelve a la vista simple: el índice y la lista de bóvedas salen de la memoria.
    pub(super) fn rest(&mut self) {
        if self.rows.is_some() || self.vaults.is_some() {
            self.rows = None;
            self.vaults = None;
            self.shown = Vec::new();
            self.look = None;
            self.new_menu = None;
            self.epoch += 1;
            self.scanning = false;
        }
    }

    /// La vista avanzada está puesta y aún no tiene índice: lo pide, una sola vez.
    pub(super) fn wake(&mut self, view: WeakEntity<Workspace>, cx: &mut App) {
        if self.rows.is_none() && !self.scanning && !self.waking {
            self.waking = true;
            cx.defer(move |cx| {
                view.update(cx, |view, cx| {
                    view.advanced.waking = false;
                    view.survey_notes(cx);
                })
                .ok();
            });
        }
    }

    /// Otra bóveda: lo de la anterior ya no vale, pero la lista de bóvedas sí.
    pub(super) fn reset(&mut self) {
        self.rows = None;
        self.shown = Vec::new();
        self.place = Place::All;
        self.filter = Filter::default();
        self.counts.set(None);
        self.new_menu = None;
        self.look = None;
        self.epoch += 1;
        self.scanning = false;
    }

    fn refilter(&mut self, graph: Option<&Graph>, root: &Path) {
        self.shown = self
            .rows
            .as_deref()
            .map(|rows| select(rows, &self.place, &self.filter, graph, root))
            .unwrap_or_default();
    }

    /// El grafo cambió: con un filtro puesto, la lista se rehace por si una nota cambió de
    /// estado o de etiquetas.
    pub(super) fn follow(&mut self, graph: Option<&Graph>, root: &Path, rev: u64) {
        if self.seen != rev {
            self.seen = rev;
            if self.filter.any() {
                self.refilter(graph, root);
            }
        }
    }

    /// Cuántas notas hay en cada estado.
    fn status_counts(&self, graph: Option<&Graph>, rev: u64) -> [usize; 4] {
        match (self.counts.get(), graph) {
            (Some((at, counts)), _) if at == rev => counts,
            (_, Some(graph)) => {
                let counts = graph.status_counts();
                self.counts.set(Some((rev, counts)));
                counts
            }
            _ => [0; 4],
        }
    }

    /// Una nota se acaba de guardar: sube la primera sin volver a recorrer la bóveda.
    pub(super) fn touched(&mut self, root: &Path, path: &Path, graph: Option<&Graph>) {
        let Some(rows) = self.rows.as_mut() else {
            return;
        };
        if path.extension().is_none_or(|x| x != "md") || !path.starts_with(root) {
            return;
        }
        let row = match rows.iter().position(|r| &*r.path == path) {
            Some(i) => rows.remove(i),
            None => Row {
                path: path.into(),
                modified: 0,
                template: !path
                    .strip_prefix(root)
                    .is_ok_and(|rest| !rest.starts_with(crate::journal::TEMPLATES_DIR[0])),
            },
        };
        rows.insert(
            0,
            Row {
                modified: now(),
                ..row
            },
        );
        self.refilter(graph, root);
    }
}

impl Workspace {
    /// Pone al día el índice de notas y la lista de bóvedas, si la vista avanzada está puesta.
    pub(super) fn survey_notes(&mut self, cx: &mut Context<Self>) {
        if !theme::advanced(cx) {
            return;
        }
        let state = &mut self.advanced;
        if state.scanning {
            state.again = true;
            return;
        }
        state.scanning = true;
        let epoch = state.epoch;
        let root = self.vault.path.clone();
        let job = cx.background_executor().spawn(async move {
            let vaults = storage::registry().and_then(|file| storage::load(&file));
            (survey(&root), vaults)
        });
        cx.spawn(async move |this, cx| {
            let (rows, vaults) = job.await;
            this.update(cx, |view, cx| {
                let state = &mut view.advanced;
                if state.epoch != epoch {
                    return;
                }
                state.scanning = false;
                state.rows = Some(rows);
                if let Ok(vaults) = vaults {
                    state.vaults = Some(vaults);
                }
                state.refilter(view.links.graph().map(|g| &**g), &view.vault.path);
                if std::mem::take(&mut state.again) {
                    view.survey_notes(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn show_place(&mut self, place: Place, cx: &mut Context<Self>) {
        let state = &mut self.advanced;
        if state.place != place {
            state.place = place;
            state.refilter(self.links.graph().map(|g| &**g), &self.vault.path);
            state.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        cx.notify();
    }

    /// Cambia el filtro de la lista. Pulsar el que ya está puesto lo quita.
    fn filter_notes(&mut self, filter: Filter, cx: &mut Context<Self>) {
        let state = &mut self.advanced;
        if state.filter != filter {
            state.filter = filter;
            state.refilter(self.links.graph().map(|g| &**g), &self.vault.path);
            state.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        cx.notify();
    }

    fn toggle_status_filter(&mut self, status: Status, cx: &mut Context<Self>) {
        let mut filter = self.advanced.filter.clone();
        filter.status = (filter.status != Some(status)).then_some(status);
        self.filter_notes(filter, cx);
    }

    /// Las etiquetas de la barra filtran la lista en la vista avanzada.
    pub(super) fn toggle_tag_filter(&mut self, tag: &str, cx: &mut Context<Self>) {
        let mut filter = self.advanced.filter.clone();
        filter.tag = (filter.tag.as_deref() != Some(tag)).then(|| tag.to_owned());
        self.filter_notes(filter, cx);
    }

    pub(super) fn tag_filtered(&self, tag: &str) -> bool {
        self.advanced.filter.tag.as_deref() == Some(tag)
    }

    /// Cambia el estado de la nota de una pestaña. Va al texto del editor, que lo guarda como
    /// cualquier otro cambio y se puede deshacer.
    fn set_note_status(
        &mut self,
        tab: usize,
        status: Option<Status>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.advanced.status_menu = None;
        let editor = self
            .panes
            .tabs()
            .find(|t| t.id == tab)
            .and_then(|t| t.editor.clone());
        if let Some(editor) = editor {
            editor.update(cx, |editor, cx| {
                if let Ok(text) = crate::status::set(&editor.content, status) {
                    editor.rewrite(text, w, cx);
                }
            });
        }
        cx.notify();
    }

    /// El estado de la nota bajo su título, en la vista avanzada: un botón que abre los cuatro.
    pub(super) fn status_pill(&self, tab: usize, text: &str, cx: &Context<Self>) -> Option<Div> {
        if !theme::advanced(cx) {
            return None;
        }
        let t = theme::of(cx);
        let dark = theme::dark(cx);
        let status = crate::status::of(text);
        let open = self.advanced.status_menu == Some(tab);
        let pill = div()
            .id("note-status")
            .role(Role::Button)
            .aria_label(match status {
                Some(status) => format!("Estado: {}. Cambiarlo", status.label()),
                None => "Poner estado".to_owned(),
            })
            .aria_expanded(open)
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(28.))
            .pl(px(8.))
            .pr(px(6.))
            .rounded(t.round(6.))
            .cursor_pointer()
            .text_size(px(13.))
            .hover(|s| s.bg(t.hover))
            .map(|d| match status {
                Some(status) => d
                    .border_1()
                    .border_color(t.line)
                    .child(ui::icon(status.icon(), 15., status.color(dark)))
                    .child(status.label()),
                None => d
                    .text_color(t.muted)
                    .child(ui::icon("status-active", 15., t.faint))
                    .child("Poner estado"),
            })
            .child(ui::icon("chevron-down", 12., t.faint))
            .on_click(cx.listener(move |v, _, _, cx| {
                let menu = &mut v.advanced.status_menu;
                *menu = if *menu == Some(tab) { None } else { Some(tab) };
                cx.notify();
            }));
        let menu = open.then(|| {
            let mut card = ui::menu(t)
                .id("status-menu")
                .role(Role::Menu)
                .aria_label("Estado de la nota")
                .w(px(200.))
                .flex()
                .flex_col()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                    v.advanced.status_menu = None;
                    cx.notify();
                }));
            for each in Status::ALL {
                card = card.child(
                    ui::tinted_menu_item(
                        each.icon(),
                        each.icon(),
                        each.color(dark),
                        each.label(),
                        t,
                    )
                    .aria_toggled((status == Some(each)).into())
                    .when(status == Some(each), |d| {
                        d.child(ui::icon("check", 13., t.accent_text))
                    })
                    .on_click(
                        cx.listener(move |v, _, w, cx| v.set_note_status(tab, Some(each), w, cx)),
                    ),
                );
            }
            if status.is_some() {
                card = card.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
                    ui::menu_item("status-none", "close", "Quitar el estado", t).on_click(
                        cx.listener(move |v, _, w, cx| v.set_note_status(tab, None, w, cx)),
                    ),
                );
            }
            // Encima de las propiedades y de los paneles de la cabecera (icono, portada), que
            // van en la capa 2.
            deferred(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .offset(point(px(0.), px(32.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(card),
            )
            .priority(MENU_LAYER)
        });
        Some(
            div()
                .relative()
                .flex()
                .ml(px(-8.))
                .mb(px(8.))
                .child(pill)
                .children(menu),
        )
    }

    /// Los estados de la barra lateral, con cuántas notas hay en cada uno.
    fn status_section(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let dark = theme::dark(cx);
        let graph = self.links.graph().map(|g| &**g);
        let counts = self.advanced.status_counts(graph, self.links.rev());
        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(self.section_title("Estados", cx));
        for status in Status::ALL {
            let on = self.advanced.filter.status == Some(status);
            let count = counts[status as usize];
            section = section.child(
                div()
                    .id(SharedString::from(status.icon()))
                    .role(Role::Button)
                    .aria_label(format!("{}, {count} notas", status.label()))
                    .aria_selected(on)
                    .flex_none()
                    .h(px(30.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(t.round(6.))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover))
                    .when(on, |d| d.bg(t.accent_soft))
                    .child(ui::icon(status.icon(), 15., status.color(dark)))
                    .child(div().flex_1().min_w_0().truncate().child(status.label()))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(t.faint)
                            .child(count.to_string()),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| v.toggle_status_filter(status, cx))),
            );
        }
        section
    }

    /// Cabecera de la barra lateral avanzada: la búsqueda y las memorias, sin selector de
    /// bóveda, porque están todas debajo.
    pub(super) fn advanced_header(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let fold = ui::icon_button(
            "hide-sidebar",
            "sidebar",
            "Ocultar la barra lateral",
            Some(ui::keys("\\")),
            t,
        )
        .on_click(cx.listener(|v, _, w, cx| v.run(palette::Command::Sidebar, w, cx)));
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                ui::drag_region(div())
                    .h(px(ui::BAR))
                    .flex()
                    .items_center()
                    .justify_end()
                    .px(px(8.))
                    .child(fold),
            )
            .child(self.search_button(cx))
            .child(self.memory_row(cx))
            .pb(px(8.))
    }

    /// El cuerpo de la barra lateral avanzada.
    pub(super) fn advanced_nav(&self, cx: &Context<Self>) -> Stateful<Div> {
        let t = theme::of(cx);
        let state = &self.advanced;
        let notes = state
            .rows
            .as_deref()
            .map(|rows| rows.iter().filter(|r| !r.template).count());
        let templates = state
            .rows
            .as_deref()
            .map(|rows| rows.iter().filter(|r| r.template).count());
        let count = |n: Option<usize>| n.map(|n| n.to_string()).unwrap_or_default();
        let mut nav = div()
            .id("advanced-nav")
            .role(Role::Group)
            .aria_label("Bóvedas y carpetas")
            .overflow_y_scroll()
            .min_h_0()
            .flex_1()
            .px(px(8.))
            .pb(px(12.))
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(
                self.nav_item("all-notes", "note", "Todas las notas", count(notes), 0., cx)
                    .when(state.place == Place::All, |d| d.bg(t.accent_soft))
                    .on_click(cx.listener(|v, _, _, cx| v.show_place(Place::All, cx))),
            )
            .child(
                self.nav_item("templates", "copy", "Plantillas", count(templates), 0., cx)
                    .when(state.place == Place::Templates, |d| d.bg(t.accent_soft))
                    .on_click(cx.listener(|v, _, _, cx| v.show_place(Place::Templates, cx))),
            )
            .child(
                self.section_title("Bóvedas", cx).child(
                    ui::icon_button("add-vault", "plus", "Añadir o crear una bóveda", None, t)
                        .on_click(cx.listener(|v, _, w, cx| v.manage(w, cx))),
                ),
            );
        let vaults = state.vaults.as_deref().unwrap_or_default();
        let active_known = vaults.iter().any(|v| v.path == self.vault.path);
        let current = (!active_known).then_some(&self.vault);
        for (i, vault) in vaults.iter().chain(current).enumerate() {
            let active = vault.path == self.vault.path;
            let path = vault.path.clone();
            let menu_path = vault.path.clone();
            let menu_key = vault.path.clone();
            // La fila y su botón «…» son hermanos: un botón dentro de otro no se puede pulsar
            // por separado con un lector de pantalla.
            let mut main = div()
                .id(("vault", i))
                .role(Role::Button)
                .aria_label(vault.name())
                .aria_selected(active)
                .flex_1()
                .min_w_0()
                .h_full()
                .pl(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .child(match vault.icon.clone() {
                    Some(icon) => div()
                        .w(px(16.))
                        .flex()
                        .justify_center()
                        .text_size(px(14.))
                        .child(icon)
                        .into_any_element(),
                    None => ui::icon("vault", 16., t.accent_text).into_any_element(),
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(active, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .child(vault.name()),
                );
            main = if active {
                main.on_click(cx.listener(|v, _, _, cx| v.show_place(Place::All, cx)))
            } else {
                main.on_click(cx.listener(move |v, _, w, cx| v.switch(path.clone(), w, cx)))
            };
            let row = div()
                .flex_none()
                .h(px(30.))
                .flex()
                .items_center()
                .rounded(t.round(6.))
                .hover(|s| s.bg(t.hover))
                .child(main)
                .child(
                    ui::icon_button(("vault-more", i), "more", "Nombre e icono", None, t).on_click(
                        cx.listener(move |v, _, w, cx| v.open_look(menu_key.clone(), w, cx)),
                    ),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |v, _, w, cx| {
                        cx.stop_propagation();
                        v.open_look(menu_path.clone(), w, cx);
                    }),
                );
            nav = nav.child(row);
            if active {
                // Las carpetas de primer nivel de la bóveda abierta, para acotar la lista.
                for (j, entry) in self.entries.iter().filter(|e| e.folder).enumerate() {
                    let dir = entry.path.clone();
                    let on = state.place == Place::Folder(dir.clone());
                    nav = nav.child(
                        self.nav_item(("folder", j), "folder", label(&dir), String::new(), 18., cx)
                            .when(on, |d| d.bg(t.accent_soft))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.show_place(Place::Folder(dir.clone()), cx)
                            })),
                    );
                }
            }
        }
        nav.child(self.status_section(cx))
            .child(div().h(px(8.)))
            .children(self.bookmark_section(cx))
            .children(self.tag_section(cx))
            .child(self.agents_section(cx))
            .children(self.plugin_sections(cx))
    }

    fn section_title(&self, text: &'static str, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(30.))
            .mt(px(10.))
            .pl(px(8.))
            .text_size(px(11.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(t.faint)
            .child(div().flex_1().child(text))
    }

    fn nav_item(
        &self,
        id: impl Into<ElementId>,
        icon: &'static str,
        name: impl Into<SharedString>,
        count: String,
        indent: f32,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let t = theme::of(cx);
        let name = name.into();
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(name.clone())
            .flex_none()
            .h(px(30.))
            .pl(px(8. + indent))
            .pr(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(t.round(6.))
            .cursor_pointer()
            .hover(|s| s.bg(t.hover))
            .child(ui::icon(icon, 15., t.muted))
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(div().text_size(px(12.)).text_color(t.faint).child(count))
    }

    /// La columna con la lista de notas.
    pub(super) fn note_list(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let state = &self.advanced;
        let title: SharedString = match &state.place {
            Place::All => "Todas las notas".into(),
            Place::Templates => "Plantillas".into(),
            Place::Folder(dir) => label(dir).into(),
        };
        let new = div()
            .flex()
            .flex_none()
            .h(px(28.))
            .rounded(t.round(7.))
            .border_1()
            .border_color(t.line_strong)
            .child(
                div()
                    .id("list-new")
                    .role(Role::Button)
                    .aria_label("Nueva nota")
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .px(px(8.))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover))
                    .child(ui::icon("plus", 13., t.text))
                    .child("Nueva")
                    .on_click(cx.listener(|v, _, w, cx| {
                        let dir = v.new_note_dir();
                        v.start_create(v.panes.active, dir, false, w, cx)
                    })),
            )
            .child(
                div()
                    .id("list-template")
                    .role(Role::Button)
                    .aria_label("Nueva nota desde plantilla")
                    .aria_expanded(self.advanced.new_menu.is_some())
                    .tooltip(ui::hint("Nueva nota desde plantilla", None))
                    .flex()
                    .items_center()
                    .px(px(5.))
                    .border_l_1()
                    .border_color(t.line_strong)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover))
                    .child(ui::icon("chevron-down", 13., t.muted))
                    .on_click(cx.listener(|v, _, _, cx| v.toggle_new_menu(cx))),
            )
            .children(self.new_menu(cx));
        let head = div()
            .flex_none()
            .h(px(ui::BAR + 4.))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(14.))
            .border_b_1()
            .border_color(t.line)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .when(state.rows.is_some(), |d| {
                d.child(
                    div()
                        .text_size(px(12.))
                        .text_color(t.faint)
                        .child(state.shown.len().to_string()),
                )
            })
            .child(div().flex_1())
            .child(new);
        let chips = state.filter.any().then(|| self.filter_chips(cx));
        let count = state.shown.len();
        let body = if state.rows.is_none() {
            div()
                .flex_1()
                .p(px(16.))
                .text_color(t.muted)
                .child(motion::pulse(
                    "list-loading",
                    div().child("Leyendo las notas…"),
                ))
                .into_any_element()
        } else if count == 0 {
            div()
                .flex_1()
                .p(px(16.))
                .text_color(t.muted)
                .line_height(px(20.))
                .child(match state.place {
                    _ if state.filter.any() => "Ninguna nota cumple el filtro.",
                    Place::Templates => {
                        "Aún no hay plantillas. Crea una desde la flecha de \
                         «Nueva»: «Nueva plantilla…»."
                    }
                    _ => "Aquí no hay notas todavía.",
                })
                .into_any_element()
        } else {
            uniform_list(
                "note-list",
                count,
                cx.processor(move |view, range: std::ops::Range<usize>, _, cx| {
                    let now = now();
                    range
                        .filter_map(|i| view.list_row(i, now, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&state.scroll)
            .flex_1()
            .into_any_element()
        };
        div()
            .flex_none()
            .w(px(LIST))
            .h_full()
            .flex()
            .flex_col()
            .bg(t.canvas)
            .border_r_1()
            .border_color(t.line)
            .child(head)
            .children(chips)
            .child(body)
    }

    /// Dónde va una nota nueva desde la lista: a la carpeta que se está viendo, o a la raíz.
    fn new_note_dir(&self) -> PathBuf {
        match &self.advanced.place {
            Place::Folder(dir) => dir.clone(),
            _ => self.vault.path.clone(),
        }
    }

    /// Abre o cierra el menú de «Nueva». Las plantillas se leen al abrirlo (una carpeta
    /// pequeña) y se sueltan al cerrarlo.
    fn toggle_new_menu(&mut self, cx: &mut Context<Self>) {
        let menu = &mut self.advanced.new_menu;
        *menu = match menu {
            Some(_) => None,
            None => Some(crate::journal::templates(
                &self.vault.path,
                &crate::journal::Kit::current(),
            )),
        };
        cx.notify();
    }

    /// El menú de «Nueva ▾»: una nota vacía, una desde cada plantilla, o una plantilla nueva.
    fn new_menu(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let templates = self.advanced.new_menu.as_ref()?;
        let t = theme::of(cx);
        let close = |v: &mut Self| v.advanced.new_menu = None;
        let mut card = ui::menu(t)
            .id("new-menu")
            .role(Role::Menu)
            .aria_label("Nueva nota")
            .w(px(240.))
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(move |v, _, _, cx| {
                close(v);
                cx.notify();
            }))
            .child(
                ui::menu_item("new-empty", "note", "Nota vacía", t).on_click(cx.listener(
                    move |v, _, w, cx| {
                        close(v);
                        let dir = v.new_note_dir();
                        v.start_create(v.panes.active, dir, false, w, cx);
                    },
                )),
            )
            .child(div().h(px(1.)).my(px(4.)).bg(t.line))
            .child(
                div()
                    .px(px(9.))
                    .py(px(4.))
                    .text_size(px(11.5))
                    .text_color(t.faint)
                    .child("Desde una plantilla"),
            );
        if templates.is_empty() {
            card = card.child(
                div()
                    .px(px(9.))
                    .pb(px(6.))
                    .text_size(px(12.5))
                    .text_color(t.muted)
                    .child("Aún no hay ninguna."),
            );
        }
        for (i, template) in templates.iter().enumerate() {
            let path = template.path.clone();
            card = card.child(
                ui::menu_item(("new-from", i), "copy", template.name.clone(), t).on_click(
                    cx.listener(move |v, _, w, cx| {
                        close(v);
                        let dir = v.new_note_dir();
                        v.create_from(dir, path.clone(), w, cx);
                    }),
                ),
            );
        }
        card = card
            .child(div().h(px(1.)).my(px(4.)).bg(t.line))
            .child(
                ui::menu_item("new-template", "note-plus", "Nueva plantilla…", t).on_click(
                    cx.listener(move |v, _, w, cx| {
                        close(v);
                        v.run(palette::Command::NewTemplate, w, cx);
                    }),
                ),
            )
            .child(
                ui::menu_item("see-templates", "folder", "Ver las plantillas", t).on_click(
                    cx.listener(move |v, _, _, cx| {
                        close(v);
                        v.show_place(Place::Templates, cx);
                    }),
                ),
            );
        Some(
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), px(30.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(card),
            )
            .priority(MENU_LAYER),
        )
    }

    /// Los filtros puestos, encima de la lista, cada uno con su aspa para quitarlo.
    fn filter_chips(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let filter = &self.advanced.filter;
        let chip = |id: &'static str, label: String, icon: Option<(&'static str, Hsla)>| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(format!("Quitar el filtro {label}"))
                .tooltip(ui::hint("Quitar el filtro", None))
                .flex()
                .items_center()
                .gap(px(5.))
                .h(px(24.))
                .pl(px(8.))
                .pr(px(6.))
                .rounded(t.round(12.))
                .bg(t.hover)
                .text_size(px(12.))
                .cursor_pointer()
                .hover(|s| s.bg(t.line_strong))
                .children(icon.map(|(name, color)| ui::icon(name, 13., color)))
                .child(div().max_w(px(150.)).truncate().child(label))
                .child(ui::icon("close", 11., t.muted))
        };
        let mut row = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .px(px(14.))
            .py(px(8.))
            .border_b_1()
            .border_color(t.line);
        if let Some(status) = filter.status {
            row = row.child(
                chip(
                    "chip-status",
                    status.label().to_owned(),
                    Some((status.icon(), status.color(theme::dark(cx)))),
                )
                .on_click(cx.listener(move |v, _, _, cx| v.toggle_status_filter(status, cx))),
            );
        }
        if let Some(tag) = filter.tag.clone() {
            row = row.child(
                chip("chip-tag", format!("#{tag}"), None)
                    .on_click(cx.listener(move |v, _, _, cx| v.toggle_tag_filter(&tag, cx))),
            );
        }
        row
    }

    fn list_row(&self, i: usize, now: u64, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let t = theme::of(cx);
        let state = &self.advanced;
        let row = state.rows.as_deref()?.get(*state.shown.get(i)? as usize)?;
        let path = row.path.to_path_buf();
        let active = self.panes.items[&self.panes.active].tab().shown() == Some(&*row.path);
        let folder = crumbs(&self.vault.path, &row.path).join(" / ");
        let menu_path = path.clone();
        let open = path.clone();
        let known = self
            .links
            .graph()
            .zip(crate::links::id(&self.vault.path, &path));
        let status = known.as_ref().and_then(|(graph, id)| graph.status_of(id));
        let (done, total) = known
            .as_ref()
            .map_or((0, 0), |(graph, id)| graph.tasks_of(id));
        // Dos etiquetas como mucho; el resto, en «+N».
        let (tags, more) = known.as_ref().map_or((String::new(), 0), |(graph, id)| {
            let all = graph.tags_of(id);
            let shown: Vec<String> = all.iter().take(2).map(|t| format!("#{t}")).collect();
            (shown.join(" "), all.len().saturating_sub(2))
        });
        Some(
            div()
                .id(("note-row", i))
                .role(Role::Button)
                .aria_label(self.shown_name(&path))
                .aria_selected(active)
                .w_full()
                .h(px(ROW))
                .px(px(14.))
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(3.))
                .border_b_1()
                .border_color(t.line)
                .cursor_pointer()
                .when(active, |d| d.bg(t.accent_soft))
                .when(!active, |d| d.hover(|s| s.bg(t.hover)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .children(status.map(|status| {
                            ui::icon(status.icon(), 13., status.color(theme::dark(cx)))
                        }))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(self.shown_name(&path)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .when(status.is_some(), |d| d.pl(px(19.)))
                        .text_size(px(12.))
                        .text_color(t.faint)
                        .whitespace_nowrap()
                        .child(div().flex_none().child(ago(now, row.modified)))
                        .when(total > 0, |d| d.child(ring(("ring", i), done, total, cx)))
                        .when(!tags.is_empty(), |d| {
                            d.child(
                                div()
                                    .min_w_0()
                                    .flex()
                                    .gap(px(4.))
                                    .child(
                                        div().min_w_0().truncate().text_color(t.muted).child(tags),
                                    )
                                    .when(more > 0, |d| {
                                        d.child(div().flex_none().child(format!("+{more}")))
                                    }),
                            )
                        })
                        .when(!folder.is_empty() && state.place == Place::All, |d| {
                            d.child(
                                div()
                                    .ml_auto()
                                    .pl(px(4.))
                                    .min_w_0()
                                    .truncate()
                                    .child(folder),
                            )
                        }),
                )
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(
                    cx.listener(move |v, _, w, cx| {
                        v.navigate(Navigation::Open(open.clone()), w, cx)
                    }),
                )
                // Arrastrada fuera de la ventana, la nota llega a otra app: a un agente, por
                // ejemplo, que recibe su archivo.
                .on_drag(note_drag::ListDrag(path.clone()), |drag, offset, _, cx| {
                    let name = note_drag::name(&drag.0);
                    cx.new(|_| note_drag::Leaving { name, offset })
                })
                .external_drag_payload(|drag: &note_drag::ListDrag, _, _| {
                    note_drag::outbound(std::slice::from_ref(&drag.0))
                })
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                        v.show_context(menu_path.clone(), false, e.position, w, cx);
                        cx.stop_propagation();
                    }),
                ),
        )
    }

    fn open_look(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        let vault = self
            .advanced
            .vaults
            .as_deref()
            .unwrap_or_default()
            .iter()
            .find(|v| v.path == path)
            .cloned()
            .unwrap_or_else(|| self.vault.clone());
        let name = cx.new(|cx| {
            let mut field = input::new(cx);
            field.placeholder = label(&path).into();
            field.content = vault.title.clone().unwrap_or_default().into();
            field
        });
        let search = cx.new(|cx| {
            let mut field = input::new(cx);
            field.placeholder = "Busca un emoji o pega uno".into();
            field
        });
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        w.focus(&name.read(cx).focus_handle(cx), cx);
        self.advanced.look = Some(Look {
            path,
            name,
            search,
            icon: vault.icon,
            error: None,
            saving: false,
        });
        cx.notify();
    }

    fn close_look(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.advanced.look.take().is_some() {
            w.focus(&self.focus, cx);
            cx.notify();
        }
    }

    fn save_look(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(look) = self.advanced.look.as_mut() else {
            return;
        };
        if look.saving {
            return;
        }
        look.saving = true;
        let (path, icon) = (look.path.clone(), look.icon.clone());
        let title = look.name.read(cx).content.to_string();
        let job = cx.background_executor().spawn(async move {
            storage::registry()
                .and_then(|file| storage::set_look(&file, &path, Some(&title), icon.as_deref()))
        });
        cx.spawn_in(w, async move |this, cx| {
            let result = job.await;
            this.update_in(cx, |v, w, cx| {
                match result {
                    Ok(vaults) => {
                        v.advanced.vaults = Some(vaults);
                        v.close_look(w, cx);
                    }
                    Err(e) => {
                        if let Some(look) = v.advanced.look.as_mut() {
                            look.saving = false;
                            look.error = Some(e.to_string());
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn look_key(
        &mut self,
        key: &Keystroke,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.advanced.look.is_none() {
            return false;
        }
        match key.key.as_str() {
            "escape" => self.close_look(w, cx),
            "enter" => self.save_look(w, cx),
            _ => return false,
        }
        true
    }

    pub(super) fn look_dialog(&self, look: &Look, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let hover = t.hover;
        let query = look.search.read(cx).content.trim().to_owned();
        let found: Vec<&'static str> = if query.is_empty() {
            crate::emoji::GROUPS
                .iter()
                .flat_map(|g| g.items().map(|(e, _)| e))
                .take(36)
                .collect()
        } else {
            crate::emoji::search(&query).into_iter().take(36).collect()
        };
        let pasted = (!query.is_empty() && crate::emoji::valid(&query)).then(|| query.clone());
        let cell = |emoji: SharedString, on: bool| {
            let own = emoji.to_string();
            div()
                .id(emoji.clone())
                .role(Role::Button)
                .aria_label(emoji.clone())
                .aria_selected(on)
                .size(px(36.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(t.round(6.))
                .cursor_pointer()
                .text_size(px(20.))
                .when(on, |d| d.bg(t.accent_soft))
                .hover(move |s| s.bg(hover))
                .child(emoji)
                .on_click(cx.listener(move |v, _, _, cx| {
                    if let Some(look) = v.advanced.look.as_mut() {
                        look.icon = Some(own.clone());
                    }
                    cx.notify();
                }))
        };
        let current = look.icon.as_deref();
        let grid = div()
            .flex()
            .flex_wrap()
            .children(pasted.map(|e| cell(e.clone().into(), current == Some(&e))))
            .children(
                found
                    .into_iter()
                    .map(|e| cell(e.into(), current == Some(e))),
            );
        let free = !look.saving;
        let card = div()
            .child(ui::heading("Nombre e icono de la bóveda"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex_none()
                            .size(px(40.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(t.round(8.))
                            .bg(t.hover)
                            .text_size(px(22.))
                            .child(match current {
                                Some(icon) => div().child(icon.to_owned()).into_any_element(),
                                None => ui::icon("vault", 20., t.accent_text).into_any_element(),
                            }),
                    )
                    .child(div().flex_1().min_w_0().child(look.name.clone())),
            )
            .child(div().text_size(px(12.)).text_color(t.muted).child(format!(
                "La carpeta sigue siendo «{}». Vacío vuelve a ese nombre.",
                label(&look.path)
            )))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().min_w_0().child(look.search.clone()))
                    .when(current.is_some(), |d| {
                        d.child(
                            ui::icon_button("look-no-icon", "trash", "Quitar el icono", None, t)
                                .on_click(cx.listener(|v, _, _, cx| {
                                    if let Some(look) = v.advanced.look.as_mut() {
                                        look.icon = None;
                                    }
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .id("look-emojis")
                    .max_h(px(160.))
                    .overflow_y_scroll()
                    .child(grid),
            )
            .children(look.error.clone().map(|e| ui::problem(e, t)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        ui::button("look-cancel", "Cancelar", ui::Kind::Plain, free, t)
                            .on_click(cx.listener(|v, _, w, cx| v.close_look(w, cx))),
                    )
                    .child(
                        ui::button("look-save", "Guardar", ui::Kind::Primary, free, t)
                            .on_click(cx.listener(|v, _, w, cx| v.save_look(w, cx))),
                    ),
            );
        ui::modal("vault-look", "Nombre e icono de la bóveda", card, t)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Advanced, Filter, Graph, Path, Place, Row, Status, UNIX_EPOCH, ago, fs, io, select, survey,
    };

    #[test]
    fn ago_reads_like_a_person() {
        let day = 86_400;
        let now = 1_000 * day;
        assert_eq!(ago(now, now - 10), "ahora");
        assert_eq!(ago(now, now - 300), "hace 5 min");
        assert_eq!(ago(now, now - 2 * 3600), "hace 2 h");
        assert_eq!(ago(now, now - day - 10), "ayer");
        assert_eq!(ago(now, now - 4 * day), "hace 4 días");
        assert_eq!(ago(now, now - 21 * day), "hace 3 semanas");
        assert_eq!(ago(now, now - 90 * day), "hace 3 meses");
        assert_eq!(ago(now, now - 400 * day), "hace 1 año");
        assert_eq!(ago(now, now - 800 * day), "hace 2 años");
        assert_eq!(ago(now, 0), "");
        // Un reloj atrasado no da fechas en el futuro.
        assert_eq!(ago(now, now + 50), "ahora");
    }

    #[test]
    fn the_list_has_every_note_newest_first_and_templates_apart() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir_all(root.join("Proyectos/Web"))?;
        fs::create_dir_all(root.join(".yggdrasil/templates"))?;
        fs::create_dir_all(root.join(".obsidian"))?;
        let at = |secs| UNIX_EPOCH + std::time::Duration::from_secs(secs);
        for (name, secs) in [
            ("Vieja.md", 100),
            ("Proyectos/Web/Nueva.md", 300),
            ("Proyectos/Plan.md", 200),
            (".yggdrasil/templates/Reunión.md", 50),
            (".obsidian/oculta.md", 400),
            ("foto.png", 500),
        ] {
            let file = fs::File::create(root.join(name))?;
            file.set_modified(at(secs))?;
        }
        let rows = survey(root);
        let names: Vec<_> = rows
            .iter()
            .map(|r| r.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["Nueva.md", "Plan.md", "Vieja.md", "Reunión.md"]);
        assert_eq!(rows[0].modified, 300);
        let none = Filter::default();
        let pick = |place: &Place| select(&rows, place, &none, None, root);
        assert_eq!(pick(&Place::All), [0, 1, 2]);
        assert_eq!(pick(&Place::Templates), [3]);
        assert_eq!(pick(&Place::Folder(root.join("Proyectos"))), [0, 1]);
        Ok(())
    }

    #[test]
    fn the_list_filters_by_status_and_tag_together() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        for (name, text) in [
            ("a.md", "---\nestado: activa\ntags: [viaje/japón]\n---\n"),
            ("b.md", "---\nestado: activa\n---\n#casa\n"),
            ("c.md", "---\nstatus: done\n---\n#viaje\n"),
            ("d.md", "Sin estado.\n- [x] uno\n- [ ] dos\n"),
        ] {
            fs::write(root.join(name), text)?;
        }
        let rows = survey(root);
        let graph = Graph::scan(root, None);
        let names = |filter: Filter| -> Vec<String> {
            let mut all: Vec<_> = select(&rows, &Place::All, &filter, Some(&graph), root)
                .into_iter()
                .map(|i| {
                    rows[i as usize]
                        .path
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into()
                })
                .collect();
            all.sort();
            all
        };
        let active = Some(Status::Active);
        let viaje = Some("viaje".to_owned());
        assert_eq!(
            names(Filter {
                status: active,
                tag: None
            }),
            ["a.md", "b.md"]
        );
        assert_eq!(
            names(Filter {
                status: None,
                tag: viaje.clone()
            }),
            ["a.md", "c.md"]
        );
        assert_eq!(
            names(Filter {
                status: active,
                tag: viaje
            }),
            ["a.md"]
        );
        assert_eq!(graph.status_counts(), [2, 0, 1, 0]);
        assert_eq!(graph.tasks_of("d"), (1, 2));
        assert_eq!(graph.tasks_of("a"), (0, 0));
        // Sin grafo todavía, un filtro no deja pasar ninguna nota.
        let early = Filter {
            status: active,
            tag: None,
        };
        assert!(select(&rows, &Place::All, &early, None, root).is_empty());
        Ok(())
    }

    #[test]
    fn a_saved_note_goes_first_without_a_new_survey() {
        let root = Path::new("/b");
        let row = |p: &str, m| Row {
            path: Path::new(p).into(),
            modified: m,
            template: false,
        };
        let mut state = Advanced {
            rows: Some(vec![row("/b/a.md", 30), row("/b/b.md", 20)]),
            ..Default::default()
        };
        state.touched(root, Path::new("/b/b.md"), None);
        state.touched(root, Path::new("/b/c.md"), None);
        state.touched(root, Path::new("/b/.yggdrasil/templates/t.md"), None);
        state.touched(root, Path::new("/fuera/d.md"), None);
        state.touched(root, Path::new("/b/foto.png"), None);
        let rows = state.rows.as_deref().unwrap();
        let names: Vec<_> = rows.iter().map(|r| r.path.to_str().unwrap()).collect();
        assert_eq!(
            names,
            [
                "/b/.yggdrasil/templates/t.md",
                "/b/c.md",
                "/b/b.md",
                "/b/a.md"
            ]
        );
        assert!(rows[0].template && !rows[1].template);
        assert_eq!(state.shown, [1, 2, 3]);
    }
}

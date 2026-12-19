//! Vista de diagrama de un archivo SQL, en la pestaña del propio archivo: cada tabla
//! es una tarjeta y cada clave foránea una línea. Mover una tarjeta cambia el archivo
//! (el comentario de posiciones), así que entra en el deshacer del editor.
use super::*;
use crate::sql::{
    self, Schema,
    edit::SchemaEdit,
    layout::{self, Positions},
    route::{Card, route},
};
use crate::theme::Theme;
use std::{cell::Cell, rc::Rc, sync::Arc};

#[path = "schema_edit.rs"]
mod schema_edit;
use schema_edit::{Popover, hit_menu};
#[path = "vault_schema.rs"]
mod vault_schema;
use vault_schema::VaultView;

/// Lo que la vista pide al espacio de trabajo.
pub(crate) enum SchemaEvent {
    /// Un cambio sobre el esquema, que se aplica al texto del editor.
    Edit(SchemaEdit),
    /// Deshacer (`false`) o rehacer (`true`) en el editor de la pestaña.
    Step(bool),
    /// En el diagrama de la bóveda: un cambio para el archivo que define la tabla.
    FileEdit(SchemaEdit),
    /// Una entrada de un plugin en el menú de una tabla o de una columna.
    Plugin {
        plugin: String,
        id: String,
        value: serde_json::Value,
    },
}

const CARD_W: f32 = 260.;
const HEAD: f32 = 36.;
const ROW: f32 = 28.;
const FOOT: f32 = 8.;
const MIN_ZOOM: f32 = 0.2;
const MAX_ZOOM: f32 = 2.5;
/// Separación de los puntos del fondo, en unidades del diagrama.
const DOTS: f32 = 24.;

/// Colores de las tablas, por su orden en el archivo.
fn tint(index: usize) -> Hsla {
    const HUES: [(f32, f32, f32); 6] = [
        (38., 0.85, 0.55),
        (205., 0.70, 0.55),
        (145., 0.45, 0.45),
        (280., 0.40, 0.58),
        (345., 0.65, 0.60),
        (20., 0.55, 0.50),
    ];
    let (h, s, l) = HUES[index % HUES.len()];
    hsla(h / 360., s, l, 1.)
}

fn card_height(columns: usize) -> f32 {
    HEAD + ROW * columns as f32 + FOOT
}

/// Tabla e índice de la columna bajo un punto del diagrama. La cabecera y el pie
/// no son columna. Si las tarjetas se solapan, gana la de encima (la última).
fn hit_column(cards: &[(String, Card, usize)], at: (f32, f32)) -> Option<(String, usize)> {
    let (name, c, columns) = cards.iter().rev().find(|(_, c, columns)| {
        at.0 >= c.x && at.0 <= c.x + c.w && at.1 >= c.y && at.1 <= c.y + card_height(*columns)
    })?;
    let row = (at.1 - c.y - HEAD) / ROW;
    (row >= 0. && (row as usize) < *columns).then(|| (name.clone(), row as usize))
}

/// La primera línea que pasa a menos de `tolerance` del punto.
fn hit_relation(paths: &[Vec<(f32, f32)>], at: (f32, f32), tolerance: f32) -> Option<usize> {
    paths.iter().position(|path| {
        path.windows(2)
            .any(|w| distance(w[0], w[1], at) <= tolerance)
    })
}

/// Distancia de `p` al segmento `a`–`b`.
fn distance(a: (f32, f32), b: (f32, f32), p: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len == 0. {
        0.
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len).clamp(0., 1.)
    };
    ((a.0 + t * dx - p.0).powi(2) + (a.1 + t * dy - p.1).powi(2)).sqrt()
}

/// Primer nombre libre: `base`, `base_2`, `base_3`…
fn free_name(taken: impl Fn(&str) -> bool, base: &str) -> String {
    if !taken(base) {
        return base.into();
    }
    (2..)
        .map(|n| format!("{base}_{n}"))
        .find(|name| !taken(name))
        .unwrap_or_default()
}

enum Drag {
    None,
    Pan(gpui::Point<Pixels>),
    Card {
        index: usize,
        from: gpui::Point<Pixels>,
        start: (f32, f32),
        moved: bool,
    },
    /// Una relación nueva, desde el tirador de una columna hasta el puntero.
    Link {
        table: String,
        column: String,
        start: (f32, f32),
        at: gpui::Point<Pixels>,
    },
}

/// Qué parte del diagrama se ve: el punto del centro y cuántos píxeles mide una unidad.
#[derive(Clone, Copy)]
struct Camera {
    x: f32,
    y: f32,
    zoom: f32,
}

pub(crate) struct SchemaMap {
    schema: Arc<Schema>,
    positions: Positions,
    /// Ya llegó la primera lectura.
    known: bool,
    /// Cambia con cada texto: lo que llegue de uno anterior se tira.
    generation: u64,
    parsing: Option<Task<()>>,
    camera: Camera,
    /// Encuadrar todo en cuanto se sepa el tamaño de la vista.
    fit_pending: bool,
    drag: Drag,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    focus: FocusHandle,
    /// La tarjeta bajo el puntero: enseña sus tiradores.
    hover: Option<usize>,
    /// La relación elegida (índice en `schema.relations`); Supr la borra.
    selected: Option<usize>,
    /// Menú o editor abierto junto a una tabla.
    popover: Option<Popover>,
    /// Diagrama de toda la bóveda en vez de un archivo.
    vault: Option<VaultView>,
}

impl EventEmitter<SchemaEvent> for SchemaMap {}

impl SchemaMap {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        Self {
            schema: Arc::default(),
            positions: Positions::new(),
            known: false,
            generation: 0,
            parsing: None,
            camera: Camera {
                x: 0.,
                y: 0.,
                zoom: 1.,
            },
            fit_pending: true,
            drag: Drag::None,
            bounds: Rc::new(Cell::new(Bounds::default())),
            focus: cx.focus_handle(),
            hover: None,
            selected: None,
            popover: None,
            vault: None,
        }
    }

    pub(crate) fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// El texto del archivo cambió: se vuelve a leer en segundo plano.
    pub(crate) fn set_text(&mut self, text: SharedString, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let job = cx.background_executor().spawn(async move {
            let schema = sql::parse(&text);
            let positions = layout::auto(&schema, &layout::read(&text));
            (schema, positions)
        });
        self.parsing = Some(cx.spawn(async move |this, cx| {
            let (schema, mut positions) = job.await;
            this.update(cx, |view, cx| {
                if view.generation != generation {
                    return;
                }
                // La tarjeta que se arrastra se queda bajo el puntero.
                if let Drag::Card { index, .. } = view.drag
                    && let Some(name) = view.schema.tables.get(index).map(|t| t.name.clone())
                    && let Some(at) = view.positions.get(&name)
                {
                    positions.insert(name, *at);
                }
                view.schema = Arc::new(schema);
                view.positions = positions;
                view.known = true;
                cx.notify();
            })
            .ok();
        }));
    }

    fn position(&self, index: usize) -> (f32, f32) {
        self.schema
            .tables
            .get(index)
            .and_then(|_| self.positions.get(&self.key(index)))
            .copied()
            .unwrap_or_default()
    }

    /// Clave de la tabla `index` en las posiciones: su nombre, o `<ruta>#<tabla>`
    /// en el diagrama de la bóveda.
    fn key(&self, index: usize) -> String {
        match &self.vault {
            Some(v) => v.shown.key(index),
            None => self.schema.tables[index].name.clone(),
        }
    }

    /// Pide un cambio: al editor de la pestaña o, en la bóveda, al archivo de su tabla.
    fn send(&mut self, edit: SchemaEdit, cx: &mut Context<Self>) {
        if self.vault.is_some() {
            self.vault_send(edit, cx);
        } else {
            cx.emit(SchemaEvent::Edit(edit));
        }
    }

    fn fit(&mut self) {
        let size = self.bounds.get().size;
        let (w, h) = (f32::from(size.width), f32::from(size.height));
        if w <= 0. || h <= 0. || self.schema.tables.is_empty() {
            return;
        }
        let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for (i, t) in self.schema.tables.iter().enumerate() {
            let (x, y) = self.position(i);
            lo = (lo.0.min(x), lo.1.min(y));
            hi = (
                hi.0.max(x + CARD_W),
                hi.1.max(y + card_height(t.columns.len())),
            );
        }
        // Deja sitio arriba para los botones.
        let zoom = ((w - 80.) / (hi.0 - lo.0)).min((h - 120.) / (hi.1 - lo.1));
        let zoom = zoom.clamp(MIN_ZOOM, 1.2);
        self.camera = Camera {
            x: (lo.0 + hi.0) / 2.,
            y: (lo.1 + hi.1) / 2. - 20. / zoom,
            zoom,
        };
        self.fit_pending = false;
    }

    /// Del diagrama a la vista (relativo a su esquina).
    fn to_screen(&self, x: f32, y: f32) -> (f32, f32) {
        let size = self.bounds.get().size;
        let cam = self.camera;
        (
            (x - cam.x) * cam.zoom + f32::from(size.width) / 2.,
            (y - cam.y) * cam.zoom + f32::from(size.height) / 2.,
        )
    }

    /// De la ventana al diagrama.
    fn to_world(&self, at: gpui::Point<Pixels>) -> (f32, f32) {
        let b = self.bounds.get();
        let c = b.center();
        let cam = self.camera;
        (
            cam.x + f32::from(at.x - c.x) / cam.zoom,
            cam.y + f32::from(at.y - c.y) / cam.zoom,
        )
    }

    /// La tarjeta bajo el puntero; la de encima si se solapan.
    fn hit(&self, at: gpui::Point<Pixels>) -> Option<usize> {
        let (wx, wy) = self.to_world(at);
        (0..self.schema.tables.len()).rev().find(|&i| {
            let (x, y) = self.position(i);
            let h = card_height(self.schema.tables[i].columns.len());
            wx >= x && wx <= x + CARD_W && wy >= y && wy <= y + h
        })
    }

    fn zoom_by(&mut self, factor: f32, cx: &mut Context<Self>) {
        self.camera.zoom = (self.camera.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        cx.notify();
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        window.prevent_default();
        let world = self.to_world(event.position);
        self.popover = None;
        if let Some(table) = hit_menu(&self.cards(), world) {
            self.open_menu(table, cx);
            return;
        }
        if event.click_count == 2
            && let Some((table, row)) = hit_column(&self.cards(), world)
        {
            self.open_column(table, row, window, cx);
            return;
        }
        if let Some((table, column, start)) = self.hit_handle(world) {
            self.drag = Drag::Link {
                table,
                column,
                start,
                at: event.position,
            };
            cx.notify();
            return;
        }
        self.drag = match self.hit(event.position) {
            Some(index) => Drag::Card {
                index,
                from: event.position,
                start: self.position(index),
                moved: false,
            },
            None => {
                let (indices, paths): (Vec<usize>, Vec<_>) = self.world_lines().into_iter().unzip();
                self.selected =
                    hit_relation(&paths, world, 6. / self.camera.zoom).map(|i| indices[i]);
                if self.selected.is_some() {
                    Drag::None
                } else {
                    Drag::Pan(event.position)
                }
            }
        };
        cx.notify();
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let zoom = self.camera.zoom;
        match &mut self.drag {
            Drag::Pan(last) => {
                let delta = event.position - *last;
                *last = event.position;
                self.camera.x -= f32::from(delta.x) / zoom;
                self.camera.y -= f32::from(delta.y) / zoom;
                cx.notify();
            }
            Drag::Card {
                index,
                from,
                start,
                moved,
            } => {
                let delta = event.position - *from;
                let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
                if !*moved && dx.abs().max(dy.abs()) < 3. {
                    return;
                }
                *moved = true;
                let at = (start.0 + dx / zoom, start.1 + dy / zoom);
                let index = *index;
                if index < self.schema.tables.len() {
                    let key = self.key(index);
                    self.positions.insert(key, at);
                }
                cx.notify();
            }
            Drag::Link { at, .. } => {
                *at = event.position;
                cx.notify();
            }
            Drag::None => {
                let hover = self.hit(event.position);
                if hover != self.hover {
                    self.hover = hover;
                    cx.notify();
                }
            }
        }
    }

    fn mouse_up(&mut self, cx: &mut Context<Self>) {
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        if let Drag::Link {
            table, column, at, ..
        } = &drag
        {
            let target = hit_column(&self.cards(), self.to_world(*at));
            if let Some((to, row)) = target
                && let Some(t) = self.schema.tables.iter().find(|t| t.name == to)
                && let Some(c) = t.columns.get(row)
                && !(to == *table && c.name == *column)
            {
                let edit = SchemaEdit::AddRelation {
                    from_table: table.clone(),
                    from_column: column.clone(),
                    to_table: to,
                    to_column: c.name.clone(),
                };
                self.send(edit, cx);
            }
        }
        if let Drag::Card {
            index, moved: true, ..
        } = drag
            && let Some(t) = self.schema.tables.get(index)
        {
            let (x, y) = self.position(index);
            if self.vault.is_some() {
                self.place(index, cx);
            } else {
                // Sin decimales sueltos en el archivo.
                cx.emit(SchemaEvent::Edit(SchemaEdit::Move {
                    table: t.name.clone(),
                    x: x.round(),
                    y: y.round(),
                }));
            }
        }
        cx.notify();
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let dy = f32::from(event.delta.pixel_delta(px(20.)).y);
        if dy == 0. {
            return;
        }
        let before = self.to_world(event.position);
        self.camera.zoom = (self.camera.zoom * (dy * 0.0025).exp()).clamp(MIN_ZOOM, MAX_ZOOM);
        // El punto bajo el puntero se queda bajo el puntero.
        let after = self.to_world(event.position);
        self.camera.x += before.0 - after.0;
        self.camera.y += before.1 - after.1;
        cx.stop_propagation();
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Intro y Escape de un menú o editor abierto, venga de su campo o del diagrama.
        if self.popover_key(&event.keystroke, window, cx) {
            cx.stop_propagation();
            return;
        }
        // Lo que se teclea en un campo de la vista no es para el diagrama.
        if !self.focus.is_focused(window) {
            return;
        }
        let key = &event.keystroke;
        if matches!(key.key.as_str(), "delete" | "backspace")
            && let Some(r) = self
                .selected
                .take()
                .and_then(|i| self.schema.relations.get(i))
        {
            let edit = SchemaEdit::DropRelation {
                from_table: r.from.0.clone(),
                from_column: r.from.1.clone(),
            };
            self.send(edit, cx);
            cx.stop_propagation();
            return;
        }
        if key.key == "escape" && self.selected.take().is_some() {
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if !key.modifiers.secondary(cx) || key.modifiers.alt {
            return;
        }
        match (key.key.as_str(), key.modifiers.shift) {
            ("z", shift) => cx.emit(SchemaEvent::Step(shift)),
            ("y", false) => cx.emit(SchemaEvent::Step(true)),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Las tarjetas como las ve `hit_column`: nombre, caja y número de columnas.
    fn cards(&self) -> Vec<(String, Card, usize)> {
        let tables = &self.schema.tables;
        (0..tables.len())
            .map(|i| {
                let (x, y) = self.position(i);
                let card = Card {
                    x,
                    y,
                    w: CARD_W,
                    row_y: 0.,
                };
                (tables[i].name.clone(), card, tables[i].columns.len())
            })
            .collect()
    }

    /// El tirador (a cada lado de una columna) bajo un punto del diagrama: tabla,
    /// columna y centro del tirador.
    fn hit_handle(&self, at: (f32, f32)) -> Option<(String, String, (f32, f32))> {
        let reach = 8. / self.camera.zoom;
        let i = self.hover?;
        let table = self.schema.tables.get(i)?;
        let (x, y) = self.position(i);
        table.columns.iter().enumerate().find_map(|(row, c)| {
            let cy = y + HEAD + ROW * row as f32 + ROW / 2.;
            [x, x + CARD_W]
                .into_iter()
                .find(|hx| (at.0 - hx).abs() <= reach && (at.1 - cy).abs() <= reach)
                .map(|hx| (table.name.clone(), c.name.clone(), (hx, cy)))
        })
    }

    /// Las líneas de cada relación, en coordenadas del diagrama, con el índice de su
    /// relación. Las que nombran una tabla o columna que no existe no se dibujan.
    fn world_lines(&self) -> Vec<(usize, Vec<(f32, f32)>)> {
        let tables = &self.schema.tables;
        let find = |(table, column): &(String, String)| {
            let i = tables.iter().position(|t| &t.name == table)?;
            let row = tables[i].columns.iter().position(|c| &c.name == column)?;
            let (x, y) = self.position(i);
            Some(Card {
                x,
                y,
                w: CARD_W,
                row_y: HEAD + ROW * row as f32 + ROW / 2.,
            })
        };
        self.schema
            .relations
            .iter()
            .enumerate()
            .filter_map(|(i, r)| Some((i, route(find(&r.from)?, find(&r.to)?))))
            .collect()
    }

    /// Las líneas en coordenadas de la vista, para pintarlas.
    fn lines(&self) -> Vec<(usize, Vec<(f32, f32)>)> {
        self.world_lines()
            .into_iter()
            .map(|(i, path)| {
                (
                    i,
                    path.into_iter()
                        .map(|(x, y)| self.to_screen(x, y))
                        .collect(),
                )
            })
            .collect()
    }

    fn add_table(&mut self, cx: &mut Context<Self>) {
        if self.vault.is_some() {
            self.create_table(cx);
            return;
        }
        let tables = &self.schema.tables;
        let name = free_name(
            |n| tables.iter().any(|t| t.name.eq_ignore_ascii_case(n)),
            "nueva_tabla",
        );
        cx.emit(SchemaEvent::Edit(SchemaEdit::AddTable { name }));
    }

    fn card(&self, index: usize, t: &Theme) -> Div {
        let table = &self.schema.tables[index];
        let z = self.camera.zoom;
        let (x, y) = self.position(index);
        let (sx, sy) = self.to_screen(x, y);
        let foreign: Vec<&str> = self
            .schema
            .relations
            .iter()
            .filter(|r| r.from.0 == table.name)
            .map(|r| r.from.1.as_str())
            .collect();
        let rows = table.columns.iter().map(|c| {
            let icon = if c.primary {
                Some(ui::icon("key", 13. * z, t.accent_text))
            } else if foreign.contains(&c.name.as_str()) {
                Some(ui::icon("link", 13. * z, t.muted))
            } else {
                None
            };
            div()
                .h(px(ROW * z))
                .px(px(12. * z))
                .flex()
                .items_center()
                .gap(px(6. * z))
                .child(div().w(px(13. * z)).flex_none().children(icon))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(t.text)
                        .child(c.name.clone()),
                )
                .child(
                    div()
                        .flex_none()
                        .max_w(px(110. * z))
                        .truncate()
                        .font_family(ui::mono())
                        .text_color(t.faint)
                        .child(c.ty.clone()),
                )
        });
        div()
            .absolute()
            .left(px(sx))
            .top(px(sy))
            .w(px(CARD_W * z))
            .pb(px(FOOT * z))
            .rounded(px(8. * z))
            .bg(t.raised)
            .border_1()
            .border_color(t.line)
            .border_t(px(3. * z))
            .border_color(tint(index))
            .shadow_sm()
            .overflow_hidden()
            .text_size(px(12. * z))
            .line_height(px(16. * z))
            .child(
                div()
                    .h(px(HEAD * z - 3. * z))
                    .px(px(12. * z))
                    .flex()
                    .items_center()
                    .gap(px(7. * z))
                    .border_b_1()
                    .border_color(t.line)
                    .child(match self.source(index) {
                        Some((icon, _)) => ui::icon(icon, 14. * z, tint(index)),
                        None => ui::icon("table", 14. * z, tint(index)),
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(13. * z))
                            .text_color(t.text)
                            .child(table.name.clone()),
                    )
                    .when_some(self.source(index), |d, (_, file)| {
                        d.child(
                            div()
                                .flex_none()
                                .max_w(px(90. * z))
                                .truncate()
                                .text_size(px(10.5 * z))
                                .text_color(t.faint)
                                .child(file),
                        )
                    })
                    .child(ui::icon("more", 14. * z, t.faint)),
            )
            .children(rows)
    }

    fn badge(&self, at: (f32, f32), label: &'static str, t: &Theme) -> Div {
        let z = self.camera.zoom;
        let side = 16. * z;
        div()
            .absolute()
            .left(px(at.0 - side / 2.))
            .top(px(at.1 - side / 2.))
            .size(px(side))
            .rounded(t.round(999.))
            .bg(t.raised)
            .border_1()
            .border_color(t.line_strong)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(9. * z))
            .text_color(t.muted)
            .child(label)
    }

    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        div()
            .absolute()
            .top(px(10.))
            .right(px(12.))
            .flex()
            .items_center()
            .gap(px(2.))
            .p(px(3.))
            .rounded(t.round(8.))
            .bg(t.raised)
            .border_1()
            .border_color(t.line)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                ui::button("schema-add", "+ Tabla", ui::Kind::Plain, true, t)
                    .on_click(cx.listener(|v, _, _, cx| v.add_table(cx))),
            )
            .child(
                ui::icon_button("schema-fit", "maximize", "Encajar", None, t).on_click(
                    cx.listener(|v, _, _, cx| {
                        v.fit();
                        cx.notify();
                    }),
                ),
            )
            .child(
                ui::icon_button("schema-out", "minus", "Alejar", None, t)
                    .on_click(cx.listener(|v, _, _, cx| v.zoom_by(1. / 1.25, cx))),
            )
            .child(
                ui::icon_button("schema-in", "plus", "Acercar", None, t)
                    .on_click(cx.listener(|v, _, _, cx| v.zoom_by(1.25, cx))),
            )
    }
}

impl Render for SchemaMap {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.fit_pending && self.known {
            self.fit();
        }
        let t = theme::of(cx);
        let lines = self.lines();
        let mut badges = Vec::new();
        for (_, line) in &lines {
            let (Some(first), Some(last)) = (line.first(), line.last()) else {
                continue;
            };
            // Junto al borde de cada tarjeta, sobre el tramo recto.
            let near = |p: &(f32, f32), q: Option<&(f32, f32)>| {
                let dir = q.map_or(0., |q| (q.0 - p.0).signum());
                (p.0 + dir * 10. * self.camera.zoom, p.1)
            };
            badges.push(self.badge(near(first, line.get(1)), "N", t));
            badges.push(self.badge(near(last, line.get(line.len().wrapping_sub(2))), "1", t));
        }
        let message = if !self.known {
            Some("Leyendo el esquema…")
        } else if self.schema.tables.is_empty() && self.vault.is_some() {
            Some("No hay tablas con estos filtros.")
        } else if self.schema.tables.is_empty() {
            Some("No hay tablas en este archivo.")
        } else {
            None
        };
        let shared = self.bounds.clone();
        let (zoom, cam) = (self.camera.zoom, self.camera);
        let (dot, ink, accent) = (t.line, t.line_strong, t.accent);
        let selected = self.selected;
        // La relación que se está trazando, del tirador al puntero.
        let pending = match &self.drag {
            Drag::Link { start, at, .. } => {
                let b = self.bounds.get().origin;
                Some((
                    self.to_screen(start.0, start.1),
                    (f32::from(at.x - b.x), f32::from(at.y - b.y)),
                ))
            }
            _ => None,
        };
        // Tiradores de la tarjeta bajo el puntero, a cada lado de cada columna.
        let handles: Vec<(f32, f32)> = self
            .hover
            .filter(|_| matches!(self.drag, Drag::None | Drag::Link { .. }))
            .and_then(|i| Some((self.position(i), self.schema.tables.get(i)?.columns.len())))
            .map(|((x, y), n)| {
                (0..n)
                    .flat_map(|row| {
                        let cy = y + HEAD + ROW * row as f32 + ROW / 2.;
                        [self.to_screen(x, cy), self.to_screen(x + CARD_W, cy)]
                    })
                    .collect()
            })
            .unwrap_or_default();
        let cards: Vec<Div> = (0..self.schema.tables.len())
            .map(|i| self.card(i, t))
            .collect();
        div()
            .id("schema-map")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(t.canvas)
            .when(matches!(self.drag, Drag::Pan(_)), |d| d.cursor_grabbing())
            .when(matches!(self.drag, Drag::Card { .. }), |d| {
                d.cursor_pointer()
            })
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(|v, _, _, cx| v.mouse_up(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|v, _, _, cx| v.mouse_up(cx)))
            .on_scroll(cx.listener(Self::scroll))
            .child(
                canvas(
                    move |bounds, window, _| {
                        // El primer cuadro aún no sabía su tamaño: hay que volver a pintar.
                        if shared.get().size != bounds.size {
                            window.refresh();
                        }
                        shared.set(bounds);
                    },
                    move |bounds, _, window, _| {
                        let o = bounds.origin;
                        let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                        // Puntos del fondo; se espacian más al alejarse para no saturar.
                        let mut step = DOTS * zoom;
                        while step < 12. {
                            step *= 2.;
                        }
                        let first = |c: f32, half: f32| (half - c * zoom).rem_euclid(step);
                        let (mut x, y0) = (first(cam.x, w / 2.), first(cam.y, h / 2.));
                        while x < w {
                            let mut y = y0;
                            while y < h {
                                let at = point(o.x + px(x), o.y + px(y));
                                window
                                    .paint_quad(fill(Bounds::new(at, size(px(1.5), px(1.5))), dot));
                                y += step;
                            }
                            x += step;
                        }
                        for (i, line) in &lines {
                            let chosen = selected == Some(*i);
                            let mut path = PathBuilder::stroke(px(if chosen { 2.5 } else { 1.5 }));
                            for (n, (x, y)) in line.iter().enumerate() {
                                let at = point(o.x + px(*x), o.y + px(*y));
                                if n == 0 {
                                    path.move_to(at);
                                } else {
                                    path.line_to(at);
                                }
                            }
                            if let Ok(path) = path.build() {
                                window.paint_path(path, if chosen { accent } else { ink });
                            }
                        }
                        if let Some((a, b)) = pending {
                            let mut path = PathBuilder::stroke(px(2.));
                            path.move_to(point(o.x + px(a.0), o.y + px(a.1)));
                            path.line_to(point(o.x + px(b.0), o.y + px(b.1)));
                            if let Ok(path) = path.build() {
                                window.paint_path(path, accent);
                            }
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(cards)
            .children(badges)
            .children(handles.into_iter().map(|(x, y)| {
                div()
                    .absolute()
                    .left(px(x - 5.))
                    .top(px(y - 5.))
                    .size(px(10.))
                    .rounded(t.round(999.))
                    .bg(t.raised)
                    .border_2()
                    .border_color(t.accent)
            }))
            .when_some(message, |d, text| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(t.muted)
                        .child(text),
                )
            })
            .child(self.toolbar(cx))
            .children(self.filters(cx))
            .children(self.popover_view(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Card, HEAD, ROW, free_name, hit_column, hit_relation};

    #[test]
    fn hits_the_column_under_the_pointer() {
        let card = Card {
            x: 100.,
            y: 50.,
            w: 260.,
            row_y: 0.,
        };
        let cards = vec![("clientes".to_string(), card, 3)];
        assert_eq!(
            hit_column(&cards, (150., 60.)),
            None,
            "la cabecera no es columna"
        );
        let second = (150., 50. + HEAD + ROW + 5.);
        assert_eq!(hit_column(&cards, second), Some(("clientes".into(), 1)));
        assert_eq!(
            hit_column(&cards, (90., 50. + HEAD + 5.)),
            None,
            "fuera de la tarjeta"
        );
    }

    #[test]
    fn hits_a_relation_within_tolerance() {
        let paths = vec![
            vec![(0., 0.), (100., 0.)],
            vec![(0., 50.), (50., 50.), (50., 150.)],
        ];
        assert_eq!(hit_relation(&paths, (40., 3.), 6.), Some(0));
        assert_eq!(hit_relation(&paths, (54., 120.), 6.), Some(1));
        assert_eq!(hit_relation(&paths, (80., 100.), 6.), None);
    }

    #[test]
    fn new_tables_get_a_free_name() {
        let taken = ["nueva_tabla", "nueva_tabla_2"];
        assert_eq!(
            free_name(|n| taken.contains(&n), "nueva_tabla"),
            "nueva_tabla_3"
        );
        assert_eq!(free_name(|_| false, "nueva_tabla"), "nueva_tabla");
    }
}

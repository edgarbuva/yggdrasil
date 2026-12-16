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

/// Lo que la vista pide al espacio de trabajo.
pub(crate) enum SchemaEvent {
    /// Un cambio sobre el esquema, que se aplica al texto del editor.
    Edit(SchemaEdit),
    /// Deshacer (`false`) o rehacer (`true`) en el editor de la pestaña.
    Step(bool),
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

enum Drag {
    None,
    Pan(gpui::Point<Pixels>),
    Card {
        index: usize,
        from: gpui::Point<Pixels>,
        start: (f32, f32),
        moved: bool,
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
            .and_then(|t| self.positions.get(&t.name))
            .copied()
            .unwrap_or_default()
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
        self.drag = match self.hit(event.position) {
            Some(index) => Drag::Card {
                index,
                from: event.position,
                start: self.position(index),
                moved: false,
            },
            None => Drag::Pan(event.position),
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
                if let Some(t) = self.schema.tables.get(index) {
                    self.positions.insert(t.name.clone(), at);
                }
                cx.notify();
            }
            Drag::None => {}
        }
    }

    fn mouse_up(&mut self, cx: &mut Context<Self>) {
        if let Drag::Card {
            index, moved: true, ..
        } = std::mem::replace(&mut self.drag, Drag::None)
            && let Some(t) = self.schema.tables.get(index)
        {
            let (x, y) = self.position(index);
            // Sin decimales sueltos en el archivo.
            cx.emit(SchemaEvent::Edit(SchemaEdit::Move {
                table: t.name.clone(),
                x: x.round(),
                y: y.round(),
            }));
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

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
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

    /// Las líneas de cada relación, en coordenadas de la vista, con el punto donde
    /// van las insignias «N» (lado de la FK) y «1» (lado de la PK).
    fn lines(&self) -> Vec<Vec<(f32, f32)>> {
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
            .filter_map(|r| Some((find(&r.from)?, find(&r.to)?)))
            .map(|(a, b)| {
                route(a, b)
                    .into_iter()
                    .map(|(x, y)| self.to_screen(x, y))
                    .collect()
            })
            .collect()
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
                    .child(ui::icon("table", 14. * z, tint(index)))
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
            .rounded_full()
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
            .rounded_lg()
            .bg(t.raised)
            .border_1()
            .border_color(t.line)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
        for line in &lines {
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
        } else if self.schema.tables.is_empty() {
            Some("No hay tablas en este archivo.")
        } else {
            None
        };
        let shared = self.bounds.clone();
        let (zoom, cam) = (self.camera.zoom, self.camera);
        let (dot, ink) = (t.line, t.line_strong);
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
                        for line in &lines {
                            let mut path = PathBuilder::stroke(px(1.5));
                            for (n, (x, y)) in line.iter().enumerate() {
                                let at = point(o.x + px(*x), o.y + px(*y));
                                if n == 0 {
                                    path.move_to(at);
                                } else {
                                    path.line_to(at);
                                }
                            }
                            if let Ok(path) = path.build() {
                                window.paint_path(path, ink);
                            }
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(cards)
            .children(badges)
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
    }
}

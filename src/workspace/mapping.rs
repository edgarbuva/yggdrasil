//! Vista del mapa de nodos, en su propia pestaña: notas como puntos y enlaces como líneas.
//! La colocación corre en segundo plano y se detiene al quedarse quieta.
use super::*;
use crate::budget;
use crate::links::{self, Graph, Id};
use crate::map::{Model, Point, Sim, radius};
use crate::raster::{self, Ink, View};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{Arc, Weak},
};

/// Lo que la vista pide al espacio de trabajo.
pub(crate) enum MapEvent {
    Open(Id),
}

enum Drag {
    None,
    Pan(gpui::Point<Pixels>),
    Node {
        node: u32,
        from: gpui::Point<Pixels>,
        moved: bool,
    },
}

/// Qué parte del mundo se ve: el punto del centro y cuántos píxeles mide una unidad.
#[derive(Clone, Copy)]
struct Camera {
    center: Point,
    zoom: f32,
}

const MIN_ZOOM: f32 = 0.02;
const MAX_ZOOM: f32 = 4.;

pub(crate) struct NoteMap {
    /// Sin retenerlo: si la vista guardara el grafo, cada tecla que lo cambia lo copiaría entero.
    graph: Weak<Graph>,
    /// Ya llegó la primera lectura de enlaces.
    known: bool,
    /// Espera a que se dejen de cambiar los enlaces antes de rehacer el modelo.
    pause: Option<Task<()>>,
    /// Todas las notas, antes de filtrar.
    full: Arc<Model>,
    /// Las que se ven, y dónde están.
    model: Arc<Model>,
    pos: Arc<Vec<Point>>,
    /// Quieta en casa, o `None` mientras trabaja en segundo plano.
    sim: Option<Sim>,
    running: bool,
    /// Cambia al rehacer el modelo: lo que llegue de antes se tira.
    generation: u64,
    pins: Vec<(u32, Option<Point>)>,
    heat: Option<bool>,
    center: Option<Id>,
    local: bool,
    folder: Option<Arc<str>>,
    /// Las etiquetas se ven como nodos. Se pueden ocultar para ver solo las notas.
    tags_shown: bool,
    folders_open: bool,
    query: Entity<input::TextInput>,
    hits: Vec<bool>,
    camera: Camera,
    /// La cámara sigue a las notas hasta que la persona la mueve.
    follow: bool,
    hover: Option<u32>,
    drag: Drag,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Píxeles de pantalla por punto, leído al pintar.
    screen: Rc<Cell<f32>>,
    building: bool,
    /// Sube cada vez que se mueve alguna nota.
    rev: u64,
    /// La última imagen dibujada, y la que se está dibujando.
    picture: Option<Picture>,
    painting: Option<Order>,
    _edits: Subscription,
}

/// Lo que decide cómo sale la imagen: si nada de esto cambia, no se vuelve a dibujar.
#[derive(Clone, Copy, PartialEq)]
struct Order {
    rev: u64,
    view: View,
    ink: Ink,
}

struct Picture {
    image: Arc<RenderImage>,
    order: Order,
}

impl EventEmitter<MapEvent> for NoteMap {}

impl NoteMap {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| {
            let mut field = input::new(cx);
            field.placeholder = "Buscar en el mapa".into();
            field.bare = true;
            field
        });
        let edits = cx.subscribe(&query, |view, _, _: &input::Edited, cx| view.search(cx));
        // Al cerrar la pestaña, la imagen sale también de la memoria de la gráfica.
        cx.on_release(|view: &mut Self, cx| {
            if let Some(old) = view.picture.take() {
                cx.drop_image(old.image, None);
            }
        })
        .detach();
        Self {
            graph: Weak::new(),
            known: false,
            pause: None,
            full: Arc::default(),
            model: Arc::default(),
            pos: Arc::default(),
            sim: None,
            running: false,
            generation: 0,
            pins: vec![],
            heat: None,
            center: None,
            local: false,
            folder: None,
            tags_shown: true,
            folders_open: false,
            query,
            hits: vec![],
            camera: Camera {
                center: [0., 0.],
                zoom: 1.,
            },
            follow: true,
            hover: None,
            drag: Drag::None,
            bounds: Rc::new(Cell::new(Bounds::default())),
            screen: Rc::new(Cell::new(1.)),
            building: false,
            rev: 0,
            picture: None,
            painting: None,
            _edits: edits,
        }
    }

    /// Nuevos enlaces. Espera a que paren de cambiar y solo rehace lo que se vea distinto.
    pub(crate) fn set_graph(&mut self, graph: &Arc<Graph>, cx: &mut Context<Self>) {
        if self.graph.ptr_eq(&Arc::downgrade(graph)) && self.known {
            return;
        }
        self.graph = Arc::downgrade(graph);
        if !self.known {
            self.known = true;
            self.rebuild(cx);
            return;
        }
        let timer = cx.background_executor().timer(Duration::from_millis(400));
        self.pause = Some(cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |view, cx| view.rebuild(cx)).ok();
        }));
    }

    /// La nota abierta, de la que salen las vecinas del modo local.
    pub(crate) fn set_center(&mut self, center: Option<Id>, cx: &mut Context<Self>) {
        if self.center == center {
            return;
        }
        self.center = center;
        if self.local {
            self.refilter(cx);
        } else {
            cx.notify();
        }
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let Some(graph) = self.graph.upgrade() else {
            return;
        };
        self.building = true;
        let job = cx
            .background_executor()
            .spawn(async move { Model::build(&graph) });
        cx.spawn(async move |this, cx| {
            let full = job.await;
            this.update(cx, |view, cx| {
                view.building = false;
                let same = view.full.ids == full.ids && view.full.edges == full.edges;
                if !same || view.full.is_empty() {
                    view.full = Arc::new(full);
                    view.refilter(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Elige las notas que se ven y empieza a colocarlas desde donde estaban.
    fn refilter(&mut self, cx: &mut Context<Self>) {
        let full = &self.full;
        let around = self
            .local
            .then(|| self.center.as_deref().and_then(|id| full.find(id)))
            .flatten()
            .map(|center| full.around(center));
        let folder = self.folder.clone();
        let tags = self.tags_shown;
        let keep = |n: u32| {
            let n = n as usize;
            let tag = crate::map::is_tag(&full.ids[n]);
            (tags || !tag)
                && folder
                    .as_ref()
                    .is_none_or(|f| tag || full.folders[full.folder[n] as usize] == *f)
                && around.as_ref().is_none_or(|keep| keep[n])
        };
        let model = if self.local && around.is_none() {
            Arc::new(Model::default())
        } else if folder.is_none() && !self.local && tags {
            full.clone()
        } else {
            Arc::new(full.subset(keep))
        };
        let known: HashMap<&str, Point> = self
            .model
            .ids
            .iter()
            .zip(self.pos.iter())
            .map(|(id, p)| (&**id, *p))
            .collect();
        let sim = Sim::new(model.clone(), |id| known.get(id).copied());
        self.pos = Arc::new(sim.pos.clone());
        self.rev += 1;
        self.model = model;
        self.sim = Some(sim);
        self.generation += 1;
        self.running = false;
        self.pins.clear();
        self.heat = None;
        self.hover = None;
        self.drag = Drag::None;
        self.follow = true;
        self.search(cx);
        self.wake(cx);
    }

    /// Pone en marcha la colocación si tiene algo que hacer.
    fn wake(&mut self, cx: &mut Context<Self>) {
        if self.running {
            return;
        }
        let Some(mut sim) = self.sim.take() else {
            return;
        };
        self.apply(&mut sim);
        if sim.stable() {
            self.sim = Some(sim);
            return;
        }
        self.running = true;
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let mut sim = sim;
            loop {
                sim = cx
                    .background_executor()
                    .spawn(async move {
                        let start = Instant::now();
                        while !sim.stable() && start.elapsed() < Duration::from_millis(14) {
                            sim.step();
                        }
                        sim
                    })
                    .await;
                let next = this.update(cx, |view, cx| view.receive(generation, sim, cx));
                match next {
                    Ok(Some(more)) => sim = more,
                    _ => break,
                }
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
            }
        })
        .detach();
    }

    fn apply(&mut self, sim: &mut Sim) {
        for (node, at) in self.pins.drain(..) {
            sim.pin(node, at);
        }
        if let Some(on) = self.heat.take() {
            sim.heat(on);
        }
    }

    fn receive(&mut self, generation: u64, mut sim: Sim, cx: &mut Context<Self>) -> Option<Sim> {
        if generation != self.generation {
            return None;
        }
        self.apply(&mut sim);
        self.pos = Arc::new(sim.pos.clone());
        self.rev += 1;
        if self.follow {
            self.fit();
        }
        cx.notify();
        if sim.stable() {
            self.sim = Some(sim);
            self.running = false;
            None
        } else {
            Some(sim)
        }
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let query = self.query.read(cx).content.to_string();
        let found = self.model.search(&query);
        self.hits = vec![false; self.model.len()];
        for &n in &found {
            self.hits[n as usize] = true;
        }
        if query.trim().is_empty() && !self.follow {
            self.follow = true;
            self.fit();
        }
        if let Some(&first) = found.first() {
            self.follow = false;
            self.camera.center = self.pos[first as usize];
            self.camera.zoom = self.camera.zoom.max(1.2);
        }
        cx.notify();
    }

    /// Ajusta la cámara para que se vean todas las notas.
    fn fit(&mut self) {
        let size = self.bounds.get().size;
        let (w, h) = (f32::from(size.width), f32::from(size.height));
        let Some((lo, hi)) = Sim::bounds(&self.pos) else {
            return;
        };
        if w <= 0. || h <= 0. {
            return;
        }
        // Deja sitio arriba para la barra de herramientas.
        let zoom = ((w - 80.) / (hi[0] - lo[0] + 1.)).min((h - 140.) / (hi[1] - lo[1] + 1.));
        self.camera = Camera {
            center: [
                (lo[0] + hi[0]) / 2.,
                (lo[1] + hi[1]) / 2. - 24. / zoom.max(MIN_ZOOM),
            ],
            zoom: zoom.clamp(MIN_ZOOM, 2.4),
        };
    }

    fn to_world(&self, at: gpui::Point<Pixels>) -> Point {
        let b = self.bounds.get();
        let c = b.center();
        let cam = self.camera;
        [
            cam.center[0] + f32::from(at.x - c.x) / cam.zoom,
            cam.center[1] + f32::from(at.y - c.y) / cam.zoom,
        ]
    }

    /// La nota bajo el puntero, si hay una a tiro.
    fn hit(&self, at: gpui::Point<Pixels>) -> Option<u32> {
        let world = self.to_world(at);
        let zoom = self.camera.zoom;
        let mut best = None;
        let mut nearest = f32::MAX;
        for (n, p) in self.pos.iter().enumerate() {
            let d = ((p[0] - world[0]).powi(2) + (p[1] - world[1]).powi(2)).sqrt() * zoom;
            let reach = radius(self.model.degree[n], zoom) + 4.;
            if d <= reach.max(7.) && d < nearest {
                nearest = d;
                best = Some(n as u32);
            }
        }
        best
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.folders_open = false;
        window.prevent_default();
        self.drag = match self.hit(event.position) {
            Some(node) => Drag::Node {
                node,
                from: event.position,
                moved: false,
            },
            None => Drag::Pan(event.position),
        };
        cx.notify();
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        match &mut self.drag {
            Drag::Pan(last) => {
                let delta = event.position - *last;
                *last = event.position;
                self.follow = false;
                self.camera.center[0] -= f32::from(delta.x) / self.camera.zoom;
                self.camera.center[1] -= f32::from(delta.y) / self.camera.zoom;
                cx.notify();
            }
            Drag::Node { node, from, moved } => {
                let node = *node;
                let far = (event.position - *from)
                    .map(|v| f32::from(v).abs())
                    .max(&gpui::Point::default());
                if !*moved && far.x.max(far.y) < 3. {
                    return;
                }
                *moved = true;
                let at = self.to_world(event.position);
                Arc::make_mut(&mut self.pos)[node as usize] = at;
                self.rev += 1;
                self.pins.push((node, Some(at)));
                self.heat = Some(true);
                self.follow = false;
                self.wake(cx);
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
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Node { node, moved, .. } if moved => {
                self.pins.push((node, None));
                self.heat = Some(false);
                self.wake(cx);
            }
            Drag::Node { node, .. } => {
                if let Some(id) = self.model.ids.get(node as usize) {
                    cx.emit(MapEvent::Open(id.clone()));
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let dy = f32::from(event.delta.pixel_delta(px(20.)).y);
        if dy == 0. {
            return;
        }
        let before = self.to_world(event.position);
        let zoom = (self.camera.zoom * (dy * 0.0025).exp()).clamp(MIN_ZOOM, MAX_ZOOM);
        self.camera.zoom = zoom;
        // El punto bajo el puntero se queda bajo el puntero.
        let after = self.to_world(event.position);
        self.camera.center[0] += before[0] - after[0];
        self.camera.center[1] += before[1] - after[1];
        self.follow = false;
        cx.stop_propagation();
        cx.notify();
    }

    fn set_local(&mut self, on: bool, cx: &mut Context<Self>) {
        self.local = on;
        self.refilter(cx);
    }

    fn set_folder(&mut self, folder: Option<Arc<str>>, cx: &mut Context<Self>) {
        self.folder = folder;
        self.folders_open = false;
        self.refilter(cx);
    }

    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let folder_label: SharedString = match &self.folder {
            None => "Todas las carpetas".into(),
            Some(f) if f.is_empty() => "Raíz de la bóveda".into(),
            Some(f) => f.to_string().into(),
        };
        let local = self.local;
        let can_local = self.center.is_some();
        let pill = |id: &'static str, label: &'static str| {
            let hover = t.hover;
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(30.))
                .px(px(10.))
                .rounded(t.round(8.))
                .cursor_pointer()
                .child(motion::hover(hover, 7.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        };
        let mut folders = ui::menu(t)
            .id("map-folders")
            .w(px(240.))
            .max_h(px(300.))
            .overflow_y_scroll()
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.folders_open = false;
                cx.notify();
            }))
            .child(
                ui::menu_item("all", "folder", "Todas las carpetas", t)
                    .on_click(cx.listener(|v, _, _, cx| v.set_folder(None, cx))),
            )
            .child(ui::separator(t));
        for (n, folder) in self.full.folders.iter().enumerate() {
            if &**folder == "#" {
                continue;
            }
            let label: SharedString = if folder.is_empty() {
                "Raíz de la bóveda".into()
            } else {
                folder.to_string().into()
            };
            let pick = folder.clone();
            folders = folders
                .child(ui::menu_item(("folder", n), "folder", label, t).on_click(
                    cx.listener(move |v, _, _, cx| v.set_folder(Some(pick.clone()), cx)),
                ));
        }
        let shown = (self.model.len(), self.model.edges.len());
        div()
            .absolute()
            .top(px(12.))
            .left(px(12.))
            .right(px(12.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                ui::surface(t)
                    .rounded(t.round(8.))
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .p(px(3.))
                    .text_size(px(13.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .w(px(210.))
                            .h(px(30.))
                            .px(px(8.))
                            .child(ui::icon("search", 15., t.muted))
                            .child(div().flex_1().min_w_0().child(self.query.clone())),
                    )
                    .child(div().w(px(1.)).h(px(18.)).bg(t.line))
                    .child(
                        div()
                            .child(
                                pill("map-folder", "Filtrar por carpeta")
                                    .child(ui::icon("folder", 15., t.muted))
                                    .child(div().max_w(px(160.)).truncate().child(folder_label))
                                    .child(ui::icon("chevron-down", 13., t.muted))
                                    .on_click(cx.listener(|v, _, _, cx| {
                                        v.folders_open = !v.folders_open;
                                        cx.notify();
                                    })),
                            )
                            .when(self.folders_open, |d| {
                                d.child(deferred(
                                    anchored()
                                        .offset(point(px(0.), px(34.)))
                                        .snap_to_window_with_margin(px(6.))
                                        .child(motion::enter("map-folders", folders)),
                                ))
                            }),
                    )
                    .child({
                        let shown = self.tags_shown;
                        pill("map-tags", "Ver las etiquetas como nodos")
                            .aria_selected(shown)
                            .when(shown, |d| d.bg(t.accent_soft).text_color(t.accent_text))
                            .child(ui::icon(
                                "hash",
                                15.,
                                if shown { t.accent_text } else { t.muted },
                            ))
                            .child("Etiquetas")
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.tags_shown = !shown;
                                v.refilter(cx);
                            }))
                    })
                    .child(
                        pill("map-local", "Solo vecinos de la nota abierta")
                            .aria_selected(local)
                            .when(local, |d| d.bg(t.accent_soft).text_color(t.accent_text))
                            .when(!can_local, |d| d.opacity(0.45))
                            .child(ui::icon(
                                "graph",
                                15.,
                                if local { t.accent_text } else { t.muted },
                            ))
                            .child("Solo vecinos")
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if can_local || local {
                                    v.set_local(!local, cx);
                                }
                            })),
                    )
                    .child(
                        ui::icon_button("map-fit", "maximize", "Ver todo el mapa", None, t)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.follow = true;
                                v.fit();
                                cx.notify();
                            })),
                    ),
            )
            .child(div().flex_1())
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(t.faint)
                    .child(format!("{} notas · {} enlaces", shown.0, shown.1)),
            )
    }
}

/// Color de GPUI en RGBA de 8 bits, sin premultiplicar.
fn rgba8(color: Hsla) -> [u8; 4] {
    let c = Rgba::from(color);
    let to = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
    [to(c.r), to(c.g), to(c.b), to(c.a)]
}

impl NoteMap {
    /// La imagen que debería verse ahora.
    fn order(&self, cx: &App) -> Option<Order> {
        let size = self.bounds.get().size;
        let scale = budget::map_scale(budget::mode(cx), self.screen.get());
        let (w, h) = (f32::from(size.width), f32::from(size.height));
        if w < 1. || h < 1. || self.model.is_empty() {
            return None;
        }
        let t = theme::of(cx);
        let dark = theme::dark(cx);
        let mut series = [[0; 3]; 8];
        for (n, slot) in series.iter_mut().enumerate() {
            let (r, g, b) = scene::color(scene::Paint::Series(n), dark);
            *slot = [r, g, b];
        }
        Some(Order {
            rev: self.rev,
            view: View {
                center: self.camera.center,
                zoom: self.camera.zoom,
                width: (w * scale).round() as u32,
                height: (h * scale).round() as u32,
                scale,
            },
            ink: Ink {
                line: rgba8(t.line_strong),
                series,
            },
        })
    }

    /// Pide una imagen nueva si la que hay ya no vale. Una sola a la vez: mientras se dibuja,
    /// la anterior se mueve con la cámara.
    fn repaint(&mut self, cx: &mut Context<Self>) {
        let Some(order) = self.order(cx) else {
            return;
        };
        if self.painting.is_some() || self.picture.as_ref().is_some_and(|p| p.order == order) {
            return;
        }
        self.painting = Some(order);
        let (model, pos) = (self.model.clone(), self.pos.clone());
        let job = cx.background_executor().spawn(async move {
            let mut px = Vec::new();
            raster::draw(&model, &pos, order.view, &order.ink, &mut px);
            let frame = image::RgbaImage::from_raw(order.view.width, order.view.height, px)?;
            Some(Arc::new(RenderImage::new(vec![image::Frame::new(frame)])))
        });
        cx.spawn(async move |this, cx| {
            let image = job.await;
            this.update(cx, |view, cx| {
                view.painting = None;
                if let Some(image) = image {
                    let old = view.picture.replace(Picture { image, order });
                    // La imagen vieja sale de la memoria de la gráfica en cuanto deja de verse.
                    if let Some(old) = old {
                        cx.drop_image(old.image, None);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// Lo que hace falta para pintar un cuadro, copiado para que el lienzo no tome prestada la vista.
struct Frame {
    model: Arc<Model>,
    pos: Arc<Vec<Point>>,
    camera: Camera,
    hover: Option<u32>,
    hits: Vec<bool>,
    searching: bool,
    center: Option<u32>,
    picture: Option<(Arc<RenderImage>, View)>,
    labels: usize,
}

fn paint(frame: &Frame, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let t = theme::of(cx);
    let dark = theme::dark(cx);
    let Frame {
        model,
        pos,
        camera,
        hover,
        hits,
        searching,
        center,
        picture,
        labels: max_labels,
    } = frame;
    let c = bounds.center();
    let zoom = camera.zoom;
    let screen = |p: Point| -> gpui::Point<Pixels> {
        point(
            c.x + px((p[0] - camera.center[0]) * zoom),
            c.y + px((p[1] - camera.center[1]) * zoom),
        )
    };
    // La imagen se dibujó con otra cámara quizá: se coloca donde caen sus esquinas ahora.
    if let Some((image, view)) = picture {
        let (iw, ih) = (
            view.width as f32 / view.scale,
            view.height as f32 / view.scale,
        );
        let corner = [
            view.center[0] - iw / 2. / view.zoom,
            view.center[1] - ih / 2. / view.zoom,
        ];
        let ratio = zoom / view.zoom;
        let place = Bounds::new(screen(corner), size(px(iw * ratio), px(ih * ratio)));
        window
            .paint_image(bounds, place, Corners::default(), image.clone(), 0, false)
            .ok();
    }
    let margin = px(40.);
    let inside = |s: gpui::Point<Pixels>| {
        s.x > bounds.left() - margin
            && s.x < bounds.right() + margin
            && s.y > bounds.top() - margin
            && s.y < bounds.bottom() + margin
    };
    let near: Vec<u32> = match hover {
        Some(h) => std::iter::once(*h)
            .chain(model.neighbors(*h).iter().copied())
            .collect(),
        None => vec![],
    };
    let quiet = hover.is_some() || *searching;
    let dot = |window: &mut Window, n: usize, ring: bool| {
        let s = screen(pos[n]);
        let r = radius(model.degree[n], zoom);
        if ring {
            let ring = r + 3.;
            let halo = Bounds::new(
                point(s.x - px(ring), s.y - px(ring)),
                size(px(2. * ring), px(2. * ring)),
            );
            window.paint_quad(fill(halo, t.accent.opacity(0.35)).corner_radii(px(ring)));
        }
        let (red, green, blue) =
            scene::color(scene::Paint::Series(model.tint[n] as usize % 8), dark);
        let ink: Hsla = rgb(u32::from(red) << 16 | u32::from(green) << 8 | u32::from(blue)).into();
        let spot = Bounds::new(
            point(s.x - px(r), s.y - px(r)),
            size(px(2. * r), px(2. * r)),
        );
        window.paint_quad(fill(spot, ink).corner_radii(px(r)));
    };
    // Al señalar o buscar, un velo apaga el resto y encima se repinta lo que importa: pocas
    // piezas, así que no cuesta memoria.
    if quiet {
        window.paint_quad(fill(bounds, t.canvas.opacity(0.82)));
    }
    if let Some(h) = hover {
        let mut lines = PathBuilder::stroke(px(1.5));
        let from = screen(pos[*h as usize]);
        for &n in &near[1..] {
            lines.move_to(from);
            lines.line_to(screen(pos[n as usize]));
        }
        if near.len() > 1
            && let Ok(path) = lines.build()
        {
            window.paint_path(path, t.accent);
        }
        for &n in &near {
            dot(window, n as usize, n == *h);
        }
    } else if *searching {
        for (n, hit) in hits.iter().enumerate() {
            if *hit && inside(screen(pos[n])) {
                dot(window, n, false);
            }
        }
    }
    if let Some(n) = *center
        && hover.is_none()
        && (n as usize) < pos.len()
    {
        dot(window, n as usize, true);
    }
    // Rótulos: de cerca, los que se ven; de lejos, solo la nota señalada, sus vecinas y lo
    // que se busca.
    let mut shown = 0;
    let mut label = |window: &mut Window, cx: &mut App, n: usize, bright: bool| {
        let s = screen(pos[n]);
        if shown == *max_labels || !inside(s) {
            return;
        }
        shown += 1;
        let id = &model.ids[n];
        let text = if crate::map::is_tag(id) {
            SharedString::from(id.to_string())
        } else {
            SharedString::from(links::name(id).to_owned())
        };
        let run = TextRun {
            len: text.len(),
            font: window.text_style().font(),
            color: if bright { t.text } else { t.muted },
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(text, px(11.5), &[run], None);
        let r = radius(model.degree[n], zoom);
        let _ = line.paint(
            point(s.x - line.width / 2., s.y + px(r + 3.)),
            px(15.),
            TextAlign::Left,
            None,
            window,
            cx,
        );
    };
    if hover.is_some() {
        for &n in &near {
            label(window, cx, n as usize, true);
        }
    } else if *searching {
        for (n, hit) in hits.iter().enumerate() {
            if *hit {
                label(window, cx, n, true);
            }
        }
    } else {
        if let Some(n) = *center
            && (n as usize) < pos.len()
        {
            label(window, cx, n as usize, true);
        }
        if zoom >= 0.85 {
            for n in 0..pos.len() {
                label(window, cx, n, false);
            }
        }
    }
}

impl Render for NoteMap {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.screen.set(window.scale_factor());
        self.repaint(cx);
        let t = theme::of(cx);
        let searching = !self.query.read(cx).content.trim().is_empty();
        let frame = Frame {
            model: self.model.clone(),
            pos: self.pos.clone(),
            camera: self.camera,
            hover: self.hover,
            hits: self.hits.clone(),
            searching,
            center: self.center.as_deref().and_then(|id| self.model.find(id)),
            picture: self
                .picture
                .as_ref()
                .filter(|p| p.order.rev <= self.rev)
                .map(|p| (p.image.clone(), p.order.view)),
            labels: budget::map_labels(budget::mode(cx)),
        };
        let shared = self.bounds.clone();
        let message = if !self.known || self.building && self.full.is_empty() {
            Some("Leyendo los enlaces…")
        } else if self.local && self.center.is_none() {
            Some("Abre una nota para ver sus vecinas.")
        } else if self.model.is_empty() {
            Some("No hay notas que mostrar.")
        } else {
            None
        };
        let hand = self.hover.is_some() || matches!(self.drag, Drag::Node { .. });
        div()
            .id("note-map")
            .relative()
            .size_full()
            .overflow_hidden()
            .when(hand, |d| d.cursor_pointer())
            .when(matches!(self.drag, Drag::Pan(_)), |d| d.cursor_grabbing())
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
                        frame
                    },
                    move |bounds, frame, window, cx| paint(&frame, bounds, window, cx),
                )
                .size_full(),
            )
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

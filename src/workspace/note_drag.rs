use super::*;
use crate::theme::Theme;

pub(super) struct DragNote {
    source: PathBuf,
    /// Todas las notas que viajan: la elegida entre varias, o solo `source`.
    pub(super) all: Vec<PathBuf>,
    pub(super) epoch: u64,
}

pub(super) struct Preview {
    source: PathBuf,
    all: Vec<PathBuf>,
    icon: Option<SharedString>,
    target: Option<PathBuf>,
    /// La fila que puso `target`: varias pueden llevar a la misma carpeta.
    row: Option<PathBuf>,
    root: PathBuf,
    folder: bool,
    offset: Point<Pixels>,
    since: Instant,
    swing: Swing,
}

/// GPUI ve un arrastre en cuanto el puntero se mueve dos píxeles. Soltar enseguida sobre la
/// misma nota es un clic con mal pulso, no un movimiento.
const SLIP: Duration = Duration::from_millis(450);

/// Lo que reciben las demás apps cuando una nota sale arrastrada de la ventana: sus archivos.
/// Un asistente de IA, una terminal o el Finder los reciben como si vinieran del Finder (una
/// terminal pega la ruta). Solo macOS y Wayland lo permiten; en los demás la nota no sale.
pub(super) fn outbound(paths: &[PathBuf]) -> Option<ExternalDragPayload> {
    let files: Vec<(PathBuf, bool)> = paths
        .iter()
        .filter(|path| path.is_file())
        .map(|path| (path.clone(), false))
        .collect();
    (!files.is_empty()).then(|| ExternalDragPayload::Files(FileDragPaths::new(files)))
}

/// Una nota arrastrada desde la lista de la vista avanzada: dentro de la ventana va a una
/// carpeta de la barra lateral o a un panel, que la abre; fuera, se suelta en otra app.
pub(super) struct ListDrag(pub(super) PathBuf);

/// Lo que lleva un arrastre de hojas: sus archivos. Solo hace falta en Windows, donde se sacan
/// de la ventana a mano; en los demás sistemas lo hace GPUI.
#[cfg(windows)]
pub(super) trait Carries {
    fn paths(&self) -> Vec<PathBuf>;
}

#[cfg(windows)]
impl Carries for DragNote {
    fn paths(&self) -> Vec<PathBuf> {
        self.all.clone()
    }
}

#[cfg(windows)]
impl Carries for ListDrag {
    fn paths(&self) -> Vec<PathBuf> {
        vec![self.0.clone()]
    }
}

impl Workspace {
    /// En Windows, GPUI no saca archivos de la ventana: cuando un arrastre de hojas cruza el
    /// borde, se cancela el suyo y sigue uno del sistema con los mismos archivos.
    #[cfg(windows)]
    pub(super) fn drag_out<T: Carries + 'static>(&self, frame: Div, cx: &Context<Self>) -> Div {
        frame.on_drag_move(cx.listener(|v, event: &DragMoveEvent<T>, window, cx| {
            let inside = Bounds::new(Point::default(), window.viewport_size());
            if inside.contains(&event.event.position) {
                return;
            }
            let paths: Vec<PathBuf> = event
                .drag(cx)
                .paths()
                .into_iter()
                .filter(|path| path.is_file())
                .collect();
            let hwnd = raw_window_handle::HasWindowHandle::window_handle(window)
                .ok()
                .and_then(|handle| match handle.as_raw() {
                    raw_window_handle::RawWindowHandle::Win32(raw) => Some(raw.hwnd.get()),
                    _ => None,
                });
            let Some(hwnd) = hwnd.filter(|_| !paths.is_empty()) else {
                return;
            };
            cx.stop_active_drag(window);
            v.explorer.drag = None;
            cx.notify();
            // El arrastre del sistema mueve los mensajes de la ventana mientras dura: se lanza
            // desde una tarea, sin la app prestada.
            cx.spawn(async move |_, _| {
                super::drag_out::run(hwnd, &paths);
            })
            .detach();
        }))
    }
}

/// La etiqueta que sigue al puntero mientras se arrastra una hoja de la lista.
pub(super) struct Leaving {
    name: String,
    offset: Point<Pixels>,
    icon: &'static str,
    swing: Swing,
}

impl Leaving {
    pub(super) fn new(name: String, offset: Point<Pixels>, icon: &'static str) -> Self {
        Self {
            name,
            offset,
            icon,
            swing: Swing::default(),
        }
    }
}

impl Render for Leaving {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let angle = self.swing.step(window, cx.reduce_motion());
        hanging(
            t,
            self.offset,
            angle,
            badge(t, self.icon, angle),
            self.name.clone(),
            "Suéltala en una carpeta, un panel u otra app".into(),
        )
    }
}

/// Un péndulo: la tarjeta cuelga de un hilo bajo el puntero y se balancea cuando este acelera,
/// hasta quedarse quieta. Se calcula en cada cuadro solo mientras se mueve.
struct Swing {
    /// Ángulo del hilo con la vertical, en radianes; positivo, hacia la derecha.
    angle: f32,
    speed: f32,
    /// Velocidad del puntero, suavizada, en píxeles por segundo.
    pointer: f32,
    last_x: Option<f32>,
    last: Instant,
}

impl Default for Swing {
    fn default() -> Self {
        Self {
            angle: 0.,
            speed: 0.,
            pointer: 0.,
            last_x: None,
            last: Instant::now(),
        }
    }
}

/// Largo del hilo.
const CORD: f32 = 46.;
/// Gravedad, en píxeles por segundo al cuadrado: con el hilo, da una oscilación de casi un
/// segundo.
const GRAVITY: f32 = 2200.;
const DAMPING: f32 = 4.2;
/// Cuánto empuja la aceleración del puntero.
const PUSH: f32 = 0.55;
const MAX_ANGLE: f32 = 1.05;

impl Swing {
    /// Avanza la simulación hasta ahora y devuelve el ángulo. Pide otro cuadro mientras haya
    /// movimiento; con «Reducir movimiento», la tarjeta cuelga recta.
    fn step(&mut self, window: &mut Window, reduced: bool) -> f32 {
        if reduced {
            return 0.;
        }
        let now = Instant::now();
        let dt = now
            .saturating_duration_since(self.last)
            .as_secs_f32()
            .clamp(1. / 240., 1. / 30.);
        self.last = now;
        let x = f32::from(window.mouse_position().x);
        let before = self.pointer;
        if let Some(last) = self.last_x {
            let raw = (x - last) / dt;
            self.pointer = self.pointer * 0.55 + raw * 0.45;
        }
        self.last_x = Some(x);
        let accel = ((self.pointer - before) / dt).clamp(-40_000., 40_000.);
        let (angle, speed) = advance(self.angle, self.speed, accel, dt);
        self.angle = angle;
        self.speed = speed;
        let moving = self.angle.abs() > 0.002 || self.speed.abs() > 0.01 || self.pointer.abs() > 1.;
        if moving {
            window.request_animation_frame();
        }
        self.angle
    }
}

/// Un paso del péndulo cuyo punto de cuelgue acelera en horizontal con `accel`.
fn advance(angle: f32, speed: f32, accel: f32, dt: f32) -> (f32, f32) {
    let force =
        -(GRAVITY / CORD) * angle.sin() - DAMPING * speed - PUSH * (accel / CORD) * angle.cos();
    let speed = speed + force * dt;
    let angle = (angle + speed * dt).clamp(-MAX_ANGLE, MAX_ANGLE);
    (angle, speed)
}

/// El icono de la tarjeta, en su cuadrito, inclinado un poco con el balanceo.
fn badge(t: &Theme, icon: &'static str, angle: f32) -> AnyElement {
    div()
        .flex_none()
        .size(px(34.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(t.round(9.))
        .bg(t.accent_soft)
        .child(
            ui::icon(icon, 18., t.accent_text)
                .with_transformation(Transformation::rotate(radians(-angle * 0.5))),
        )
        .into_any_element()
}

/// La tarjeta colgada del puntero: un hilo desde la punta hasta el icono, y el nombre entero
/// (hasta dos líneas) al lado.
fn hanging(
    t: &Theme,
    offset: Point<Pixels>,
    angle: f32,
    badge: AnyElement,
    title: String,
    detail: SharedString,
) -> Div {
    let (dx, dy) = (CORD * angle.sin(), CORD * angle.cos());
    // El hilo sale de la punta del puntero y llega al centro de arriba del icono, que está a
    // 10 + 17 píxeles del borde de la tarjeta.
    let anchor = 27.;
    let cord_color = t.line_strong;
    let pin = t.accent;
    let cord = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let start = bounds.origin + point(px(CORD), px(0.));
            let end = bounds.origin + point(px(CORD + dx), px(dy));
            let mut line = PathBuilder::stroke(px(1.5));
            line.move_to(start);
            line.line_to(end);
            if let Ok(path) = line.build() {
                window.paint_path(path, cord_color);
            }
            window.paint_quad(
                fill(Bounds::centered_at(start, size(px(6.), px(6.))), pin).corner_radii(px(3.)),
            );
        },
    )
    .absolute()
    .left(px(-CORD))
    .top_0()
    .w(px(2. * CORD))
    .h(px(CORD + 2.));
    div()
        .relative()
        .left(offset.x)
        .top(offset.y)
        .child(cord)
        .child(
            ui::surface(t)
                .absolute()
                .left(px(dx - anchor))
                .top(px(dy))
                .w(px(300.))
                .rounded(t.round(12.))
                .p(px(10.))
                .flex()
                .items_center()
                .gap(px(10.))
                .text_color(t.text)
                .child(badge)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(13.5))
                                .line_height(px(18.))
                                .max_h(px(36.))
                                .overflow_hidden()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(12.))
                                .text_color(t.muted)
                                .child(detail),
                        ),
                ),
        )
}

pub(super) fn name(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let angle = self.swing.step(window, cx.reduce_motion());
        let title = if self.all.len() > 1 {
            selection::count(self.all.len())
        } else {
            name(&self.source)
        };
        let detail: SharedString = match self.target.as_ref() {
            Some(path) if path == &self.root => "Mover a la raíz de la rama".into(),
            Some(path) => format!("Mover a «{}»", label(path)).into(),
            None if self.all.len() > 1 => "Suéltalas en una carpeta".into(),
            None => "Suéltala en una carpeta".into(),
        };
        let badge = match self.icon.as_ref() {
            Some(_) => div()
                .flex_none()
                .size(px(34.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(t.round(9.))
                .bg(t.hover)
                .child(header::badge(self.icon.as_ref(), 18., t.muted))
                .into_any_element(),
            None => badge(t, if self.folder { "folder" } else { "note" }, angle),
        };
        hanging(t, self.offset, angle, badge, title, detail)
    }
}

/// Si soltar `path` en `dir` lo cambia de sitio: ni ya está ahí, ni es una carpeta que acabaría
/// dentro de sí misma.
pub(super) fn moves(path: &Path, dir: &Path) -> bool {
    path.parent() != Some(dir) && !dir.starts_with(path)
}

impl Workspace {
    fn is_folder(&self, path: &Path) -> bool {
        path != self.vault.path && path.is_dir()
    }

    /// Hace de `row` un sitio donde soltar: lo que llegue va a `dir`. `key` es la ruta de la
    /// fila, que no siempre es `dir`: soltar sobre una hoja lleva a la carpeta de esa hoja.
    pub(super) fn destination(
        &self,
        row: Stateful<Div>,
        key: &Path,
        dir: &Path,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let target = dir.to_owned();
        let folder = target.clone();
        let own = key.to_owned();
        let key = own.clone();
        row.on_drag_move(
            cx.listener(move |v, event: &DragMoveEvent<DragNote>, _, cx| {
                let Some(preview) = v.explorer.drag.as_ref().and_then(WeakEntity::upgrade) else {
                    return;
                };
                let inside = event.bounds.contains(&event.event.position);
                let state = preview.read(cx);
                if state.all.iter().all(|p| !moves(p, &target))
                    || inside == (state.row.as_ref() == Some(&key))
                {
                    return;
                }
                preview.update(cx, |p, cx| {
                    p.target = inside.then(|| target.clone());
                    p.row = inside.then(|| key.clone());
                    cx.notify();
                });
                cx.notify();
            }),
        )
        .on_drop(cx.listener(move |v, drag: &DragNote, w, cx| {
            let preview = v.explorer.drag.take().and_then(|p| p.upgrade());
            let slip = preview.is_some_and(|p| p.read(cx).since.elapsed() < SLIP);
            cx.notify();
            if slip && drag.source == own {
                match v.is_folder(&own) {
                    true => v.toggle(own.clone(), cx),
                    false => v.navigate(Navigation::Open(own.clone()), w, cx),
                }
                return;
            }
            if drag.epoch != v.explorer.epoch
                || !folder.starts_with(&v.vault.path)
                || v.explorer.busy
            {
                return;
            }
            // Las que ya están en esa carpeta se quedan; el resto va una detrás de otra.
            let mut moves = drag
                .all
                .iter()
                .filter(|p| moves(p, &folder))
                .filter_map(|p| Some((p.clone(), folder.join(p.file_name()?))))
                .collect::<Vec<_>>()
                .into_iter();
            let Some((first, dest)) = moves.next() else {
                return;
            };
            v.explorer.error = None;
            v.explorer.queue = moves.collect();
            v.navigate(Navigation::Change(first, Some(dest), false), w, cx);
        }))
    }

    pub(super) fn drag_preview<'a>(&self, cx: &'a App) -> Option<&'a Preview> {
        if !cx.has_active_drag() {
            return None;
        }
        Some(self.explorer.drag.as_ref()?.upgrade()?.read(cx))
    }

    pub(super) fn tree_header(&self, cx: &Context<Self>) -> Div {
        let Some(drag) = self.drag_preview(cx) else {
            return self.notes_bar(cx).unwrap_or_else(|| self.toolbar(cx));
        };
        if drag
            .all
            .iter()
            .all(|p| p.parent() == Some(self.vault.path.as_path()))
        {
            return self.toolbar(cx);
        }
        let t = theme::of(cx);
        let over = drag.target.as_ref() == Some(&self.vault.path);
        // Occupy the toolbar slot so that the folders do not shift under the pointer.
        let root = div()
            .id("drop-at-root")
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .rounded(t.round(6.))
            .border_1()
            .border_dashed()
            .border_color(if over { t.accent } else { t.line_strong })
            .text_color(if over { t.accent_text } else { t.muted })
            .when(over, |d| d.bg(t.accent_soft))
            .child("Soltar en la raíz de la rama");
        div()
            .h(px(44.))
            .flex_none()
            .flex()
            .px(px(8.))
            .pt(px(8.))
            .pb(px(4.))
            .child(self.destination(root, &self.vault.path, &self.vault.path, cx))
    }

    /// Alto de una lista ya desplegada, para abrirla y cerrarla sin saltos.
    fn span(&self, entries: &[Entry]) -> f32 {
        if entries.is_empty() {
            return 34.;
        }
        entries
            .iter()
            .map(|entry| match self.branches.get(&entry.path) {
                Some(Branch::Open(children)) => {
                    31. + self.span(children) * self.motion.fold(&entry.path)
                }
                Some(Branch::Failed(_)) => 110.,
                _ => 31.,
            })
            .sum()
    }

    pub(super) fn tree(&self, entries: &[Entry], cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let (hover, press) = (t.hover, t.active);
        let root = std::ptr::eq(entries, self.entries.as_slice());
        let mut tree = div().flex_none().flex().flex_col().gap(px(1.));
        let active = self.panes.items[&self.panes.active].tab().shown();
        let selected = self
            .explorer
            .context
            .as_ref()
            .map(|m| m.path.as_path())
            .or(active);
        let drag = self.drag_preview(cx);
        for (i, entry) in entries.iter().enumerate() {
            let path = &entry.path;
            let branch = self.branches.get(path);
            let folder = entry.folder;
            let source = drag.is_some_and(|d| d.all.contains(path));
            let target = drag.is_some_and(|d| d.target.as_ref() == Some(path));
            let title = if folder {
                label(path)
            } else {
                self.shown_name(path)
            };
            let open = matches!(branch, Some(Branch::Open(_))) && !self.closing(path);
            let unfolded = if matches!(branch, Some(Branch::Open(_))) {
                self.motion.fold(path)
            } else {
                0.
            };
            let many = &self.explorer.selection.notes;
            let chosen = drag.is_none()
                && if many.is_empty() {
                    selected == Some(path)
                } else {
                    many.contains(path)
                };
            let mut row = div()
                .id(("entry", i))
                .role(Role::Button)
                .aria_label(title.clone())
                .aria_selected(chosen)
                .when(folder, |d| d.aria_expanded(open))
                .min_h(px(30.))
                .rounded(t.round(6.))
                .px(px(8.))
                .cursor_pointer()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_color(if folder { t.text } else { t.muted })
                .child(motion::glow("chosen", t.accent_soft, 6., chosen))
                .when(drag.is_none() && !chosen, |d| {
                    // Responde al pulsar, sin esperar a que se suelte el botón.
                    d.child(motion::hover(hover, 6.))
                        .active(move |s| s.bg(press))
                })
                .when(chosen, |d| {
                    d.text_color(t.text).font_weight(FontWeight::MEDIUM)
                })
                // La fila elegida con el teclado lleva un borde, como un botón enfocado.
                .border_1()
                .border_color(transparent_black())
                .when(
                    self.keys.lit == super::keyboard::Region::Tree
                        && self.keys.cursor.as_ref() == Some(path),
                    |d| d.border_color(t.text),
                )
                .when(source, |d| d.opacity(0.45))
                .relative()
                .children(self.flash(path, Some(&self.keys.scroll), cx))
                .when(target, |d| d.text_color(t.accent_text))
                .child(match branch {
                    Some(Branch::Loading) => {
                        motion::pulse("loading", ui::icon("folder", 16., t.accent_text))
                            .into_any_element()
                    }
                    Some(Branch::Failed(_)) => ui::icon("alert", 16., t.danger).into_any_element(),
                    Some(_) if open => ui::icon("folder-open", 16., t.muted).into_any_element(),
                    _ if folder => ui::icon("folder", 16., t.muted).into_any_element(),
                    _ if crate::sql::is_sql(&entry.path) => {
                        let icon = crate::sql::vault::Dialect::of(&entry.path)
                            .map_or("code", crate::sql::vault::Dialect::icon);
                        ui::icon(icon, 16., if chosen { t.accent_text } else { t.faint })
                            .into_any_element()
                    }
                    _ if crate::bases::is_base(&entry.path) => {
                        ui::icon("table", 16., if chosen { t.accent_text } else { t.faint })
                            .into_any_element()
                    }
                    _ if is_canvas(path) => {
                        ui::icon("pencil", 16., t.accent_text).into_any_element()
                    }
                    _ => header::badge(
                        entry.icon.as_ref(),
                        16.,
                        if chosen { t.accent_text } else { t.faint },
                    ),
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(title))
                        .when_some(self.explorer.privacy.badge(path), |d, label| {
                            d.child(div().text_xs().text_color(t.muted).child(label))
                        })
                        .when_some(branch, |d, b| match b {
                            Branch::Failed(reason) => d.child(
                                div()
                                    .pb(px(4.))
                                    .text_xs()
                                    .text_color(t.danger)
                                    .child(format!("{reason} Pulsa para reintentar.")),
                            ),
                            _ => d,
                        }),
                )
                .when(folder, |d| {
                    d.child(ui::icon("chevron-right", 14., t.faint).with_transformation(
                        Transformation::rotate(radians(unfolded * std::f32::consts::FRAC_PI_2)),
                    ))
                });
            let menu_path = path.clone();
            row = row.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                    v.show_context(menu_path.clone(), folder, e.position, w, cx);
                    cx.stop_propagation();
                }),
            );
            let into = if folder {
                path.as_path()
            } else {
                path.parent().unwrap_or(&self.vault.path)
            };
            row = self.destination(row, path, into, cx);
            {
                let owner = cx.weak_entity();
                let icon = entry.icon.clone();
                // Si la nota forma parte de una selección, el arrastre lleva toda la selección.
                let all = match &self.explorer.selection.notes {
                    many if many.len() > 1 && many.contains(path) => many.clone(),
                    _ => vec![path.clone()],
                };
                row = row
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_mouse_down(MouseButton::Middle, {
                        let note = path.clone();
                        cx.listener(move |v, _, w, cx| {
                            w.prevent_default();
                            cx.stop_propagation();
                            if !folder {
                                v.open_behind(note.clone(), w, cx);
                            }
                        })
                    })
                    .on_drag(
                        DragNote {
                            source: path.clone(),
                            all: all.clone(),
                            epoch: self.explorer.epoch,
                        },
                        move |drag, offset, _, cx| {
                            let root = owner.upgrade().unwrap().read(cx).vault.path.clone();
                            let preview = cx.new(|_| Preview {
                                source: drag.source.clone(),
                                all: drag.all.clone(),
                                icon: icon.clone(),
                                target: None,
                                row: None,
                                root,
                                folder,
                                offset,
                                since: Instant::now(),
                                swing: Swing::default(),
                            });
                            owner
                                .update(cx, |v, cx| {
                                    v.explorer.drag = Some(preview.downgrade());
                                    v.explorer.error = None;
                                    cx.notify();
                                })
                                .ok();
                            preview
                        },
                    )
                    .external_drag_payload(|drag: &DragNote, _, _| outbound(&drag.all));
            }
            let path = path.clone();
            let mut group = div()
                .id(("branch", i))
                .rounded(t.round(6.))
                .when(target, |d| d.bg(t.accent_soft))
                .child(row.on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                    // La fila pulsada marca la carpeta en la que nacen las hojas nuevas.
                    v.keys.cursor = Some(path.clone());
                    if folder {
                        v.toggle(path.clone(), cx)
                    } else if is_canvas(&path) || !v.pick_note(&path, e.modifiers(), cx) {
                        v.clear_selection(cx);
                        v.navigate(Navigation::Open(path.clone()), w, cx)
                    }
                })));
            if let Some(Branch::Open(children)) = branch {
                let moving = unfolded < 1.;
                let children_view = div()
                    .ml(px(15.5))
                    .border_l_1()
                    .border_color(t.line)
                    .pl(px(7.))
                    .when(children.is_empty(), |d| {
                        d.child(
                            div()
                                .px(px(8.))
                                .py(px(6.))
                                .text_size(px(12.5))
                                .text_color(t.faint)
                                .child("Carpeta vacía"),
                        )
                    })
                    .child(self.tree(children, cx));
                group = group.child(
                    div()
                        .when(moving, |d| {
                            d.max_h(px(self.span(children) * unfolded))
                                .overflow_hidden()
                                .opacity(unfolded)
                        })
                        .child(children_view),
                );
            }
            let arrival = if root { self.motion.arrival(i) } else { 1. };
            if arrival < 1. {
                group = group
                    .relative()
                    .left(px(-10. * (1. - arrival)))
                    .opacity(arrival);
            }
            tree = tree.child(group);
        }
        tree
    }
}

#[cfg(test)]
mod outbound_tests {
    use super::{ExternalDragPayload, outbound};
    use std::{fs, io};

    #[test]
    fn only_notes_that_exist_leave_the_window() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let note = dir.path().join("Plan.md");
        fs::write(&note, "# Plan\n")?;
        let gone = dir.path().join("Borrada.md");
        let Some(ExternalDragPayload::Files(files)) =
            outbound(&[note.clone(), gone.clone(), dir.path().to_path_buf()])
        else {
            panic!("la nota que existe debe salir");
        };
        assert_eq!(files.entries(), &[(note, false)]);
        assert_eq!(outbound(&[gone]), None);
        Ok(())
    }
}

#[cfg(test)]
mod swing_tests {
    use super::{MAX_ANGLE, advance};

    #[test]
    fn the_card_swings_against_the_push_and_comes_to_rest() {
        let dt = 1. / 120.;
        // El puntero arranca hacia la derecha: la tarjeta se queda atrás, a la izquierda.
        let (mut angle, mut speed) = (0., 0.);
        for _ in 0..6 {
            (angle, speed) = advance(angle, speed, 20_000., dt);
        }
        assert!(angle < 0., "{angle}");
        // Suelta, oscila y acaba quieta, sin pasar nunca del tope.
        let mut crossed = false;
        for _ in 0..600 {
            let before = angle;
            (angle, speed) = advance(angle, speed, 0., dt);
            crossed |= before < 0. && angle >= 0.;
            assert!(angle.abs() <= MAX_ANGLE);
        }
        assert!(crossed, "pasa al otro lado al menos una vez");
        assert!(angle.abs() < 0.01 && speed.abs() < 0.05, "{angle} {speed}");
        // Un empujón enorme no lo dispara.
        let (angle, _) = advance(0., 0., 1e9, dt);
        assert!(angle.abs() <= MAX_ANGLE);
    }
}

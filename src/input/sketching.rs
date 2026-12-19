//! Dibujar a mano alzada dentro de la nota. El formato está en `crate::sketch`; aquí, el
//! lienzo: lápiz, goma, color y grosor. Cada trazo se guarda en el bloque al soltar el ratón,
//! como un paso que se puede deshacer.
use super::{
    TextInput,
    markdown::{Block, COLUMN},
    typing,
    visual::{self, Edit, Kind},
};
use crate::{
    drawing,
    sketch::{self, Sketch, Stroke},
    theme::{self, Theme},
    ui,
};
use gpui::{prelude::*, *};
use std::{cell::Cell, rc::Rc};

/// Dibujo que se está editando.
pub(super) struct Sketching {
    /// Dónde empieza su bloque: así se encuentra aunque cambie el texto de dentro.
    pub at: usize,
    pub drawing: Sketch,
    pub current: Option<Stroke>,
    pub color: usize,
    pub width: f32,
    pub eraser: bool,
    /// Se borró algo durante este gesto de goma.
    erased: bool,
    pub focus: FocusHandle,
    /// Dónde se pintó el lienzo en el último cuadro.
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

/// Alto en pantalla de un dibujo en la columna más ancha; en una más estrecha, se reduce.
fn height(drawing: &Sketch) -> f32 {
    drawing.height as f32 * (COLUMN / drawing.width as f32).min(1.)
}

/// Escala y margen con que se pinta `drawing` dentro de `bounds`.
fn fit(drawing: &Sketch, w: f32, h: f32) -> (f32, f32) {
    let factor = (w / drawing.width as f32)
        .min(h / drawing.height as f32)
        .min(1.);
    (factor, (w - drawing.width as f32 * factor) / 2.)
}

fn placed(drawing: &Sketch, current: Option<&Stroke>, w: f32, h: f32) -> crate::scene::Scene {
    let mut scene = sketch::scene(drawing);
    scene.shapes.extend(current.and_then(sketch::stroke_shape));
    let (factor, left) = fit(drawing, w, h);
    let mut scene = scene.scaled(factor);
    scene.shift(left, 0.);
    scene
}

impl TextInput {
    /// El bloque de dibujo que empieza en `at`, si sigue ahí.
    fn sketch_block(&self, at: usize) -> Option<Block> {
        let list = self.list();
        list.iter()
            .find(|b| b.range.start == at && self.is_sketch(b))
            .cloned()
    }

    pub(super) fn is_sketch(&self, block: &Block) -> bool {
        block.code && self.language(block).as_deref() == Some(sketch::LANGUAGE)
    }

    /// Abre el lienzo del dibujo cuyo bloque empieza en `at`.
    pub(super) fn open_sketch(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(block) = self.sketch_block(at) else {
            return;
        };
        let Some(inside) = block.inside.clone() else {
            return;
        };
        let Ok(drawing) = sketch::parse(&self.content[inside]) else {
            return;
        };
        self.close_menus(cx);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.body.as_mut().unwrap().sketch = Some(Sketching {
            at,
            drawing,
            current: None,
            color: 0,
            width: sketch::WIDTHS[1],
            eraser: false,
            erased: false,
            focus,
            bounds: Rc::default(),
        });
        cx.notify();
    }

    pub(super) fn close_sketch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.body.as_mut().and_then(|b| b.sketch.take()) else {
            return;
        };
        window.focus(&self.focus_handle, cx);
        // El cursor sale del bloque: dentro se vería el texto del dibujo en vez del dibujo.
        let list = self.list();
        if let Some(i) = list.iter().position(|b| b.range.start == state.at) {
            let place = typing::next(&list, i)
                .map(|n| typing::edges(&self.content, &list, n).start)
                .or_else(|| {
                    typing::previous(&list, i).map(|p| typing::edges(&self.content, &list, p).end)
                });
            match place {
                Some(at) => self.move_to(at, window, cx),
                None => self.commit(typing::append(&self.content), window, cx),
            }
        }
        cx.notify();
    }

    /// Escribe el dibujo en su bloque.
    fn save_sketch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.body.as_ref().and_then(|b| b.sketch.as_ref()) else {
            return;
        };
        let (at, text) = (state.at, sketch::write(&state.drawing));
        let Some(inside) = self.sketch_block(at).and_then(|b| b.inside) else {
            return;
        };
        let next = format!(
            "{}{text}{}",
            &self.content[..inside.start],
            &self.content[inside.end..]
        );
        self.swap(next, window, cx);
    }

    /// Punto del dibujo bajo el puntero, o `None` si no se ha pintado aún.
    fn sketch_point(&self, position: Point<Pixels>) -> Option<(f32, f32)> {
        let state = self.body.as_ref()?.sketch.as_ref()?;
        let bounds = state.bounds.get();
        if bounds.size.width <= px(0.) {
            return None;
        }
        let (w, h): (f32, f32) = (bounds.size.width.into(), bounds.size.height.into());
        let (factor, left) = fit(&state.drawing, w, h);
        let x: f32 = (position.x - bounds.origin.x).into();
        let y: f32 = (position.y - bounds.origin.y).into();
        let drawing = &state.drawing;
        Some((
            ((x - left) / factor).clamp(0., drawing.width as f32),
            (y / factor).clamp(0., drawing.height as f32),
        ))
    }

    fn erase_at(&mut self, point: (f32, f32)) {
        let Some(state) = self.body.as_mut().and_then(|b| b.sketch.as_mut()) else {
            return;
        };
        let before = state.drawing.strokes.len();
        state.drawing.strokes.retain(|s| !s.near(point, 6.));
        state.erased |= state.drawing.strokes.len() != before;
    }

    fn sketch_down(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(point) = self.sketch_point(event.position) else {
            return;
        };
        let Some(state) = self.body.as_mut().and_then(|b| b.sketch.as_mut()) else {
            return;
        };
        if state.eraser {
            state.erased = false;
            state.current = Some(Stroke {
                color: 0,
                width: 0.,
                points: vec![],
            });
            self.erase_at(point);
        } else {
            let mut stroke = Stroke {
                color: state.color,
                width: state.width,
                points: vec![],
            };
            stroke.push(point);
            state.current = Some(stroke);
        }
        cx.notify();
    }

    fn sketch_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let Some(point) = self.sketch_point(event.position) else {
            return;
        };
        let Some(state) = self.body.as_mut().and_then(|b| b.sketch.as_mut()) else {
            return;
        };
        if state.current.is_none() {
            return;
        }
        if state.eraser {
            self.erase_at(point);
        } else if let Some(stroke) = &mut state.current {
            stroke.push(point);
        }
        cx.notify();
    }

    fn sketch_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.body.as_mut().and_then(|b| b.sketch.as_mut()) else {
            return;
        };
        let Some(stroke) = state.current.take() else {
            return;
        };
        let changed = if state.eraser {
            std::mem::take(&mut state.erased)
        } else if stroke.points.is_empty() {
            false
        } else {
            state.drawing.strokes.push(stroke);
            true
        };
        if changed {
            self.save_sketch(window, cx);
        }
        cx.notify();
    }

    fn undo_stroke(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.body.as_mut().and_then(|b| b.sketch.as_mut()) else {
            return;
        };
        if state.drawing.strokes.pop().is_some() {
            self.save_sketch(window, cx);
        }
    }

    fn tweak(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Sketching)) {
        if let Some(state) = self.body.as_mut().and_then(|b| b.sketch.as_mut()) {
            change(state);
            cx.notify();
        }
    }

    /// Inserta un dibujo vacío donde está el cursor y abre su lienzo.
    pub(super) fn insert_sketch(
        &mut self,
        text: String,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let eol = visual::eol(&text);
        let raw = format!(
            "```{}{eol}{}{eol}```",
            sketch::LANGUAGE,
            sketch::write(&Sketch::default())
        );
        let edit = typing::place(
            &text,
            &super::markdown::blocks(&text),
            at,
            Kind::Other,
            Some(&raw),
        );
        self.commit(Edit::new(edit.text, edit.caret), window, cx);
        let caret = self.cursor_offset();
        let start = self
            .list()
            .iter()
            .filter(|b| self.is_sketch(b))
            .map(|b| b.range.clone())
            .min_by_key(|r| r.start.abs_diff(caret).min(r.end.abs_diff(caret)))
            .map(|r| r.start);
        if let Some(start) = start {
            self.open_sketch(start, window, cx);
        }
    }

    /// El dibujo tal cual, en la nota. Al pulsarlo se abre su lienzo.
    pub(super) fn sketch_view(
        &self,
        at: usize,
        key: u64,
        made: Rc<Result<Sketch, String>>,
        t: &'static Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Ok(drawing) = made.as_ref() else {
            return div().id(("sketch", at));
        };
        let empty = drawing.strokes.is_empty();
        let tall = height(drawing);
        div()
            .id(("sketch", at))
            .relative()
            .w_full()
            .my(px(4.))
            .rounded(t.round(8.))
            .cursor_pointer()
            .when(empty, |d| d.border_1().border_color(t.line))
            .hover(|s| s.bg(t.hover))
            .child(drawing::still(
                tall,
                key,
                move |w, h| match made.as_ref() {
                    Ok(drawing) => placed(drawing, None, w, h),
                    Err(_) => crate::scene::Scene::default(),
                },
                cx,
            ))
            .when(empty, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(6.))
                        .text_color(t.faint)
                        .text_size(px(13.))
                        .child(ui::icon("pencil", 15., t.faint))
                        .child("Dibujo vacío · pulsa para dibujar"),
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |input, _, window, cx| {
                    cx.stop_propagation();
                    input.open_sketch(at, window, cx);
                }),
            )
    }

    /// El lienzo con sus herramientas.
    pub(super) fn sketch_editor(&self, t: &'static Theme, cx: &mut Context<Self>) -> Div {
        let state = self.body.as_ref().unwrap().sketch.as_ref().unwrap();
        let dark = theme::dark(cx);
        let tall = height(&state.drawing);
        let drawing = state.drawing.clone();
        let current = state.current.clone();
        let bounds = state.bounds.clone();
        let stop = |_: &MouseDownEvent, window: &mut Window, cx: &mut App| {
            window.prevent_default();
            cx.stop_propagation();
        };
        let mut tools = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.))
            .child(
                ui::icon_button("sketch-pen", "pencil", "Lápiz", None, t)
                    .when(!state.eraser, |d| d.bg(t.active))
                    .on_click(cx.listener(|input, _, _, cx| input.tweak(cx, |s| s.eraser = false))),
            )
            .child(
                ui::icon_button("sketch-eraser", "eraser", "Goma", None, t)
                    .when(state.eraser, |d| d.bg(t.active))
                    .on_click(cx.listener(|input, _, _, cx| input.tweak(cx, |s| s.eraser = true))),
            )
            .child(div().w(px(1.)).h(px(18.)).mx(px(4.)).bg(t.line));
        for color in 0..sketch::COLORS {
            let fill = drawing::color(sketch::paint(color), t, dark);
            let on = state.color == color && !state.eraser;
            tools = tools.child(
                div()
                    .id(("sketch-color", color))
                    .size(px(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(t.round(999.))
                    .cursor_pointer()
                    .when(on, |d| d.border_2().border_color(t.accent))
                    .hover(|s| s.bg(t.hover))
                    .child(div().size(px(14.)).rounded(t.round(999.)).bg(fill))
                    .on_click(cx.listener(move |input, _, _, cx| {
                        input.tweak(cx, |s| {
                            s.color = color;
                            s.eraser = false;
                        })
                    })),
            );
        }
        tools = tools.child(div().w(px(1.)).h(px(18.)).mx(px(4.)).bg(t.line));
        for (n, width) in sketch::WIDTHS.into_iter().enumerate() {
            let on = state.width == width;
            tools = tools.child(
                div()
                    .id(("sketch-width", n))
                    .size(px(26.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(t.round(6.))
                    .cursor_pointer()
                    .when(on, |d| d.bg(t.active))
                    .hover(|s| s.bg(t.hover))
                    .child(div().size(px(width + 2.)).rounded(t.round(999.)).bg(t.text))
                    .on_click(
                        cx.listener(move |input, _, _, cx| input.tweak(cx, |s| s.width = width)),
                    ),
            );
        }
        tools = tools
            .child(div().flex_1())
            .child(
                ui::icon_button("sketch-undo", "back", "Deshacer trazo", None, t)
                    .on_click(cx.listener(|input, _, window, cx| input.undo_stroke(window, cx))),
            )
            .child(
                ui::button("sketch-done", "Listo", ui::Kind::Primary, true, t)
                    .on_click(cx.listener(|input, _, window, cx| input.close_sketch(window, cx))),
            );
        div()
            .track_focus(&state.focus)
            .flex()
            .flex_col()
            .gap(px(6.))
            .my(px(4.))
            .p(px(8.))
            .rounded(t.round(8.))
            .border_1()
            .border_color(t.accent.opacity(0.6))
            .on_mouse_down(MouseButton::Left, stop)
            .on_key_down(cx.listener(|input, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if key.key == "escape" {
                    input.close_sketch(window, cx);
                } else if key.key == "z" && key.modifiers.secondary(cx) {
                    input.undo_stroke(window, cx);
                } else {
                    return;
                }
                cx.stop_propagation();
                window.prevent_default();
            }))
            .child(tools)
            .child(
                div()
                    .id("sketch-canvas")
                    .relative()
                    .w_full()
                    .rounded(t.round(6.))
                    .bg(t.canvas)
                    .cursor(if state.eraser {
                        CursorStyle::PointingHand
                    } else {
                        CursorStyle::Crosshair
                    })
                    .child(drawing::view(
                        tall,
                        move |w, h| placed(&drawing, current.as_ref(), w, h),
                        cx,
                    ))
                    .child(
                        canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|input, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            input.sketch_down(event, cx)
                        }),
                    )
                    .on_mouse_move(cx.listener(|input, event: &MouseMoveEvent, _, cx| {
                        input.sketch_move(event, cx)
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|input, _, window, cx| input.sketch_up(window, cx)),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|input, _, window, cx| input.sketch_up(window, cx)),
                    ),
            )
    }
}

impl TextInput {
    /// «Insertar dibujo» desde fuera del editor: debajo de donde está el cursor.
    pub fn add_sketch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.body.is_none() || self.raw() {
            return;
        }
        let text = self.content.to_string();
        let at = self.cursor_offset();
        self.insert_sketch(text, at, window, cx);
    }
}

impl TextInput {
    /// Cambia el lenguaje de la valla de un bloque de código: con `Some("sketch")` se vuelve un
    /// dibujo y con `None` vuelve a ser código sin más. El contenido no se toca.
    pub(super) fn fence_language(&self, block: &Block, language: Option<&str>) -> Option<Edit> {
        let inside = block.inside.as_ref()?;
        let head = &self.content[block.range.start..inside.start];
        let fence: String = head
            .trim_start()
            .chars()
            .take_while(|c| matches!(c, '`' | '~'))
            .collect();
        if fence.len() < 3 {
            return None;
        }
        let eol = visual::eol(&self.content);
        let lead = &head[..head.len() - head.trim_start().len()];
        let line = format!("{lead}{fence}{}{eol}", language.unwrap_or_default());
        let mut text = self.content.to_string();
        text.replace_range(block.range.start..inside.start, &line);
        Some(Edit::new(text, block.range.start + line.len()))
    }
}

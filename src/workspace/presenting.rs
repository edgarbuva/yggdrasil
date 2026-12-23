//! Presentar una nota: una diapositiva por cada `---`, a pantalla completa, con las flechas.
//! Las diapositivas se trocean al empezar y se sueltan al salir.
use super::*;
use std::{cell::Cell, rc::Rc};

pub(super) struct Slides {
    title: SharedString,
    pages: Vec<String>,
    at: usize,
    /// Hacia dónde fue el último paso: la diapositiva nueva entra desde ese lado.
    forward: bool,
    /// La carpeta de la hoja y la de la rama, para encontrar sus imágenes.
    base: PathBuf,
    root: PathBuf,
    focus: FocusHandle,
    /// Cuánto se encoge el texto para que la diapositiva quepa en la pantalla: 1 es su tamaño.
    /// Se mide después de dibujarla y se ajusta en el cuadro siguiente.
    fit: Rc<Cell<f32>>,
    /// La ventana no estaba a pantalla completa: al salir vuelve a como estaba.
    restore: bool,
}

impl Workspace {
    /// Presenta la nota abierta, con el texto de su editor.
    pub(super) fn start_slides(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.panes.current();
        let (Some(path), Some(editor)) = (current.path(), current.editor.as_ref()) else {
            self.announce("Abre antes la hoja que quieres presentar.", cx);
            return;
        };
        // Como al exportar: una consulta o una incrustación enseñan su contenido.
        let place = crate::export::Place {
            note: path.to_owned(),
            root: self.vault.path.clone(),
        };
        let text = crate::export::whole(&editor.read(cx).content, &place, false);
        let pages = crate::slides::split(&text);
        if pages.is_empty() {
            self.announce("La hoja está vacía: no hay nada que presentar.", cx);
            return;
        }
        let title = label(path).into();
        let base = path.parent().unwrap_or(&self.vault.path).to_owned();
        let root = self.vault.path.clone();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let restore = !window.is_fullscreen();
        if restore {
            window.toggle_fullscreen();
        }
        self.menu = None;
        self.slides = Some(Slides {
            title,
            pages,
            at: 0,
            forward: true,
            base,
            root,
            focus,
            fit: Rc::new(Cell::new(1.)),
            restore,
        });
        cx.notify();
    }

    fn stop_slides(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(slides) = self.slides.take()
            && slides.restore
            && window.is_fullscreen()
        {
            window.toggle_fullscreen();
        }
        self.focus_editor(window, cx);
        cx.notify();
    }

    fn step_slides(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(slides) = &mut self.slides {
            let last = slides.pages.len() - 1;
            let at = slides.at.saturating_add_signed(by).min(last);
            if at != slides.at {
                slides.forward = at > slides.at;
                slides.at = at;
                slides.fit.set(1.);
                cx.notify();
            }
        }
    }

    pub(super) fn slides_view(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let slides = self.slides.as_ref()?;
        let t = theme::of(cx);
        let (at, total) = (slides.at, slides.pages.len());
        // El texto crece con la pantalla: se lee igual desde el fondo de la sala.
        let viewport = window.viewport_size();
        let full = (f32::from(viewport.height) / 30.).clamp(20., 40.);
        // Una tabla larga o mucho texto encogen la letra hasta caber, con un mínimo legible; por
        // debajo de él, la diapositiva se desplaza con la rueda.
        let floor = 11. / full;
        let size = full * slides.fit.get();
        // Lo que queda entre los márgenes y el pie.
        let room = f32::from(viewport.height) - full * 3. - 48.;
        let fit = slides.fit.clone();
        let blocks =
            crate::input::render_slide(&slides.pages[at], size, &slides.base, &slides.root, cx);
        // Opaco aunque el tema deje ver el escritorio: en una presentación no debe asomar nada.
        let stage = Hsla { a: 1., ..t.canvas };
        let shift = if slides.forward { 24. } else { -24. };
        let page = div()
            .w_full()
            .max_w(px(full * 42.))
            .max_h_full()
            .flex()
            .flex_col()
            .gap(px(size * 0.6))
            .line_height(relative(1.4))
            .children(blocks)
            .on_children_prepainted(move |bounds, window, _| {
                let (Some(first), Some(last)) = (bounds.first(), bounds.last()) else {
                    return;
                };
                let tall = f32::from(last.bottom() - first.top());
                let now = fit.get();
                // Encoge si no cabe; crece si sobra mucho, por si la ventana se hizo más grande.
                let next = if tall > room * 1.01 && now > floor {
                    (now * (room / tall).max(0.6)).max(floor)
                } else if tall < room * 0.8 && now < 1. {
                    (now * (room / tall).min(1.25) * 0.97).min(1.)
                } else {
                    return;
                };
                if (next - now).abs() > 0.005 {
                    fit.set(next);
                    window.refresh();
                }
            })
            .id("slide-page")
            .overflow_y_scroll()
            .with_animation(
                ("slide", at),
                Animation::new(std::time::Duration::from_millis(260)).with_easing(motion::ease),
                move |page, p| page.relative().opacity(p).left(px(shift * (1. - p))),
            );
        let progress = (at + 1) as f32 / total as f32;
        Some(
            div()
                .id("slides")
                .role(Role::Dialog)
                .aria_label(format!("Presentación, diapositiva {} de {total}", at + 1))
                .track_focus(&slides.focus)
                .absolute()
                .inset_0()
                .occlude()
                .bg(stage)
                .text_color(t.text)
                .flex()
                .flex_col()
                .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                    let key = &event.keystroke;
                    match key.key.as_str() {
                        "right" | "down" | "space" | "pagedown" | "enter" | "n" | "l" | "j"
                            if !key.modifiers.shift =>
                        {
                            view.step_slides(1, cx)
                        }
                        "space" | "enter" => view.step_slides(-1, cx),
                        "left" | "up" | "pageup" | "backspace" | "p" | "h" | "k" => {
                            view.step_slides(-1, cx)
                        }
                        "home" => view.step_slides(isize::MIN, cx),
                        "end" => view.step_slides(isize::MAX, cx),
                        "f" => window.toggle_fullscreen(),
                        "escape" | "q" => view.stop_slides(window, cx),
                        digit if digit.len() == 1 && digit.as_bytes()[0].is_ascii_digit() => {
                            // 1 a 9 saltan a esa diapositiva; 0, a la última.
                            let n = (digit.as_bytes()[0] - b'0') as isize;
                            let target = if n == 0 { isize::MAX } else { n - 1 };
                            if let Some(slides) = &view.slides {
                                view.step_slides(target.saturating_sub(slides.at as isize), cx);
                            }
                        }
                        _ => return,
                    }
                    cx.stop_propagation();
                }))
                // Un clic en la mitad derecha avanza; en la izquierda, retrocede.
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|view, event: &MouseDownEvent, window, cx| {
                        let half = window.viewport_size().width / 2.;
                        view.step_slides(if event.position.x >= half { 1 } else { -1 }, cx);
                    }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .px(px(full * 3.))
                        .py(px(full * 1.5))
                        .child(page),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .px(px(24.))
                        .py(px(14.))
                        .text_size(px(12.5))
                        .text_color(t.faint)
                        .child(div().flex_1().truncate().child(slides.title.clone()))
                        .child("← → para moverte · 1–9 para saltar · F pantalla completa · Esc para salir")
                        .child(
                            div()
                                .text_color(t.muted)
                                .child(format!("{} / {total}", at + 1)),
                        ),
                )
                .child(
                    div().flex_none().h(px(3.)).w_full().bg(t.hover).child(
                        div()
                            .h_full()
                            .w(relative(progress))
                            .bg(t.accent),
                    ),
                ),
        )
    }
}

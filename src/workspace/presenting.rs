//! Presentar una nota: una diapositiva por cada `---`, a pantalla completa, con las flechas.
//! Las diapositivas se trocean al empezar y se sueltan al salir.
use super::*;

pub(super) struct Slides {
    title: SharedString,
    pages: Vec<String>,
    at: usize,
    focus: FocusHandle,
    /// La ventana no estaba a pantalla completa: al salir vuelve a como estaba.
    restore: bool,
}

impl Workspace {
    /// Presenta la nota abierta, con el texto de su editor.
    pub(super) fn start_slides(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.panes.current();
        let (Some(path), Some(editor)) = (current.path(), current.editor.as_ref()) else {
            self.announce("Abre antes la nota que quieres presentar.", cx);
            return;
        };
        let pages = crate::slides::split(&editor.read(cx).content);
        if pages.is_empty() {
            self.announce("La nota está vacía: no hay nada que presentar.", cx);
            return;
        }
        let title = label(path).into();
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
            focus,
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
            slides.at = slides.at.saturating_add_signed(by).min(last);
            cx.notify();
        }
    }

    pub(super) fn slides_view(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let slides = self.slides.as_ref()?;
        let t = theme::of(cx);
        let (at, total) = (slides.at, slides.pages.len());
        let page = &slides.pages[at];
        let lines = crate::input::render_static(page, 26., usize::MAX, t);
        Some(
            div()
                .id("slides")
                .track_focus(&slides.focus)
                .absolute()
                .inset_0()
                .occlude()
                .bg(t.canvas)
                .text_color(t.text)
                .flex()
                .flex_col()
                .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                    match event.keystroke.key.as_str() {
                        "right" | "down" | "space" | "pagedown" | "enter" => {
                            view.step_slides(1, cx)
                        }
                        "left" | "up" | "pageup" | "backspace" => view.step_slides(-1, cx),
                        "home" => view.step_slides(isize::MIN, cx),
                        "end" => view.step_slides(isize::MAX, cx),
                        "escape" => view.stop_slides(window, cx),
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
                        .px(px(64.))
                        .child(
                            div()
                                .id("slide-page")
                                .w_full()
                                .max_w(px(1000.))
                                .max_h_full()
                                .overflow_y_scroll()
                                .flex()
                                .flex_col()
                                .gap(px(14.))
                                .line_height(relative(1.4))
                                .children(lines),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .px(px(24.))
                        .py(px(14.))
                        .text_size(px(12.5))
                        .text_color(t.faint)
                        .child(div().flex_1().truncate().child(slides.title.clone()))
                        .child("← → para moverte · Esc para salir")
                        .child(
                            div()
                                .text_color(t.muted)
                                .child(format!("{} / {total}", at + 1)),
                        ),
                ),
        )
    }
}

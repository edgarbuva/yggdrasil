//! Campo de contraseña: guarda lo escrito sin enseñarlo y lo suelta en cuanto se usa.
use crate::{theme, ui};
use gpui::{prelude::*, *};

/// Se pulsó Intro en el campo.
pub struct Submit;

/// Lo escrito y dónde está el cursor, en bytes y siempre entre dos caracteres.
#[derive(Default)]
struct Typed {
    value: String,
    caret: usize,
}

impl Typed {
    fn insert(&mut self, text: &str) {
        self.value.insert_str(self.caret, text);
        self.caret += text.len();
    }

    fn before(&self) -> usize {
        self.value[..self.caret]
            .chars()
            .next_back()
            .map_or(0, |c| self.caret - c.len_utf8())
    }

    fn after(&self) -> usize {
        self.value[self.caret..]
            .chars()
            .next()
            .map_or(self.caret, |c| self.caret + c.len_utf8())
    }

    /// Borra hacia atrás: un carácter, o todo lo que hay antes del cursor.
    fn erase(&mut self, all: bool) {
        let from = if all { 0 } else { self.before() };
        self.value.drain(from..self.caret);
        self.caret = from;
    }

    fn delete(&mut self) {
        let to = self.after();
        self.value.drain(self.caret..to);
    }

    /// Lo que se pinta a cada lado del cursor.
    fn shown(&self, reveal: bool) -> (String, String) {
        let (left, right) = self.value.split_at(self.caret);
        if reveal {
            return (left.into(), right.into());
        }
        let dots = |text: &str| "•".repeat(text.chars().count());
        (dots(left), dots(right))
    }
}

pub struct Secret {
    typed: Typed,
    focus: FocusHandle,
    placeholder: SharedString,
    /// Se ve lo escrito mientras se mantiene pulsado el ojo.
    reveal: bool,
    /// Deja a la vista el cursor cuando lo escrito no cabe.
    scroll: ScrollHandle,
    claim: crate::native_focus::Claim,
}

impl EventEmitter<Submit> for Secret {}

impl Secret {
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            typed: Typed::default(),
            focus: cx.focus_handle(),
            placeholder: placeholder.into(),
            reveal: false,
            scroll: ScrollHandle::new(),
            claim: Default::default(),
        }
    }

    /// Lo escrito, que deja de estar en el campo.
    pub fn take(&mut self, cx: &mut Context<Self>) -> String {
        self.reveal = false;
        cx.notify();
        std::mem::take(&mut self.typed).value
    }

    pub fn handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    fn show(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.reveal != on {
            self.reveal = on;
            cx.notify();
        }
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let held = &stroke.modifiers;
        // En muchos teclados AltGr llega como Ctrl+Alt y escribe «@» o «#».
        let command = held.platform || (held.control && !held.alt);
        let typed = &mut self.typed;
        match stroke.key.as_str() {
            "backspace" => typed.erase(command),
            "delete" => typed.delete(),
            "left" if !command => typed.caret = typed.before(),
            "right" if !command => typed.caret = typed.after(),
            "home" | "left" => typed.caret = 0,
            "end" | "right" => typed.caret = typed.value.len(),
            "enter" => cx.emit(Submit),
            "v" if command => {
                let pasted = cx.read_from_clipboard().and_then(|c| c.text());
                if let Some(text) = pasted {
                    typed.insert(text.lines().next().unwrap_or_default());
                }
            }
            _ if command => return,
            _ => match &stroke.key_char {
                Some(text) if !text.chars().any(char::is_control) => typed.insert(text),
                _ => return,
            },
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for Secret {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.claim.follow(&self.focus, window, cx);
        let t = theme::of(cx);
        let focused = self.focus.is_focused(window);
        let reveal = self.reveal && window.is_window_active();
        let empty = self.typed.value.is_empty();
        let (left, right) = self.typed.shown(reveal);
        self.scroll.scroll_to_item(1);
        let text = |text: String| div().flex_none().whitespace_nowrap().child(text);
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .id("secret")
                    .role(Role::TextInput)
                    .aria_label(self.placeholder.clone())
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(|field, event, _, cx| field.key(event, cx)))
                    // Bloq Mayús no escribe nada, pero cambia el aviso.
                    .on_modifiers_changed(cx.listener(|_, _, _, cx| cx.notify()))
                    .on_click(cx.listener(|field, _, window, cx| window.focus(&field.focus, cx)))
                    .w_full()
                    .h(px(36.))
                    .pl(px(12.))
                    .pr(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .rounded(t.round(8.))
                    .border_1()
                    .border_color(if focused { t.accent } else { t.line_strong })
                    .bg(t.raised)
                    .cursor_text()
                    .text_size(px(15.))
                    .child(
                        div()
                            .id("typed")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .items_center()
                            .overflow_x_scroll()
                            .track_scroll(&self.scroll)
                            .child(text(left))
                            .child(
                                div()
                                    .flex_none()
                                    .w(px(1.5))
                                    .h(px(18.))
                                    .when(focused, |d| d.bg(t.accent)),
                            )
                            .child(if empty {
                                text(self.placeholder.to_string()).text_color(t.faint)
                            } else {
                                text(right)
                            }),
                    )
                    .when(!empty, |d| {
                        d.child(
                            div()
                                .id("reveal")
                                .role(Role::Button)
                                .aria_label("Ver lo escrito mientras se pulsa")
                                .flex_none()
                                .size(px(28.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(t.round(6.))
                                .cursor_pointer()
                                .hover(|s| s.bg(t.hover))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|field, _, window, cx| {
                                        // El campo conserva el foco.
                                        window.prevent_default();
                                        cx.stop_propagation();
                                        field.show(true, cx);
                                    }),
                                )
                                .on_mouse_up(
                                    MouseButton::Left,
                                    cx.listener(|field, _, _, cx| field.show(false, cx)),
                                )
                                .on_mouse_up_out(
                                    MouseButton::Left,
                                    cx.listener(|field, _, _, cx| field.show(false, cx)),
                                )
                                .child(ui::icon(
                                    "eye",
                                    16.,
                                    if reveal { t.accent_text } else { t.muted },
                                )),
                        )
                    }),
            )
            .when(focused && window.capslock().on, |d| {
                d.child(
                    div()
                        .text_size(px(12.))
                        .text_color(t.muted)
                        .child("Bloq Mayús está activado."),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::Typed;

    #[test]
    fn the_caret_moves_by_characters_and_dots_hide_them() {
        let mut typed = Typed::default();
        typed.insert("añ€");
        typed.caret = typed.before();
        assert_eq!(typed.shown(true), ("añ".into(), "€".into()));
        assert_eq!(typed.shown(false), ("••".into(), "•".into()));
        typed.erase(false);
        typed.insert("b");
        assert_eq!(typed.value, "ab€");
        typed.delete();
        typed.delete();
        assert_eq!(typed.value, "ab");
        typed.caret = 1;
        typed.erase(true);
        typed.erase(false);
        assert_eq!((typed.value.as_str(), typed.caret), ("b", 0));
    }
}

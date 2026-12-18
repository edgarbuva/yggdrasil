//! Campo de contraseña: guarda lo escrito sin enseñarlo y lo suelta en cuanto se usa.
use crate::theme;
use gpui::{prelude::*, *};

/// Se pulsó Intro en el campo.
pub struct Submit;

pub struct Secret {
    value: String,
    focus: FocusHandle,
    placeholder: SharedString,
}

impl EventEmitter<Submit> for Secret {}

impl Secret {
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            value: String::new(),
            focus: cx.focus_handle(),
            placeholder: placeholder.into(),
        }
    }

    /// Lo escrito, que deja de estar en el campo.
    pub fn take(&mut self, cx: &mut Context<Self>) -> String {
        cx.notify();
        std::mem::take(&mut self.value)
    }

    pub fn handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let command = stroke.modifiers.platform || stroke.modifiers.control;
        match stroke.key.as_str() {
            "backspace" => {
                self.value.pop();
            }
            "enter" => cx.emit(Submit),
            "v" if command => {
                let pasted = cx.read_from_clipboard().and_then(|c| c.text());
                if let Some(text) = pasted {
                    self.value.push_str(text.lines().next().unwrap_or_default());
                }
            }
            _ if command => return,
            _ => match &stroke.key_char {
                Some(typed) if !typed.chars().any(char::is_control) => self.value.push_str(typed),
                _ => return,
            },
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.value.clear();
    }
}

impl Render for Secret {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let focused = self.focus.is_focused(window);
        let count = self.value.chars().count();
        div()
            .id("secret")
            .role(Role::TextInput)
            .aria_label(self.placeholder.clone())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|field, event, _, cx| field.key(event, cx)))
            .on_click(cx.listener(|field, _, window, cx| window.focus(&field.focus, cx)))
            .w_full()
            .h(px(36.))
            .px(px(12.))
            .flex()
            .items_center()
            .rounded_lg()
            .border_1()
            .border_color(if focused { t.accent } else { t.line_strong })
            .bg(t.raised)
            .cursor_text()
            .text_size(px(15.))
            .child(if count == 0 {
                div().text_color(t.faint).child(self.placeholder.clone())
            } else {
                div().child("•".repeat(count.min(64)))
            })
    }
}

//! Comentarios desde la app: comentar la selección, responder y resolver. El formato y la
//! lógica están en `crate::comments`.
use super::{
    Edited, TextInput,
    markdown::commented,
    typing,
    visual::{Edit, Mark},
};
use crate::{comments, motion, theme::Theme, ui};
use gpui::{prelude::*, *};

/// Un comentario abierto y cuántas respuestas tiene.
pub(super) struct Here {
    pub comment: comments::Comment,
    pub replies: usize,
}

fn stop(_: &MouseDownEvent, window: &mut Window, cx: &mut App) {
    window.prevent_default();
    cx.stop_propagation();
}

impl TextInput {
    /// Si la selección se puede comentar: un trozo de un solo bloque que no toca otro
    /// comentario.
    pub(super) fn can_comment(&self) -> bool {
        let [(i, part)] = &self.parts()[..] else {
            return false;
        };
        let quote = &self.content[part.clone()];
        let spans = typing::spans(&self.content, &self.cells()[*i]);
        !quote.contains('\n')
            && !quote.contains("<mark")
            && !quote.contains("</mark>")
            && !spans.iter().any(|span| {
                span.mark == Mark::Comment
                    && span.outer.start < part.end
                    && part.start < span.outer.end
            })
    }

    /// Abre en la barra el campo para comentar la selección.
    pub(super) fn open_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_comment() {
            return;
        }
        let field = cx.new(|cx| {
            let mut field = super::with_name(cx, String::new());
            field.placeholder = "Escribe un comentario".into();
            field.bare = true;
            field
        });
        let focus = field.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
        let body = self.body.as_mut().unwrap();
        body.link = None;
        body.find = None;
        body.comment = Some(field);
        cx.notify();
    }

    pub(super) fn save_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.body.as_mut().unwrap().comment.take() else {
            return;
        };
        window.focus(&self.focus_handle, cx);
        let note = field.read(cx).content.to_string();
        let [(_, part)] = &self.parts()[..] else {
            return;
        };
        let part = part.clone();
        let made = comments::add_at(
            &self.content,
            part.clone(),
            &note,
            &comments::me(),
            &comments::today(),
        );
        if let Ok((text, id)) = made {
            // El cursor queda al final del trozo, dentro: se ve el comentario recién hecho.
            let caret = part.end + format!("<mark data-comment=\"{id}\">").len();
            self.commit(Edit::new(text, caret), window, cx);
        }
        cx.notify();
    }

    /// Cambia la nota sin mover la vista: el cursor sigue sobre el mismo texto.
    pub(super) fn swap(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.content.as_ref() == text {
            return;
        }
        let at = self.cursor_offset();
        let caret = keep(&self.content, &text, at);
        self.snapshot(false);
        self.content = text.into();
        self.selected_range = caret..caret;
        self.selection_reversed = false;
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(Edited);
        cx.notify();
    }

    pub(super) fn resolve_comment(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Ok(text) = comments::resolve(&self.content, id) {
            self.swap(text, window, cx);
        }
    }

    pub(super) fn delete_comment(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Ok(text) = comments::delete(&self.content, id) {
            self.swap(text, window, cx);
        }
    }

    fn purge_comments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = comments::purge(&self.content);
        if text != *self.content {
            self.swap(text, window, cx);
        }
    }

    pub(super) fn open_reply(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| {
            let mut field = super::with_name(cx, String::new());
            field.placeholder = "Responde…".into();
            field.bare = true;
            field
        });
        let focus = field.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
        self.body.as_mut().unwrap().reply = Some((id, field));
        cx.notify();
    }

    fn send_reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, field)) = self.body.as_mut().unwrap().reply.take() else {
            return;
        };
        let note = field.read(cx).content.to_string();
        window.focus(&self.focus_handle, cx);
        let made = comments::reply(
            &self.content,
            &id,
            &note,
            &comments::me(),
            &comments::today(),
        );
        if let Ok((text, _)) = made {
            self.swap(text, window, cx);
        }
        cx.notify();
    }

    /// El comentario del trozo donde está el cursor, si lo hay.
    pub(super) fn comment_here(&self) -> Option<Here> {
        if !self.selected_range.is_empty() {
            return None;
        }
        let at = self.cursor_offset();
        let list = self.list();
        let block = list.get(typing::home(&list, at))?;
        let span = typing::spans(&self.content, block)
            .into_iter()
            .find(|s| s.mark == Mark::Comment && s.inner.start <= at && at <= s.inner.end)?;
        let id = comments::opened_by(&self.content[span.outer.start..span.inner.start])?;
        let all = comments::read(&self.content);
        let comment = all.iter().find(|c| c.id == id && !c.resolved)?.clone();
        let replies = all
            .iter()
            .filter(|c| c.reply_to.as_deref() == Some(id))
            .count();
        Some(Here { comment, replies })
    }

    /// Tarjeta con el comentario del trozo donde está el cursor.
    pub(super) fn comment_card(
        &self,
        here: Here,
        t: &'static Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Here { comment, replies } = here;
        let id = comment.id.clone();
        let answers = match replies {
            0 => String::new(),
            1 => " · 1 respuesta".to_owned(),
            n => format!(" · {n} respuestas"),
        };
        let walk = &self.body.as_ref().unwrap().walk;
        ui::arrows(ui::menu(t).id("comment-here"), walk)
            .on_key_down(cx.listener(Self::menu_escape))
            .w(px(300.))
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .text_size(px(13.))
            .on_mouse_down(MouseButton::Left, stop)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(11.5))
                    .text_color(t.faint)
                    .child(ui::icon("comment", 14., t.muted))
                    .child(format!("{} · {}{answers}", comment.author, comment.date)),
            )
            .child(div().text_color(t.text).child(comment.text))
            .child({
                let gone = id.clone();
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(4.))
                    .child(
                        ui::icon_button("delete-here", "trash", "Borrar el comentario", None, t)
                            .on_click(cx.listener(move |input, _, window, cx| {
                                input.delete_comment(&gone, window, cx)
                            })),
                    )
                    .child(
                        ui::button("resolve-here", "Cerrar", ui::Kind::Plain, true, t).on_click(
                            cx.listener(move |input, _, window, cx| {
                                input.resolve_comment(&id, window, cx)
                            }),
                        ),
                    )
            })
    }

    /// Lista de los comentarios de la nota, en lugar del bloque con sus datos.
    pub(super) fn comments_view(
        &self,
        block: &str,
        t: &'static Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let all = comments::read(block);
        let threads = comments::threads(&all);
        let solved = all
            .iter()
            .filter(|c| c.reply_to.is_none() && c.resolved)
            .count();
        let quotes = comments::quotes(&self.content);
        let replying = self.body.as_ref().and_then(|b| b.reply.as_ref());
        let mut list = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(12.))
            .rounded(t.round(8.))
            .border_1()
            .border_color(t.line)
            .text_size(px(13.))
            .child(
                div()
                    .text_color(t.muted)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("Comentarios · {}", threads.len())),
            );
        let said = |c: &comments::Comment| {
            div()
                .child(
                    div()
                        .text_color(t.faint)
                        .text_size(px(11.5))
                        .child(format!("{} · {}", c.author, c.date)),
                )
                .child(c.text.clone())
        };
        for (n, (comment, replies)) in threads.into_iter().enumerate() {
            let quote = quotes
                .iter()
                .find(|(id, _)| *id == comment.id)
                .map(|(_, q)| crate::comments::without(q));
            let mut thread = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(6.))
                .children(quote.map(|q| {
                    div()
                        .text_color(t.muted)
                        .italic()
                        .truncate()
                        .child(format!("«{}»", q.trim()))
                }))
                .child(said(comment));
            for reply in replies {
                thread = thread.child(
                    div()
                        .pl(px(12.))
                        .border_l_1()
                        .border_color(t.line)
                        .child(said(reply)),
                );
            }
            let id = comment.id.clone();
            let field = replying
                .filter(|(to, _)| *to == comment.id)
                .map(|(_, field)| field.clone());
            thread = match field {
                Some(field) => thread.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(t.round(6.))
                        .border_1()
                        .border_color(t.line_strong)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_key_down(cx.listener(|input, event: &KeyDownEvent, window, cx| {
                            match event.keystroke.key.as_str() {
                                "enter" => input.send_reply(window, cx),
                                "escape" => {
                                    input.body.as_mut().unwrap().reply = None;
                                    window.focus(&input.focus_handle, cx);
                                    cx.notify();
                                }
                                _ => return,
                            }
                            cx.stop_propagation();
                            window.prevent_default();
                        }))
                        .child(div().flex_1().min_w_0().overflow_hidden().child(field))
                        .child(
                            ui::icon_button(
                                ("send-reply", n),
                                "check",
                                "Enviar respuesta",
                                Some("↩".into()),
                                t,
                            )
                            .on_click(
                                cx.listener(|input, _, window, cx| input.send_reply(window, cx)),
                            ),
                        ),
                ),
                None => {
                    let to = id.clone();
                    thread.child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .child(
                                action(("reply", n), "Responder", t)
                                    .on_mouse_down(MouseButton::Left, stop)
                                    .on_click(cx.listener(move |input, _, window, cx| {
                                        input.open_reply(to.clone(), window, cx)
                                    })),
                            )
                            .child({
                                let to = id.clone();
                                action(("resolve", n), "Cerrar", t)
                                    .on_mouse_down(MouseButton::Left, stop)
                                    .on_click(cx.listener(move |input, _, window, cx| {
                                        input.resolve_comment(&to, window, cx)
                                    }))
                            })
                            .child(
                                ui::icon_button(
                                    ("delete", n),
                                    "trash",
                                    "Borrar el comentario",
                                    None,
                                    t,
                                )
                                .size(px(22.))
                                .on_mouse_down(MouseButton::Left, stop)
                                .on_click(cx.listener(
                                    move |input, _, window, cx| {
                                        input.delete_comment(&id, window, cx)
                                    },
                                )),
                            ),
                    )
                }
            };
            list = list.child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_none()
                            .w(px(3.))
                            .rounded(t.round(999.))
                            .bg(commented(t)),
                    )
                    .child(thread),
            );
        }
        if solved > 0 {
            let count = match solved {
                1 => "1 comentario cerrado".to_owned(),
                n => format!("{n} comentarios cerrados"),
            };
            list =
                list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_color(t.faint)
                        .text_size(px(11.5))
                        .child(count)
                        .child(
                            action("purge", "Borrarlos", t)
                                .on_mouse_down(MouseButton::Left, stop)
                                .on_click(cx.listener(|input, _, window, cx| {
                                    input.purge_comments(window, cx)
                                })),
                        ),
                );
        }
        list
    }
}

/// Botón de texto pequeño de la lista de comentarios.
fn action(id: impl Into<ElementId>, label: &'static str, t: &'static Theme) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .px(px(8.))
        .py(px(2.))
        .rounded(t.round(6.))
        .text_size(px(12.))
        .text_color(t.muted)
        .cursor_pointer()
        .child(motion::hover(t.hover, 6.))
        .child(label)
}

/// Dónde queda el cursor `at` de `old` en `new`, si lo que cambió está en otro sitio.
fn keep(old: &str, new: &str, at: usize) -> usize {
    let same = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let moved = if at <= same {
        at
    } else {
        at.saturating_add_signed(new.len() as isize - old.len() as isize)
            .max(same)
    };
    new.floor_char_boundary(moved.min(new.len()))
}

#[cfg(test)]
mod tests {
    use super::keep;

    #[test]
    fn the_caret_stays_on_its_text() {
        assert_eq!(keep("abc fin", "abc fin!", 2), 2);
        assert_eq!(keep("<m>abc</m> fin", "abc fin", 12), 5);
        assert_eq!(keep("abc", "", 2), 0);
    }
}

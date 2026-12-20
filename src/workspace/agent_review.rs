//! Los cambios de la IA en detalle: una ventana con la lista de lo que hicieron los agentes en
//! la rama y, al lado, qué líneas quitaron y cuáles añadieron. Se abre desde la sección
//! «Agentes» siempre que haya historial, esté conectado un agente o no.
//!
//! Lo que enseña se lee al abrirla y se suelta al cerrarla: solo se guarda el texto del cambio
//! elegido, ya convertido en líneas.
use super::agents_panel::{change_meta, change_name, now_ms};
use super::*;
use crate::history::{self, Action, Brief, Mark};

/// Cambios que se listan como mucho.
const MAX: usize = 60;
/// Líneas distintas que se comparan como mucho por lado.
const MAX_LINES: usize = 600;

pub(super) struct Review {
    changes: Option<Vec<Brief>>,
    selected: usize,
    detail: Option<Detail>,
    /// Cambia con cada lectura: lo que llegue tarde de otra se tira.
    epoch: u64,
    busy: bool,
    error: Option<String>,
    scroll: ScrollHandle,
}

struct Detail {
    id: String,
    lines: Vec<(Mark, String)>,
    added: usize,
    removed: usize,
    reversible: bool,
}

impl Workspace {
    /// Abre la ventana y lee el historial de la rama. `keep` elige ese cambio al terminar.
    pub(super) fn open_review(
        &mut self,
        keep: Option<String>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let epoch = self
            .agents
            .review
            .as_ref()
            .map_or(0, |r| r.epoch.wrapping_add(1));
        let selected = self.agents.review.as_ref().map_or(0, |r| r.selected);
        self.agents.review = Some(Review {
            changes: None,
            selected,
            detail: None,
            epoch,
            busy: false,
            error: None,
            scroll: ScrollHandle::new(),
        });
        let root = self.vault.path.clone();
        let job = cx.background_executor().spawn(async move {
            storage::data()
                .map(|data| history::recent(&data, &root, MAX))
                .unwrap_or_default()
        });
        cx.spawn(async move |this, cx| {
            let changes = job.await;
            this.update(cx, |view, cx| {
                let Some(review) = view.agents.review.as_mut() else {
                    return;
                };
                if review.epoch != epoch {
                    return;
                }
                let at = keep
                    .and_then(|id| changes.iter().position(|c| c.id == id))
                    .unwrap_or(review.selected.min(changes.len().saturating_sub(1)));
                review.changes = Some(changes);
                view.pick_change(at, cx);
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn close_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.agents.review.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// Elige un cambio de la lista y lee sus textos para compararlos.
    fn pick_change(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(review) = self.agents.review.as_mut() else {
            return;
        };
        let Some(change) = review.changes.as_deref().and_then(|c| c.get(at)) else {
            cx.notify();
            return;
        };
        review.selected = at;
        review.error = None;
        review.scroll.set_offset(point(px(0.), px(0.)));
        if review.detail.as_ref().is_some_and(|d| d.id == change.id) {
            cx.notify();
            return;
        }
        review.detail = None;
        let (id, epoch) = (change.id.clone(), review.epoch);
        let job = cx.background_executor().spawn(async move {
            let change = history::get(&storage::data()?, &id)?;
            let before = change.before.as_deref().unwrap_or("");
            let after = change.after.as_deref().unwrap_or("");
            let lines = history::line_diff(before, after, MAX_LINES);
            let count = |mark| lines.iter().filter(|(m, _)| *m == mark).count();
            io::Result::Ok(Detail {
                added: count(Mark::Added),
                removed: count(Mark::Removed),
                reversible: change.action.reversible() && !change.undone,
                id: change.id,
                lines,
            })
        });
        cx.spawn(async move |this, cx| {
            let detail = job.await;
            this.update(cx, |view, cx| {
                let Some(review) = view.agents.review.as_mut() else {
                    return;
                };
                if review.epoch != epoch {
                    return;
                }
                match detail {
                    Ok(detail) => review.detail = Some(detail),
                    Err(e) => review.error = Some(format!("No se pudo leer el cambio. {e}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Deshace el cambio elegido, como «Revertir» en Configuración › Historial.
    fn revert_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = self.agents.review.as_mut() else {
            return;
        };
        let Some(detail) = review.detail.as_ref().filter(|d| d.reversible) else {
            return;
        };
        if review.busy {
            return;
        }
        review.busy = true;
        let id = detail.id.clone();
        let job = cx.background_executor().spawn({
            let id = id.clone();
            async move { history::undo(&storage::data()?, &id, crate::trash::discard) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(message) => {
                        view.announce(message, cx);
                        // El historial ya dice «deshecho»: se vuelve a leer.
                        view.agents.stamp = None;
                        view.open_review(Some(id), window, cx);
                    }
                    Err(e) => {
                        if let Some(review) = view.agents.review.as_mut() {
                            review.busy = false;
                            review.error = Some(format!("No se pudo revertir. {e}"));
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn review_key(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(review) = self.agents.review.as_ref() else {
            return false;
        };
        let total = review.changes.as_ref().map_or(0, Vec::len);
        let at = review.selected;
        match key.key.as_str() {
            "escape" => self.close_review(window, cx),
            "down" if at + 1 < total => self.pick_change(at + 1, cx),
            "up" if at > 0 => self.pick_change(at - 1, cx),
            "up" | "down" => {}
            _ => return false,
        }
        true
    }

    pub(super) fn review_dialog(&self, review: &Review, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let dark = theme::dark(cx);
        let hue = sections::Section::Agents.hue(dark);
        let now = now_ms();
        let changes = review.changes.as_deref();
        let mut list = div()
            .id("review-list")
            .flex_none()
            .w(px(280.))
            .h_full()
            .overflow_y_scroll()
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .border_r_1()
            .border_color(t.line);
        match changes {
            None => {
                list = list.child(motion::pulse(
                    "review-loading",
                    div()
                        .p(px(8.))
                        .text_color(t.muted)
                        .child("Leyendo el historial…"),
                ))
            }
            Some([]) => {
                list = list.child(
                    div()
                        .p(px(8.))
                        .text_color(t.muted)
                        .child("Ningún agente ha cambiado nada en esta rama todavía."),
                )
            }
            Some(changes) => {
                for (i, change) in changes.iter().enumerate() {
                    let on = i == review.selected;
                    list = list.child(
                        div()
                            .id(("review-change", i))
                            .role(Role::Button)
                            .aria_selected(on)
                            .aria_label(format!(
                                "{} «{}», {}",
                                change.action.label(),
                                change_name(change),
                                change_meta(change, now)
                            ))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(9.))
                            .px(px(8.))
                            .py(px(7.))
                            .rounded(t.round(8.))
                            .cursor_pointer()
                            .child(motion::glow("review-on", hue.opacity(0.16), 8., on))
                            .child(motion::hover(t.hover, 8.))
                            .child(
                                div()
                                    .flex_none()
                                    .size(px(24.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(t.round(6.))
                                    .bg(action_color(change.action, dark).opacity(0.15))
                                    .child(ui::icon(
                                        action_icon(change.action),
                                        13.,
                                        action_color(change.action, dark),
                                    )),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .truncate()
                                            .font_weight(FontWeight::MEDIUM)
                                            .when(change.undone, |d| d.text_color(t.muted))
                                            .child(format!(
                                                "{} «{}»",
                                                change.action.label(),
                                                change_name(change)
                                            )),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(11.5))
                                            .text_color(t.faint)
                                            .child(change_meta(change, now)),
                                    ),
                            )
                            .on_click(cx.listener(move |v, _, _, cx| v.pick_change(i, cx))),
                    );
                }
            }
        }
        let selected = changes.and_then(|c| c.get(review.selected));
        let body = self.review_detail(review, selected, cx);
        let card = div()
            .id("review")
            .role(Role::Dialog)
            .aria_label("Cambios de la IA")
            .relative()
            .occlude()
            .overflow_hidden()
            .w(px(940.))
            .max_w_full()
            .h(px(620.))
            .max_h_full()
            .flex()
            .flex_col()
            .rounded(t.round(18.))
            .bg(t.raised)
            .border_1()
            .border_color(t.line_strong)
            .shadow(ui::lift(t, 48.))
            .text_color(t.text)
            .text_size(px(13.))
            .child(ui::sheen(t, 96.))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(18.))
                    .h(px(54.))
                    .border_b_1()
                    .border_color(t.line)
                    .child(
                        div()
                            .size(px(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(t.round(8.))
                            .bg(hue.opacity(0.16))
                            .child(ui::icon("spark", 15., hue)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(ui::heading("Cambios de la IA").text_size(px(15.)))
                            .child(div().text_size(px(12.)).text_color(t.muted).child(format!(
                                "En «{}». ↑ ↓ para recorrerlos.",
                                label(&self.vault.path)
                            ))),
                    )
                    .child(
                        ui::icon_button("review-close", "close", "Cerrar", Some("Esc".into()), t)
                            .on_click(cx.listener(|v, _, w, cx| v.close_review(w, cx))),
                    ),
            )
            .child(div().flex_1().min_h_0().flex().child(list).child(body));
        ui::layer(
            div()
                .child(motion::glow("scrim", t.scrim, 0., true).entering())
                .flex()
                .items_center()
                .justify_center()
                .p(px(24.))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|v, _, w, cx| v.close_review(w, cx)),
                )
                .child(motion::pop(
                    "review",
                    card.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                )),
        )
    }

    fn review_detail(&self, review: &Review, selected: Option<&Brief>, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let dark = theme::dark(cx);
        let pane = div().flex_1().min_w_0().h_full().flex().flex_col();
        let Some(change) = selected else {
            return pane;
        };
        let added = rgb(if dark { 0x5fbf74 } else { 0x2f7d43 });
        let removed = rgb(if dark { 0xf08070 } else { 0xb8392c });
        let path = change.to.as_deref().unwrap_or(&change.path).to_owned();
        let (id, gone) = (change.id.clone(), change.action == Action::Delete);
        let mut head = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(18.))
            .py(px(12.))
            .border_b_1()
            .border_color(t.line)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!(
                                "{} «{}»",
                                change.action.label(),
                                change_name(change)
                            )),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(t.muted)
                            .child(match &change.to {
                                Some(to) => format!("{} → {to}", change.path),
                                None => change.path.clone(),
                            }),
                    ),
            );
        if let Some(detail) = review.detail.as_ref().filter(|d| d.id == change.id) {
            head = head
                .child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(added)
                        .child(format!("+{}", detail.added)),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(removed)
                        .child(format!("−{}", detail.removed)),
                );
        }
        head = head.child(
            ui::button("review-open", "Abrir la hoja", ui::Kind::Plain, !gone, t).on_click(
                cx.listener(move |v, _, w, cx| {
                    v.close_review(w, cx);
                    v.open_change(id.clone(), &path, gone, w, cx);
                }),
            ),
        );
        let can_revert = review
            .detail
            .as_ref()
            .is_some_and(|d| d.id == change.id && d.reversible);
        if can_revert || change.undone {
            head = head.child(
                ui::button(
                    "review-undo",
                    if change.undone {
                        "Revertido"
                    } else {
                        "Revertir"
                    },
                    ui::Kind::Plain,
                    can_revert && !review.busy,
                    t,
                )
                .on_click(cx.listener(|v, _, w, cx| v.revert_change(w, cx))),
            );
        }
        let mut lines = div()
            .id("review-lines")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&review.scroll)
            .py(px(8.))
            .font_family("monospace")
            .text_size(px(12.5))
            .line_height(px(19.));
        match (&review.detail, &review.error) {
            (_, Some(error)) => {
                lines = lines.child(div().p(px(18.)).child(ui::problem(error.clone(), t)))
            }
            (Some(detail), _) if detail.id == change.id => {
                if detail.lines.iter().all(|(m, _)| *m == Mark::Skipped) {
                    lines = lines.child(
                        div()
                            .px(px(18.))
                            .py(px(8.))
                            .font_family(t.font.clone().unwrap_or_else(|| ".SystemUIFont".into()))
                            .text_color(t.muted)
                            .child(if change.action == Action::Move {
                                "La hoja cambió de sitio; su texto no cambió."
                            } else {
                                "Este cambio no tocó el texto."
                            }),
                    );
                }
                for (k, (mark, line)) in detail.lines.iter().enumerate() {
                    let (sign, color, back) = match mark {
                        Mark::Added => ("+", added.into(), Some(Hsla::from(added).opacity(0.12))),
                        Mark::Removed => {
                            ("−", removed.into(), Some(Hsla::from(removed).opacity(0.12)))
                        }
                        Mark::Same => (" ", t.muted, None),
                        Mark::Skipped => ("", t.faint, None),
                    };
                    let row = div()
                        .id(("review-line", k))
                        .flex()
                        .gap(px(10.))
                        .px(px(18.))
                        .when_some(back, |d, back| d.bg(back));
                    lines = lines.child(if *mark == Mark::Skipped {
                        row.py(px(2.)).text_color(t.faint).child(format!(
                            "··· {line} {} iguales",
                            if line == "1" { "línea" } else { "líneas" }
                        ))
                    } else {
                        row.child(div().flex_none().w(px(10.)).text_color(color).child(sign))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_color(if *mark == Mark::Same { t.muted } else { t.text })
                                    .child(if line.is_empty() {
                                        " ".to_owned()
                                    } else {
                                        line.clone()
                                    }),
                            )
                    });
                }
            }
            _ => {
                lines = lines.child(motion::pulse(
                    "review-detail-loading",
                    div()
                        .px(px(18.))
                        .text_color(t.muted)
                        .child("Leyendo el cambio…"),
                ))
            }
        }
        pane.child(head).child(lines)
    }
}

fn action_icon(action: Action) -> &'static str {
    match action {
        Action::Create => "note-plus",
        Action::Edit => "pencil",
        Action::Move => "right",
        Action::Delete => "trash",
        Action::Folder => "folder-plus",
        Action::Image => "image",
        Action::Vault => "vault",
    }
}

fn action_color(action: Action, dark: bool) -> Hsla {
    let hex = match (action, dark) {
        (Action::Delete, false) => 0xb8392c,
        (Action::Delete, true) => 0xf08070,
        (Action::Create | Action::Folder | Action::Image | Action::Vault, false) => 0x2f7d43,
        (Action::Create | Action::Folder | Action::Image | Action::Vault, true) => 0x5fbf74,
        (Action::Move, false) => 0x7a4fc4,
        (Action::Move, true) => 0xb08cf0,
        (Action::Edit, false) => 0x2f6fca,
        (Action::Edit, true) => 0x6aa3f0,
    };
    rgb(hex).into()
}

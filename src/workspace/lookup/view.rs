use super::*;
impl Workspace {
    fn lookup_results(&self, l: &Lookup, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let message = |text: &'static str| div().px_4().pb_3().text_color(t.muted).child(text);
        let Some(Ok(access)) = &l.access else {
            return div();
        };
        if let Some(items) = &l.selection.preview {
            return self.selection_view(l, items, cx);
        }
        if l.search.pending {
            return message("Buscando en las notas guardadas…");
        }
        let results = match &l.search.result {
            None => return message("Pulsa Intro para buscar en este contexto."),
            Some(Err(e)) => {
                let text = match e {
                    memory::Error::Stale | memory::Error::Denied => {
                        "El alcance cambió. Repite la consulta."
                    }
                    _ => "No se pudo consultar el índice.",
                };
                return message(text)
                    .text_color(t.danger)
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        ui::button("retry-memory", "Reintentar", ui::Kind::Plain, true, t)
                            .on_click(cx.listener(|v, _, _, cx| v.submit_lookup(cx))),
                    );
            }
            Some(Ok(r)) if r.hits.is_empty() && r.incomplete => {
                return message(
                    "Sin resultados verificables. Cobertura incompleta. Actualiza desde Estado de memoria.",
                );
            }
            Some(Ok(r)) if r.hits.is_empty() => {
                return message("Sin resultados verificables. Prueba con otros términos.");
            }
            Some(Ok(r)) => r,
        };
        if let Some(d) = &l.search.detail
            && let Some(hit) = results.hits.iter().find(|h| h.reference == d.reference)
            && let Some(name) = access.name(d.reference.vault)
        {
            return div()
                .flex()
                .flex_col()
                .min_h_0()
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_4()
                        .pb_2()
                        .child(self.mark_button(l, &d.reference, 0, cx))
                        .map(|row| {
                            row.child(
                                ui::button("open-fragment", "Abrir nota", ui::Kind::Plain, true, t)
                                    .on_click(cx.listener(|v, _, w, cx| v.open_fragment(w, cx))),
                            )
                        })
                        .child(
                            ui::button("close-fragment", "Volver", ui::Kind::Plain, true, t)
                                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                                .on_click(cx.listener(|v, _, _, cx| {
                                    if let Some(l) = &mut v.lookup {
                                        l.search.dismiss();
                                        cx.notify()
                                    }
                                })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(t.muted)
                                .child(format!("{name} · {}", d.reference.path.display())),
                        ),
                )
                .child(
                    div()
                        .id("fragment")
                        .track_scroll(&d.scroll)
                        .max_h(px(360.))
                        .overflow_y_scroll()
                        .px_4()
                        .pb_4()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(hit.title.clone()),
                        )
                        .when(!hit.section.is_empty(), |el| {
                            el.child(div().text_color(t.accent_text).child(hit.section.clone()))
                        })
                        .child(
                            div().mt_3().child(
                                d.text
                                    .clone()
                                    .unwrap_or_else(|| "Verificando fuente…".into()),
                            ),
                        ),
                );
        }
        let mut list = div()
            .id("memory-hits")
            .max_h(px(400.))
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&l.scroll)
            .flex()
            .flex_col()
            .px_2();
        for (i, h) in results.hits.iter().enumerate() {
            let Some(name) = access.name(h.reference.vault) else {
                continue;
            };
            let path = format!("{}  ·  {}", name, h.reference.path.display());
            let row = div()
                .id(("memory-hit", i))
                .role(Role::Button)
                .cursor_pointer()
                .when(l.search.selected == Some(i), |row| row.bg(t.accent_soft))
                .hover(|s| s.bg(t.hover))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(cx.listener(move |v, _, _, cx| v.expand_hit(i, cx)))
                .flex_none()
                .rounded(t.round(8.))
                .p_3()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(t.muted)
                                .child(path),
                        )
                        .child(self.mark_button(l, &h.reference, i, cx)),
                )
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(if h.section.is_empty() {
                            h.title.clone()
                        } else {
                            format!("{}  ›  {}", h.title, h.section)
                        }),
                )
                .child(div().child(h.excerpt.clone()));
            list = list.child(row);
        }
        let limit = l.search.limit;
        let footer = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .px_4()
            .py_2()
            .border_t_1()
            .border_color(t.line)
            .text_xs()
            .text_color(t.muted)
            .child(match results.hits.len() {
                1 => "1 fragmento visible".to_owned(),
                n => format!("{n} fragmentos visibles"),
            })
            .child("↑↓ elegir · Intro ampliar")
            .when(l.search.more, |d| {
                d.child(
                    ui::button("more-memory", "Mostrar más", ui::Kind::Plain, true, t)
                        .on_click(cx.listener(move |v, _, _, cx| v.request_page(limit + PAGE, cx))),
                )
                .child(ui::keys("Intro"))
            });
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .when(results.incomplete, |d| {
                d.child(message(
                    "Cobertura incompleta. Revisa las fuentes en Estado de memoria.",
                ))
            })
            .child(list)
            .child(footer)
    }

    pub(in crate::workspace) fn lookup_view(&self, l: &Lookup, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let label = match &l.access {
            None => "Consultando el registro…".to_owned(),
            Some(Err(e)) => e.to_string(),
            Some(Ok(a)) => format!(
                "{} · {}",
                a.name(a.owner).unwrap_or_default(),
                a.scope.label()
            ),
        };
        let card = div()
            .id("memories")
            .role(Role::Dialog)
            .aria_label("Consultar memorias")
            .w(px(660.))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(t.raised)
            .rounded(t.round(12.))
            .border_1()
            .border_color(t.line)
            .text_sm()
            .on_mouse_down_out(cx.listener(|v, _, w, cx| {
                if !v.blocked() {
                    v.close_lookup(w, cx)
                }
            }))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_2()
                    .p_3()
                    .child(ui::icon("tree", 18., t.accent_text))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Consultar memorias"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(t.muted)
                            .child(label),
                    )
                    .child(
                        ui::icon_button("dismiss-memory", "close", "Cerrar", Some("Esc".into()), t)
                            .on_click(cx.listener(|v, _, w, cx| {
                                if !v.blocked() {
                                    v.close_lookup(w, cx)
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_3()
                    .p_4()
                    .border_t_1()
                    .border_color(t.line)
                    .child(ui::icon("search", 18., t.muted))
                    .child(div().flex_1().min_w_0().child(l.field.clone())),
            )
            .child(self.selection_bar(l, cx))
            .child(self.lookup_results(l, cx));
        ui::layer(
            div()
                .bg(t.scrim.opacity(0.6))
                .flex()
                .justify_center()
                .items_start()
                .pt(px(60.))
                .pb_4()
                .px_4()
                .child(card),
        )
    }
}

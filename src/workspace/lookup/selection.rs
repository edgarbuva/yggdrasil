use super::*;

#[derive(Default)]
pub(super) struct Selection {
    pub refs: Vec<Reference>,
    pub preview: Option<Vec<memory::Evidence>>,
    pub message: Option<String>,
    version: u64,
}

impl Selection {
    pub(super) fn add(&mut self, r: Reference) {
        if !self.refs.contains(&r) {
            self.refs.push(r);
            self.version += 1;
            self.preview = None;
            self.message = None;
        }
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&Reference) -> bool) {
        let before = self.refs.len();
        self.refs.retain(|r| keep(r));
        if self.refs.len() != before {
            self.version += 1;
            if let Some(items) = &mut self.preview {
                items.retain(|e| self.refs.contains(&e.reference));
            }
            let omitted = before - self.refs.len();
            self.message = Some(if self.refs.is_empty() {
                "Ya no queda evidencia vigente.".into()
            } else {
                format!("Se omitieron {omitted} fragmentos. Revisa la selección.")
            });
        }
    }

    fn remove(&mut self, r: &Reference) {
        self.retain(|item| item != r);
        self.message = None;
        if self.refs.is_empty() {
            self.preview = None;
        }
    }

    pub fn back(&mut self) {
        self.version += 1;
        self.preview = None;
        self.message = None;
    }
}

fn same_context(previous: &Option<memory::Result<Access>>, current: &Access) -> bool {
    matches!(previous,Some(Ok(old)) if old.same_context(current))
}

impl Workspace {
    pub(super) fn review_selection(&mut self, cx: &mut Context<Self>) {
        let Some(l) = &mut self.lookup else { return };
        let Some(session) = l.session.clone() else {
            return;
        };
        if l.selection.refs.is_empty() {
            return;
        }
        let field = l.field.clone();
        let refs = l.selection.refs.clone();
        l.selection.version += 1;
        let version = l.selection.version;
        l.selection.message = Some("Verificando citas…".into());
        cx.notify();
        let job = cx.background_executor().spawn(async move {
            let context = session.context(refs).wait()?;
            Ok::<_, memory::Error>((session.access()?, context))
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |v, cx| {
                let Some(l) = v
                    .lookup
                    .as_mut()
                    .filter(|l| l.field == field && l.selection.version == version)
                else {
                    return;
                };
                let s = &mut l.selection;
                match result {
                    Ok((access, context)) if same_context(&l.access, &access) => {
                        s.message = None;
                        s.retain(|r| context.fragments.iter().any(|e| &e.reference == r));
                        s.preview = Some(context.fragments);
                        l.access = Some(Ok(access));
                    }
                    _ => {
                        s.preview = None;
                        s.message =
                            Some("No se pudo verificar la selección. Vuelve a intentarlo.".into());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn mark_button(
        &self,
        l: &Lookup,
        r: &Reference,
        index: usize,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let selected = l.selection.refs.contains(r);
        let label = if selected { "Quitar" } else { "Añadir" };
        let r = r.clone();
        let t = theme::of(cx);
        div()
            .id(("mark-fragment", index))
            .role(Role::Button)
            .aria_label(label)
            .cursor_pointer()
            .rounded_md()
            .px_2()
            .py_1()
            .text_xs()
            .text_color(t.accent_text)
            .hover(|s| s.bg(t.accent_soft))
            .child(label)
            .on_mouse_down(MouseButton::Left, |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation()
            })
            .on_click(cx.listener(move |v, _, _, cx| {
                cx.stop_propagation();
                if let Some(l) = &mut v.lookup {
                    if selected {
                        l.selection.remove(&r)
                    } else {
                        l.selection.add(r.clone())
                    }
                    cx.notify();
                }
            }))
    }

    pub(super) fn selection_bar(&self, l: &Lookup, cx: &Context<Self>) -> Div {
        let s = &l.selection;
        let t = theme::of(cx);
        let preview = s.preview.is_some();
        div()
            .flex_none()
            .px_4()
            .pb_2()
            .flex()
            .flex_col()
            .gap_1()
            .when_some(s.message.clone(), |d, msg| {
                d.child(div().text_xs().text_color(t.muted).child(msg))
            })
            .when(!s.refs.is_empty() || preview, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .child(format!("Selección ({})", s.refs.len())),
                        )
                        .child(
                            ui::button(
                                "review",
                                if preview { "Volver" } else { "Revisar" },
                                ui::Kind::Plain,
                                true,
                                t,
                            )
                            .on_click(cx.listener(
                                move |v, _, _, cx| {
                                    if preview {
                                        if let Some(l) = &mut v.lookup {
                                            l.selection.back();
                                            cx.notify();
                                        }
                                    } else {
                                        v.review_selection(cx)
                                    }
                                },
                            )),
                        )
                        .when(!s.refs.is_empty(), |row| {
                            row.child(
                                ui::button("clear-selection", "Vaciar", ui::Kind::Plain, true, t)
                                    .on_click(cx.listener(|v, _, _, cx| {
                                        if let Some(l) = &mut v.lookup {
                                            l.selection.back();
                                            l.selection.refs.clear();
                                            l.selection.message = None;
                                            cx.notify();
                                        }
                                    })),
                            )
                        }),
                )
            })
    }

    pub(super) fn selection_view(
        &self,
        l: &Lookup,
        items: &[memory::Evidence],
        cx: &Context<Self>,
    ) -> Div {
        let t = theme::of(cx);
        let mut list = div()
            .id("citation-preview")
            .max_h(px(400.))
            .min_h_0()
            .overflow_y_scroll()
            .px_4();
        for (i, e) in items.iter().enumerate() {
            let Some(name) = l
                .access
                .as_ref()
                .and_then(|a| a.as_ref().ok())
                .and_then(|a| a.name(e.reference.vault))
            else {
                continue;
            };
            list = list.child(
                div()
                    .py_3()
                    .border_t_1()
                    .border_color(t.line)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .flex_1()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(e.title.clone()),
                            )
                            .child(self.mark_button(l, &e.reference, i, cx)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(t.muted)
                            .child(format!("{name} · {}", e.reference.path.display())),
                    )
                    .when(!e.section.is_empty(), |d| {
                        d.child(div().text_color(t.accent_text).child(e.section.clone()))
                    })
                    .child(div().mt_2().child(e.text.clone())),
            );
        }
        list
    }
}

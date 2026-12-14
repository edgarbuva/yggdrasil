use super::*;
use yggdrasil::memory::{self, Access, Results, Session};

const PAGE: usize = 40;

#[derive(Default)]
struct Search {
    revision: u64,
    pending: bool,
    result: Option<memory::Result<Results>>,
    limit: usize,
    more: bool,
}
impl Search {
    fn clear(&mut self) {
        self.revision += 1;
        self.pending = false;
        self.result = None;
        self.more = false;
        self.limit = PAGE;
    }
    fn begin(&mut self, text: &str) -> Option<u64> {
        self.clear();
        self.pending = text.chars().any(char::is_alphanumeric);
        self.pending.then_some(self.revision)
    }
    fn complete(&mut self, revision: u64, result: memory::Result<Results>) {
        if self.revision == revision && self.pending {
            self.pending = false;
            self.result = Some(result.map(|mut r| {
                self.more = r.hits.len() > self.limit;
                r.hits.truncate(self.limit);
                r
            }));
        }
    }
}

pub(super) struct Lookup {
    field: Entity<input::TextInput>,
    previous: Option<FocusHandle>,
    session: Option<Session>,
    search: Search,
    scroll: ScrollHandle,
    _edits: Subscription,
    access: Option<memory::Result<Access>>,
}

impl Workspace {
    pub(super) fn open_lookup(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.blocked() || self.lookup.is_some() || self.prompt.is_some() {
            return;
        }
        self.menu = None;
        self.explorer.dismiss();
        let field = cx.new(|cx| {
            let mut f = input::new(cx);
            f.placeholder = "Buscar en las notas guardadas".into();
            f.bare = true;
            f
        });
        let previous = w.focused(cx);
        w.focus(&field.read(cx).focus_handle(cx), cx);
        let session = memory::local().map(|engine| engine.activate(self.vault.id));
        let edits = cx.subscribe(&field, |v, field, _: &input::Edited, cx| {
            if let Some(l) = v.lookup.as_mut().filter(|l| l.field == field) {
                l.search.clear();
                cx.notify();
            }
        });
        self.lookup = Some(Lookup {
            session: session.clone(),
            search: Search::default(),
            scroll: ScrollHandle::new(),
            _edits: edits,
            field: field.clone(),
            previous,
            access: None,
        });
        let task = cx
            .background_executor()
            .spawn(async move { session.ok_or(memory::Error::Stopped)?.access() });
        cx.spawn(async move |this, cx| {
            let access = task.await;
            this.update(cx, |v, cx| {
                if let Some(l) = v.lookup.as_mut().filter(|l| l.field == field) {
                    let submit = l.search.pending && access.is_ok();
                    l.search.pending = false;
                    l.access = Some(access);
                    if submit {
                        v.submit_lookup(cx);
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn submit_lookup(&mut self, cx: &mut Context<Self>) {
        self.request_page(PAGE, cx);
    }

    fn request_page(&mut self, limit: usize, cx: &mut Context<Self>) {
        let Some(l) = self.lookup.as_mut() else {
            return;
        };
        if l.access.is_none() {
            l.search.begin(&l.field.read(cx).content);
            cx.notify();
            return;
        }
        let (Some(session), Some(Ok(access))) = (l.session.clone(), l.access.as_ref()) else {
            return;
        };
        let field = l.field.clone();
        let text = field.read(cx).content.to_string();
        cx.notify();
        let Some(revision) = l.search.begin(&text) else {
            return;
        };
        l.search.limit = limit;
        if limit == PAGE {
            l.scroll = ScrollHandle::new();
        }
        let access = access.clone();
        let job = cx.background_executor().spawn(async move {
            let current = session.access()?;
            if !access.same_context(&current) {
                return Err(memory::Error::Stale);
            }
            let result = session.search(text, limit + 1).wait();
            let after = session.access()?;
            if !current.same_context(&after) {
                return Err(memory::Error::Stale);
            }
            let result = result.map(|mut r| {
                r.hits.retain(|h| after.name(h.reference.vault).is_some());
                r
            });
            Ok((after, result))
        });
        cx.spawn(async move |this, cx| {
            let response = job.await;
            this.update(cx, |v, cx| {
                let Some(l) = v
                    .lookup
                    .as_mut()
                    .filter(|l| l.field == field && l.search.revision == revision)
                else {
                    return;
                };
                match response {
                    Ok((access, result)) => {
                        l.access = Some(Ok(access));
                        l.search.complete(revision, result);
                        if limit > PAGE {
                            l.scroll.scroll_to_item(limit - PAGE);
                        }
                    }
                    Err(e) => {
                        l.search.clear();
                        l.access = Some(Err(e));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn close_lookup(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(l) = self.lookup.take() {
            w.focus(l.previous.as_ref().unwrap_or(&self.focus), cx);
            cx.notify();
        }
    }

    pub(super) fn lookup_key(
        &mut self,
        key: &Keystroke,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match key.key.as_str() {
            "escape" => self.close_lookup(w, cx),
            "enter"
                if key.modifiers.secondary(cx)
                    && self.lookup.as_ref().is_some_and(|l| l.search.more) =>
            {
                let limit = self.lookup.as_ref().unwrap().search.limit;
                self.request_page(limit + PAGE, cx);
            }
            "enter" => self.submit_lookup(cx),
            "tab" => {}
            _ => return false,
        }
        true
    }

    fn lookup_results(&self, l: &Lookup, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let message = |text: &'static str| div().px_4().pb_3().text_color(t.muted).child(text);
        let Some(Ok(access)) = &l.access else {
            return div();
        };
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
            Some(Ok(r)) if r.hits.is_empty() => {
                return message("Sin resultados verificables. Prueba con otros términos.");
            }
            Some(Ok(r)) => r,
        };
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
                .flex_none()
                .rounded_lg()
                .p_3()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_xs().text_color(t.muted).child(path))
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
            .when(l.search.more, |d| {
                d.child(
                    ui::button("more-memory", "Mostrar más", ui::Kind::Plain, true, t)
                        .on_click(cx.listener(move |v, _, _, cx| v.request_page(limit + PAGE, cx))),
                )
                .child(ui::keys("Intro"))
            });
        div().flex().flex_col().min_h_0().child(list).child(footer)
    }

    pub(super) fn lookup_view(&self, l: &Lookup, cx: &Context<Self>) -> Div {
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
            .rounded_xl()
            .border_1()
            .border_color(t.line)
            .text_sm()
            .on_mouse_down_out(cx.listener(|v, _, w, cx| v.close_lookup(w, cx)))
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
                            .on_click(cx.listener(|v, _, w, cx| v.close_lookup(w, cx))),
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
            .child(self.lookup_results(l, cx));
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(t.scrim.opacity(0.6))
            .flex()
            .justify_center()
            .items_start()
            .pt(px(60.))
            .pb_4()
            .px_4()
            .child(card)
    }
}

#[cfg(test)]
mod tests {
    use super::{Search, memory};
    #[test]
    fn stale_responses_cannot_replace_newer_or_cleared_queries() {
        let mut s = Search::default();
        let first = s.begin("uno").unwrap();
        let second = s.begin("dos").unwrap();
        s.complete(second, Err(memory::Error::Stopped));
        s.complete(first, Err(memory::Error::Denied));
        assert!(matches!(s.result, Some(Err(memory::Error::Stopped))));
        let third = s.begin("á").unwrap();
        assert!(s.begin(" --- !").is_none());
        s.complete(third, Err(memory::Error::Stopped));
        assert!(s.result.is_none() && !s.pending);
    }
}

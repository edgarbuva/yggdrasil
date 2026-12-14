use super::*;
use yggdrasil::memory::{self, Access, Results, Session};

const PAGE: usize = 40;

#[derive(Default)]
struct Search {
    revision: u64,
    pending: bool,
    result: Option<memory::Result<Results>>,
}
impl Search {
    fn clear(&mut self) {
        self.revision += 1;
        self.pending = false;
        self.result = None;
    }
    fn begin(&mut self, text: &str) -> Option<u64> {
        self.clear();
        self.pending = text.chars().any(char::is_alphanumeric);
        self.pending.then_some(self.revision)
    }
    fn complete(&mut self, revision: u64, result: memory::Result<Results>) {
        if self.revision == revision && self.pending {
            self.pending = false;
            self.result = Some(result);
        }
    }
}

pub(super) struct Lookup {
    field: Entity<input::TextInput>,
    previous: Option<FocusHandle>,
    session: Option<Session>,
    search: Search,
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
        let access = access.clone();
        let job = cx.background_executor().spawn(async move {
            let current = session.access()?;
            if !access.same_context(&current) {
                return Err(memory::Error::Stale);
            }
            let result = session.search(text, PAGE).wait();
            let after = session.access()?;
            if !current.same_context(&after) {
                return Err(memory::Error::Stale);
            }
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
            "enter" => self.submit_lookup(cx),
            "tab" => {}
            _ => return false,
        }
        true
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
        let status = if l.search.pending {
            "Buscando…".to_owned()
        } else {
            match &l.search.result {
                Some(Ok(r)) => format!("{} coincidencias", r.hits.len()),
                Some(Err(_)) => "Falló la consulta".into(),
                None => "Intro para buscar".into(),
            }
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
            .child(div().px_4().pb_3().text_color(t.muted).child(status));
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

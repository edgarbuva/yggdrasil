use super::*;
use yggdrasil::memory::{self, Access};

pub(super) struct Lookup {
    field: Entity<input::TextInput>,
    previous: Option<FocusHandle>,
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
        self.lookup = Some(Lookup {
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
                    l.access = Some(access);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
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
            );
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

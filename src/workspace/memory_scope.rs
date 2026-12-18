use super::*;

#[derive(Default)]
pub(super) struct Prompt {
    choice: Scope,
    error: Option<String>,
}

impl Prompt {
    pub fn for_vault(vault: &Vault) -> Option<Self> {
        vault.pending().then(Self::default)
    }
}

impl Workspace {
    pub(crate) fn refresh_registration(&mut self, records: &[Vault], cx: &mut Context<Self>) {
        self.explorer.privacy.invalidate();
        self.refresh_lookup(records);
        if let Some(list) = &mut self.explorer.vaults {
            *list = records.to_vec();
        }
        if let Some(current) = records
            .iter()
            .find(|v| v.id == self.vault.id && v.path == self.vault.path)
        {
            self.vault = current.clone();
        } else {
            self.vault.revoke();
        }
        if !self.vault.pending() {
            self.prompt = None;
        }
        if self.explorer.maintenance.is_some() {
            self.inspect_memory(false, cx);
        }
        self.load_badges(cx);
        cx.notify();
    }

    pub(super) fn scope_key(
        &mut self,
        key: &Keystroke,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.prompt.is_none() {
            return false;
        }
        if !self.explorer.busy {
            match key.key.as_str() {
                "escape" => self.defer_scope(w, cx),
                "enter" => self.save_scope(cx),
                _ => {}
            }
        }
        true
    }

    fn defer_scope(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.prompt = None;
        w.focus(&self.focus, cx);
        cx.notify();
    }

    fn save_scope(&mut self, cx: &mut Context<Self>) {
        let Some(prompt) = &self.prompt else { return };
        if self.explorer.busy {
            return;
        }
        self.explorer.busy = true;
        let choice = prompt.choice;
        let vault = self.vault.clone();
        let task = cx
            .background_executor()
            .spawn(async move { storage::confirm_scope(&storage::registry()?, &vault, choice) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |v, cx| {
                v.explorer.busy = false;
                match result {
                    Ok(vault) => {
                        v.vault = vault;
                        v.prompt = None;
                    }
                    Err(e) => {
                        if let Some(prompt) = &mut v.prompt {
                            prompt.error = Some(format!("No se pudo guardar el contexto. {e}"));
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

    pub(super) fn scope_dialog(&self, prompt: &Prompt, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let overlay = div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(t.scrim)
            .flex()
            .items_center()
            .justify_center();
        let card = div().id("scope-card").overflow_y_scroll().max_h_full()
            .w(px(470.)).max_w_full().rounded(t.round(12.)).bg(t.raised).p_6().text_sm()
            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD)
                .child(format!("Configurar «{}»", label(&self.vault.path))))
            .child(div().text_color(t.muted).mt_1().mb_4()
                .child("Esta bóveda se creó antes de elegir un contexto. Si lo aplazas, podrás editar tus notas sin usar la memoria."))
            .when_some(prompt.error.clone(), |d,e| d.child(div().text_color(t.danger).child(e)));
        if self.explorer.busy {
            return overlay.child(card.child("Guardando…"));
        }
        let choices = scope::options(
            prompt.choice,
            |v, choice| {
                if let Some(p) = &mut v.prompt {
                    p.choice = choice;
                }
            },
            cx,
        );
        let later = div()
            .id("later")
            .rounded(t.round(6.))
            .px_3()
            .py_2()
            .cursor_pointer()
            .hover(|s| s.bg(t.hover))
            .child("Más tarde")
            .on_click(cx.listener(|v, _, w, cx| v.defer_scope(w, cx)));
        let confirm = div()
            .id("confirm-scope")
            .rounded(t.round(6.))
            .bg(t.accent)
            .text_color(t.on_accent)
            .px_3()
            .py_2()
            .cursor_pointer()
            .hover(|s| s.opacity(0.85))
            .child("Confirmar contexto")
            .on_click(cx.listener(|v, _, _, cx| v.save_scope(cx)));
        let actions = div()
            .mt_4()
            .flex()
            .justify_end()
            .gap_2()
            .child(later)
            .child(confirm);
        overlay.child(card.child(choices).child(actions))
    }
}

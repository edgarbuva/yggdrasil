use super::*;
use yggdrasil::memory::{self, Participation};

#[derive(Default)]
pub(super) struct Privacy {
    pub dialog: Option<Dialog>,
    inspection: u64,
    inspected: Option<Participation>,
    saving: bool,
}

pub(super) enum Dialog {
    Rule(PathBuf, bool),
}

fn description(state: &Participation) -> String {
    match state {
        Participation::Enabled => "Participa en la memoria".into(),
        Participation::Explicit => "Exclusión propia".into(),
        Participation::Inherited(p) => format!("Excluida por {}", p.display()),
        Participation::Nested => "Pertenece a otra bóveda".into(),
        Participation::Suspended => "Cambio de contexto pendiente · memoria suspendida".into(),
        Participation::Unavailable => "Memoria no disponible".into(),
    }
}

impl Workspace {
    pub(super) fn inspect_source(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let id = self.vault.id;
        let root = self.vault.path.clone();
        self.explorer.privacy.inspected = None;
        self.explorer.privacy.inspection += 1;
        let inspection = self.explorer.privacy.inspection;
        let job = cx.background_executor().spawn(async move {
            let state = storage::registry()
                .and_then(|file| storage::load(&file))
                .ok()
                .filter(|all| all.iter().any(|v| v.id == id && v.path == root))
                .and_then(|all| {
                    path.strip_prefix(&root)
                        .ok()
                        .map(|rel| memory::participation(&all, id, rel))
                })
                .unwrap_or(Participation::Unavailable);
            (path, state)
        });
        cx.spawn(async move |this, cx| {
            let (path, state) = job.await;
            this.update(cx, |v, cx| {
                if v.explorer.privacy.inspection == inspection
                    && v.vault.id == id
                    && v.explorer.context.as_ref().is_some_and(|m| m.path == path)
                {
                    v.explorer.privacy.inspected = Some(state);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn source_actions(&self, path: &Path, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let privacy = &self.explorer.privacy;
        let mut row = div().px_2().py_1().text_xs().text_color(t.muted);
        if privacy.saving {
            return row.child("Guardando regla…");
        }
        let Some(state) = &privacy.inspected else {
            return row.child("Consultando participación…");
        };
        row = row.child(description(state));
        let Ok(rel) = path.strip_prefix(&self.vault.path) else {
            return row;
        };
        let rel = rel.to_owned();
        if matches!(state, Participation::Enabled) {
            row = row.child(
                ui::menu_item("exclude", "tree", "Excluir de memoria", t).on_click(cx.listener(
                    move |v, _, _, cx| {
                        v.explorer.context = None;
                        v.explorer.privacy.dialog = Some(Dialog::Rule(rel.clone(), true));
                        cx.notify();
                    },
                )),
            );
        }
        row
    }

    pub(super) fn privacy_dialog(&self, dialog: &Dialog, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let Dialog::Rule(path, exclude) = dialog;
        let (title, action) = if *exclude {
            ("¿Excluir de la memoria?", "Excluir")
        } else {
            ("¿Retirar esta regla?", "Retirar regla")
        };
        let card=div().child(ui::heading(title)).child(path.display().to_string())
            .child(div().text_color(t.muted).child("La regla se aplica a esta ruta y sus descendientes. Los archivos seguirán disponibles para editar y buscar."))
            .child(div().flex().justify_end().gap_2()
                .child(ui::button("cancel-rule","Cancelar",ui::Kind::Plain,true,t).on_click(cx.listener(|v,_,_,cx|{
                    v.explorer.privacy.dialog=None;cx.notify();
                })))
                .child(ui::button("save-rule",action,ui::Kind::Primary,true,t).on_click(cx.listener(|v,_,_,cx|v.persist_rule(cx)))));
        ui::modal("rule", title, card, t)
    }

    fn persist_rule(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Rule(path, exclude)) = self.explorer.privacy.dialog.take() else {
            return;
        };
        let Some(engine) = memory::local() else {
            self.explorer.error = Some("Motor no disponible. No se guardó la regla.".into());
            cx.notify();
            return;
        };
        let id = self.vault.id;
        self.explorer.privacy.saving = true;
        self.explorer.error = None;
        cx.notify();
        let request = engine.exclude(id, path, exclude);
        let saved = cx
            .background_executor()
            .spawn(async move { request.persisted() });
        cx.spawn(async move |this, cx| {
            let result = saved.await;
            let Ok(Some(job)) = this.update(cx, |v, cx| {
                if v.vault.id != id {
                    return None;
                }
                v.explorer.privacy.saving = false;
                if let Some(m) = &v.explorer.context {
                    v.inspect_source(m.path.clone(), cx);
                }
                cx.notify();
                match result {
                    Ok((records, job)) => {
                        v.refresh_registration(&records, cx);
                        v.announce(
                            if exclude {
                                "Exclusión guardada."
                            } else {
                                "Regla retirada."
                            },
                            cx,
                        );
                        Some(job)
                    }
                    Err(e) => {
                        v.explorer.error = Some(format!("No se guardó la regla. {e}"));
                        None
                    }
                }
            }) else {
                return;
            };
            if cx
                .background_executor()
                .spawn(async move { job.wait() })
                .await
                .is_err()
            {
                this.update(cx, |v, cx| {
                    if v.vault.id == id {
                        v.explorer.error =
                            Some("Regla guardada. Actualización del índice pendiente.".into());
                        cx.notify();
                    }
                })
                .ok();
            }
        })
        .detach();
    }
}

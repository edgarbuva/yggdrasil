use super::*;

pub(super) struct Dialog {
    vault: Vault,
    choice: Scope,
    error: Option<String>,
}

impl Home {
    pub(super) fn review_change(&mut self, path: PathBuf) {
        if let Some(v) = self.vaults.iter().find(|v| v.path == path)
            && let Some(choice) = v.destination.or(v.scope())
        {
            self.change = Some(Dialog {
                vault: v.clone(),
                choice,
                error: None,
            });
        }
    }

    pub(super) fn change_dialog(&self, d: &Dialog, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let v = &d.vault;
        let current = v.scope().unwrap();
        let retry = v.destination.is_some();
        let mut card = div()
            .child(ui::heading(format!(
                "Cambiar contexto de «{}»",
                v.path.file_name().unwrap_or_default().to_string_lossy()
            )))
            .child(
                div()
                    .text_color(t.muted)
                    .child(v.path.display().to_string()),
            )
            .child(format!("Contexto actual: {}", current.label()));
        if self.busy {
            card = card.child(format!(
                "Cambiando a {}… Puedes seguir editando tus notas.",
                d.choice.label()
            ));
        } else {
            if retry {
                let destination = d.choice.label();
                card = card.child(format!(
                    "Cambio pendiente a {destination}. La memoria está suspendida hasta completar la operación."
                ));
            } else {
                card = card.child(scope::options(
                    d.choice,
                    |home: &mut Home, value| {
                        if let Some(dialog) = &mut home.change {
                            dialog.choice = value;
                            dialog.error = None;
                        }
                    },
                    cx,
                ));
            }
            if current != d.choice {
                let warning = match d.choice {
                    Scope::Global => {
                        "Las notas habilitadas podrán aparecer en las consultas de todas las bóvedas globales de este equipo."
                    }
                    Scope::Isolated => {
                        "Otras bóvedas dejarán de encontrar estas memorias. Esta bóveda dejará de consultar fuentes globales."
                    }
                };
                card = card.child(div().text_color(t.accent_text).child(warning));
            }
            card = card
                .when_some(d.error.clone(), |c, msg| {
                    c.child(div().text_color(t.danger).child(msg))
                })
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(self.action(
                            if retry { "Cerrar" } else { "Cancelar" },
                            ui::Kind::Plain,
                            true,
                            cx,
                            |h, _, _| h.change = None,
                        ))
                        .child(self.action(
                            if retry {
                                "Reintentar"
                            } else if d.choice == Scope::Global {
                                "Confirmar y compartir"
                            } else {
                                "Confirmar cambio"
                            },
                            ui::Kind::Primary,
                            current != d.choice,
                            cx,
                            |h, _, cx| h.apply_change(cx),
                        )),
                );
        }
        ui::modal("change-scope", "Cambiar contexto de memoria", card, t)
    }

    fn apply_change(&mut self, cx: &mut Context<Self>) {
        let Some(d) = &self.change else { return };
        let vault = d.vault.clone();
        let choice = d.choice;
        if vault.scope() == Some(choice) {
            return;
        }
        self.busy = true;
        for handle in cx.windows() {
            if let Some(work) = handle.downcast::<workspace::Workspace>() {
                work.update(cx, |v, _, cx| v.invalidate_lookup(vault.id, cx))
                    .ok();
            }
        }
        let path = vault.path.clone();
        let task = cx.background_executor().spawn(async move {
            let file = storage::registry()?;
            let result = yggdrasil::memory::change_scope(&file, &vault, choice);
            let records = storage::load(&file).map_err(|e| match &result {
                Err(cause) => std::io::Error::other(format!("{cause} {e}")),
                Ok(()) => e,
            })?;
            Ok::<_, std::io::Error>((records, result))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            if let Ok((records, _)) = &result {
                cx.update(|cx| {
                    for handle in cx.windows() {
                        if let Some(work) = handle.downcast::<workspace::Workspace>() {
                            work.update(cx, |v, _, cx| v.refresh_registration(records, cx))
                                .ok();
                        }
                    }
                });
            }
            this.update(cx, |home, cx| {
                home.busy = false;
                match result {
                    Ok((records, outcome)) => {
                        home.vaults = records;
                        if let Err(e) = outcome {
                            home.review_change(path);
                            if let Some(d) = &mut home.change {
                                d.error = Some(e.to_string());
                            }
                        } else {
                            home.change = None;
                        }
                    }
                    Err(e) => {
                        if let Some(d) = &mut home.change {
                            d.error = Some(format!("No se pudo verificar el registro. {e}"))
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

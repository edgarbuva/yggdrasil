use super::*;
use yggdrasil::memory::{self, Health, IndexScope, Operation, Phase, Target};

pub(super) struct Panel {
    id: uuid::Uuid,
    confirm: Option<IndexScope>,
    pending: bool,
    inspection: Option<memory::Result<(IndexScope, Health)>>,
}

fn scan_label(report: &memory::Report) -> String {
    let operation = if report.operation == Operation::Rebuild {
        "Reconstrucción"
    } else {
        "Actualización"
    };
    let state = match report.phase {
        Phase::Running => "en curso",
        Phase::Finished => "completada",
        Phase::Failed if report.counts.values().any(|(_, ok)| !*ok) => "con cobertura incompleta",
        Phase::Failed => "fallida",
    };
    format!("{operation} {state}")
}

fn unavailable(error: &memory::Error) -> &'static str {
    match error {
        memory::Error::Stopped => {
            "El motor local no pudo iniciarse. Puedes seguir editando y guardando."
        }
        memory::Error::Suspended => {
            "Cambio de contexto pendiente. Reinténtalo desde el administrador de bóvedas."
        }
        memory::Error::Pending => "Elige un contexto de memoria en el administrador.",
        memory::Error::Denied => "La bóveda ya no está autorizada. Revisa el registro.",
        _ => "No se pudo verificar el registro. Revisa el acceso a las bóvedas.",
    }
}

impl Workspace {
    pub(super) fn open_maintenance(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.blocked() || self.lookup.is_some() {
            return;
        }
        self.explorer.dismiss();
        self.menu = None;
        w.focus(&self.focus, cx);
        self.inspect_memory(false, cx);
    }

    pub(super) fn pause_maintenance(&mut self, id: uuid::Uuid, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.explorer.maintenance {
            p.id = uuid::Uuid::new_v4();
            p.inspection = Some(Err(if self.vault.id == id {
                memory::Error::Suspended
            } else {
                memory::Error::Stale
            }));
            cx.notify();
        }
    }

    pub(super) fn inspect_memory(&mut self, restart: bool, cx: &mut Context<Self>) {
        let id = uuid::Uuid::new_v4();
        self.explorer.maintenance = Some(Panel {
            id,
            confirm: None,
            pending: false,
            inspection: None,
        });
        cx.notify();
        let owner = self.vault.clone();
        let mut engine = self.engine.clone();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            if restart && engine.is_none() {
                executor.spawn(async { memory::start_local() }).await;
                engine = memory::local().cloned();
            }
            loop {
                let probe = engine.clone();
                let owner = owner.clone();
                let result = executor
                    .spawn(async move { probe.ok_or(memory::Error::Stopped)?.inspect(&owner) })
                    .await;
                if !this
                    .update(cx, |v, cx| {
                        let Some(panel) = v.explorer.maintenance.as_mut().filter(|p| p.id == id)
                        else {
                            return false;
                        };
                        v.engine = engine.clone();
                        if !matches!(&result,Ok((current,_)) if panel.confirm.as_ref()==Some(current)){panel.confirm=None;}
                        panel.inspection = Some(result);
                        cx.notify();
                        engine.is_some()
                    })
                    .unwrap_or(false)
                {
                    break;
                }
                executor.timer(Duration::from_millis(800)).await;
                if !this
                    .update(cx, |v, _| {
                        v.explorer.maintenance.as_ref().is_some_and(|p| p.id == id)
                    })
                    .unwrap_or(false)
                {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn close_maintenance(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.explorer.maintenance = None;
        w.focus(&self.focus, cx);
        cx.notify();
    }

    fn confirm_rebuild(&mut self, scope: Option<IndexScope>, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.explorer.maintenance {
            panel.confirm = scope;
            cx.notify();
        }
    }

    fn run_maintenance(&mut self, scope: IndexScope, op: Operation, cx: &mut Context<Self>) {
        let (Some(engine), Some(panel)) = (&self.engine, &mut self.explorer.maintenance) else {
            return;
        };
        if panel.pending || !matches!(&panel.inspection,Some(Ok((current,_))) if current==&scope) {
            return;
        }
        if op == Operation::Rebuild && panel.confirm.take().as_ref() != Some(&scope) {
            return;
        }
        panel.pending = true;
        let target = scope.target;
        let id = panel.id;
        let job = engine.maintain(scope, op);
        let wait = cx.background_executor().spawn(async move { job.wait() });
        cx.spawn(async move |this, cx| {
            if wait.await.is_ok() && op == Operation::Rebuild {
                cx.update(|cx| {
                    for window in cx.windows() {
                        if let Some(work) = window.downcast::<Workspace>() {
                            work.update(cx, |v, _, cx| v.replaced_index(target, cx))
                                .ok();
                        }
                    }
                });
            }
            let _ = this.update(cx, |v, cx| {
                if v.explorer.maintenance.as_ref().is_some_and(|p| p.id == id) {
                    v.inspect_memory(false, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn index_diagnostics(&self, scope: &IndexScope, health: Health, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let Some(engine) = &self.engine else {
            return div();
        };
        let status = engine.status(scope.target);
        let title = match scope.target {
            Target::Global => format!("Índice global compartido · {} bóvedas", scope.sources.len()),
            Target::Isolated(id) => format!("Índice aislado · {id}"),
        };
        let mut body = div().flex().flex_col().gap_2().child(title);
        if let Some(report) = &status.scan {
            body = body.child(scan_label(report));
        }
        if engine
            .rejected(Some(scope.owner))
            .or_else(|| engine.rejected(None))
            .is_some()
        {
            body = body.child(ui::problem(
                "Una operación no pudo iniciarse. Comprueba el registro y vuelve a intentarlo.",
                t,
            ));
        }
        body = match health {
            Health::Ready => body.child(
                div()
                    .text_xs()
                    .text_color(t.muted)
                    .child("Índice local disponible"),
            ),
            Health::Missing => body.child(ui::problem(
                "Falta el índice local. Actualiza desde Markdown.",
                t,
            )),
            Health::Unavailable => body.child(ui::problem(
                "No se puede leer el índice. Comprueba los permisos o reconstruye desde Markdown.",
                t,
            )),
        };
        for (id, name) in &scope.sources {
            let count = status.scan.as_ref().and_then(|s| s.counts.get(id));
            let note = match count {
                Some((n, true)) => format!("{n} notas"),
                Some((n, false)) => format!("{n} notas · incompleta"),
                None => "Sin recuento".into(),
            };
            let mut row = div()
                .flex()
                .flex_col()
                .gap_1()
                .border_t_1()
                .border_color(t.line)
                .pt_2()
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                        .child(div().text_xs().text_color(t.muted).child(note)),
                );
            if let Some(phase) = status.writes.get(id) {
                let message = match phase {
                    Phase::Running => "Indexando cambios…",
                    Phase::Finished => "Último cambio procesado",
                    Phase::Failed => {
                        "El cambio en disco se conservó. Falló la indexación. Actualiza la memoria."
                    }
                };
                row = row.child(
                    div()
                        .text_xs()
                        .text_color(if *phase == Phase::Failed {
                            t.danger
                        } else {
                            t.muted
                        })
                        .child(message),
                );
            }
            body = body.child(row);
        }
        body
    }

    pub(super) fn maintenance_view(&self, p: &Panel, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let title = "Estado de memoria";
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .child(ui::heading(title))
            .child(
                ui::icon_button("close-status", "close", "Cerrar", Some("Esc".into()), t)
                    .on_click(cx.listener(|v, _, w, cx| v.close_maintenance(w, cx))),
            );
        let mut content = div().id("status-body").max_h(px(178.)).overflow_y_scroll();
        let mut actions = div().flex().justify_end().gap_2();
        match &p.inspection {
            None => content = content.child("Verificando el índice…"),
            Some(Err(error)) => {
                content = content.child(ui::problem(unavailable(error), t));
                if matches!(error, memory::Error::Stopped) {
                    actions = actions.child(
                        ui::button(
                            "restart-engine",
                            "Reintentar inicio",
                            ui::Kind::Primary,
                            true,
                            t,
                        )
                        .on_click(cx.listener(|v, _, _, cx| v.inspect_memory(true, cx))),
                    );
                } else {
                    actions = actions.child(
                        ui::button(
                            "manager-from-status",
                            "Administrar bóvedas",
                            ui::Kind::Plain,
                            true,
                            t,
                        )
                        .on_click(cx.listener(|v, _, w, cx| {
                            v.close_maintenance(w, cx);
                            v.manage(w, cx)
                        })),
                    );
                }
            }
            Some(Ok((scope, health))) => {
                content = content.child(self.index_diagnostics(scope, *health, cx));
                let scan = self
                    .engine
                    .as_ref()
                    .and_then(|e| e.status(scope.target).scan);
                if p.pending || scan.as_ref().is_some_and(|r| r.phase == Phase::Running) {
                    actions = actions.child("Mantenimiento en curso…");
                } else if p.confirm.as_ref() == Some(scope) {
                    let impact = match scope.target {
                        Target::Global => {
                            format!("todas las bóvedas globales ({})", scope.sources.len())
                        }
                        Target::Isolated(id) => format!("solo la bóveda aislada {id}"),
                    };
                    content=div().id("confirm-body").max_h(px(178.)).overflow_y_scroll()
                        .child(format!("Se sustituirá el índice de {impact} desde Markdown guardado. Se respetarán las exclusiones y se descartarán las referencias anteriores. Las notas se conservarán."));
                    let selected = scope.clone();
                    actions = actions
                        .child(
                            ui::button("cancel-rebuild", "Cancelar", ui::Kind::Plain, true, t)
                                .on_click(cx.listener(|v, _, _, cx| v.confirm_rebuild(None, cx))),
                        )
                        .child(
                            ui::button(
                                "accept-rebuild",
                                "Confirmar reconstrucción",
                                ui::Kind::Primary,
                                true,
                                t,
                            )
                            .on_click(cx.listener(
                                move |v, _, _, cx| {
                                    v.run_maintenance(selected.clone(), Operation::Rebuild, cx)
                                },
                            )),
                        );
                } else {
                    let selected = scope.clone();
                    let label = if scan.as_ref().is_some_and(|r| {
                        r.operation == Operation::Rebuild && r.phase == Phase::Failed
                    }) {
                        "Reintentar reconstrucción"
                    } else {
                        "Reconstruir"
                    };
                    actions = actions.child(
                        ui::button("rebuild-index", label, ui::Kind::Plain, true, t).on_click(
                            cx.listener(move |v, _, _, cx| {
                                v.confirm_rebuild(Some(selected.clone()), cx)
                            }),
                        ),
                    );
                    let selected = scope.clone();
                    let label = if scan.as_ref().is_some_and(|r| {
                        r.operation == Operation::Refresh && r.phase == Phase::Failed
                    }) {
                        "Reintentar actualización"
                    } else {
                        "Actualizar"
                    };
                    actions = actions.child(
                        ui::button("refresh-index", label, ui::Kind::Primary, true, t).on_click(
                            cx.listener(move |v, _, _, cx| {
                                v.run_maintenance(selected.clone(), Operation::Refresh, cx)
                            }),
                        ),
                    );
                }
            }
        }
        let card = div()
            .child(header)
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label(&self.vault.path)),
            )
            .child(content)
            .child(actions);
        ui::modal("memory-panel", title, card, t)
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "windows")))]
mod tests {
    #[test]
    #[ignore = "requires a graphical desktop and a dedicated GPUI event loop"]
    fn cancel_rebuild_in_workspace() {
        use super::*;
        use std::fs;
        use yggdrasil::storage::{self, Scope};
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("vaults.json");
        let vault = Vault::new(dir.path().join("A"), Scope::Global);
        fs::create_dir(&vault.path).unwrap();
        storage::register(&file, &vault).unwrap();
        let (engine, _) = memory::Engine::start(file.clone()).unwrap();
        engine.refresh(vault.id).wait().unwrap();
        let db = dir.path().join("memory/global.db");
        let data = fs::read(&db).unwrap();
        let registry = fs::read(&file).unwrap();
        let observer = engine.clone();
        let (done, completed) = std::sync::mpsc::channel();
        gpui_platform::application()
            .with_assets(crate::assets::Assets)
            .run(move |cx| {
                theme::init(cx);
                motion::sync(cx);
                let opening = cx.open_window(
                    WindowOptions {
                        show: false,
                        focus: false,
                        ..Default::default()
                    },
                    move |_, cx| {
                        cx.new(|cx| Workspace::new(vault, vec![], cx.focus_handle(), 264., false))
                    },
                );
                cx.spawn(async move |cx| {
                    let handle = opening.await.unwrap();
                    handle
                        .update(cx, |v, w, cx| {
                            v.engine = Some(engine);
                            v.open_maintenance(w, cx);
                        })
                        .unwrap();
                    for _ in 0..200 {
                        cx.background_executor()
                            .timer(Duration::from_millis(25))
                            .await;
                        if handle
                            .update(cx, |v, w, cx| {
                                let panel = v.explorer.maintenance.as_ref().unwrap();
                                let Some(Ok((scope, _))) = &panel.inspection else {
                                    return false;
                                };
                                let scope = scope.clone();
                                v.confirm_rebuild(Some(scope.clone()), cx);
                                v.confirm_rebuild(None, cx);
                                v.run_maintenance(scope, Operation::Rebuild, cx);
                                assert!(!v.explorer.maintenance.as_ref().unwrap().pending);
                                v.close_maintenance(w, cx);
                                true
                            })
                            .unwrap()
                        {
                            done.send(()).unwrap();
                            break;
                        }
                    }
                    cx.update(|cx| cx.quit());
                })
                .detach();
            });
        completed.try_recv().unwrap();
        assert_eq!(
            observer.status(Target::Global).scan.unwrap().operation,
            Operation::Refresh
        );
        assert_eq!(fs::read(db).unwrap(), data);
        assert_eq!(fs::read(file).unwrap(), registry);
    }
}

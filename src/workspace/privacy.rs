use super::*;
use yggdrasil::memory::{self, Participation};

enum Retry {
    Cleanup,
    Refresh(memory::IndexScope),
}

#[derive(Default)]
pub(super) struct Privacy {
    pub dialog: Option<Dialog>,
    inspection: u64,
    inspected: Option<Participation>,
    saving: bool,
    retry: Option<Retry>,
    verified: Option<bool>,
    badges: Option<HashMap<PathBuf, Participation>>,
    revision: u64,
}

pub(super) enum Dialog {
    Rule(PathBuf, bool),
    Move(PathBuf, PathBuf),
    List,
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
    pub(super) fn registry_file(&self) -> impl FnOnce() -> io::Result<PathBuf> + use<> {
        let path = self.engine.as_ref().map(|e| e.registry_path().to_owned());
        move || path.map_or_else(storage::registry, Ok)
    }

    pub(super) fn inspect_source(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let id = self.vault.id;
        let root = self.vault.path.clone();
        self.explorer.privacy.inspected = None;
        self.explorer.privacy.inspection += 1;
        let inspection = self.explorer.privacy.inspection;
        let registry = self.registry_file();
        let job = cx.background_executor().spawn(async move {
            let state = registry()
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
        if matches!(
            state,
            Participation::Enabled | Participation::Explicit | Participation::Inherited(_)
        ) {
            let exclude = *state != Participation::Explicit;
            let action = match state {
                Participation::Explicit => "Retirar exclusión",
                Participation::Inherited(_) => "Añadir regla propia",
                _ => "Excluir de memoria",
            };
            row = row.child(
                ui::menu_item("exclude", "tree", action, t).on_click(cx.listener(
                    move |v, _, _, cx| {
                        v.explorer.context = None;
                        v.explorer.privacy.dialog = Some(Dialog::Rule(rel.clone(), exclude));
                        cx.notify();
                    },
                )),
            );
        }
        row
    }

    pub(super) fn privacy_dialog(&self, dialog: &Dialog, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        if let Dialog::Move(old, new) = dialog {
            let title = "¿Habilitar la nota en memoria?";
            let relative = |p: &Path| {
                p.strip_prefix(&self.vault.path)
                    .unwrap_or(p)
                    .display()
                    .to_string()
            };
            let cancel = ui::button("cancel-move", "Cancelar", ui::Kind::Plain, true, t).on_click(
                cx.listener(|v, _, _, cx| {
                    v.explorer.privacy.dialog = None;
                    cx.notify();
                }),
            );
            let confirm = ui::button(
                "confirm-move",
                "Mover y habilitar",
                ui::Kind::Primary,
                true,
                t,
            )
            .on_click(cx.listener(|v, _, w, cx| {
                if let Some(Dialog::Move(from, to)) = v.explorer.privacy.dialog.take() {
                    v.navigate(Navigation::Change(from, Some(to), true), w, cx);
                }
            }));
            let card=div().child(ui::heading(title))
                .child(format!("{} → {}",relative(old),relative(new)))
                .child("La exclusión se conserva en la ruta anterior. La memoria podrá consultar la nota en su nueva ubicación.")
                .child(div().flex().justify_end().gap_2().child(cancel).child(confirm));
            return ui::modal("move-privacy", title, card, t);
        }
        let Dialog::Rule(path, exclude) = dialog else {
            return self.rules_dialog(cx);
        };
        let (title, action) = if *exclude {
            ("¿Excluir de la memoria?", "Excluir")
        } else {
            ("¿Retirar esta regla?", "Retirar regla")
        };
        let explanation = if *exclude {
            "Se excluirán esta ruta y sus descendientes. Los archivos seguirán disponibles para editar y buscar."
        } else {
            "Se volverá a consultar la última revisión guardada si ninguna carpeta superior la excluye. Las demás reglas se conservarán."
        };
        let cancel = ui::button("cancel-rule", "Cancelar", ui::Kind::Plain, true, t).on_click(
            cx.listener(|v, _, _, cx| {
                v.explorer.privacy.dialog = None;
                cx.notify();
            }),
        );
        let confirm = ui::button("save-rule", action, ui::Kind::Primary, true, t)
            .on_click(cx.listener(|v, _, _, cx| v.persist_rule(cx)));
        let card = div()
            .child(ui::heading(title))
            .child(path.display().to_string())
            .child(div().text_color(t.muted).child(explanation))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(cancel)
                    .child(confirm),
            );
        ui::modal("rule", title, card, t)
    }

    fn persist_rule(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Rule(path, exclude)) = self.explorer.privacy.dialog.take() else {
            return;
        };
        let Some(engine) = self.engine.clone() else {
            self.explorer.error = Some("Motor no disponible. No se guardó la regla.".into());
            cx.notify();
            return;
        };
        let id = self.vault.id;
        self.explorer.privacy.saving = true;
        self.explorer.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            // Gather visible paths without running identity checks on the UI thread.
            let mut visible = cx.update(|cx| {
                let mut paths = std::collections::HashSet::new();
                for window in cx.windows() {
                    if let Some(work) = window.downcast::<Workspace>() {
                        work.update(cx, |v, _, _| paths.extend(v.visible_sources(id)))
                            .ok();
                    }
                }
                paths
            });
            let request = engine.exclude(id, path.clone(), exclude);
            let result = cx
                .background_executor()
                .spawn(async move {
                    let (records, job) = request.persisted()?;
                    let state = memory::participation(&records, id, &path);
                    visible.retain(|p| {
                        memory::participation(&records, id, p) != Participation::Enabled
                    });
                    Ok::<_, memory::Error>((records, job, state, visible))
                })
                .await;
            if let Ok((records, _, _, revoked)) = &result {
                cx.update(|cx| {
                    for window in cx.windows() {
                        if let Some(work) = window.downcast::<Workspace>() {
                            work.update(cx, |v, _, cx| {
                                v.revoke_sources(id, revoked);
                                v.refresh_registration(records, cx);
                            })
                            .ok();
                        }
                    }
                });
            }
            let Ok(Some((job,retry))) = this.update(cx, |v, cx| {
                if v.vault.id != id {
                    return None;
                }
                v.explorer.privacy.saving = false;
                if let Some(m) = &v.explorer.context {
                    v.inspect_source(m.path.clone(), cx);
                }
                cx.notify();
                match result {
                    Ok((records, job, state, _)) => {
                        if !exclude && state != Participation::Enabled {
                            v.explorer.error =
                                Some(format!("Regla retirada. {}", description(&state)));
                        } else {
                            v.announce(
                                if exclude {
                                    "Exclusión guardada."
                                } else {
                                    "Regla retirada."
                                },
                                cx,
                            );
                        }
                        let retry=if exclude{ Some(Retry::Cleanup) }else{memory::IndexScope::resolve(&records,id).ok().map(Retry::Refresh)};
                        Some((job,retry))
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
                        v.explorer.privacy.retry = retry;
                        let notice = "Regla guardada. Actualización pendiente. Reintenta desde Exclusiones de memoria.";
                        v.explorer.error = Some(notice.into());
                        cx.notify();
                    }
                })
                .ok();
            }
        })
        .detach();
    }
}

impl Privacy {
    pub fn invalidate(&mut self) {
        self.revision += 1;
        self.badges = None;
        self.verified = None;
    }
    pub fn badge(&self, path: &Path) -> Option<String> {
        let state = self.badges.as_ref()?.get(path)?;
        matches!(
            state,
            Participation::Explicit | Participation::Inherited(_) | Participation::Nested
        )
        .then(|| description(state))
    }
}

impl Workspace {
    pub(super) fn load_badges(&mut self, cx: &mut Context<Self>) {
        let privacy = &mut self.explorer.privacy;
        if privacy.badges.is_some() {
            return;
        }
        privacy.badges = Some(HashMap::new());
        let revision = privacy.revision;
        let epoch = self.explorer.epoch;
        let root = self.vault.path.clone();
        let id = self.vault.id;
        let paths = self
            .entries
            .iter()
            .chain(
                self.branches
                    .values()
                    .filter_map(|b| match b {
                        Branch::Open(entries) => Some(entries.iter()),
                        _ => None,
                    })
                    .flatten(),
            )
            .map(|e| e.path.clone())
            .collect::<Vec<_>>();
        let registry = self.registry_file();
        let job = cx.background_executor().spawn(async move {
            let all = storage::load(&registry()?)?;
            let mut badges = HashMap::new();
            for path in paths {
                if let Ok(rel) = path.strip_prefix(&root) {
                    let state = memory::participation(&all, id, rel);
                    if state != Participation::Enabled {
                        badges.insert(path, state);
                    }
                }
            }
            Ok::<_, io::Error>((all, badges))
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |v, cx| {
                if v.vault.id != id
                    || v.explorer.epoch != epoch
                    || v.explorer.privacy.revision != revision
                {
                    return;
                }
                if let Ok((all, badges)) = result
                    && let Some(current) = all.iter().find(|x| x.id == id && x.path == v.vault.path)
                {
                    v.vault = current.clone();
                    v.explorer.privacy.badges = Some(badges);
                    v.explorer.privacy.verified = Some(true);
                } else {
                    v.explorer.privacy.verified = Some(false);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn open_rules(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.blocked() {
            return;
        }
        self.explorer.dismiss();
        self.explorer.privacy.invalidate();
        self.explorer.privacy.dialog = Some(Dialog::List);
        w.focus(&self.focus, cx);
        cx.notify();
    }

    fn retry_memory(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let id = self.vault.id;
        let privacy = &mut self.explorer.privacy;
        if privacy.saving {
            return;
        }
        privacy.saving = true;
        self.explorer.error = None;
        let job = if let Some(Retry::Refresh(scope)) = &privacy.retry {
            engine.maintain(scope.clone(), memory::Operation::Refresh)
        } else {
            engine.cleanup()
        };
        let task = cx.background_executor().spawn(async move { job.wait() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |v, cx| {
                if v.vault.id != id {
                    return;
                }
                v.explorer.privacy.saving = false;
                if result.is_ok() {
                    v.explorer.privacy.retry = None;
                    v.announce("Memoria actualizada.", cx);
                } else if matches!(
                    result,
                    Err(memory::Error::Stale
                        | memory::Error::Denied
                        | memory::Error::Suspended
                        | memory::Error::Pending)
                ) {
                    v.explorer.privacy.retry = None;
                    v.explorer.error = Some(
                        "Cambió el contexto. Revisa Estado de memoria o administra las bóvedas."
                            .into(),
                    );
                } else {
                    v.explorer.error =
                        Some("La actualización sigue pendiente. Vuelve a intentarlo.".into());
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn rules_dialog(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let title = "Exclusiones de memoria";
        let pending = self.vault.destination.is_some() || self.vault.scope().is_none();
        let mut list = div().id("rules-scroll").max_h(px(260.)).overflow_y_scroll();
        let verified = self.explorer.privacy.verified;
        let mut paths = if verified == Some(true) {
            self.vault.exclusions().to_vec()
        } else {
            vec![]
        };
        paths.sort();
        if paths.is_empty() {
            list = list.child(match verified {
                None => "Consultando registro…",
                Some(false) => {
                    "No se pudo verificar la bóveda. Cierra la lista y vuelve a intentarlo."
                }
                Some(true) => "No hay reglas propias para esta bóveda.",
            })
        }
        for (i, path) in paths.into_iter().enumerate() {
            let remove = ui::icon_button(("remove-rule", i), "close", "Retirar exclusión", None, t)
                .on_click(cx.listener({
                    let rel = path.clone();
                    move |v, _, _, cx| {
                        v.explorer.privacy.dialog = Some(Dialog::Rule(rel.clone(), false));
                        cx.notify();
                    }
                }));
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .py_1()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(path.display().to_string()))
                    .when(!pending && !self.explorer.privacy.saving, |d| {
                        d.child(remove)
                    }),
            );
        }
        let close = ui::button("close-rules", "Cerrar", ui::Kind::Plain, true, t).on_click(
            cx.listener(|v, _, _, cx| {
                v.explorer.privacy.dialog = None;
                cx.notify();
            }),
        );
        let card = div()
            .child(ui::heading(title))
            .child(
                div()
                    .text_color(t.muted)
                    .child("Estas reglas se conservan aunque la ruta ya no exista."),
            )
            .when(pending, |d| d.child(self.vault.label()))
            .child(list)
            .when(self.explorer.privacy.retry.is_some(), |d| {
                d.child(
                    ui::button(
                        "retry-cleanup",
                        "Reintentar actualización",
                        ui::Kind::Primary,
                        !self.explorer.privacy.saving,
                        t,
                    )
                    .on_click(cx.listener(|v, _, _, cx| v.retry_memory(cx))),
                )
            })
            .child(close);
        ui::modal("memory-rules", title, card, t)
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "windows")))]
mod tests {
    #[test]
    #[ignore = "requires a graphical desktop and a dedicated GPUI event loop"]
    fn cancel_rule_and_private_move_in_workspace() {
        use super::*;
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("vaults.json");
        let vault = Vault::new(dir.path().join("Trabajo"), Scope::Global);
        let folder = vault.path.join("Privada");
        fs::create_dir_all(&folder).unwrap();
        let src = folder.join("Plan.md");
        let dest = vault.path.join("Plan.md");
        fs::write(&src, "decisión").unwrap();
        storage::register(&file, &vault).unwrap();
        let before = fs::read(&file).unwrap();
        let (engine, _) = memory::Engine::start(file.clone()).unwrap();
        engine.refresh(vault.id).wait().unwrap();
        let entries = list(&vault.path).unwrap();
        let done = Arc::new(AtomicBool::new(false));
        let passed = done.clone();
        let original = src.clone();
        let target = dest.clone();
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
                        cx.new(|cx| {
                            let mut v =
                                Workspace::new(vault, entries, cx.focus_handle(), 264., false);
                            v.engine = Some(engine);
                            v
                        })
                    },
                );
                cx.spawn(async move |cx| {
                    let handle = opening.await.unwrap();
                    let escape = Keystroke::parse("escape").unwrap();
                    handle
                        .update(cx, |v, w, cx| {
                            v.explorer.privacy.dialog = Some(Dialog::Rule("Privada".into(), true));
                            assert!(v.explorer_key(&escape, w, cx));
                            assert!(v.explorer.privacy.dialog.is_none());
                            assert_eq!(fs::read(&file).unwrap(), before);
                            v.explorer.privacy.dialog = Some(Dialog::Rule("Privada".into(), true));
                            v.persist_rule(cx);
                        })
                        .unwrap();
                    let mut moving = false;
                    for _ in 0..200 {
                        cx.background_executor()
                            .timer(Duration::from_millis(25))
                            .await;
                        let finished = handle
                            .update(cx, |v, w, cx| {
                                if !moving && v.explorer.privacy.badge(&folder).is_some() {
                                    assert_eq!(v.vault.exclusions(), &[PathBuf::from("Privada")]);
                                    v.navigate(
                                        Navigation::Change(src.clone(), Some(dest.clone()), false),
                                        w,
                                        cx,
                                    );
                                    moving = true;
                                }
                                if matches!(v.explorer.privacy.dialog, Some(Dialog::Move(..))) {
                                    assert!(v.explorer_key(&escape, w, cx));
                                    return v.explorer.privacy.dialog.is_none();
                                }
                                false
                            })
                            .unwrap();
                        if finished {
                            passed.store(true, Ordering::SeqCst);
                            break;
                        }
                    }
                    cx.update(|cx| cx.quit());
                })
                .detach();
            });
        assert!(done.load(Ordering::SeqCst));
        assert_eq!(fs::read_to_string(original).unwrap(), "decisión");
        assert!(!target.exists());
    }
}

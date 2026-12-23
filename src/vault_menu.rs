use super::*;

pub(super) struct Menu {
    path: PathBuf,
    focus: FocusHandle,
}

pub(super) struct Rename {
    path: PathBuf,
    pub(super) input: Entity<input::TextInput>,
    moved: Option<PathBuf>,
    error: Option<String>,
}

impl Rename {
    /// La carpeta ya se movió y falta registrarla: no se puede abandonar a medias.
    pub(super) fn pending(&self) -> bool {
        self.moved.is_some()
    }
}

enum Operation {
    Forget,
    Explore,
    Rename(String, bool),
}

impl Home {
    pub(super) fn vault_row(
        &self,
        index: usize,
        vault: &Vault,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let t = theme::of(cx);
        let free = self.rename.is_none() && self.change.is_none();
        let path = vault.path.as_path();
        let selected = path.to_owned();
        let open = self.menu.as_ref().filter(|menu| menu.path == path);
        let options = ui::icon_button(
            ("vault-options", index),
            "more",
            "Opciones de la rama",
            None,
            t,
        )
        .on_click(cx.listener(move |home, _, window, cx| {
            cx.stop_propagation();
            if home.busy {
                return;
            }
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            home.vault_error = None;
            home.retry_open = None;
            home.menu = Some(Menu {
                path: selected.clone(),
                focus,
            });
            cx.notify();
        }));
        let target = path.to_owned();
        let name = vault.name();
        let (hover, ring) = (t.hover, t.accent);
        let lit = t.accent.opacity(0.5);
        div()
            .id(("open-vault", index))
            .role(Role::Button)
            .aria_label(format!("Abrir {name}"))
            .when(free, |d| d.tab_index(0))
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(14.))
            .py(px(12.))
            .rounded(t.round(18.))
            .overflow_hidden()
            .border_1()
            .border_color(t.line)
            .bg(t.hover.opacity(0.5))
            .cursor_pointer()
            .child(ui::sheen(t, 56.))
            .child(motion::hover(hover, 18.))
            .hover(move |s| s.border_color(lit))
            .focus_visible(move |s| s.border_color(ring))
            .when(open.is_some(), |d| d.bg(t.hover))
            .on_click(cx.listener(move |home, _, window, cx| {
                home.open_vault(target.clone(), window.window_handle(), cx);
            }))
            .child(
                div()
                    .flex_none()
                    .size(px(44.))
                    .rounded(t.round(14.))
                    .bg(t.accent_soft)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(match vault.icon.clone() {
                        Some(icon) => div().text_size(px(22.)).child(icon).into_any_element(),
                        None => ui::icon("vault", 22., t.accent_text).into_any_element(),
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(15.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(name),
                    )
                    .child(
                        div()
                            .text_ellipsis_middle()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(12.5))
                            .text_color(t.muted)
                            .child(ui::short_path(path)),
                    )
                    .child(scope::badge(vault, t)),
            )
            .when(index < 9, |d| d.child(ui::kbd((index + 1).to_string(), t)))
            .child(div().child(options).when_some(open, |d, menu| {
                d.child(
                    deferred(
                        anchored()
                            .anchor(Anchor::TopRight)
                            .offset(point(px(28.), px(4.)))
                            .snap_to_window_with_margin(px(8.))
                            .child(self.options(menu, cx)),
                    )
                    .priority(1),
                )
            }))
    }

    fn options(&self, menu: &Menu, cx: &Context<Self>) -> Stateful<Div> {
        let t = theme::of(cx);
        let item =
            |icon,
             label: &'static str,
             run: fn(&mut Home, PathBuf, &mut Window, &mut Context<Home>)| {
                ui::menu_item(label, icon, label, t).on_click(cx.listener(
                    move |home, _, window, cx| {
                        cx.stop_propagation();
                        if let Some(menu) = home.menu.take() {
                            run(home, menu.path, window, cx);
                            cx.notify();
                        }
                    },
                ))
            };
        ui::arrows(ui::menu(t).id("vault-options-menu"), &menu.focus)
            .w(px(290.))
            .on_mouse_down_out(cx.listener(|home, _, _, cx| {
                home.menu = None;
                cx.notify();
            }))
            .child(item(
                "reveal",
                "Mostrar en la carpeta",
                |home, path, _, cx| home.manage(path, Operation::Explore, cx),
            ))
            .when(
                self.vaults
                    .iter()
                    .any(|v| v.path == menu.path && v.scope().is_some()),
                |d| {
                    d.child(item(
                        "vault",
                        "Cambiar contexto de memoria",
                        |home, path, _, _| home.review_change(path),
                    ))
                },
            )
            .child(item("pencil", "Renombrar", |home, path, window, cx| {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let input = cx.new(|cx| input::with_name(cx, name));
                window.focus(&input.read(cx).focus_handle(cx), cx);
                home.rename = Some(Rename {
                    path,
                    input,
                    moved: None,
                    error: None,
                });
            }))
            .child(ui::separator(t))
            // Solo olvida la ruta: las notas siguen en disco, así que no es una acción destructiva.
            .child(item("close", "Quitar de la lista", |home, path, _, cx| {
                home.manage(path, Operation::Forget, cx)
            }))
    }

    pub(super) fn confirm_rename(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = &self.rename else { return };
        if self.busy {
            return;
        }
        let name = edit.input.read(cx).content.to_string();
        self.manage(
            edit.path.clone(),
            Operation::Rename(name, edit.moved.is_some()),
            cx,
        );
    }

    pub(super) fn rename_dialog(&self, edit: &Rename, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let retry = edit.moved.is_some();
        let card = div()
            .child(ui::heading("Renombrar rama"))
            .child(
                div()
                    .text_color(t.muted)
                    .child("También cambia el nombre de la carpeta en el disco."),
            )
            .when(!retry, |card| card.child(edit.input.clone()))
            .children(edit.error.clone().map(|e| ui::problem(e, t)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .when(!retry, |d| {
                        d.child(
                            self.action("Cancelar", ui::Kind::Plain, true, cx, |home, _, _| {
                                home.rename = None
                            }),
                        )
                    })
                    .child(self.action(
                        if retry {
                            "Reintentar registro"
                        } else {
                            "Renombrar"
                        },
                        ui::Kind::Primary,
                        true,
                        cx,
                        |home, _, cx| home.confirm_rename(cx),
                    )),
            );
        ui::modal("rename-vault", "Renombrar rama", card, t)
    }

    fn manage(&mut self, path: PathBuf, action: Operation, cx: &mut Context<Self>) {
        if matches!(action, Operation::Rename(..))
            && self
                .owner
                .and_then(|h| h.read(cx).ok())
                .is_some_and(|v| v.vault.path.starts_with(&path))
        {
            if let Some(edit) = &mut self.rename {
                edit.error = Some("Cambia de rama antes de renombrar la que está en uso.".into());
            }
            cx.notify();
            return;
        }
        self.busy = true;
        let forgetting = matches!(action, Operation::Forget);
        let renamed = match &action {
            Operation::Rename(name, _) => Some(path.with_file_name(name)),
            _ => None,
        };
        let target = path.clone();
        let task = cx.background_executor().spawn(async move {
            match action {
                Operation::Explore => storage::explore(&target).map(|_| None),
                Operation::Forget => storage::forget(&storage::registry()?, &target)
                    .map(|paths| Some(storage::RegistryUpdate::Saved(paths))),
                Operation::Rename(name, retry) => {
                    let update = storage::rename(&storage::registry()?, &target, &name, retry)?;
                    // Las copias de sus notas se guardan por ruta.
                    crate::snapshots::moved(
                        &storage::data()?,
                        &target,
                        &target.with_file_name(&name),
                    );
                    Ok(Some(update))
                }
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |home, cx| {
                home.busy = false;
                match result {
                    Ok(None) => {}
                    Ok(Some(storage::RegistryUpdate::Saved(paths))) => {
                        if let Some(new) = renamed {
                            for selected in home
                                .parent
                                .iter_mut()
                                .chain(home.created.iter_mut().map(|v| &mut v.path))
                            {
                                if let Ok(rest) = selected.strip_prefix(&path) {
                                    *selected = new.join(rest);
                                }
                            }
                        }
                        if let Some(owner) = home.owner {
                            owner
                                .update(cx, |v, _, cx| v.refresh_registration(&paths, cx))
                                .ok();
                        }
                        if forgetting {
                            home.cleanup(cx);
                        }
                        home.vaults = paths;
                        home.rename = None;
                    }
                    Ok(Some(storage::RegistryUpdate::Pending(new, error))) => {
                        if let Some(edit) = home.rename.as_mut() {
                            edit.moved = Some(new);
                            edit.error = Some(format!(
                                "La carpeta cambió de nombre. Falló el registro. {error}"
                            ));
                        }
                    }
                    Err(error) => {
                        if let Some(edit) = home.rename.as_mut() {
                            edit.error = Some(error.to_string())
                        } else {
                            home.vault_error = Some(format!("{} · {error}", path.display()));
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

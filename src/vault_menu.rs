use super::*;
use std::path::Path;

pub(super) struct Menu {
    path: PathBuf,
    focus: FocusHandle,
}

pub(super) struct Rename {
    path: PathBuf,
    input: Entity<input::TextInput>,
    moved: Option<PathBuf>,
    error: Option<String>,
}

enum Operation {
    Forget,
    Explore,
    Rename(String, bool),
}

impl Home {
    pub(super) fn vault_row(&self, index: usize, path: &Path, cx: &Context<Self>) -> Div {
        let selected = path.to_owned();
        let button = div()
            .id(("vault-options", index))
            .flex_none()
            .text_lg()
            .px_2()
            .rounded_md()
            .hover(|s| s.bg(rgb(0x415557)))
            .cursor_pointer()
            .child("⋮")
            .on_click(cx.listener(move |home, _, window, cx| {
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
        div()
            .flex_none()
            .rounded_md()
            .hover(|s| s.bg(rgb(0x2b3e40)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .pr_2()
                    .child(
                        div()
                            .id(("open-vault", index))
                            .p_2()
                            .cursor_pointer()
                            .on_click(cx.listener(move |home, _, window, cx| {
                                home.open_vault(target.clone(), window.window_handle(), cx);
                            }))
                            .flex_1()
                            .min_w_0()
                            .child(
                                div().text_base().text_color(rgb(0xf3f8f5)).child(
                                    path.file_name()
                                        .unwrap_or_default()
                                        .to_string_lossy()
                                        .into_owned(),
                                ),
                            )
                            .child(div().mt_1().child(path.display().to_string())),
                    )
                    .child(div().child(button).when_some(
                        self.menu.as_ref().filter(|menu| menu.path == path),
                        |d, menu| {
                            d.child(
                                deferred(
                                    anchored()
                                        .anchor(Anchor::TopLeft)
                                        .offset(point(px(40.), px(-32.)))
                                        .snap_to_window_with_margin(px(8.))
                                        .child(self.options(menu, cx)),
                                )
                                .priority(1),
                            )
                        },
                    )),
            )
    }

    fn options(&self, menu: &Menu, cx: &Context<Self>) -> Div {
        let item =
            |label: &'static str, run: fn(&mut Home, PathBuf, &mut Window, &mut Context<Home>)| {
                div()
                    .id(label)
                    .rounded_md()
                    .px_3()
                    .py_2()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0x405658)))
                    .on_click(cx.listener(move |home, _, window, cx| {
                        if let Some(menu) = home.menu.take() {
                            run(home, menu.path, window, cx);
                            cx.notify();
                        }
                    }))
                    .child(label)
            };
        div()
            .occlude()
            .track_focus(&menu.focus)
            .w(px(300.))
            .p_1()
            .bg(rgb(0x27383b))
            .text_sm()
            .text_color(rgb(0xeef6f2))
            .shadow_lg()
            .rounded_lg()
            .border_1()
            .border_color(rgb(0x465859))
            .on_mouse_down_out(cx.listener(|home, _, _, cx| {
                home.menu = None;
                cx.notify();
            }))
            .on_key_down(cx.listener(|home, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    home.menu = None;
                    cx.notify();
                }
            }))
            .child(item(
                "Mostrar en el explorador de archivos",
                |home, path, _, cx| home.manage(path, Operation::Explore, cx),
            ))
            .child(item("Renombrar bóveda", |home, path, window, cx| {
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
            .child(
                item("Eliminar de la lista", |home, path, _, cx| {
                    home.manage(path, Operation::Forget, cx)
                })
                .text_color(rgb(0xffb9a9)),
            )
    }

    pub(super) fn rename_dialog(&self, edit: &Rename, cx: &Context<Self>) -> Div {
        let retry = edit.moved.is_some();
        let card =
            div()
                .flex()
                .flex_col()
                .gap_4()
                .rounded_xl()
                .bg(rgb(0x233134))
                .w(px(420.))
                .max_w_full()
                .p_6()
                .child(div().text_lg().child("Renombrar bóveda"))
                .child(
                    div().text_sm().text_color(rgb(0xb4c7c6)).child(
                        edit.moved
                            .as_ref()
                            .unwrap_or(&edit.path)
                            .display()
                            .to_string(),
                    ),
                )
                .when(!retry && !self.busy, |card| card.child(edit.input.clone()))
                .when_some(edit.error.clone(), |d, error| {
                    d.child(div().text_sm().text_color(rgb(0xffb9a9)).child(error))
                })
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .when(!retry, |d| {
                            d.child(self.action("Cancelar", false, true, cx, |home, _, _| {
                                home.rename = None
                            }))
                        })
                        .child(self.action(
                            if retry {
                                "Reintentar registro"
                            } else {
                                "Renombrar"
                            },
                            true,
                            true,
                            cx,
                            |home, _, cx| {
                                let Some(edit) = &home.rename else { return };
                                let name = edit.input.read(cx).content.to_string();
                                home.manage(
                                    edit.path.clone(),
                                    Operation::Rename(name, edit.moved.is_some()),
                                    cx,
                                );
                            },
                        )),
                );
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x00000080))
            .flex()
            .items_center()
            .justify_center()
            .child(card)
    }

    fn manage(&mut self, path: PathBuf, action: Operation, cx: &mut Context<Self>) {
        if matches!(action, Operation::Rename(..))
            && self
                .owner
                .and_then(|h| h.read(cx).ok())
                .is_some_and(|v| v.root.starts_with(&path))
        {
            if let Some(edit) = &mut self.rename {
                edit.error = Some("Cambia de bóveda antes de renombrar la que está en uso.".into());
            }
            cx.notify();
            return;
        }
        self.busy = true;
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
                    storage::rename(&storage::registry()?, &target, &name, retry).map(Some)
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
                            for selected in
                                [&mut home.parent, &mut home.created].into_iter().flatten()
                            {
                                if let Ok(rest) = selected.strip_prefix(&path) {
                                    *selected = new.join(rest);
                                }
                            }
                        }
                        home.paths = paths;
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

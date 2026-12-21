//! La papelera, fija abajo en la barra lateral avanzada junto al botón de Configuración: las
//! hojas que Drasil borró en esta rama, con un botón para devolver cada una a su sitio. Se lee en segundo plano mientras la vista
//! avanzada está puesta y se suelta al volver a la simple.
use super::sections::{Head, Section};
use super::*;

/// Hojas que se enseñan como mucho; las demás siguen guardadas.
const SHOWN: usize = 25;

impl Workspace {
    /// Vuelve a leer la papelera de la rama abierta.
    pub(super) fn read_trash(&mut self, cx: &mut Context<Self>) {
        if !theme::advanced(cx) {
            return;
        }
        let root = self.vault.path.clone();
        let job = cx.background_executor().spawn(async move {
            storage::data()
                .map(|data| crate::trash::list(&data, Some(&root)))
                .unwrap_or_default()
        });
        cx.spawn(async move |this, cx| {
            let items = job.await;
            this.update(cx, |view, cx| {
                if theme::advanced(cx) {
                    view.advanced.trash = Some(items);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn restore_trashed(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let job = cx
            .background_executor()
            .spawn(async move { crate::trash::restore(&storage::data()?, &id) });
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(path) => {
                        view.announce(
                            format!("«{}» volvió a su sitio.", note_drag::name(&path)),
                            cx,
                        );
                        view.survey_links(cx);
                        view.navigate(Navigation::Open(path), window, cx);
                    }
                    Err(e) => view.announce(format!("No se pudo restaurar. {e}"), cx),
                }
                view.read_trash(cx);
            })
            .ok();
        })
        .detach();
    }

    fn forget_trashed(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(items) = self.advanced.trash.as_mut() {
            items.retain(|item| item.id != id);
        }
        let job = cx
            .background_executor()
            .spawn(async move { crate::trash::forget(&storage::data()?, &id) });
        cx.spawn(async move |this, cx| {
            if let Err(e) = job.await {
                this.update(cx, |view, cx| {
                    view.announce(format!("No se pudo quitar de la papelera. {e}"), cx);
                    view.read_trash(cx);
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    /// La sección «Papelera»: solo lo que borró Drasil, nunca el resto de la papelera del
    /// sistema. Va fija sobre la barra de abajo y solo se pinta abierta; su cabecera la cierra.
    pub(super) fn trash_dock(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        if !self.advanced.trash_open {
            return None;
        }
        let items = self.advanced.trash.as_deref();
        let head = match items {
            Some(items) => Head::count(items.len()),
            None => Head::bare(),
        };
        let card = self.section_card(Section::Trash, head, || self.trash_rows(cx), cx);
        Some(
            div()
                .id("trash-dock")
                .flex_none()
                .max_h(px(300.))
                .overflow_y_scroll()
                .px(px(8.))
                .child(motion::rise("trash-dock-in", 180, 8., card)),
        )
    }

    /// El botón de la barra de abajo que abre y cierra la Papelera, con cuántas hojas guarda.
    pub(super) fn trash_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        let t = theme::of(cx);
        let open = self.advanced.trash_open;
        let count = self.advanced.trash.as_deref().map_or(0, <[_]>::len);
        let label = if count == 0 {
            "Papelera de Drasil, vacía".to_owned()
        } else {
            format!("Papelera de Drasil, {count} hojas")
        };
        div()
            .id("trash-toggle")
            .role(Role::Button)
            .aria_label(label.clone())
            .aria_expanded(open)
            .tooltip(ui::hint(label, None))
            .flex_none()
            .h(px(28.))
            .px(px(7.))
            .flex()
            .items_center()
            .gap(px(5.))
            .rounded(t.round(6.))
            .cursor_pointer()
            .when(open, |d| d.bg(t.active))
            .child(motion::hover(t.hover, 6.))
            .child(ui::icon("trash", 15., if open { t.text } else { t.muted }))
            .when(count > 0, |d| {
                d.child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.faint)
                        .child(count.to_string()),
                )
            })
            .on_click(cx.listener(|v, _, _, cx| v.fold_section(Section::Trash, cx)))
    }

    fn trash_rows(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = theme::of(cx);
        let hue = t.faint;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let Some(items) = self.advanced.trash.as_deref() else {
            return vec![self.section_note("Leyendo…", cx)];
        };
        if items.is_empty() {
            return vec![self.section_note(
                "Vacía. Las hojas que borres desde Drasil esperan aquí 30 días.",
                cx,
            )];
        }
        let mut rows = Vec::new();
        for (i, item) in items.iter().take(SHOWN).enumerate() {
            let group = SharedString::from(format!("trashed-{i}"));
            let name = note_drag::name(&item.path);
            let folder = crumbs(&self.vault.path, &item.path).join(" / ");
            let (restore, forget) = (item.id.clone(), item.id.clone());
            let when = advanced::ago(now, item.when);
            let meta = if folder.is_empty() {
                format!("Borrada {when}")
            } else {
                format!("Borrada {when} · {folder}")
            };
            rows.push(
                div()
                    .id(("trashed", i))
                    .group(group.clone())
                    .aria_label(format!("{name}, {meta}"))
                    .flex_none()
                    .h(px(40.))
                    .pl(px(8.))
                    .pr(px(2.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(t.round(6.))
                    .child(motion::hover(t.hover, 6.))
                    .child(ui::icon("note", 15., hue))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().truncate().text_color(t.muted).child(name))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.))
                                    .text_color(t.faint)
                                    .child(meta),
                            ),
                    )
                    .child(
                        div()
                            .invisible()
                            .group_hover(group.clone(), |s| s.visible())
                            .child(
                                ui::icon_button(
                                    ("trash-forget", i),
                                    "close",
                                    "Quitar de la papelera de Drasil",
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(
                                    move |v, _, _, cx| v.forget_trashed(forget.clone(), cx),
                                )),
                            ),
                    )
                    .child(
                        ui::icon_button(("trash-restore", i), "undo-time", "Restaurar", None, t)
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.restore_trashed(restore.clone(), w, cx)
                            })),
                    )
                    .into_any_element(),
            );
        }
        if items.len() > SHOWN {
            rows.push(
                div()
                    .px(px(8.))
                    .py(px(4.))
                    .text_size(px(11.5))
                    .text_color(t.faint)
                    .child(format!(
                        "Y {} más, de las más antiguas.",
                        items.len() - SHOWN
                    ))
                    .into_any_element(),
            );
        }
        rows
    }
}

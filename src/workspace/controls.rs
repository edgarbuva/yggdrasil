#[derive(Clone)]
struct DragTab {
    id: usize,
    title: String,
}

impl Render for DragTab {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(rgb(0x304c47))
            .px_3()
            .py_2()
            .rounded_md()
            .text_color(rgb(0xeef6f2))
            .child(self.title.clone())
    }
}
use super::panes::{Direction, Layout};
use super::*;

pub(super) struct Draft {
    pane: usize,
    name: Entity<input::TextInput>,
    pub saving: bool,
    folder: bool,
    error: Option<String>,
}

pub(super) fn note_name(name: &str) -> io::Result<String> {
    let name = name.trim();
    let base = name.trim_end_matches(".md");
    let file = format!("{base}.md");
    if !storage::valid(base) || !storage::valid(&file) {
        return Err(io::Error::other(
            "Escribe un nombre válido sin incluir una ruta.",
        ));
    }
    Ok(file)
}
fn create_note(root: &Path, name: &str) -> io::Result<PathBuf> {
    let path = root.join(note_name(name)?);
    fs::File::create_new(&path)?;
    Ok(path)
}

impl Workspace {
    pub(super) fn start_note(&mut self, pane: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.start_create(pane, false, window, cx)
    }
    pub(super) fn start_create(
        &mut self,
        pane: usize,
        folder: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.draft.is_some()
            || self.editing.pending.is_some()
            || self.explorer.busy
            || self.explorer.form.is_some()
        {
            return;
        }
        self.menu = None;
        self.panes.active = pane;
        let name = cx.new(|cx| {
            let mut field = input::new(cx);
            field.placeholder = if folder {
                "Nombre de la carpeta"
            } else {
                "Nombre de la nota"
            }
            .into();
            field
        });
        window.focus(&name.read(cx).focus_handle(cx), cx);
        self.draft = Some(Draft {
            pane,
            folder,
            name,
            saving: false,
            error: None,
        });
        cx.notify();
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.draft.as_ref().is_some_and(|d| d.saving) {
            return;
        }
        self.draft = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        if draft.saving {
            return;
        }
        draft.saving = true;
        draft.error = None;
        let pane = draft.pane;
        let folder = draft.folder;
        let name = draft.name.read(cx).content.clone();
        let root = self.root.clone();
        let focus = self.focus.clone();
        window.focus(&focus, cx);
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            if folder {
                storage::create(&root, name.trim()).map(|_| root.join(name.trim()))
            } else {
                create_note(&root, &name)
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(path) => {
                        view.draft = None;
                        view.entries.retain(|entry| entry.path != path);
                        let index = view.entries.partition_point(|e| {
                            (e.folder && !folder) || (e.folder == folder && e.path < path)
                        });
                        view.entries.insert(
                            index,
                            Entry {
                                path: path.clone(),
                                folder,
                            },
                        );
                        if folder {
                            cx.notify();
                            return;
                        }
                        view.panes.active = pane;
                        if view.panes.current().note.is_some() {
                            view.panes.add(pane);
                        }
                        let tab = view.panes.current();
                        tab.read_id += 1;
                        let target = tab.id;
                        view.install(target, path, Ok(String::new()), true, window, cx);
                    }
                    Err(error) => {
                        if let Some(draft) = view.draft.as_mut() {
                            draft.saving = false;
                            draft.error = Some(if error.kind() == io::ErrorKind::AlreadyExists {
                                "Ese nombre ya existe. Elige otro.".into()
                            } else {
                                error.to_string()
                            });
                            window.focus(&draft.name.read(cx).focus_handle(cx), cx);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        if self.explorer_key(key, window, cx) || self.edit_key(key, window, cx) {
            cx.stop_propagation();
            window.prevent_default();
            return;
        }
        match key.key.as_str() {
            "escape" if cx.stop_active_drag(window) => {}
            "escape" if self.menu.is_some() => {
                self.menu = None;
                cx.notify();
            }
            "escape" if self.draft.is_some() => self.cancel(window, cx),
            "enter" if self.draft.is_some() => self.save(window, cx),
            "n" if key.modifiers.control
                && !key.modifiers.alt
                && !key.modifiers.shift
                && !event.is_held =>
            {
                self.start_note(self.panes.active, window, cx)
            }
            _ => return,
        }
        cx.stop_propagation();
        window.prevent_default();
    }

    pub(super) fn dialog(&self, draft: &Draft, cx: &Context<Self>) -> Div {
        let button = |label: &'static str| {
            div()
                .id(label)
                .rounded_md()
                .px_4()
                .py_2()
                .cursor_pointer()
                .hover(|s| s.opacity(0.85))
                .child(label)
        };
        let card = div()
            .w(px(420.))
            .max_w_full()
            .p_6()
            .rounded_xl()
            .bg(rgb(0x233134))
            .flex()
            .flex_col()
            .gap_4()
            .child(div().text_lg().child(if draft.folder {
                "Nueva carpeta"
            } else {
                "Nueva nota"
            }))
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(0xb4c7c6))
                    .child(format!("Destino · {}", self.root.display())),
            )
            .when_some(draft.error.clone(), |d, e| {
                d.child(div().text_sm().text_color(rgb(0xffb9a9)).child(e))
            })
            .when(draft.saving, |d| d.child("Creando…"))
            .when(!draft.saving, |d| {
                d.child(draft.name.clone()).child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .text_sm()
                        .child(
                            button("Cancelar")
                                .bg(rgb(0x344748))
                                .on_click(cx.listener(|v, _, w, cx| v.cancel(w, cx))),
                        )
                        .child(
                            button("Crear")
                                .bg(rgb(0x92e3ba))
                                .text_color(rgb(0x102a23))
                                .on_click(cx.listener(|v, _, w, cx| v.save(w, cx))),
                        ),
                )
            });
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

    fn split_menu(&self, id: usize, cx: &Context<Self>) -> Div {
        let option = |label: &'static str, direction| {
            div()
                .id(label)
                .rounded_md()
                .px_3()
                .py_2()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0x405658)))
                .child(label)
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.menu = None;
                    v.panes.split(id, direction);
                    cx.notify();
                }))
        };
        div()
            .occlude()
            .w(px(206.))
            .p_1()
            .rounded_lg()
            .shadow_lg()
            .bg(rgb(0x27383b))
            .border_1()
            .border_color(rgb(0x465859))
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.menu = None;
                cx.notify();
            }))
            .child(option("Dividir a la derecha", Direction::Right))
            .child(option("Dividir abajo", Direction::Down))
    }

    pub(super) fn layout(&self, node: &Layout, cx: &Context<Self>) -> Div {
        let frame = div().flex().flex_1().min_w_0().min_h_0().overflow_hidden();
        match node {
            Layout::Split(direction, a, b) => frame
                .when(matches!(direction, Direction::Down), |d| d.flex_col())
                .bg(rgb(0x405152))
                .gap(px(1.))
                .child(self.layout(a, cx))
                .child(self.layout(b, cx)),
            Layout::Leaf(id) => frame.child(self.panel(*id, cx)),
        }
    }

    fn panel(&self, id: usize, cx: &Context<Self>) -> Stateful<Div> {
        let pane = &self.panes.items[&id];
        let tab = pane.tab();
        let icon = |name: &'static str, symbol: &'static str| {
            div()
                .id(name)
                .flex_none()
                .w(px(30.))
                .h(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .text_lg()
                .rounded_md()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0x415557)))
                .child(symbol)
        };
        let mut strip = div()
            .id("tabs")
            .flex_1()
            .min_w_0()
            .flex()
            .overflow_x_scroll()
            .track_scroll(&pane.strip);
        for (index, item) in pane.tabs.iter().enumerate() {
            let mut title = item
                .note
                .as_ref()
                .map(|(path, _)| label(path))
                .unwrap_or_else(|| "Nueva pestaña".into());
            if item.dirty(cx) {
                title.push_str(" •");
            }
            strip = strip.child(
                div()
                    .id(("tab", item.id))
                    .on_drag(
                        DragTab {
                            id: item.id,
                            title: title.clone(),
                        },
                        |drag, _, _, cx| cx.new(|_| drag.clone()),
                    )
                    .drag_over::<DragTab>(|s, _, _, _| s.border_l_2().border_color(rgb(0x92e3ba)))
                    .on_drop(cx.listener(move |view, drag: &DragTab, _, cx| {
                        view.panes.relocate(drag.id, id, index);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .flex_none()
                    .flex()
                    .items_center()
                    .rounded_t_md()
                    .pl_3()
                    .pr_1()
                    .gap_2()
                    .hover(|s| s.bg(rgb(0x29393b)))
                    .when(index == pane.current, |d| {
                        d.bg(rgb(0x121c20)).text_color(rgb(0x92e3ba))
                    })
                    .child(
                        div()
                            .id("title")
                            .max_w(px(170.))
                            .truncate()
                            .py_2()
                            .cursor_pointer()
                            .child(title)
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.panes.active = id;
                                v.panes.items.get_mut(&id).unwrap().activate(index);
                                cx.notify();
                            })),
                    )
                    .child(
                        icon("close", "×").on_click(cx.listener(move |v, _, window, cx| {
                            v.navigate(Navigation::Close(id, index), window, cx);
                            cx.notify();
                        })),
                    ),
            );
        }
        strip = strip.child(
            div()
                .id("append")
                .min_w(px(14.))
                .flex_1()
                .h(px(34.))
                .drag_over::<DragTab>(|s, _, _, _| s.border_l_2().border_color(rgb(0x92e3ba)))
                .on_drop(cx.listener(move |view, drag: &DragTab, _, cx| {
                    view.panes.relocate(drag.id, id, usize::MAX);
                    cx.stop_propagation();
                    cx.notify();
                })),
        );
        let menu = div()
            .child(
                icon("options", "⋮").on_click(cx.listener(move |v, _, _, cx| {
                    v.panes.active = id;
                    v.menu = Some(id);
                    cx.notify();
                })),
            )
            .when(self.menu == Some(id), |d| {
                d.child(deferred(
                    anchored()
                        .anchor(Anchor::TopRight)
                        .offset(point(px(30.), px(4.)))
                        .snap_to_window_with_margin(px(6.))
                        .child(self.split_menu(id, cx)),
                ))
            });
        let bar = div()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, w, cx| {
                    w.focus(&v.focus, cx);
                    cx.stop_propagation();
                }),
            )
            .flex()
            .flex_none()
            .items_center()
            .pt_1()
            .px_1()
            .gap_1()
            .bg(rgb(0x1d292c))
            .text_sm()
            .border_b_1()
            .border_color(rgb(if id == self.panes.active {
                0x609d88
            } else {
                0x344748
            }))
            .child(strip)
            .child(icon("plus", "+").on_click(cx.listener(move |v, _, _, cx| {
                v.panes.add(id);
                cx.notify();
            })))
            .child(menu);
        let mut panel = div()
            .id(("panel", id))
            .drag_over::<DragTab>(|s, _, _, _| s.border_1().border_color(rgb(0x92e3ba)))
            .on_drop(cx.listener(move |view, drag: &DragTab, _, cx| {
                if view.panes.items[&id]
                    .tabs
                    .iter()
                    .all(|tab| tab.id != drag.id)
                {
                    view.panes.relocate(drag.id, id, usize::MAX);
                    cx.notify();
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x121c20))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, _, _, cx| {
                    v.panes.active = id;

                    cx.notify();
                }),
            )
            .child(bar)
            .when_some(tab.error.clone(), |d, e| {
                d.child(div().p_3().text_color(rgb(0xffb9a9)).child(e))
            });
        if let Some((path, _)) = &tab.note {
            panel = panel.child(self.document(tab, path, cx));
        } else {
            panel = panel.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .text_sm()
                    .child(
                        div()
                            .id("new-note")
                            .flex()
                            .items_center()
                            .gap_3()
                            .rounded_full()
                            .border_1()
                            .border_color(rgb(0x405758))
                            .px_4()
                            .py_2()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(0x263b3b)))
                            .child(div().text_color(rgb(0x92e3ba)).text_lg().child("✎"))
                            .child("Nueva nota")
                            .child(
                                div()
                                    .rounded_md()
                                    .px_2()
                                    .py_1()
                                    .text_xs()
                                    .bg(rgb(0x2a393d))
                                    .child("Ctrl + N"),
                            )
                            .on_click(cx.listener(move |v, _, w, cx| v.start_note(id, w, cx))),
                    )
                    .child(
                        div()
                            .text_color(rgb(0xa0b3b4))
                            .child("O selecciona una nota del explorador."),
                    ),
            );
        }
        panel
    }
}

#[cfg(test)]
mod tests {
    use super::{create_note, fs, io};

    #[test]
    fn new_note_validates_and_never_overwrites() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        for invalid in ["", "  ", ".md", "..", "../otras", "a/b", "a\\b"] {
            assert!(create_note(root, invalid).is_err());
        }
        assert_eq!(super::note_name("Plan.md.md")?, "Plan.md");
        assert_eq!(fs::read_dir(root)?.count(), 0);
        let path = create_note(root, "  Reunión  ")?;
        assert_eq!(path, root.join("Reunión.md"));
        assert_eq!(fs::metadata(&path)?.len(), 0);
        fs::write(&path, "texto")?;
        assert_eq!(
            create_note(root, "Reunión.md").unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read_to_string(path)?, "texto");
        Ok(())
    }
}

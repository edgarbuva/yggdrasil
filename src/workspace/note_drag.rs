use super::*;

struct DragNote {
    source: PathBuf,
    epoch: u64,
}

pub(super) struct Preview {
    source: PathBuf,
    target: Option<PathBuf>,
    root: PathBuf,
    offset: Point<Pixels>,
}

fn name(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let offset = self.offset;
        div()
            .relative()
            .left(offset.x + px(12.))
            .top(offset.y + px(12.))
            .child(
                div()
                    .bg(rgba(0x08080bef))
                    .rounded_md()
                    .shadow_lg()
                    .px_3()
                    .py_2()
                    .text_sm()
                    .text_color(rgb(0xffffff))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                canvas(
                                    |_, _, _| (),
                                    |b, _, w, _| {
                                        let mut p = PathBuilder::stroke(px(1.3));
                                        let at = |x, y| b.origin + point(px(x), px(y));
                                        p.move_to(at(2., 1.));
                                        for (x, y) in [
                                            (9., 1.),
                                            (13., 5.),
                                            (13., 15.),
                                            (2., 15.),
                                            (2., 1.),
                                            (9., 1.),
                                            (9., 5.),
                                            (13., 5.),
                                        ] {
                                            p.line_to(at(x, y));
                                        }
                                        if let Ok(path) = p.build() {
                                            w.paint_path(path, rgb(0xbebec2));
                                        }
                                    },
                                )
                                .size(px(16.)),
                            )
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(name(&self.source)),
                            ),
                    )
                    .when_some(self.target.as_ref(), |d, path| {
                        let title = if path == &self.root {
                            "Raíz de la bóveda".into()
                        } else {
                            label(path)
                        };
                        d.child(
                            div()
                                .text_color(rgb(0xc4c4c8))
                                .child(format!("Mover a “{title}”")),
                        )
                    }),
            )
    }
}

impl Workspace {
    fn destination(&self, row: Stateful<Div>, dir: &Path, cx: &Context<Self>) -> Stateful<Div> {
        let target = dir.to_owned();
        let folder = target.clone();
        row.on_drag_move(
            cx.listener(move |v, event: &DragMoveEvent<DragNote>, _, cx| {
                let Some(preview) = v.explorer.drag.as_ref().and_then(WeakEntity::upgrade) else {
                    return;
                };
                let inside = event.bounds.contains(&event.event.position);
                let state = preview.read(cx);
                if state.source.parent() == Some(&target)
                    || inside == (state.target.as_ref() == Some(&target))
                {
                    return;
                }
                preview.update(cx, |p, cx| {
                    p.target = inside.then(|| target.clone());
                    cx.notify();
                });
                cx.notify();
            }),
        )
        .on_drop(cx.listener(move |v, drag: &DragNote, w, cx| {
            v.explorer.drag = None;
            cx.notify();
            if drag.epoch != v.explorer.epoch
                || drag.source.parent() == Some(&folder)
                || !folder.starts_with(&v.root)
                || v.explorer.busy
            {
                return;
            }
            let Some(file) = drag.source.file_name() else {
                return;
            };
            let dest = folder.join(file);
            v.explorer.error = None;
            v.navigate(Navigation::Change(drag.source.clone(), Some(dest)), w, cx);
        }))
    }

    pub(super) fn drag_preview<'a>(&self, cx: &'a App) -> Option<&'a Preview> {
        if !cx.has_active_drag() {
            return None;
        }
        Some(self.explorer.drag.as_ref()?.upgrade()?.read(cx))
    }

    pub(super) fn tree_header(&self, cx: &Context<Self>) -> Div {
        let Some(drag) = self.drag_preview(cx) else {
            return self.toolbar(cx);
        };
        if drag.source.parent() == Some(self.root.as_path()) {
            return self.toolbar(cx);
        }
        // Occupy the toolbar slot so that the folders do not shift under the pointer.
        let root = div()
            .id("drop-at-root")
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .rounded_lg()
            .text_sm()
            .text_color(rgb(0xe2d7ff))
            .bg(rgb(if drag.target.as_ref() == Some(&self.root) {
                0x6743bd
            } else {
                0x393245
            }))
            .child("↑  Raíz de la bóveda");
        div()
            .h(px(53.))
            .flex_none()
            .flex()
            .p_2()
            .child(self.destination(root, &self.root, cx))
    }

    pub(super) fn tree(&self, entries: &[Entry], cx: &Context<Self>) -> Div {
        let mut tree = div().flex_none();
        let active = self.panes.items[&self.panes.active].tab().path();
        let selected = self
            .explorer
            .context
            .as_ref()
            .map(|m| m.path.as_path())
            .or(active);
        let drag = self.drag_preview(cx);
        for (i, entry) in entries.iter().enumerate() {
            let path = &entry.path;
            let branch = self.branches.get(path);
            let folder = entry.folder;
            let source = drag.is_some_and(|d| &d.source == path);
            let target = drag.is_some_and(|d| d.target.as_ref() == Some(path));
            let title = if folder { label(path) } else { name(path) };
            let mut row = div()
                .id(("entry", i))
                .min_h(px(31.))
                .rounded_lg()
                .py_1()
                .pr_2()
                .pl(px(8.))
                .cursor_pointer()
                .flex()
                .items_center()
                .gap_1()
                .when(!source && drag.is_none(), |d| {
                    d.hover(|s| s.bg(rgb(0x373739)))
                })
                .when(drag.is_none() && selected == Some(path), |d| {
                    d.bg(rgb(0x39383e)).text_color(rgb(0xffffff))
                })
                .when(source, |d| {
                    d.bg(rgb(0x895bf5))
                        .text_color(rgb(0xffffff))
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(target, |d| d.text_color(rgb(0xc7adff)))
                .child(
                    div()
                        .w(px(16.))
                        .flex_none()
                        .text_color(rgb(0x919195))
                        .child(match branch {
                            Some(Branch::Loading) => "…",
                            Some(Branch::Open(_)) => "⌄",
                            Some(Branch::Failed(_)) => "!",
                            None if folder => "›",
                            None => "",
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(title))
                        .when_some(branch, |d, b| match b {
                            Branch::Failed(reason) => d.child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0xffb9a9))
                                    .child(format!("Reintentar · {reason}")),
                            ),
                            _ => d,
                        }),
                );
            if folder {
                row = self.destination(row, path, cx);
            } else {
                let target = path.clone();
                let owner = cx.weak_entity();
                row = row
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                            v.show_context(target.clone(), e.position, w, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .on_drag(
                        DragNote {
                            source: path.clone(),
                            epoch: self.explorer.epoch,
                        },
                        move |drag, offset, _, cx| {
                            let root = owner.upgrade().unwrap().read(cx).root.clone();
                            let preview = cx.new(|_| Preview {
                                source: drag.source.clone(),
                                target: None,
                                root,
                                offset,
                            });
                            owner
                                .update(cx, |v, cx| {
                                    v.explorer.drag = Some(preview.downgrade());
                                    v.explorer.hover = None;
                                    v.explorer.error = None;
                                    cx.notify();
                                })
                                .ok();
                            preview
                        },
                    );
            }
            let path = path.clone();
            let mut group = div()
                .id(("branch", i))
                .rounded_md()
                .when(target, |d| d.bg(rgb(0x393246)))
                .child(row.on_click(cx.listener(move |v, _, w, cx| {
                    if folder {
                        v.toggle(path.clone(), cx)
                    } else {
                        v.navigate(Navigation::Open(path.clone()), w, cx)
                    }
                })));
            if let Some(Branch::Open(children)) = branch {
                group = group.child(
                    div()
                        .ml(px(15.))
                        .border_l_1()
                        .border_color(rgb(0x49484e))
                        .pl(px(5.))
                        .when(children.is_empty(), |d| {
                            d.child(
                                div()
                                    .pl_3()
                                    .py_1()
                                    .text_xs()
                                    .text_color(rgb(0xaaaaaf))
                                    .child("Carpeta vacía"),
                            )
                        })
                        .child(self.tree(children, cx)),
                );
            }
            tree = tree.child(group);
        }
        tree
    }
}

use super::*;

struct DragNote {
    source: PathBuf,
    /// Todas las notas que viajan: la elegida entre varias, o solo `source`.
    all: Vec<PathBuf>,
    epoch: u64,
}

pub(super) struct Preview {
    source: PathBuf,
    all: Vec<PathBuf>,
    icon: Option<SharedString>,
    target: Option<PathBuf>,
    root: PathBuf,
    offset: Point<Pixels>,
    since: Instant,
}

/// GPUI ve un arrastre en cuanto el puntero se mueve dos píxeles. Soltar enseguida sobre la
/// misma nota es un clic con mal pulso, no un movimiento.
const SLIP: Duration = Duration::from_millis(450);

/// Lo que reciben las demás apps cuando una nota sale arrastrada de la ventana: sus archivos.
/// Un asistente de IA, una terminal o el Finder los reciben como si vinieran del Finder (una
/// terminal pega la ruta). Solo macOS y Wayland lo permiten; en los demás la nota no sale.
pub(super) fn outbound(paths: &[PathBuf]) -> Option<ExternalDragPayload> {
    let files: Vec<(PathBuf, bool)> = paths
        .iter()
        .filter(|path| path.is_file())
        .map(|path| (path.clone(), false))
        .collect();
    (!files.is_empty()).then(|| ExternalDragPayload::Files(FileDragPaths::new(files)))
}

/// Una nota arrastrada desde la lista de la vista avanzada: dentro de la ventana no va a
/// ninguna parte; fuera, se suelta en otra app.
pub(super) struct ListDrag(pub(super) PathBuf);

/// La etiqueta que sigue al puntero mientras se arrastra una nota de la lista.
pub(super) struct Leaving {
    pub(super) name: String,
    pub(super) offset: Point<Pixels>,
}

impl Render for Leaving {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        div()
            .relative()
            .left(self.offset.x + px(12.))
            .top(self.offset.y + px(12.))
            .child(
                ui::surface(t)
                    .rounded(t.round(8.))
                    .px(px(12.))
                    .py(px(8.))
                    .text_size(px(13.5))
                    .text_color(t.text)
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.muted)
                            .child("Suéltala en otra app"),
                    ),
            )
    }
}

pub(super) fn name(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let offset = self.offset;
        div()
            .relative()
            .left(offset.x + px(12.))
            .top(offset.y + px(12.))
            .child(
                ui::surface(t)
                    .rounded(t.round(8.))
                    .px(px(12.))
                    .py(px(8.))
                    .text_size(px(13.5))
                    .text_color(t.text)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(header::badge(self.icon.as_ref(), 16., t.muted))
                            .child(div().font_weight(FontWeight::MEDIUM).child(
                                if self.all.len() > 1 {
                                    selection::count(self.all.len())
                                } else {
                                    name(&self.source)
                                },
                            )),
                    )
                    .when_some(self.target.as_ref(), |d, path| {
                        let title = if path == &self.root {
                            "la raíz de la bóveda".into()
                        } else {
                            format!("«{}»", label(path))
                        };
                        d.child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.muted)
                                .child(format!("Mover a {title}")),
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
                if state.all.iter().all(|p| p.parent() == Some(&target))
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
                || !folder.starts_with(&v.vault.path)
                || v.explorer.busy
            {
                return;
            }
            // Las que ya están en esa carpeta se quedan; el resto va una detrás de otra.
            let mut moves = drag
                .all
                .iter()
                .filter(|p| p.parent() != Some(&folder))
                .filter_map(|p| Some((p.clone(), folder.join(p.file_name()?))))
                .collect::<Vec<_>>()
                .into_iter();
            let Some((first, dest)) = moves.next() else {
                return;
            };
            v.explorer.error = None;
            v.explorer.queue = moves.collect();
            v.navigate(Navigation::Change(first, Some(dest), false), w, cx);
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
            return self.notes_bar(cx).unwrap_or_else(|| self.toolbar(cx));
        };
        if drag
            .all
            .iter()
            .all(|p| p.parent() == Some(self.vault.path.as_path()))
        {
            return self.toolbar(cx);
        }
        let t = theme::of(cx);
        let over = drag.target.as_ref() == Some(&self.vault.path);
        // Occupy the toolbar slot so that the folders do not shift under the pointer.
        let root = div()
            .id("drop-at-root")
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .rounded(t.round(6.))
            .border_1()
            .border_dashed()
            .border_color(if over { t.accent } else { t.line_strong })
            .text_color(if over { t.accent_text } else { t.muted })
            .when(over, |d| d.bg(t.accent_soft))
            .child("Soltar en la raíz de la bóveda");
        div()
            .h(px(44.))
            .flex_none()
            .flex()
            .px(px(8.))
            .pt(px(8.))
            .pb(px(4.))
            .child(self.destination(root, &self.vault.path, cx))
    }

    /// Alto de una lista ya desplegada, para abrirla y cerrarla sin saltos.
    fn span(&self, entries: &[Entry]) -> f32 {
        if entries.is_empty() {
            return 34.;
        }
        entries
            .iter()
            .map(|entry| match self.branches.get(&entry.path) {
                Some(Branch::Open(children)) => {
                    31. + self.span(children) * self.motion.fold(&entry.path)
                }
                Some(Branch::Failed(_)) => 110.,
                _ => 31.,
            })
            .sum()
    }

    pub(super) fn tree(&self, entries: &[Entry], cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let (hover, press) = (t.hover, t.active);
        let root = std::ptr::eq(entries, self.entries.as_slice());
        let mut tree = div().flex_none().flex().flex_col().gap(px(1.));
        let active = self.panes.items[&self.panes.active].tab().shown();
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
            let source = drag.is_some_and(|d| d.all.contains(path));
            let target = drag.is_some_and(|d| d.target.as_ref() == Some(path));
            let title = if folder {
                label(path)
            } else {
                self.shown_name(path)
            };
            let open = matches!(branch, Some(Branch::Open(_))) && !self.closing(path);
            let unfolded = if matches!(branch, Some(Branch::Open(_))) {
                self.motion.fold(path)
            } else {
                0.
            };
            let many = &self.explorer.selection.notes;
            let chosen = drag.is_none()
                && if many.is_empty() {
                    selected == Some(path)
                } else {
                    many.contains(path)
                };
            let mut row = div()
                .id(("entry", i))
                .role(Role::Button)
                .aria_label(title.clone())
                .aria_selected(chosen)
                .when(folder, |d| d.aria_expanded(open))
                .min_h(px(30.))
                .rounded(t.round(6.))
                .px(px(8.))
                .cursor_pointer()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_color(if folder { t.text } else { t.muted })
                .child(motion::glow("chosen", t.accent_soft, 6., chosen))
                .when(drag.is_none() && !chosen, |d| {
                    // Responde al pulsar, sin esperar a que se suelte el botón.
                    d.child(motion::hover(hover, 6.))
                        .active(move |s| s.bg(press))
                })
                .when(chosen, |d| {
                    d.text_color(t.text).font_weight(FontWeight::MEDIUM)
                })
                // La fila elegida con el teclado lleva un borde, como un botón enfocado.
                .border_1()
                .border_color(transparent_black())
                .when(
                    self.keys.lit == super::keyboard::Region::Tree
                        && self.keys.cursor.as_ref() == Some(path),
                    |d| d.border_color(t.text),
                )
                .when(source, |d| d.opacity(0.45))
                .when(target, |d| d.text_color(t.accent_text))
                .child(match branch {
                    Some(Branch::Loading) => {
                        motion::pulse("loading", ui::icon("folder", 16., t.accent_text))
                            .into_any_element()
                    }
                    Some(Branch::Failed(_)) => ui::icon("alert", 16., t.danger).into_any_element(),
                    Some(_) if open => ui::icon("folder-open", 16., t.muted).into_any_element(),
                    _ if folder => ui::icon("folder", 16., t.muted).into_any_element(),
                    _ if crate::sql::is_sql(&entry.path) => {
                        let icon = crate::sql::vault::Dialect::of(&entry.path)
                            .map_or("code", crate::sql::vault::Dialect::icon);
                        ui::icon(icon, 16., if chosen { t.accent_text } else { t.faint })
                            .into_any_element()
                    }
                    _ if crate::bases::is_base(&entry.path) => {
                        ui::icon("table", 16., if chosen { t.accent_text } else { t.faint })
                            .into_any_element()
                    }
                    _ if is_canvas(path) => {
                        ui::icon("pencil", 16., t.accent_text).into_any_element()
                    }
                    _ => header::badge(
                        entry.icon.as_ref(),
                        16.,
                        if chosen { t.accent_text } else { t.faint },
                    ),
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(title))
                        .when_some(self.explorer.privacy.badge(path), |d, label| {
                            d.child(div().text_xs().text_color(t.muted).child(label))
                        })
                        .when_some(branch, |d, b| match b {
                            Branch::Failed(reason) => d.child(
                                div()
                                    .pb(px(4.))
                                    .text_xs()
                                    .text_color(t.danger)
                                    .child(format!("{reason} Pulsa para reintentar.")),
                            ),
                            _ => d,
                        }),
                )
                .when(folder, |d| {
                    d.child(ui::icon("chevron-right", 14., t.faint).with_transformation(
                        Transformation::rotate(radians(unfolded * std::f32::consts::FRAC_PI_2)),
                    ))
                });
            let menu_path = path.clone();
            row = row.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                    v.show_context(menu_path.clone(), folder, e.position, w, cx);
                    cx.stop_propagation();
                }),
            );
            if folder {
                row = self.destination(row, path, cx);
            } else {
                let owner = cx.weak_entity();
                let own = path.clone();
                let icon = entry.icon.clone();
                // Si la nota forma parte de una selección, el arrastre lleva toda la selección.
                let all = match &self.explorer.selection.notes {
                    many if many.len() > 1 && many.contains(path) => many.clone(),
                    _ => vec![path.clone()],
                };
                row = row
                    .on_drop(cx.listener(move |v, drag: &DragNote, w, cx| {
                        let slip = v
                            .explorer
                            .drag
                            .take()
                            .and_then(|preview| preview.upgrade())
                            .is_some_and(|preview| preview.read(cx).since.elapsed() < SLIP);
                        cx.notify();
                        if slip && drag.source == own {
                            v.navigate(Navigation::Open(own.clone()), w, cx);
                        }
                    }))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_mouse_down(MouseButton::Middle, {
                        let note = path.clone();
                        cx.listener(move |v, _, w, cx| {
                            w.prevent_default();
                            cx.stop_propagation();
                            v.open_behind(note.clone(), w, cx);
                        })
                    })
                    .on_drag(
                        DragNote {
                            source: path.clone(),
                            all: all.clone(),
                            epoch: self.explorer.epoch,
                        },
                        move |drag, offset, _, cx| {
                            let root = owner.upgrade().unwrap().read(cx).vault.path.clone();
                            let preview = cx.new(|_| Preview {
                                source: drag.source.clone(),
                                all: drag.all.clone(),
                                icon: icon.clone(),
                                target: None,
                                root,
                                offset,
                                since: Instant::now(),
                            });
                            owner
                                .update(cx, |v, cx| {
                                    v.explorer.drag = Some(preview.downgrade());
                                    v.explorer.error = None;
                                    cx.notify();
                                })
                                .ok();
                            preview
                        },
                    )
                    .external_drag_payload(|drag: &DragNote, _, _| outbound(&drag.all));
            }
            let path = path.clone();
            let mut group = div()
                .id(("branch", i))
                .rounded(t.round(6.))
                .when(target, |d| d.bg(t.accent_soft))
                .child(row.on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                    if folder {
                        v.toggle(path.clone(), cx)
                    } else if is_canvas(&path) || !v.pick_note(&path, e.modifiers(), cx) {
                        v.clear_selection(cx);
                        v.navigate(Navigation::Open(path.clone()), w, cx)
                    }
                })));
            if let Some(Branch::Open(children)) = branch {
                let moving = unfolded < 1.;
                let children_view = div()
                    .ml(px(15.5))
                    .border_l_1()
                    .border_color(t.line)
                    .pl(px(7.))
                    .when(children.is_empty(), |d| {
                        d.child(
                            div()
                                .px(px(8.))
                                .py(px(6.))
                                .text_size(px(12.5))
                                .text_color(t.faint)
                                .child("Carpeta vacía"),
                        )
                    })
                    .child(self.tree(children, cx));
                group = group.child(
                    div()
                        .when(moving, |d| {
                            d.max_h(px(self.span(children) * unfolded))
                                .overflow_hidden()
                                .opacity(unfolded)
                        })
                        .child(children_view),
                );
            }
            let arrival = if root { self.motion.arrival(i) } else { 1. };
            if arrival < 1. {
                group = group
                    .relative()
                    .left(px(-10. * (1. - arrival)))
                    .opacity(arrival);
            }
            tree = tree.child(group);
        }
        tree
    }
}

#[cfg(test)]
mod outbound_tests {
    use super::{ExternalDragPayload, outbound};
    use std::{fs, io};

    #[test]
    fn only_notes_that_exist_leave_the_window() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let note = dir.path().join("Plan.md");
        fs::write(&note, "# Plan\n")?;
        let gone = dir.path().join("Borrada.md");
        let Some(ExternalDragPayload::Files(files)) =
            outbound(&[note.clone(), gone.clone(), dir.path().to_path_buf()])
        else {
            panic!("la nota que existe debe salir");
        };
        assert_eq!(files.entries(), &[(note, false)]);
        assert_eq!(outbound(&[gone]), None);
        Ok(())
    }
}

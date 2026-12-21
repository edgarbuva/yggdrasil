//! Etiquetas en la barra lateral: un árbol con cuántas notas lleva cada una. Sale del grafo
//! de la bóveda, que ya las tiene apuntadas, sin releer ninguna nota.
use super::*;
use crate::tags::Node;
use std::{cell::RefCell, collections::HashSet, rc::Rc};

#[derive(Default)]
pub(super) struct Tagging {
    /// La sección está abierta. Empieza plegada: solo se ve su título y cuántas hay.
    pub open: bool,
    /// Ramas desplegadas, por su etiqueta entera.
    pub expanded: HashSet<String>,
    /// El árbol de la última versión del grafo, para no rehacerlo en cada cuadro.
    tree: RefCell<Option<(u64, Rc<Vec<Node>>)>>,
}

impl Workspace {
    pub(super) fn tag_tree(&self) -> Option<Rc<Vec<Node>>> {
        let graph = self.links.graph()?;
        let rev = self.links.rev();
        let mut cached = self.tagging.tree.borrow_mut();
        if let Some((at, tree)) = cached.as_ref()
            && *at == rev
        {
            return Some(tree.clone());
        }
        let tree = Rc::new(graph.tag_tree());
        *cached = Some((rev, tree.clone()));
        Some(tree)
    }

    /// Las etiquetas de la bóveda en la barra lateral. Sin etiquetas, no se ve.
    pub(super) fn tag_section(&self, cx: &Context<Self>) -> Option<Div> {
        let tree = self.tag_tree()?;
        if tree.is_empty() {
            return None;
        }
        let t = theme::of(cx);
        let open = self.tagging.open;
        let mut section = div()
            .flex()
            .flex_col()
            .pb(px(8.))
            .mb(px(4.))
            .border_b_1()
            .border_color(t.line)
            .child(
                div()
                    .id("tags-head")
                    .role(Role::Button)
                    .aria_label("Etiquetas")
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(t.round(6.))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover))
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.muted)
                    .child(ui::icon("hash", 13., t.muted))
                    .child(div().flex_1().child("Etiquetas"))
                    .child(div().text_color(t.faint).child(tree.len().to_string()))
                    .child(ui::icon(
                        if open {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        12.,
                        t.faint,
                    ))
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.tagging.open = !view.tagging.open;
                        cx.notify();
                    })),
            );
        if open {
            let mut rows = Vec::new();
            self.tag_rows(&tree, 0, &mut rows, cx);
            section = section.children(rows);
        }
        Some(section)
    }

    pub(super) fn tag_rows(
        &self,
        level: &[Node],
        depth: usize,
        rows: &mut Vec<Stateful<Div>>,
        cx: &Context<Self>,
    ) {
        let t = theme::of(cx);
        let advanced = theme::advanced(cx);
        for node in level {
            let expanded = self.tagging.expanded.contains(&node.path);
            let (path, toggle) = (node.path.clone(), node.path.clone());
            let branch = !node.children.is_empty();
            rows.push(
                div()
                    .id(SharedString::from(format!("tag-{}", node.path)))
                    .role(Role::Button)
                    .aria_label(format!("#{}, {} hojas", node.path, node.count))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .h(px(28.))
                    .pl(px(8. + 14. * depth as f32))
                    .pr(px(8.))
                    .rounded(t.round(6.))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover))
                    .child(
                        div()
                            .id(SharedString::from(format!("tag-fold-{}", node.path)))
                            .flex_none()
                            .w(px(14.))
                            .when(branch, |d| {
                                d.child(ui::icon(
                                    if expanded {
                                        "chevron-down"
                                    } else {
                                        "chevron-right"
                                    },
                                    12.,
                                    t.faint,
                                ))
                                .on_click(cx.listener(
                                    move |view, _, _, cx| {
                                        cx.stop_propagation();
                                        if !view.tagging.expanded.remove(&toggle) {
                                            view.tagging.expanded.insert(toggle.clone());
                                        }
                                        cx.notify();
                                    },
                                ))
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(t.accent_text)
                            .child(format!("#{}", node.name)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(11.5))
                            .text_color(t.faint)
                            .child(node.count.to_string()),
                    )
                    .when(advanced && self.tag_filtered(&node.path), |d| {
                        d.bg(t.accent_soft)
                    })
                    .on_click(cx.listener(move |view, _, window, cx| {
                        // En la vista avanzada acota la lista; en la simple, busca.
                        if theme::advanced(cx) {
                            view.toggle_tag_filter(&path, cx);
                        } else {
                            view.open_palette_with(&format!("#{path}"), window, cx);
                        }
                    })),
            );
            if expanded {
                self.tag_rows(&node.children, depth + 1, rows, cx);
            }
        }
    }
}

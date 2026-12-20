//! Consultas vivas: un bloque ```consulta se ve, mientras no se edita, como la lista de
//! notas que cumplen sus filtros. Es una Base en línea: lo lee `bases::inline` y lo
//! ejecuta `bases::query`, en segundo plano.
//!
//! *Memoria:* se guardan como mucho `MOST` consultas, solo las que se pintaron en el
//! último cuadro (`sweep`), y de cada una solo las `ROWS` primeras filas. Al guardar
//! cualquier nota se marcan para repetir (`stale`) y se repiten al volver a pintarse; la
//! lista vieja se sigue viendo mientras tanto.
use super::{NoteLink, TextInput};
use crate::{
    bases::{self, Found, found_of},
    links,
    theme::Theme,
    ui,
};
use gpui::{
    Context, FontWeight, InteractiveElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

/// Consultas distintas que se guardan a la vez.
const MOST: usize = 8;
/// Notas que se enseñan de una consulta.
const ROWS: usize = 50;
struct Query {
    /// `None` hasta la primera respuesta.
    state: Option<Result<Rc<Found>, Rc<str>>>,
    /// Alguna nota cambió desde la última vez.
    stale: bool,
    task: Option<gpui::Task<()>>,
}

#[derive(Default)]
pub(super) struct Queries {
    cache: RefCell<HashMap<String, Query>>,
    used: RefCell<HashSet<String>>,
}

impl Queries {
    /// Suelta las que no se pintaron desde el último barrido.
    pub(super) fn sweep(&self) {
        let used = std::mem::take(&mut *self.used.borrow_mut());
        self.cache
            .borrow_mut()
            .retain(|source, _| used.contains(source));
    }

    /// La nota ya no se ve: se suelta todo.
    pub(super) fn rest(&self) {
        self.cache.borrow_mut().clear();
        self.used.borrow_mut().clear();
    }

    /// Una nota se guardó: todas pueden haber cambiado. Devuelve si había alguna.
    pub(super) fn stale(&self) -> bool {
        let mut cache = self.cache.borrow_mut();
        for query in cache.values_mut() {
            query.stale = true;
        }
        !cache.is_empty()
    }
}

impl TextInput {
    /// Lo que hay de la consulta `source`; si aún no se tiene, o cambió algo, se pide.
    fn query_state(
        &self,
        source: &str,
        cx: &mut Context<Self>,
    ) -> Option<Result<Rc<Found>, Rc<str>>> {
        let body = self.body.as_ref()?;
        body.queries.used.borrow_mut().insert(source.to_owned());
        let mut cache = body.queries.cache.borrow_mut();
        if let Some(query) = cache.get_mut(source) {
            if query.stale && query.task.is_none() {
                query.stale = false;
                query.task = Some(self.run_query(source, cx));
            }
            return query.state.clone();
        }
        if cache.len() >= MOST {
            return Some(Err("Hay demasiadas consultas a la vista.".into()));
        }
        let task = self.run_query(source, cx);
        cache.insert(
            source.to_owned(),
            Query {
                state: None,
                stale: false,
                task: Some(task),
            },
        );
        None
    }

    fn run_query(&self, source: &str, cx: &mut Context<Self>) -> gpui::Task<()> {
        let body = self.body.as_ref().expect("solo se piden con cuerpo");
        let root = body.root.clone();
        let me = links::path(&root, &body.around.from);
        let (key, text) = (source.to_owned(), source.to_owned());
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move {
                    let base = bases::inline(&text)?;
                    let table = bases::query::query(&root, &base, None)?;
                    Ok::<_, String>(found_of(table, &root, &me, ROWS))
                })
                .await;
            this.update(cx, |input, cx| {
                let Some(body) = input.body.as_ref() else {
                    return;
                };
                if let Some(query) = body.queries.cache.borrow_mut().get_mut(&key) {
                    query.state = Some(found.map(Rc::new).map_err(Into::into));
                    query.task = None;
                }
                cx.notify();
            })
            .ok();
        })
    }

    /// La lista de una consulta. Al pulsarla se edita el bloque; cada nota se abre con
    /// un clic. Devuelve también si ya tiene su alto definitivo.
    pub(super) fn query_view(
        &self,
        source: &str,
        start: usize,
        t: &'static Theme,
        cx: &mut Context<Self>,
    ) -> (gpui::Stateful<gpui::Div>, bool) {
        let state = self.query_state(source, cx);
        let settled = state.is_some();
        let count = match &state {
            Some(Ok(found)) => match found.total {
                0 => "ninguna nota".to_owned(),
                1 => "1 nota".to_owned(),
                n => format!("{n} notas"),
            },
            _ => String::new(),
        };
        let head = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(12.5))
            .text_color(t.muted)
            .child(ui::icon("search", 14., t.faint))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Consulta"))
            .child(div().flex_1().min_w_0().truncate().child(count));
        let mut card = div()
            .id(("query", start))
            .w_full()
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(14.))
            .py(px(10.))
            .rounded(t.round(8.))
            .border_l_2()
            .border_color(t.accent)
            .bg(t.code)
            .line_height(px(24.))
            .child(head)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |input, _, window, cx| {
                    cx.stop_propagation();
                    input.close_menus(cx);
                    window.focus(&input.focus_handle, cx);
                    input.move_to(start, window, cx);
                }),
            );
        card = match state {
            None => card.child(div().text_color(t.faint).child("Buscando…")),
            Some(Err(why)) => card.child(div().text_color(t.faint).child(why.to_string())),
            Some(Ok(found)) if found.hits.is_empty() => card.child(
                div()
                    .text_color(t.faint)
                    .child("Ninguna nota cumple la consulta."),
            ),
            Some(Ok(found)) => {
                let more = found.total.saturating_sub(found.hits.len());
                let rows = found.hits.iter().enumerate().map(|(i, hit)| {
                    let target = format!("/{}", hit.id);
                    div()
                        .id(("query-hit", start * 64 + i))
                        .flex()
                        .items_baseline()
                        .gap(px(10.))
                        .px(px(6.))
                        .mx(px(-6.))
                        .rounded(t.round(6.))
                        .cursor_pointer()
                        .hover(|d| d.bg(t.hover))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(NoteLink {
                                target: target.clone(),
                                open: true,
                            });
                        }))
                        .child(
                            div()
                                .flex_none()
                                .max_w(px(320.))
                                .truncate()
                                .text_color(t.accent)
                                .child(hit.name.clone()),
                        )
                        .when(!hit.rest.is_empty(), |d| {
                            d.child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.))
                                    .text_color(t.muted)
                                    .child(hit.rest.clone()),
                            )
                        })
                });
                card.children(rows).when(more > 0, |d| {
                    d.child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.faint)
                            .child(format!("y {more} más")),
                    )
                })
            }
        };
        (card.when(!settled, |d| d.opacity(0.7)), settled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_list_leaves_out_its_own_note_and_names_the_columns() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (path, text) in [
            ("Ideas/Una.md", "---\nestado: hecho\n---\n#idea"),
            ("Ideas/Dos.md", "#idea sin estado"),
            (
                "Índice.md",
                "```consulta\nfile.hasTag(\"idea\")\n```\n#idea",
            ),
        ] {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let base = bases::inline(
            "filters: file.hasTag(\"idea\")\nviews:\n  - type: table\n    order: [file.name, estado]\n",
        )
        .unwrap();
        let table = bases::query::query(root, &base, None).unwrap();
        assert_eq!(table.total, 3);
        let found = found_of(table, root, &root.join("Índice.md"), ROWS);
        assert_eq!(found.total, 2);
        let hits: Vec<_> = found
            .hits
            .iter()
            .map(|h| (h.id.as_str(), h.name.as_str(), h.rest.as_str()))
            .collect();
        assert_eq!(
            hits,
            [
                ("Ideas/Dos", "Dos", ""),
                ("Ideas/Una", "Una", "estado: hecho")
            ]
        );
    }
}

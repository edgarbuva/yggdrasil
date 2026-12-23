//! El kanban de una hoja, pintado: tarjetas que se arrastran entre columnas, se escriben y se
//! quitan ahí mismo. Cada cambio reescribe solo su tabla y se deshace como cualquier otro.
use super::{
    NoteLink, TextInput,
    markdown::Block,
    table::{self, Align},
    visual,
};
use crate::{
    board::{self, Board, Column},
    motion,
    theme::{self, Theme},
    ui,
};
use gpui::{prelude::*, *};
use std::ops::Range;

const COLUMN: f32 = 192.;
/// Tarjetas que se pintan como mucho en una columna: GPUI construye todas en cada cuadro.
const MOST: usize = 60;

/// Lo que se está escribiendo en el tablero.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Spot {
    Card(usize, usize),
    NewCard(usize),
    Name(usize),
    NewColumn,
}

pub(super) struct Writing {
    /// Dónde empieza la tabla del tablero.
    at: usize,
    spot: Spot,
    field: Entity<TextInput>,
}

/// Una tarjeta que se arrastra.
struct Card {
    at: usize,
    /// El texto de la hoja al empezar: si cambió, la tarjeta ya no es la que era.
    content: SharedString,
    from: (usize, usize),
    name: SharedString,
}

struct Ghost(SharedString);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        div()
            .max_w(px(COLUMN))
            .px(px(11.))
            .py(px(7.))
            .rounded(t.round(8.))
            .bg(t.raised)
            .border_1()
            .border_color(t.accent)
            .shadow_md()
            .text_size(px(13.5))
            .text_color(t.text)
            .child(self.0.clone())
    }
}

/// Markdown de un kanban nuevo, vacío.
pub(super) fn fresh(eol: &str) -> String {
    let columns = board::START.map(|name| Column {
        name: name.to_owned(),
        cards: Vec::new(),
    });
    let grid = Board {
        columns: columns.into(),
    }
    .grid();
    let mark = crate::chart::comment(crate::chart::Kind::Board);
    format!("{mark}{eol}{}", table::write(&grid, &[], eol))
}

impl TextInput {
    /// La tabla del tablero que empieza en `at`, si sigue ahí.
    fn board_table(&self, at: usize) -> Option<Block> {
        let list = self.list();
        let table = (list.iter()).find_map(|b| b.board.clone().filter(|r| r.start == at))?;
        Some(Block {
            rows: table::rows(&self.content, table.clone()),
            range: table,
            ..Default::default()
        })
    }

    fn board_of(&self, table: &Range<usize>) -> Board {
        let rows: Vec<Vec<String>> = (table::rows(&self.content, table.clone()).iter())
            .map(|row| {
                row.iter()
                    .map(|cell| self.content[cell.clone()].to_owned())
                    .collect()
            })
            .collect();
        Board::read(&rows)
    }

    /// Cambia el tablero que empieza en `at` y reescribe su tabla.
    fn change_board(
        &mut self,
        at: usize,
        change: impl FnOnce(&mut Board),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(block) = self.board_table(at) else {
            return;
        };
        let old = self.board_of(&block.range);
        let mut new = old.clone();
        change(&mut new);
        if new == old || new.columns.is_empty() {
            return;
        }
        // La alineación solo vale si las columnas siguen siendo las mismas.
        let same = new.columns.len() == old.columns.len()
            && (new.columns.iter().zip(&old.columns)).all(|(a, b)| a.name == b.name);
        let sides: Vec<Align> = match same {
            true => table::aligns(&self.content, &block),
            false => Vec::new(),
        };
        let table = table::write(&new.grid(), &sides, visual::eol(&self.content));
        let range = block.range.clone();
        let text = format!(
            "{}{table}{}",
            &self.content[..range.start],
            &self.content[range.end..]
        );
        self.swap(text, window, cx);
    }

    fn write_board(&mut self, at: usize, spot: Spot, window: &mut Window, cx: &mut Context<Self>) {
        let Some(block) = self.board_table(at) else {
            return;
        };
        let now = self.board_of(&block.range);
        let (text, hint) = match spot {
            Spot::Card(c, i) => {
                let card = now.columns.get(c).and_then(|c| c.cards.get(i));
                (
                    card.map(|card| card.replace("\\|", "|")),
                    "Texto de la tarjeta",
                )
            }
            Spot::NewCard(_) => (None, "Texto de la tarjeta"),
            Spot::Name(c) => (
                now.columns.get(c).map(|c| c.name.clone()),
                "Nombre de la columna",
            ),
            Spot::NewColumn => (None, "Nombre de la columna"),
        };
        let field = cx.new(|cx| {
            let mut field = super::with_name(cx, text.unwrap_or_default());
            field.placeholder = hint.into();
            field
        });
        self.close_menus(cx);
        let focus = field.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
        if let Some(body) = self.body.as_mut() {
            body.board = Some(Writing { at, spot, field });
        }
        cx.notify();
    }

    /// Guarda lo escrito. Con `more`, tras una tarjeta nueva se queda listo para otra.
    fn save_board(&mut self, more: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Writing { at, spot, field }) = self.body.as_mut().and_then(|b| b.board.take())
        else {
            return;
        };
        let typed = table::fit(field.read(cx).content.trim());
        window.focus(&self.focus_handle, cx);
        cx.notify();
        if typed.is_empty() {
            // Vaciar una tarjeta la quita; un nombre vacío no cambia nada.
            if let Spot::Card(c, i) = spot {
                self.change_board(at, |b| drop(b.columns[c].cards.remove(i)), window, cx);
            }
            return;
        }
        self.change_board(
            at,
            |b| match spot {
                Spot::Card(c, i) => {
                    if let Some(card) = b.columns.get_mut(c).and_then(|c| c.cards.get_mut(i)) {
                        *card = typed;
                    }
                }
                Spot::NewCard(c) => {
                    if let Some(column) = b.columns.get_mut(c) {
                        column.cards.push(typed);
                    }
                }
                Spot::Name(c) => {
                    if let Some(column) = b.columns.get_mut(c) {
                        column.name = typed;
                    }
                }
                Spot::NewColumn => b.columns.push(Column {
                    name: typed,
                    cards: Vec::new(),
                }),
            },
            window,
            cx,
        );
        if more && matches!(spot, Spot::NewCard(_)) {
            self.write_board(at, spot, window, cx);
        }
    }

    fn drop_card(
        &mut self,
        card: &Card,
        at: usize,
        to: usize,
        before: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if card.at == at && card.content == self.content {
            let from = card.from;
            self.change_board(at, |b| b.carry(from, to, before), window, cx);
        }
    }

    /// El tablero del bloque `block`. `active` si el cursor está en él: se borra entero.
    pub(super) fn board_view(
        &self,
        block: &Block,
        active: bool,
        t: &'static Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let table = block.board.clone().unwrap_or(block.range.clone());
        let at = table.start;
        let now = self.board_of(&table);
        let writing = self
            .body
            .as_ref()
            .and_then(|b| b.board.as_ref())
            .filter(|w| w.at == at);
        let field = |spot: Spot, cx: &Context<Self>| {
            let writing = writing.filter(|w| w.spot == spot)?;
            Some(
                div()
                    .w_full()
                    .on_key_down(cx.listener(|input, e: &KeyDownEvent, window, cx| {
                        match e.keystroke.key.as_str() {
                            "enter" => input.save_board(true, window, cx),
                            "escape" => {
                                if let Some(body) = input.body.as_mut() {
                                    body.board = None;
                                }
                                window.focus(&input.focus_handle, cx);
                                cx.notify();
                            }
                            _ => return,
                        }
                        cx.stop_propagation();
                        window.prevent_default();
                    }))
                    .on_mouse_down_out(
                        cx.listener(|input, _, window, cx| input.save_board(false, window, cx)),
                    )
                    .child(writing.field.clone()),
            )
        };
        let id = |what: &str, c: usize, i: usize| -> SharedString {
            format!("board-{at}-{what}-{c}-{i}").into()
        };
        let small = |id: SharedString, icon, label: &'static str| {
            ui::icon_button(id, icon, label, None, t).size(px(22.))
        };
        let count = now.columns.len();
        let columns: Vec<_> = now
            .columns
            .iter()
            .enumerate()
            .map(|(c, column)| {
                let name = match field(Spot::Name(c), cx) {
                    Some(field) => field.into_any_element(),
                    None => div()
                        .id(id("name", c, 0))
                        .role(Role::Button)
                        .aria_label(format!("Renombrar la columna {}", column.name))
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .cursor(CursorStyle::IBeam)
                        .child(if column.name.is_empty() {
                            "Sin nombre".to_owned()
                        } else {
                            board::plain(&column.name)
                        })
                        .on_click(cx.listener(move |input, _, window, cx| {
                            input.write_board(at, Spot::Name(c), window, cx)
                        }))
                        .into_any_element(),
                };
                let slide = |by: isize, icon, label| {
                    small(id(label, c, 0), icon, label).on_click(cx.listener(
                        move |input, _, window, cx| {
                            input.change_board(at, |b| b.slide(c, by), window, cx)
                        },
                    ))
                };
                let tools = div()
                    .flex_none()
                    .flex()
                    .invisible()
                    .group_hover("board-column", |s| s.visible())
                    .when(c > 0, |d| {
                        d.child(slide(-1, "left", "Mover la columna a la izquierda"))
                    })
                    .when(c + 1 < count, |d| {
                        d.child(slide(1, "right", "Mover la columna a la derecha"))
                    })
                    // Con tarjetas dentro no se quita: se perderían de un clic.
                    .when(column.cards.is_empty() && count > 1, |d| {
                        d.child(
                            small(id("drop", c, 0), "close", "Quitar la columna").on_click(
                                cx.listener(move |input, _, window, cx| {
                                    let drop = |b: &mut Board| drop(b.columns.remove(c));
                                    input.change_board(at, drop, window, cx)
                                }),
                            ),
                        )
                    });
                let cards = column
                    .cards
                    .iter()
                    .enumerate()
                    .take(MOST)
                    .map(|(i, card)| {
                        if let Some(field) = field(Spot::Card(c, i), cx) {
                            return field.into_any_element();
                        }
                        let shown: SharedString = board::plain(card).into();
                        let drag = Card {
                            at,
                            content: self.content.clone(),
                            from: (c, i),
                            name: shown.clone(),
                        };
                        let accent = t.accent;
                        div()
                            .id(id("card", c, i))
                            .role(Role::Button)
                            .aria_label(format!("Tarjeta: {shown}"))
                            .group("board-card")
                            .relative()
                            .w_full()
                            .px(px(11.))
                            .py(px(7.))
                            .rounded(t.round(8.))
                            .bg(t.raised)
                            .border_1()
                            .border_color(t.line)
                            .hover(|s| s.border_color(t.line_strong))
                            .cursor_grab()
                            .text_size(px(14.))
                            .line_height(px(20.))
                            .child(shown)
                            .child(
                                div()
                                    .absolute()
                                    .top(px(4.))
                                    .right(px(4.))
                                    .flex()
                                    .rounded(t.round(6.))
                                    .bg(t.raised)
                                    .invisible()
                                    .group_hover("board-card", |s| s.visible())
                                    .children(board::link(card).map(|target| {
                                        small(id("open", c, i), "link", "Abrir la hoja").on_click(
                                            cx.listener(move |_, _, _, cx| {
                                                cx.stop_propagation();
                                                cx.emit(NoteLink {
                                                    target: target.clone(),
                                                    open: true,
                                                })
                                            }),
                                        )
                                    }))
                                    .child(
                                        small(id("trash", c, i), "close", "Quitar la tarjeta")
                                            .on_click(cx.listener(move |input, _, window, cx| {
                                                cx.stop_propagation();
                                                let drop = |b: &mut Board| {
                                                    drop(b.columns[c].cards.remove(i))
                                                };
                                                input.change_board(at, drop, window, cx)
                                            })),
                                    ),
                            )
                            .on_click(cx.listener(move |input, _, window, cx| {
                                input.write_board(at, Spot::Card(c, i), window, cx)
                            }))
                            .on_drag(drag, |drag, _, _, cx| {
                                let name = drag.name.clone();
                                cx.new(|_| Ghost(name))
                            })
                            // Soltar encima de otra tarjeta la deja delante de ella.
                            .drag_over::<Card>(move |s, _, _, _| s.border_color(accent))
                            .on_drop(cx.listener(move |input, card: &Card, window, cx| {
                                cx.stop_propagation();
                                input.drop_card(card, at, c, Some(i), window, cx)
                            }))
                            .into_any_element()
                    })
                    .collect::<Vec<_>>();
                let more = column.cards.len().saturating_sub(MOST);
                let add = match field(Spot::NewCard(c), cx) {
                    Some(field) => field.into_any_element(),
                    None => plus(id("add", c, 0), "Añadir tarjeta", t)
                        .on_click(cx.listener(move |input, _, window, cx| {
                            input.write_board(at, Spot::NewCard(c), window, cx)
                        }))
                        .into_any_element(),
                };
                let soft = t.hover;
                div()
                    .id(id("column", c, 0))
                    .group("board-column")
                    // Tres caben en una hoja de ancho normal, sin desplazarse.
                    .flex_1()
                    .flex_basis(px(COLUMN))
                    .min_w(px(COLUMN))
                    .max_w(px(COLUMN * 1.6))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .p(px(8.))
                    .rounded(t.round(10.))
                    .bg(t.code)
                    .drag_over::<Card>(move |s, _, _, _| s.bg(soft))
                    .on_drop(cx.listener(move |input, card: &Card, window, cx| {
                        input.drop_card(card, at, c, None, window, cx)
                    }))
                    .child(
                        div()
                            .h(px(24.))
                            .px(px(4.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.muted)
                            .child(name)
                            .child(tools)
                            .child(
                                div()
                                    .flex_none()
                                    .text_color(t.faint)
                                    .child(column.cards.len().to_string()),
                            ),
                    )
                    .children(cards)
                    .when(more > 0, |d| {
                        d.child(
                            div()
                                .px(px(4.))
                                .text_size(px(12.5))
                                .text_color(t.faint)
                                .child(format!("y {more} más: se ven al verlo como tabla")),
                        )
                    })
                    .child(add)
            })
            .collect();
        let end = div()
            .flex_none()
            .w(px(170.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(match field(Spot::NewColumn, cx) {
                Some(field) => field.into_any_element(),
                None => plus(id("grow", 0, 0), "Añadir columna", t)
                    .on_click(cx.listener(move |input, _, window, cx| {
                        input.write_board(at, Spot::NewColumn, window, cx)
                    }))
                    .into_any_element(),
            })
            .child(
                ui::menu_item(id("table", 0, 0), "table", "Ver como tabla", t)
                    .h(px(28.))
                    .text_size(px(13.))
                    .text_color(t.faint)
                    .on_click(cx.listener(move |input, _, window, cx| {
                        let made = crate::chart::set(&input.content, at, None);
                        if let Some((text, shift)) = made {
                            window.focus(&input.focus_handle, cx);
                            let start = at.saturating_add_signed(shift);
                            let end = start + (table.end - at);
                            let block = Block {
                                rows: table::rows(&text, start..end),
                                ..Default::default()
                            };
                            let caret = match table::is(&block) {
                                true => table::caret(&text, &block, 0, 0),
                                false => start,
                            };
                            input.commit(visual::Edit::new(text, caret), window, cx);
                        }
                    })),
            );
        div()
            .id(("board", at))
            .w_full()
            .p(px(4.))
            .rounded(t.round(12.))
            .border_2()
            .border_color(if active {
                t.accent
            } else {
                transparent_black()
            })
            .overflow_x_scroll()
            .flex()
            .items_start()
            .gap(px(10.))
            .line_height(px(20.))
            // Pulsar el tablero no mueve el cursor de la hoja.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(columns)
            .child(end)
    }
}

fn plus(id: SharedString, label: &'static str, t: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .h(px(28.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(t.round(7.))
        .cursor_pointer()
        .text_size(px(13.))
        .text_color(t.muted)
        .child(motion::hover(t.hover, 7.))
        .child(ui::icon("plus", 14., t.muted))
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::super::markdown::blocks;
    use super::{fresh, table, visual};

    #[test]
    fn a_fresh_board_is_a_marked_table() {
        let text = format!("Antes\n\n{}\n\nDespués", fresh("\n"));
        let list = blocks(&text);
        let board = list.iter().find_map(|b| b.board.clone()).unwrap();
        assert_eq!(table::rows(&text, board)[0].len(), 3);
        // Es un solo bloque, que se quita entero.
        let i = list.iter().position(|b| b.board.is_some()).unwrap();
        assert!(list[i].solid() && !list.iter().any(table::is));
        assert_eq!(visual::remove(&text, i).text, "Antes\n\nDespués");
        // Sin el comentario vuelve a ser una tabla.
        let start = list[i].board.clone().unwrap().start;
        let (plain, _) = crate::chart::set(&text, start, None).unwrap();
        assert!(blocks(&plain).iter().any(table::is));
    }
}

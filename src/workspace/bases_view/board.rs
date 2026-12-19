//! Las otras vistas de una Base: kanban (columnas por el valor de una propiedad; mover una
//! tarjeta lo cambia), tarjetas (con el icono y la portada de cada nota) y calendario (un
//! mes, cada nota en el día de una propiedad de fecha).
//!
//! *Memoria:* las tres pintan de las filas que ya tiene la tabla, sin leer nada más, y
//! enseñan como mucho `MOST` tarjetas por columna o por vista.
use super::*;
use crate::bases::query::{Group, Row};
use jiff::civil::Date;
use std::collections::HashMap;

/// Tarjetas que se pintan como mucho en una columna o en la vista de tarjetas. GPUI
/// construye todas las que se pintan en cada cuadro y su arena no vuelve a encoger: con
/// 200 por columna, un kanban de 1 000 notas dejaba 25 MB de más tras cerrarlo.
const MOST: usize = 50;
/// Notas que se ven en un día del calendario; el resto se cuenta.
const DAY: usize = 3;
const COLUMN: f32 = 264.;
const CARD: f32 = 232.;
const MONTHS: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];
const WEEKDAYS: [&str; 7] = ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"];

/// Una tarjeta que se arrastra a otra columna.
struct CardDrag {
    path: PathBuf,
}

/// Lo que se ve bajo el puntero mientras se arrastra.
struct CardGhost {
    name: SharedString,
}

impl Render for CardGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        div()
            .px(px(12.))
            .py(px(8.))
            .rounded(t.round(8.))
            .bg(t.raised)
            .border_1()
            .border_color(t.accent)
            .shadow_md()
            .text_size(px(13.5))
            .child(self.name.clone())
    }
}

/// El nombre que se enseña de la columna de un valor.
fn column_name(value: &str) -> String {
    if value.is_empty() {
        "Sin valor".to_owned()
    } else {
        value.to_owned()
    }
}

/// Las demás columnas de una fila, «título: valor», sin el nombre ni las que se saltan.
fn lines(table: &Table, row: &Row, skip: Option<&str>) -> Vec<String> {
    table
        .columns
        .iter()
        .zip(&row.cells)
        .skip(1)
        .filter(|(c, v)| Some(c.key.as_str()) != skip && !v.trim().is_empty())
        .map(|(c, v)| format!("{}: {v}", c.title))
        .collect()
}

/// El primer día del mes anterior (`-1`) o siguiente (`1`).
fn shift(first: Date, by: i8) -> Date {
    let (mut year, mut month) = (first.year(), first.month() + by);
    if month == 0 {
        (year, month) = (year - 1, 12);
    } else if month == 13 {
        (year, month) = (year + 1, 1);
    }
    Date::new(year, month, 1).unwrap_or(first)
}

/// El primer día del mes de hoy.
fn this_month() -> Date {
    let today = jiff::Zoned::now().date();
    today.first_of_month()
}

impl BasesView {
    /// Mueve una tarjeta a la columna `value`: cambia la propiedad de su nota.
    fn move_card(&mut self, path: PathBuf, value: String, cx: &mut Context<Self>) {
        let Some(group) = self.table.as_ref().and_then(|t| t.group.clone()) else {
            return;
        };
        let Group {
            key, kind, movable, ..
        } = group;
        if !movable {
            self.problem = Some(format!(
                "«{key}» no se cambia desde aquí: mueve las tarjetas en la nota."
            ));
            cx.notify();
            return;
        }
        let same = self
            .table
            .as_ref()
            .and_then(|t| t.rows.iter().find(|r| r.path == path))
            .is_some_and(|r| {
                r.group
                    .as_deref()
                    .unwrap_or("")
                    .eq_ignore_ascii_case(&value)
            });
        if same {
            return;
        }
        let value = if value.is_empty() {
            None
        } else {
            match properties::read(kind, &value) {
                Ok(v) => Some(v),
                Err(why) => {
                    self.problem = Some(why);
                    cx.notify();
                    return;
                }
            }
        };
        cx.emit(BaseEvent::Edit { path, key, value });
    }

    fn card(
        &self,
        table: &Table,
        index: usize,
        skip: Option<&str>,
        t: &'static Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let row = &table.rows[index];
        let name: SharedString = row.cells.first().cloned().unwrap_or_default().into();
        let open = row.path.clone();
        div()
            .id(("base-card", index))
            .w_full()
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(12.))
            .py(px(8.))
            .rounded(t.round(8.))
            .bg(t.raised)
            .border_1()
            .border_color(t.line)
            .hover(|s| s.border_color(t.line_strong))
            .child(
                div()
                    .id(("base-card-name", index))
                    .role(Role::Link)
                    .truncate()
                    .text_size(px(13.5))
                    .text_color(t.text)
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .on_click(
                        cx.listener(move |_, _, _, cx| cx.emit(BaseEvent::Open(open.clone()))),
                    )
                    .child(name),
            )
            .children(lines(table, row, skip).into_iter().map(|line| {
                div()
                    .truncate()
                    .text_size(px(12.5))
                    .text_color(t.muted)
                    .child(line)
            }))
    }

    pub(super) fn kanban(&self, table: &Table, t: &'static Theme, cx: &Context<Self>) -> Div {
        let group = table.group.as_ref().expect("solo con columnas");
        let columns = group.values.iter().enumerate().map(|(c, value)| {
            let members: Vec<usize> = (0..table.rows.len())
                .filter(|i| {
                    table.rows[*i]
                        .group
                        .as_deref()
                        .unwrap_or("")
                        .eq_ignore_ascii_case(value)
                })
                .collect();
            let count = members.len();
            let cards = members.iter().take(MOST).map(|&i| {
                let path = table.rows[i].path.clone();
                let name: SharedString = table.rows[i]
                    .cells
                    .first()
                    .cloned()
                    .unwrap_or_default()
                    .into();
                let card = self.card(table, i, Some(&group.key), t, cx);
                if !group.movable {
                    return card;
                }
                // Además de arrastrar, con los botones se mueve sin ratón fino.
                let arrows = [(-1, "left", "a la izquierda"), (1, "right", "a la derecha")]
                    .into_iter()
                    .filter_map(|(by, icon, side)| {
                        let to = c
                            .checked_add_signed(by)
                            .filter(|to| *to < group.values.len())?;
                        let target = group.values[to].clone();
                        let path = path.clone();
                        Some(
                            div()
                                .id(SharedString::from(format!("base-move-{i}-{by}")))
                                .role(Role::Button)
                                .aria_label(SharedString::from(format!(
                                    "Mover {side}, a «{}»",
                                    column_name(&target)
                                )))
                                .p(px(2.))
                                .rounded(t.round(4.))
                                .cursor_pointer()
                                .hover(|s| s.bg(t.hover))
                                .child(ui::icon(icon, 13., t.faint))
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.move_card(path.clone(), target.clone(), cx)
                                })),
                        )
                    })
                    .collect::<Vec<_>>();
                card.cursor_grab()
                    .on_drag(CardDrag { path: path.clone() }, move |_, _, _, cx| {
                        let name = name.clone();
                        cx.new(|_| CardGhost { name })
                    })
                    .child(div().flex().justify_end().gap(px(2.)).children(arrows))
            });
            let more = count.saturating_sub(MOST);
            let target = value.clone();
            div()
                .id(("base-column", c))
                .flex_none()
                .w(px(COLUMN))
                .h_full()
                .flex()
                .flex_col()
                .gap(px(8.))
                .p(px(8.))
                .rounded(t.round(10.))
                .bg(t.code)
                .when(group.movable, |d| {
                    d.drag_over::<CardDrag>(move |s, _, _, _| s.bg(t.hover))
                        .on_drop(cx.listener(move |v, drag: &CardDrag, _, cx| {
                            v.move_card(drag.path.clone(), target.clone(), cx)
                        }))
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .px(px(4.))
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.muted)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(column_name(value)),
                        )
                        .child(div().text_color(t.faint).child(count.to_string())),
                )
                .child(
                    div()
                        .id(("base-column-cards", c))
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .children(cards)
                        .when(more > 0, |d| {
                            d.child(
                                div()
                                    .px(px(4.))
                                    .text_size(px(12.5))
                                    .text_color(t.faint)
                                    .child(format!("y {more} más")),
                            )
                        }),
                )
        });
        div().flex_1().min_h_0().flex().child(
            div()
                .id("base-kanban")
                .size_full()
                .overflow_x_scroll()
                .flex()
                .gap(px(12.))
                .px(px(input::GUTTER - 10.))
                .py(px(12.))
                .children(columns),
        )
    }

    pub(super) fn cards(&self, table: &Table, t: &'static Theme, cx: &Context<Self>) -> Div {
        let more = table.rows.len().saturating_sub(MOST);
        let cards = (0..table.rows.len().min(MOST)).map(|i| {
            let row = &table.rows[i];
            let band = match row.cover.as_deref() {
                Some(cover) => match header::paint(cover) {
                    Some(paint) => div().h(px(56.)).bg(paint),
                    // Una imagen: se marca su sitio sin cargarla.
                    None => div()
                        .h(px(56.))
                        .bg(t.hover)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(ui::icon("image", 18., t.faint)),
                },
                None => div().h(px(8.)),
            };
            let icon = row.icon.clone().map(|icon| {
                div()
                    .px(px(12.))
                    .mt(px(-18.))
                    .text_size(px(28.))
                    .line_height(px(34.))
                    .child(icon)
            });
            div()
                .flex_none()
                .w(px(CARD))
                .flex()
                .flex_col()
                .rounded(t.round(10.))
                .overflow_hidden()
                .border_1()
                .border_color(t.line)
                .bg(t.raised)
                .child(band)
                .children(icon)
                .child(
                    self.card(table, i, None, t, cx)
                        .border_0()
                        .rounded_none()
                        .bg(t.raised),
                )
        });
        div().flex_1().min_h_0().flex().child(
            div()
                .id("base-cards")
                .size_full()
                .overflow_y_scroll()
                .px(px(input::GUTTER))
                .py(px(16.))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(14.))
                        .children(cards)
                        .when(more > 0, |d| {
                            d.child(
                                div()
                                    .w_full()
                                    .text_size(px(12.5))
                                    .text_color(t.faint)
                                    .child(format!("y {more} más")),
                            )
                        }),
                ),
        )
    }

    fn set_month(&mut self, month: Option<Date>, cx: &mut Context<Self>) {
        self.month = month;
        cx.notify();
    }

    pub(super) fn calendar(&self, table: &Table, t: &'static Theme, cx: &Context<Self>) -> Div {
        let first = self.month.unwrap_or_else(this_month);
        let today = jiff::Zoned::now().date();
        let mut by_day: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, row) in table.rows.iter().enumerate() {
            if let Some(day) = row.group.as_deref() {
                by_day.entry(day).or_default().push(i);
            }
        }
        let undated = table.rows.iter().filter(|r| r.group.is_none()).count();
        let nav = |id: &'static str, icon: &'static str, label: &'static str, to: Option<Date>| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .p(px(4.))
                .rounded(t.round(6.))
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .child(ui::icon(icon, 15., t.muted))
                .on_click(cx.listener(move |v, _, _, cx| v.set_month(to, cx)))
        };
        let head = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .min_w(px(160.))
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!(
                        "{} de {}",
                        MONTHS[first.month() as usize - 1],
                        first.year()
                    )),
            )
            .child(nav(
                "base-month-back",
                "left",
                "Mes anterior",
                Some(shift(first, -1)),
            ))
            .child(nav(
                "base-month-next",
                "right",
                "Mes siguiente",
                Some(shift(first, 1)),
            ))
            .child(
                div()
                    .id("base-month-today")
                    .role(Role::Button)
                    .px(px(8.))
                    .py(px(2.))
                    .rounded(t.round(6.))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .text_color(t.muted)
                    .hover(|s| s.bg(t.hover))
                    .child("Hoy")
                    .on_click(cx.listener(|v, _, _, cx| v.set_month(None, cx))),
            )
            .when(undated > 0, |d| {
                d.child(
                    div()
                        .flex_1()
                        .text_right()
                        .text_size(px(12.5))
                        .text_color(t.faint)
                        .child(match undated {
                            1 => "1 nota sin fecha".to_owned(),
                            n => format!("{n} notas sin fecha"),
                        }),
                )
            });
        // Un séptimo exacto por columna: con `flex_1`, el borde y el relleno de cada día se
        // sumaban a su ancho y las semanas no cuadraban con las vacías.
        let seventh = relative(1. / 7.);
        let names = div().flex().children(WEEKDAYS.iter().map(|d| {
            div()
                .w(seventh)
                .flex_none()
                .px(px(6.))
                .text_size(px(12.))
                .text_color(t.faint)
                .child(*d)
        }));
        let lead = first.weekday().to_monday_zero_offset() as usize;
        let days = first.days_in_month() as usize;
        let weeks = (lead + days).div_ceil(7);
        let grid = (0..weeks).map(|w| {
            let cells = (0..7).map(|d| {
                let n = w * 7 + d;
                let Some(day) = n
                    .checked_sub(lead)
                    .filter(|k| *k < days)
                    .and_then(|k| Date::new(first.year(), first.month(), k as i8 + 1).ok())
                else {
                    return div().w(seventh).flex_none();
                };
                let key = day.strftime("%Y-%m-%d").to_string();
                let notes = by_day.get(key.as_str()).cloned().unwrap_or_default();
                let more = notes.len().saturating_sub(DAY);
                let chips = notes.into_iter().take(DAY).map(|i| {
                    let row = &table.rows[i];
                    let open = row.path.clone();
                    div()
                        .id(("base-day-note", i))
                        .role(Role::Link)
                        .px(px(6.))
                        .rounded(t.round(4.))
                        .bg(t.hover)
                        .truncate()
                        .text_size(px(12.))
                        .cursor_pointer()
                        .hover(|s| s.text_color(t.accent_text))
                        .on_click(
                            cx.listener(move |_, _, _, cx| cx.emit(BaseEvent::Open(open.clone()))),
                        )
                        .child(row.cells.first().cloned().unwrap_or_default())
                });
                // Cada línea una vez: derecha y abajo siempre; arriba e izquierda solo si
                // ahí no hay otro día que ya la pinte.
                let above = n < 7 || n - 7 < lead;
                let left = d == 0 || n - 1 < lead;
                div()
                    .w(seventh)
                    .flex_none()
                    .min_w_0()
                    .min_h(px(92.))
                    .p(px(4.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .border_r_1()
                    .border_b_1()
                    .when(above, |d| d.border_t_1())
                    .when(left, |d| d.border_l_1())
                    .border_color(t.line)
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(if day == today { t.accent_text } else { t.muted })
                            .when(day == today, |d| d.font_weight(FontWeight::BOLD))
                            .child(day.day().to_string()),
                    )
                    .children(chips)
                    .when(more > 0, |d| {
                        d.child(
                            div()
                                .px(px(6.))
                                .text_size(px(11.5))
                                .text_color(t.faint)
                                .child(format!("+{more} más")),
                        )
                    })
            });
            div().flex().children(cells)
        });
        div().flex_1().min_h_0().flex().child(
            div()
                .id("base-calendar")
                .size_full()
                .overflow_y_scroll()
                .px(px(input::GUTTER))
                .py(px(14.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(head)
                .child(div().flex().flex_col().child(names).children(grid)),
        )
    }
}

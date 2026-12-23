//! Las otras vistas de una Base: kanban (columnas por el valor de una propiedad; mover una
//! tarjeta lo cambia), tarjetas (con el icono y la portada de cada nota) y calendario (un
//! mes o una semana, cada nota en el día de una propiedad de fecha).
//!
//! *Memoria:* las tres pintan de las filas que ya tiene la tabla, y enseñan como mucho
//! `MOST` tarjetas por columna o por vista. Las portadas se cargan reducidas al ancho de la
//! tarjeta y se sueltan al dejar de verse.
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
/// Notas que se ven en un día de la semana.
const WEEK_DAY: usize = 12;
/// Alto de la portada de una tarjeta.
const BAND: f32 = 96.;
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

/// El mismo día de la semana anterior (`-1`) o siguiente (`1`).
fn shift_week(day: Date, by: i64) -> Date {
    day.checked_add(jiff::Span::new().weeks(by)).unwrap_or(day)
}

/// El lunes de la semana de `day`.
fn monday(day: Date) -> Date {
    let back = i64::from(day.weekday().to_monday_zero_offset());
    day.checked_sub(jiff::Span::new().days(back)).unwrap_or(day)
}

/// «9 – 15 de marzo de 2026», con los dos meses si la semana los cruza.
fn week_title(first: Date) -> String {
    let last = first
        .checked_add(jiff::Span::new().days(6))
        .unwrap_or(first);
    let month = |d: Date| MONTHS[d.month() as usize - 1];
    if first.month() == last.month() {
        format!(
            "{} – {} de {} de {}",
            first.day(),
            last.day(),
            month(first),
            last.year()
        )
    } else {
        format!(
            "{} de {} – {} de {} de {}",
            first.day(),
            month(first),
            last.day(),
            month(last),
            last.year()
        )
    }
}

/// El archivo de la portada de una nota, si es una imagen de la rama que se puede pintar.
fn cover_file(root: &Path, cover: &str) -> Option<PathBuf> {
    let name = cover.trim();
    let name = name
        .strip_prefix("[[")
        .or_else(|| name.strip_prefix("![["))
        .and_then(|n| n.strip_suffix("]]"))
        .map_or(name, |n| n.split('|').next().unwrap_or(n));
    if !header::drawable(Path::new(name)) {
        return None;
    }
    input::local(root, name)
}

/// El orden nuevo de las tarjetas al dejar `card` delante de `before` (o al final): las que
/// se ven, `shown`, y detrás las que ya estaban en la lista y no se ven.
fn reordered(old: &[String], shown: &[String], card: &str, before: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = shown.iter().filter(|id| *id != card).cloned().collect();
    let at = before
        .and_then(|b| out.iter().position(|id| id == b))
        .unwrap_or(out.len());
    out.insert(at, card.to_owned());
    let rest: Vec<String> = old.iter().filter(|id| !out.contains(id)).cloned().collect();
    out.extend(rest);
    out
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
                "«{key}» no se cambia desde aquí: mueve las tarjetas en la hoja."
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

    /// Las tarjetas de la columna `group` (o todas, sin columnas) que se ven, por su ruta
    /// en la rama, en orden.
    fn shown_cards(&self, group: Option<&str>) -> Vec<String> {
        let rows = self.table.iter().flat_map(|t| &t.rows);
        rows.filter(|r| {
            group.is_none_or(|g| r.group.as_deref().unwrap_or("").eq_ignore_ascii_case(g))
        })
        .take(MOST)
        .filter_map(|r| Some(crate::links::id(&self.root, &r.path)?.to_string()))
        .collect()
    }

    /// Deja la tarjeta `path` delante de `before` (o al final) y, en un kanban, en su
    /// columna. El orden se guarda en la Base, no en las hojas.
    fn place_card(
        &mut self,
        path: PathBuf,
        before: Option<PathBuf>,
        group: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if before.as_ref() == Some(&path) {
            return;
        }
        let id = |p: &Path| crate::links::id(&self.root, p).map(|id| id.to_string());
        let Some(card) = id(&path) else { return };
        let before = before.as_deref().and_then(id);
        let old = crate::bases::Base::parse(&self.text)
            .ok()
            .and_then(|b| Some(b.view(self.view.as_deref())?.cards.clone()))
            .unwrap_or_default();
        let shown = self.shown_cards(group.as_deref());
        let order = reordered(&old, &shown, &card, before.as_deref());
        if let Some(value) = group {
            self.move_card(path, value, cx);
            if self.problem.is_some() {
                return;
            }
        }
        if order != shown || !old.is_empty() {
            self.sort = None;
            self.set_key("cardOrder", Some(serde_json::json!(order)), cx);
        }
    }

    /// Sube (`-1`) o baja (`1`) una tarjeta un puesto.
    fn step_card(
        &mut self,
        path: PathBuf,
        by: isize,
        group: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let shown = self.shown_cards(group.as_deref());
        let Some(at) = crate::links::id(&self.root, &path)
            .and_then(|id| shown.iter().position(|s| **s == *id))
        else {
            return;
        };
        let before = if by < 0 {
            let Some(up) = at.checked_sub(1) else { return };
            shown.get(up)
        } else if at + 1 >= shown.len() {
            return;
        } else {
            shown.get(at + 2)
        };
        let before = before.map(|id| crate::links::path(&self.root, id));
        self.place_card(path, before, group, cx);
    }

    /// Las portadas de las tarjetas que se ven, y suelta las que no.
    pub(super) fn look_covers(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<Option<Arc<RenderImage>>> {
        let rows = match &self.table {
            Some(table) if table.kind == "cards" => &table.rows[..],
            _ => &[],
        };
        // Algo menos que la densidad de la pantalla: son miniaturas, y a tamaño completo
        // cincuenta portadas serían decenas de megas.
        let scale = window.scale_factor().min(1.25);
        let view = cx.entity_id();
        let found = rows
            .iter()
            .take(MOST)
            .map(|row| {
                let file = cover_file(&self.root, row.cover.as_deref()?)?;
                match self
                    .covers
                    .look(&file, Want::Load, |_| CARD * scale, view, cx)
                {
                    Look::Ready(_, image) => image,
                    _ => None,
                }
            })
            .collect();
        self.covers.sweep();
        found
    }

    /// Los botones para subir y bajar una tarjeta sin arrastrarla.
    fn steps(
        &self,
        index: usize,
        path: &Path,
        group: Option<&str>,
        t: &Theme,
        cx: &Context<Self>,
    ) -> Vec<Stateful<Div>> {
        [
            (-1, "up", "Subir la tarjeta"),
            (1, "down", "Bajar la tarjeta"),
        ]
        .into_iter()
        .map(|(by, icon, label)| {
            let (path, group) = (path.to_owned(), group.map(str::to_owned));
            div()
                .id(SharedString::from(format!("base-step-{index}-{by}")))
                .role(Role::Button)
                .aria_label(label)
                .p(px(2.))
                .rounded(t.round(4.))
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .child(ui::icon(icon, 13., t.faint))
                .on_click(
                    cx.listener(move |v, _, _, cx| {
                        v.step_card(path.clone(), by, group.clone(), cx)
                    }),
                )
        })
        .collect()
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
            // Una columna sin tarjetas se puede quitar; con ellas, volvería a salir.
            let empty = count == 0 && group.movable && !value.is_empty();
            let gone = value.clone();
            let drop = ui::icon_button(
                ("base-column-drop", c),
                "close",
                "Quitar la columna",
                None,
                t,
            )
            .size(px(22.))
            .on_click(cx.listener(move |v, _, _, cx| v.remove_column(&gone, cx)));
            let cards = members.iter().take(MOST).map(|&i| {
                let path = table.rows[i].path.clone();
                let name: SharedString = table.rows[i]
                    .cells
                    .first()
                    .cloned()
                    .unwrap_or_default()
                    .into();
                let before = path.clone();
                let column = value.clone();
                // Soltar encima de otra tarjeta la deja delante de ella.
                let card = self
                    .card(table, i, Some(&group.key), t, cx)
                    .drag_over::<CardDrag>(move |s, _, _, _| s.border_color(t.accent))
                    .on_drop(cx.listener(move |v, drag: &CardDrag, _, cx| {
                        cx.stop_propagation();
                        v.place_card(
                            drag.path.clone(),
                            Some(before.clone()),
                            Some(column.clone()),
                            cx,
                        )
                    }));
                let steps = self.steps(i, &path, Some(value), t, cx);
                // Además de arrastrar, con los botones se mueve sin ratón fino.
                let arrows = [(-1, "left", "a la izquierda"), (1, "right", "a la derecha")]
                    .into_iter()
                    .filter(|_| group.movable)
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
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(2.))
                            .children(steps)
                            .children(arrows),
                    )
            });
            let more = count.saturating_sub(MOST);
            let target = value.clone();
            let panel = Panel::New {
                group: Some(value.clone()),
                day: None,
            };
            let add = ui::icon_button(("base-column-new", c), "plus", "Hoja nueva aquí", None, t)
                .size(px(22.))
                .on_click(cx.listener(move |v, _, w, cx| v.toggle(panel.clone(), w, cx)));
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
                        .child(div().text_color(t.faint).child(count.to_string()))
                        .when(empty, |d| d.child(drop))
                        .when(group.movable, |d| d.child(add)),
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
                .children(columns)
                .when(group.movable, |d| d.child(self.new_column(t, cx))),
        )
    }

    pub(super) fn cards(
        &self,
        table: &Table,
        covers: Vec<Option<Arc<RenderImage>>>,
        t: &'static Theme,
        cx: &Context<Self>,
    ) -> Div {
        let more = table.rows.len().saturating_sub(MOST);
        let cards = (0..table.rows.len().min(MOST)).map(|i| {
            let row = &table.rows[i];
            let band = match row.cover.as_deref() {
                Some(cover) => match header::paint(cover) {
                    Some(paint) => div().h(px(BAND)).bg(paint),
                    // Una imagen: su sitio está desde el principio y se pinta al llegar.
                    None => match covers.get(i).cloned().flatten() {
                        Some(image) => div().h(px(BAND)).overflow_hidden().child(
                            img(ImageSource::Render(image))
                                .size_full()
                                .object_fit(ObjectFit::Cover),
                        ),
                        None => div()
                            .h(px(BAND))
                            .bg(t.hover)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ui::icon("image", 18., t.faint)),
                    },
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
            let (path, before) = (row.path.clone(), row.path.clone());
            let name: SharedString = row.cells.first().cloned().unwrap_or_default().into();
            let steps = self.steps(i, &row.path, None, t, cx);
            div()
                .id(("base-cover-card", i))
                .on_drag(CardDrag { path }, move |_, _, _, cx| {
                    let name = name.clone();
                    cx.new(|_| CardGhost { name })
                })
                .drag_over::<CardDrag>(move |s, _, _, _| s.border_color(t.accent))
                .on_drop(cx.listener(move |v, drag: &CardDrag, _, cx| {
                    v.place_card(drag.path.clone(), Some(before.clone()), None, cx)
                }))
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
                        .bg(t.raised)
                        .child(div().flex().justify_end().gap(px(2.)).children(steps)),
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
        let today = jiff::Zoned::now().date();
        let shown = self.month.unwrap_or(today);
        let week = table.week;
        let first = if week {
            monday(shown)
        } else {
            shown.first_of_month()
        };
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
                    .child(if week {
                        week_title(first)
                    } else {
                        format!("{} de {}", MONTHS[first.month() as usize - 1], first.year())
                    }),
            )
            .child(if week {
                let to = Some(shift_week(first, -1));
                nav("base-month-back", "left", "Semana anterior", to)
            } else {
                let to = Some(shift(first, -1));
                nav("base-month-back", "left", "Mes anterior", to)
            })
            .child(if week {
                let to = Some(shift_week(first, 1));
                nav("base-month-next", "right", "Semana siguiente", to)
            } else {
                let to = Some(shift(first, 1));
                nav("base-month-next", "right", "Mes siguiente", to)
            })
            .children([(false, "Mes"), (true, "Semana")].map(|(to, label)| {
                div()
                    .id(label)
                    .role(Role::Tab)
                    .aria_label(label)
                    .aria_selected(week == to)
                    .px(px(8.))
                    .py(px(2.))
                    .rounded(t.round(6.))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .text_color(t.muted)
                    .when(week == to, |d| d.bg(t.active).text_color(t.text))
                    .when(week != to, |d| d.hover(|s| s.bg(t.hover)))
                    .child(label)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.set_key("span", to.then(|| serde_json::json!("week")), cx)
                    }))
            }))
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
                            1 => "1 hoja sin fecha".to_owned(),
                            n => format!("{n} hojas sin fecha"),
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
        let days = if week {
            7
        } else {
            first.days_in_month() as usize
        };
        let most = if week { WEEK_DAY } else { DAY };
        let weeks = (lead + days).div_ceil(7);
        let grid = (0..weeks).map(|w| {
            let cells = (0..7).map(|d| {
                let n = w * 7 + d;
                let Some(day) = n
                    .checked_sub(lead)
                    .filter(|k| *k < days)
                    .and_then(|k| first.checked_add(jiff::Span::new().days(k as i64)).ok())
                else {
                    return div().w(seventh).flex_none();
                };
                let key = day.strftime("%Y-%m-%d").to_string();
                let notes = by_day.get(key.as_str()).cloned().unwrap_or_default();
                let more = notes.len().saturating_sub(most);
                let chips = notes.into_iter().take(most).map(|i| {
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
                let panel = Panel::New {
                    group: None,
                    day: Some(key.clone()),
                };
                let add = table.date.is_some().then(|| {
                    ui::icon_button(("base-day-new", n), "plus", "Hoja nueva este día", None, t)
                        .size(px(18.))
                        .invisible()
                        .group_hover("base-day", |s| s.visible())
                        .on_click(cx.listener(move |v, _, w, cx| v.toggle(panel.clone(), w, cx)))
                });
                div()
                    .group("base-day")
                    .w(seventh)
                    .flex_none()
                    .min_w_0()
                    .min_h(px(if week { 320. } else { 92. }))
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
                            .h(px(18.))
                            .flex()
                            .justify_between()
                            .text_size(px(12.))
                            .text_color(if day == today { t.accent_text } else { t.muted })
                            .when(day == today, |d| d.font_weight(FontWeight::BOLD))
                            .child(day.day().to_string())
                            .children(add),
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

#[cfg(test)]
mod tests {
    use super::{cover_file, monday, reordered, shift_week, week_title};
    use jiff::civil::Date;
    use std::path::Path;

    #[test]
    fn cards_land_where_they_are_dropped() {
        let ids = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let shown = ids("a b c");
        assert_eq!(reordered(&[], &shown, "c", Some("a")), ids("c a b"));
        assert_eq!(reordered(&[], &shown, "a", None), ids("b c a"));
        // De otra columna, y conserva las que no se ven.
        let old = ids("z b x a");
        assert_eq!(reordered(&old, &shown, "x", Some("b")), ids("a x b c z"));
    }

    #[test]
    fn weeks_start_on_monday_and_cross_months() {
        let day = Date::new(2026, 3, 1).unwrap();
        let first = monday(day);
        assert_eq!(first.to_string(), "2026-02-23");
        assert_eq!(week_title(first), "23 de febrero – 1 de marzo de 2026");
        let next = shift_week(first, 1);
        assert_eq!(week_title(next), "2 – 8 de marzo de 2026");
        assert_eq!(monday(next), next);
    }

    #[test]
    fn a_cover_is_a_picture_of_the_vault() {
        let root = Path::new("/rama");
        assert!(cover_file(root, "[[fotos/a b.png|x]]").is_some_and(|p| p.ends_with("a b.png")));
        assert!(cover_file(root, "https://x.es/a.png").is_none());
        assert!(cover_file(root, "color-ambar").is_none());
    }
}

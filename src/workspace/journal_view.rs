//! Diario continuo: los días del diario uno tras otro, del más reciente al más antiguo. Solo
//! se leen y se pintan los días cerca de la vista; los que se alejan se sueltan.
use super::*;
use jiff::civil::Date;
use std::{
    collections::{HashMap, VecDeque},
    rc::Rc,
};

/// Días que se guardan leídos a la vez. Los más lejanos de la vista se sueltan antes.
const KEEP: usize = 16;
/// Un día más largo que esto se corta en la vista: entero se lee abriéndolo.
const MAX_DAY: u64 = 128 * 1024;
/// Bloques que se pintan de cada día.
const MAX_BLOCKS: usize = 400;

const DAYS: [&str; 7] = [
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
    "domingo",
];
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

/// «sábado, 14 de marzo de 2026»
pub(crate) fn long_date(day: Date) -> String {
    let weekday = DAYS[day.weekday().to_monday_zero_offset() as usize];
    let month = MONTHS[(day.month() - 1) as usize];
    format!("{weekday}, {} de {month} de {}", day.day(), day.year())
}

pub(super) enum JournalEvent {
    Open(PathBuf),
    Today,
}

impl EventEmitter<JournalEvent> for JournalView {}

pub(super) struct JournalView {
    /// `None` hasta terminar de buscar los días.
    days: Option<Vec<(Date, PathBuf)>>,
    list: ListState,
    texts: HashMap<PathBuf, Rc<str>>,
    /// Orden de lectura, para soltar los días que se alejan.
    order: VecDeque<PathBuf>,
    reading: HashMap<PathBuf, Task<()>>,
    _find: Task<()>,
}

impl JournalView {
    pub(super) fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let kit = crate::journal::Kit::current();
        let job = cx
            .background_executor()
            .spawn(async move { crate::journal::days(&root, &kit) });
        let find = cx.spawn(async move |this, cx| {
            let days = job.await;
            this.update(cx, |view, cx| {
                view.list.reset(days.len());
                view.days = Some(days);
                cx.notify();
            })
            .ok();
        });
        Self {
            days: None,
            list: ListState::new(0, ListAlignment::Top, px(600.)),
            texts: HashMap::new(),
            order: VecDeque::new(),
            reading: HashMap::new(),
            _find: find,
        }
    }

    /// Una nota del diario cambió: se vuelve a pintar con lo nuevo.
    pub(super) fn changed(&mut self, path: &Path, text: &str, cx: &mut Context<Self>) {
        let Some(index) = self
            .days
            .as_ref()
            .and_then(|days| days.iter().position(|(_, p)| p == path))
        else {
            return;
        };
        if self.texts.contains_key(path) {
            self.texts.insert(path.to_owned(), text.into());
            self.list.splice(index..index + 1, 1);
            cx.notify();
        }
    }

    fn load(&mut self, index: usize, path: PathBuf, cx: &mut Context<Self>) {
        if self.reading.contains_key(&path) {
            return;
        }
        let read = path.clone();
        let job = cx.background_executor().spawn(async move {
            use std::io::Read;
            let mut bytes = Vec::new();
            std::fs::File::open(&read)
                .and_then(|f| f.take(MAX_DAY).read_to_end(&mut bytes))
                .ok();
            String::from_utf8_lossy(&bytes).into_owned()
        });
        let key = path.clone();
        let task = cx.spawn(async move |this, cx| {
            let text = job.await;
            this.update(cx, |view, cx| {
                view.reading.remove(&key);
                view.keep(key, text.into());
                if index < view.list.item_count() {
                    view.list.splice(index..index + 1, 1);
                }
                cx.notify();
            })
            .ok();
        });
        self.reading.insert(path, task);
    }

    /// Guarda un día leído y suelta el que lleva más tiempo sin pedirse.
    fn keep(&mut self, path: PathBuf, text: Rc<str>) {
        self.order.retain(|p| *p != path);
        self.order.push_back(path.clone());
        self.texts.insert(path, text);
        while self.order.len() > KEEP {
            if let Some(old) = self.order.pop_front() {
                self.texts.remove(&old);
            }
        }
    }

    fn day(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let t = theme::of(cx);
        let Some((day, path)) = self.days.as_ref().and_then(|d| d.get(index)).cloned() else {
            return div().into_any_element();
        };
        let text = self.texts.get(&path).cloned();
        if text.is_some() {
            // Pedido otra vez: pasa al final de la cola, lejos de soltarse.
            self.order.retain(|p| *p != path);
            self.order.push_back(path.clone());
        } else {
            self.load(index, path.clone(), cx);
        }
        let today = jiff::Zoned::now().date() == day;
        let open = path.clone();
        let body: Vec<AnyElement> = match &text {
            Some(text) if text.trim().is_empty() => {
                vec![div().text_color(t.faint).child("Vacío").into_any_element()]
            }
            Some(text) => input::render_static(text, 15., MAX_BLOCKS, t)
                .into_iter()
                .map(IntoElement::into_any_element)
                .collect(),
            None => vec![div().h(px(80.)).into_any_element()],
        };
        div()
            .w_full()
            .flex()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .max_w(theme::column(cx))
                    .px(px(input::GUTTER))
                    .pt(px(26.))
                    .pb(px(18.))
                    .border_b_1()
                    .border_color(t.line)
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .id(("journal-day", index))
                            .role(Role::Link)
                            .aria_label(long_date(day))
                            .flex()
                            .items_baseline()
                            .gap(px(10.))
                            .cursor_pointer()
                            .child(
                                div()
                                    .text_size(px(22.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .child(long_date(day)),
                            )
                            .when(today, |d| {
                                d.child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(t.accent_text)
                                        .child("Hoy"),
                                )
                            })
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(JournalEvent::Open(open.clone()))
                            })),
                    )
                    .children(body),
            )
            .into_any_element()
    }
}

impl Render for JournalView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let has_today = self.days.as_ref().is_some_and(|d| {
            d.first()
                .is_some_and(|(day, _)| *day == jiff::Zoned::now().date())
        });
        let bar = div()
            .flex_none()
            .w_full()
            .flex()
            .justify_center()
            .border_b_1()
            .border_color(t.line)
            .child(
                div()
                    .w_full()
                    .max_w(theme::column(cx))
                    .px(px(input::GUTTER))
                    .h(px(48.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(ui::icon("calendar", 16., t.muted))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(match &self.days {
                                None => "Diario · buscando los días…".to_owned(),
                                Some(d) if d.len() == 1 => "Diario · 1 día".to_owned(),
                                Some(d) => format!("Diario · {} días", d.len()),
                            }),
                    )
                    .when(!has_today, |d| {
                        d.child(
                            ui::button("journal-today", "Escribir hoy", ui::Kind::Plain, true, t)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(JournalEvent::Today))),
                        )
                    }),
            );
        let body = match &self.days {
            Some(days) if days.is_empty() => div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(t.muted)
                .child("Aún no hay hojas diarias. Empieza con «Escribir hoy» o Mayús+D.")
                .into_any_element(),
            _ => gpui::list(
                self.list.clone(),
                cx.processor(|view, index, _, cx| view.day(index, cx)),
            )
            .flex_1()
            .min_h_0()
            .into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(t.canvas)
            .text_color(t.text)
            .child(bar)
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates_read_in_spanish() {
        let day = crate::journal::date("2026-03-14").unwrap();
        assert_eq!(super::long_date(day), "sábado, 14 de marzo de 2026");
    }
}

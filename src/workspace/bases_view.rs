//! Una Base vista como tabla: la definición es el YAML del editor y las filas salen de
//! consultar la bóveda en segundo plano. Solo guarda el texto de las celdas; al cerrar la
//! pestaña o volver al YAML se suelta entera.
use super::*;
use crate::bases::{
    Base,
    query::{Table, query, sort_rows},
};
use crate::theme::Theme;
use gpui::{UniformListScrollHandle, uniform_list};

/// Pausa tras teclear en el YAML o guardar una nota antes de repetir la consulta.
const PAUSE: Duration = Duration::from_millis(300);
const ROW: f32 = 32.;
/// Ancho de la primera columna, la del nombre.
const NAME: f32 = 240.;

pub(super) enum BaseEvent {
    Open(PathBuf),
}

impl EventEmitter<BaseEvent> for BasesView {}

pub(super) struct BasesView {
    root: PathBuf,
    text: SharedString,
    /// La vista elegida; `None` es la primera.
    view: Option<String>,
    table: Option<Table>,
    error: Option<String>,
    /// Orden pedido al pulsar un título: columna y si va al revés. Solo en esta sesión.
    sort: Option<(usize, bool)>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    /// La consulta en marcha; la siguiente la sustituye y esta se cancela al soltarla.
    query: Option<Task<()>>,
    wait: Option<Task<()>>,
}

impl BasesView {
    pub(super) fn new(root: PathBuf, text: SharedString, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            root,
            text,
            view: None,
            table: None,
            error: None,
            sort: None,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            query: None,
            wait: None,
        };
        view.run(cx);
        view
    }

    pub(super) fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// El YAML cambió: se relee tras una pausa, por si se sigue escribiendo.
    pub(super) fn set_text(&mut self, text: SharedString, cx: &mut Context<Self>) {
        if text == self.text {
            return;
        }
        self.text = text;
        self.later(cx);
    }

    /// Una nota se guardó: las filas pueden haber cambiado.
    pub(super) fn changed(&mut self, path: &Path, cx: &mut Context<Self>) {
        if path.extension().is_some_and(|e| e == "md") && path.starts_with(&self.root) {
            self.later(cx);
        }
    }

    fn later(&mut self, cx: &mut Context<Self>) {
        self.wait = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            this.update(cx, |view, cx| view.run(cx)).ok();
        }));
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        let (root, text, view) = (self.root.clone(), self.text.clone(), self.view.clone());
        let job = cx.background_executor().spawn(async move {
            let base = Base::parse(&text)?;
            query(&root, &base, view.as_deref())
        });
        self.query = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |view, cx| {
                view.query = None;
                match result {
                    Ok(mut table) => {
                        if let Some((column, back)) = view.sort
                            && column < table.columns.len()
                        {
                            sort_rows(&mut table.rows, column, back);
                        }
                        view.table = Some(table);
                        view.error = None;
                    }
                    Err(error) => {
                        view.table = None;
                        view.error = Some(error);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn choose(&mut self, name: String, cx: &mut Context<Self>) {
        self.view = Some(name);
        self.sort = None;
        self.run(cx);
        cx.notify();
    }

    /// Primer clic: ordena por la columna; el segundo, al revés.
    fn sort_by(&mut self, column: usize, cx: &mut Context<Self>) {
        let back = self.sort == Some((column, false));
        self.sort = Some((column, back));
        if let Some(table) = &mut self.table {
            sort_rows(&mut table.rows, column, back);
        }
        cx.notify();
    }

    fn row(&self, index: usize, t: &Theme, cx: &Context<Self>) -> Stateful<Div> {
        let table = self.table.as_ref().unwrap();
        let row = &table.rows[index];
        let open = row.path.clone();
        let cells = row.cells.iter().enumerate().map(|(i, cell)| {
            let first = i == 0;
            div()
                .when(first, |d| d.flex_none().w(px(NAME)))
                .when(!first, |d| d.flex_1().min_w_0())
                .px(px(10.))
                .truncate()
                .when(first, |d| d.text_color(t.text))
                .when(!first, |d| d.text_color(t.muted))
                .child(cell.clone())
        });
        div()
            .id(("base-row", index))
            .h(px(ROW))
            .w_full()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(t.line)
            .text_size(px(13.5))
            .cursor_pointer()
            .hover(|s| s.bg(t.hover))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(BaseEvent::Open(open.clone()))))
            .children(cells)
    }
}

impl Render for BasesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let busy = self.query.is_some();
        let summary = match (&self.table, &self.error) {
            (Some(table), _) if table.rows.len() < table.total => {
                format!("{} de {} notas", table.rows.len(), table.total)
            }
            (Some(table), _) if table.total == 1 => "1 nota".to_owned(),
            (Some(table), _) => format!("{} notas", table.total),
            (None, Some(_)) => "No se puede ver la tabla".to_owned(),
            (None, None) => "Buscando las notas…".to_owned(),
        };
        let views = self
            .table
            .as_ref()
            .filter(|table| table.views.len() > 1)
            .map(|table| {
                let chosen = table.view.clone();
                table
                    .views
                    .iter()
                    .enumerate()
                    .map(|(i, name)| {
                        let on = *name == chosen;
                        let pick = name.clone();
                        div()
                            .id(("base-view", i))
                            .role(Role::Tab)
                            .aria_label(SharedString::from(name.clone()))
                            .aria_selected(on)
                            .px(px(10.))
                            .h(px(26.))
                            .flex()
                            .items_center()
                            .rounded(t.round(6.))
                            .cursor_pointer()
                            .text_size(px(13.))
                            .when(on, |d| d.bg(t.active).text_color(t.text))
                            .when(!on, |d| d.text_color(t.muted).hover(|s| s.bg(t.hover)))
                            .on_click(cx.listener(move |v, _, _, cx| v.choose(pick.clone(), cx)))
                            .child(name.clone())
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let warnings = self
            .table
            .as_ref()
            .filter(|table| !table.warnings.is_empty())
            .map(|table| table.warnings.join(" "));
        let bar = div()
            .flex_none()
            .w_full()
            .px(px(input::GUTTER))
            .min_h(px(44.))
            .flex()
            .items_center()
            .gap(px(10.))
            .border_b_1()
            .border_color(t.line)
            .child(ui::icon("table", 16., t.muted))
            .children(views)
            .child(
                div()
                    .flex_none()
                    .text_size(px(13.))
                    .text_color(t.muted)
                    .child(if busy && self.table.is_some() {
                        format!("{summary} · actualizando…")
                    } else {
                        summary
                    }),
            )
            .children(warnings.map(|w| {
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.5))
                    .text_color(t.faint)
                    .child(w)
            }));
        let body = match (&self.table, &self.error) {
            (_, Some(error)) => div()
                .p(px(input::GUTTER))
                .child(ui::problem(error.clone(), t))
                .into_any_element(),
            (Some(table), None) => {
                let titles = table.columns.iter().enumerate().map(|(i, column)| {
                    let mark = match self.sort {
                        Some((c, false)) if c == i => " ↑",
                        Some((c, true)) if c == i => " ↓",
                        _ => "",
                    };
                    div()
                        .id(("base-title", i))
                        .role(Role::Button)
                        .aria_label(SharedString::from(format!("Ordenar por {}", column.title)))
                        .when(i == 0, |d| d.flex_none().w(px(NAME)))
                        .when(i != 0, |d| d.flex_1().min_w_0())
                        .px(px(10.))
                        .truncate()
                        .cursor_pointer()
                        .hover(|s| s.text_color(t.text))
                        .on_click(cx.listener(move |v, _, _, cx| v.sort_by(i, cx)))
                        .child(format!("{}{mark}", column.title))
                });
                let count = table.rows.len();
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_none()
                            .h(px(ROW))
                            .px(px(input::GUTTER - 10.))
                            .flex()
                            .items_center()
                            .border_b_1()
                            .border_color(t.line_strong)
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.muted)
                            .children(titles),
                    )
                    .child(
                        uniform_list(
                            "base-rows",
                            count,
                            cx.processor(move |view, range: std::ops::Range<usize>, _, cx| {
                                let t = theme::of(cx);
                                range.map(|i| view.row(i, t, cx)).collect::<Vec<_>>()
                            }),
                        )
                        .track_scroll(&self.scroll)
                        .flex_1()
                        .px(px(input::GUTTER - 10.)),
                    )
                    .into_any_element()
            }
            (None, None) => div().into_any_element(),
        };
        div()
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(t.canvas)
            .child(bar)
            .child(body)
    }
}

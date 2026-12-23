//! Una Base vista como tabla: la definición es el YAML del editor y las filas salen de
//! consultar la bóveda en segundo plano. Solo guarda el texto de las celdas; al cerrar la
//! pestaña o volver al YAML se suelta entera.
use super::*;
use crate::bases::{
    Base,
    query::{Table, fingerprint, query, sort_rows, watched},
};
use crate::{
    pictures::{Look, Pictures, Want},
    properties::{self, Kind, Value},
    theme::Theme,
};
use gpui::{UniformListScrollHandle, uniform_list};
use std::sync::Arc;

mod board;
mod tools;
mod views;
use tools::{Panel, Tools};

/// Pausa tras teclear en el YAML o guardar una nota antes de repetir la consulta.
const PAUSE: Duration = Duration::from_millis(300);
/// Cada cuánto se mira si las notas de la tabla cambiaron por fuera, como el explorador.
const LOOK: Duration = Duration::from_secs(2);
const ROW: f32 = 32.;
/// Ancho de la primera columna, la del nombre.
const NAME: f32 = 240.;

pub(super) enum BaseEvent {
    Open(PathBuf),
    /// Cambiar una propiedad de una nota; `None` la quita. El resultado vuelve con
    /// `edited`.
    Edit {
        path: PathBuf,
        key: String,
        value: Option<Value>,
    },
    /// El YAML de la Base, cambiado desde sus botones.
    Rewrite(String),
    /// Una hoja nueva con sus propiedades. El resultado vuelve con `created`.
    New {
        dir: PathBuf,
        name: String,
        props: Vec<(String, Value)>,
    },
}

/// La celda que se está escribiendo.
struct CellEdit {
    path: PathBuf,
    /// La propiedad, no la posición: la consulta puede cambiar las columnas mientras se
    /// escribe.
    key: String,
    field: Entity<input::TextInput>,
}

impl EventEmitter<BaseEvent> for BasesView {}

/// Si el texto de una celda es el de una casilla, y cuál. Vacío cuenta como sin marcar.
fn checked(cell: &str) -> Option<bool> {
    match cell.trim() {
        "" => Some(false),
        c if c == Value::Check(true).plain() => Some(true),
        c if c == Value::Check(false).plain() => Some(false),
        _ => None,
    }
}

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
    /// Algo cambió mientras se consultaba: hay que repetir al acabar.
    stale: bool,
    editing: Option<CellEdit>,
    /// Por qué no se guardó la última celda.
    problem: Option<String>,
    /// Calendario: un día del mes o de la semana que se ve; `None` es hoy.
    month: Option<jiff::civil::Date>,
    /// Las vistas de la Base: nombre y tipo. Siguen a la vista aunque la consulta falle.
    views: Vec<(String, String)>,
    menu: Option<views::Menu>,
    /// La columna de kanban que se está añadiendo.
    column: Option<Entity<input::TextInput>>,
    /// El panel de botones abierto.
    tools: Option<Tools>,
    /// Las portadas de las tarjetas que se ven.
    covers: Pictures,
    /// Las notas de las filas y de sus relaciones, con la huella de cuando se consultaron:
    /// si otro programa cambia una, la tabla se repite.
    watch: Arc<[PathBuf]>,
    print: u64,
    _looking: Task<()>,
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
            stale: false,
            editing: None,
            problem: None,
            month: None,
            views: Vec::new(),
            menu: None,
            column: None,
            tools: None,
            covers: Pictures::default(),
            watch: Arc::from([]),
            print: 0,
            _looking: Self::look(cx),
        };
        view.run(cx);
        view
    }

    pub(super) fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// La pestaña dejó de verse: suelta los píxeles de las portadas.
    pub(super) fn rest(&self) {
        self.covers.rest();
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
        let scope = self.table.as_ref().map_or(&self.root, |t| &t.scope);
        // Con relaciones, la nota enlazada puede estar fuera de la carpeta que se recorre.
        let follows = self.table.as_ref().is_some_and(|t| t.follows);
        if path.extension().is_some_and(|e| e == "md") && (follows || path.starts_with(scope)) {
            self.later(cx);
        }
    }

    fn later(&mut self, cx: &mut Context<Self>) {
        self.wait = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            this.update(cx, |view, cx| {
                // Con una consulta en marcha no se lanza otra: se repite una vez al acabar.
                if view.query.is_some() {
                    view.stale = true;
                } else {
                    view.run(cx);
                }
            })
            .ok();
        }));
    }

    /// Mientras la vista exista, mira cada `LOOK` la huella de sus notas en segundo plano.
    fn look(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                let Ok(watch) = this.update(cx, |view, _| {
                    (view.query.is_none() && !view.watch.is_empty())
                        .then(|| (view.watch.clone(), view.print))
                }) else {
                    return;
                };
                let Some((files, old)) = watch else { continue };
                let new = cx
                    .background_executor()
                    .spawn(async move { fingerprint(&files) })
                    .await;
                if new != old
                    && this
                        .update(cx, |view, cx| {
                            view.print = new;
                            view.later(cx);
                        })
                        .is_err()
                {
                    return;
                }
            }
        })
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        let (root, text, view) = (self.root.clone(), self.text.clone(), self.view.clone());
        let job = cx.background_executor().spawn(async move {
            let base = Base::parse(&text)?;
            let views: Vec<(String, String)> = (base.views.iter())
                .map(|v| (v.name.clone(), v.kind.clone()))
                .collect();
            // Si la vista ya no está (se deshizo o se cambió en el YAML), la primera.
            let view = view.filter(|name| views.iter().any(|(n, _)| n == name));
            let table = query(&root, &base, view.as_deref()).map(|table| {
                let files = watched(&table);
                let print = fingerprint(&files);
                (table, files, print)
            });
            Ok::<_, String>((views, view, table))
        });
        self.query = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |view, cx| {
                view.query = None;
                let stale = std::mem::take(&mut view.stale);
                let result = result.and_then(|(views, chosen, table)| {
                    view.views = views;
                    if !stale {
                        view.view = chosen;
                    }
                    table
                });
                match result {
                    Ok((mut table, files, print)) => {
                        view.watch = files.into();
                        view.print = print;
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
                if stale {
                    view.run(cx);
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

    /// Pulsar una celda editable: una casilla cambia sin más; lo demás abre un campo.
    fn edit(&mut self, index: usize, column: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(table) = &self.table else { return };
        let (Some(row), Some(col)) = (table.rows.get(index), table.columns.get(column)) else {
            return;
        };
        if !col.editable {
            return;
        }
        let path = row.path.clone();
        let text = row.cells.get(column).cloned().unwrap_or_default();
        self.problem = None;
        // Una casilla cambia con un clic, salvo que su valor no sea de casilla: entonces se
        // escribe, para no perder lo que diga.
        if col.kind == Kind::Check
            && let Some(on) = checked(&text)
        {
            let (key, value) = (col.key.clone(), Some(Value::Check(!on)));
            cx.emit(BaseEvent::Edit { path, key, value });
            return;
        }
        let (kind, key) = (col.kind, col.key.clone());
        let field = cx.new(|cx| {
            let mut field = input::with_name(cx, text);
            field.placeholder = match kind {
                Kind::Date => "AAAA-MM-DD".into(),
                Kind::List => "uno, dos, tres".into(),
                Kind::Link => "Nombre de la hoja".into(),
                _ => "Vacío".into(),
            };
            field
        });
        window.focus(&field.read(cx).focus_handle(cx), cx);
        self.editing = Some(CellEdit { path, key, field });
        cx.notify();
    }

    /// ↩ o pulsar fuera: guarda si el valor vale para el tipo de la columna. Vacío quita
    /// la propiedad.
    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &self.editing else { return };
        let found = self.table.as_ref().and_then(|t| {
            let column = t.columns.iter().position(|c| c.key == edit.key)?;
            Some((column, &t.columns[column]))
        });
        let Some((column, col)) = found else {
            self.editing = None;
            return;
        };
        let typed = edit.field.read(cx).content.trim().to_owned();
        let before = self.table.as_ref().and_then(|t| {
            let row = t.rows.iter().find(|r| r.path == edit.path)?;
            row.cells.get(column).map(|c| c.trim().to_owned())
        });
        // Sin cambios no se escribe: la nota queda tal cual, con su forma de escribir el valor.
        if before.as_deref() == Some(typed.as_str()) {
            self.cancel(window, cx);
            return;
        }
        let value = if typed.is_empty() {
            Ok(None)
        } else {
            properties::read(col.kind, &typed).map(Some)
        };
        match value {
            Ok(value) => {
                let (path, key) = (edit.path.clone(), col.key.clone());
                cx.emit(BaseEvent::Edit { path, key, value });
            }
            Err(why) => self.problem = Some(format!("{}: {why}", col.title)),
        }
        cx.notify();
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.take().is_some() {
            self.problem = None;
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// Lo que pasó al escribir la propiedad. Si se guardó, la celda enseña ya el valor
    /// nuevo, sin esperar a repetir la consulta.
    pub(super) fn edited(
        &mut self,
        path: &Path,
        key: &str,
        result: Result<Option<Value>, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(value) => {
                if let Some(table) = &mut self.table
                    && let Some(column) = table.columns.iter().position(|c| c.key == key)
                    && let Some(row) = table.rows.iter_mut().find(|r| r.path == path)
                {
                    row.cells[column] = value.clone().map(|v| v.plain()).unwrap_or_default();
                }
                // En un kanban, la tarjeta se va ya a su columna nueva.
                if let Some(table) = &mut self.table
                    && table.group.as_ref().is_some_and(|g| g.key == key)
                    && let Some(row) = table.rows.iter_mut().find(|r| r.path == path)
                {
                    row.group = Some(value.map(|v| v.plain()).unwrap_or_default());
                }
                self.problem = None;
                if self.editing.take().is_some() {
                    window.focus(&self.focus, cx);
                }
            }
            Err(why) => self.problem = Some(why),
        }
        cx.notify();
    }

    fn row(&self, index: usize, t: &Theme, cx: &Context<Self>) -> Stateful<Div> {
        let table = self.table.as_ref().unwrap();
        let row = &table.rows[index];
        let open = row.path.clone();
        let editing = self
            .editing
            .as_ref()
            .filter(|e| e.path == row.path)
            .and_then(|e| {
                let column = table.columns.iter().position(|c| c.key == e.key)?;
                Some((column, e.field.clone()))
            });
        let cells = row.cells.iter().enumerate().map(|(i, cell)| {
            let first = i == 0;
            let editable = table.columns.get(i).is_some_and(|c| c.editable);
            let cell_div = div()
                .id(("base-cell", index * 1000 + i))
                .h_full()
                .flex()
                .items_center()
                .when(first, |d| d.flex_none().w(px(NAME)))
                .when(!first, |d| d.flex_1().min_w_0())
                .px(px(10.));
            match &editing {
                // El campo ya lleva su borde: la celda no añade otro.
                Some((column, field)) if *column == i => cell_div
                    .on_key_down(cx.listener(|v, e: &KeyDownEvent, w, cx| {
                        match e.keystroke.key.as_str() {
                            "enter" => v.commit(w, cx),
                            "escape" => v.cancel(w, cx),
                            _ => return,
                        }
                        cx.stop_propagation();
                    }))
                    .on_mouse_down_out(cx.listener(|v, _, w, cx| v.commit(w, cx)))
                    .child(div().flex_1().min_w_0().child(field.clone())),
                _ if first => {
                    let open = open.clone();
                    cell_div
                        .role(Role::Link)
                        .text_color(t.text)
                        .cursor_pointer()
                        .on_click(
                            cx.listener(move |_, _, _, cx| cx.emit(BaseEvent::Open(open.clone()))),
                        )
                        .child(div().truncate().child(cell.clone()))
                }
                _ if row.targets.get(i).is_some_and(Option::is_some) => {
                    // Una relación no se edita aquí: lleva a la nota enlazada.
                    let target = row.targets[i].clone().unwrap_or_default();
                    let title = table.columns.get(i).map_or("", |c| c.title.as_str());
                    cell_div
                        .role(Role::Link)
                        .aria_label(SharedString::from(format!("{title}: {cell}")))
                        .text_color(t.muted)
                        .cursor_pointer()
                        .hover(|s| s.bg(t.hover).text_color(t.text))
                        .on_click(
                            cx.listener(move |_, _, _, cx| {
                                cx.emit(BaseEvent::Open(target.clone()))
                            }),
                        )
                        .child(div().truncate().child(cell.clone()))
                }
                _ => cell_div
                    .text_color(t.muted)
                    .when(editable, |d| {
                        let title = table.columns.get(i).map_or("", |c| c.title.as_str());
                        let name = row.cells.first().map_or("", String::as_str);
                        d.role(Role::Button)
                            .aria_label(SharedString::from(format!("{title} de {name}: {cell}")))
                            .cursor_text()
                            .hover(|s| s.bg(t.hover))
                            .on_click(cx.listener(move |v, _, w, cx| v.edit(index, i, w, cx)))
                    })
                    .child(div().truncate().child(cell.clone())),
            }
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
            .children(cells)
    }
}

impl Render for BasesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let covers = self.look_covers(window, cx);
        let t = theme::of(cx);
        let busy = self.query.is_some();
        let summary = match (&self.table, &self.error) {
            (Some(table), _) if table.rows.len() < table.total => {
                format!("{} de {} hojas", table.rows.len(), table.total)
            }
            (Some(table), _) if table.total == 1 => "1 hoja".to_owned(),
            (Some(table), _) => format!("{} hojas", table.total),
            (None, Some(_)) => "No se puede ver la tabla".to_owned(),
            (None, None) => "Buscando las hojas…".to_owned(),
        };
        let warnings = self
            .table
            .as_ref()
            .filter(|table| !table.warnings.is_empty())
            .map(|table| table.warnings.join(" "));
        let problem = self.problem.clone();
        let bar = div()
            .flex_none()
            .w_full()
            .px(px(input::GUTTER))
            .py(px(7.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .border_b_1()
            .border_color(t.line)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(self.tabs(t, cx))
                    .child(self.new_button(t, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.))
                    .child(self.buttons(t, cx).ml(px(-9.)))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(12.5))
                            .text_color(t.faint)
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
                    })),
            )
            .children(problem.map(|p| ui::problem(p, t)));
        let body = match (&self.table, &self.error) {
            (_, Some(error)) => div()
                .p(px(input::GUTTER))
                .child(ui::problem(error.clone(), t))
                .into_any_element(),
            (Some(table), None) if table.kind == "kanban" && table.group.is_none() => {
                self.kanban_guide(t, cx).into_any_element()
            }
            // Un kanban con columnas o un calendario vacíos ya enseñan dónde poner la primera.
            (Some(table), None)
                if table.rows.is_empty()
                    && table.kind != "calendar"
                    && table.group.as_ref().is_none_or(|g| g.values.is_empty()) =>
            {
                self.empty_guide(t, cx).into_any_element()
            }
            (Some(table), None) if table.kind == "kanban" => {
                self.kanban(table, t, cx).into_any_element()
            }
            (Some(table), None) if table.kind == "cards" => {
                self.cards(table, covers, t, cx).into_any_element()
            }
            (Some(table), None) if table.kind == "calendar" => {
                self.calendar(table, t, cx).into_any_element()
            }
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
                    .child(self.sums(table, t, cx))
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
            .children(self.panel(t, cx))
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::checked;

    #[test]
    fn only_a_real_checkbox_toggles_with_one_click() {
        assert_eq!(checked("sí"), Some(true));
        assert_eq!(checked("no"), Some(false));
        assert_eq!(checked(""), Some(false));
        assert_eq!(checked("a medias"), None);
    }
}

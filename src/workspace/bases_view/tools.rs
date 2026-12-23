//! Los botones de una Base: columnas, condiciones, vistas, resúmenes y hojas nuevas. Cada
//! cambio reescribe solo su clave en el YAML del editor (`bases::edit`), así que se
//! deshace con ⌘Z como cualquier otro y se ve igual en Obsidian.
//!
//! *Memoria:* las propiedades de la rama se leen al abrir un panel y se sueltan al cerrarlo.
use super::*;
use crate::bases::{edit, query::SUMMARIES};
use serde_json::json;

/// Propiedades que se ofrecen como mucho, las más usadas.
const KEYS: usize = 60;

/// Lo que se está cambiando.
#[derive(Clone, PartialEq)]
pub(super) enum Panel {
    Columns,
    Filters,
    View,
    /// El resumen de una columna.
    Summary(String),
    /// Una hoja nueva: en una columna del kanban, en un día o donde toque.
    New {
        group: Option<String>,
        day: Option<String>,
    },
}

pub(super) struct Tools {
    pub panel: Panel,
    keys: Vec<(String, Kind)>,
    _read: Option<Task<()>>,
    /// La propiedad y el operador de la condición que se escribe.
    key: String,
    op: usize,
    name: Entity<input::TextInput>,
    value: Entity<input::TextInput>,
}

/// Lo que se puede preguntar de una propiedad: el operador y cómo se lee.
const OPS: [(&str, &str); 7] = [
    ("==", "es"),
    ("!=", "no es"),
    ("contains", "contiene"),
    (">", "más que"),
    ("<", "menos que"),
    ("empty", "está vacía"),
    ("filled", "tiene valor"),
];

/// Preguntas sobre la hoja, no sobre una propiedad suya.
const ABOUT: [(&str, &str); 3] = [
    ("file.hasTag", "Etiqueta"),
    ("file.inFolder", "Carpeta"),
    ("file.hasText", "Texto"),
];

/// Campos del archivo que se ofrecen como columnas.
const FILE: [(&str, &str); 5] = [
    ("file.folder", "Carpeta"),
    ("file.mtime", "Modificada"),
    ("file.ctime", "Creada"),
    ("file.size", "Tamaño"),
    ("file.tags", "Etiquetas"),
];

/// Una propiedad escrita en una expresión.
fn reference(key: &str) -> String {
    let plain = key
        .chars()
        .enumerate()
        .all(|(i, c)| c == '_' || c.is_alphabetic() || i > 0 && c.is_alphanumeric());
    let word = ["true", "false", "null", "file", "note", "formula", "this"].contains(&key);
    if key.starts_with("file.") || key.starts_with("formula.") || plain && !word {
        return key.to_owned();
    }
    format!("note[{}]", quoted(key))
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// La condición que dicen los botones, como expresión de la Base.
fn condition(key: &str, kind: Kind, op: &str, typed: &str) -> Result<String, String> {
    let typed = typed.trim();
    let needs = !matches!(op, "empty" | "filled") || key.starts_with("file.");
    if needs && typed.is_empty() {
        return Err("Escribe el valor del filtro.".into());
    }
    if ABOUT.iter().any(|(k, _)| *k == key) {
        let no = if op == "!=" { "!" } else { "" };
        return Ok(format!("{no}{key}({})", quoted(typed)));
    }
    let name = reference(key);
    Ok(match op {
        "empty" => format!("{name}.isEmpty()"),
        "filled" => format!("!{name}.isEmpty()"),
        "contains" => format!("{name}.contains({})", quoted(typed)),
        op => {
            // Un enlace o una lista se comparan por lo que contienen.
            if matches!(kind, Kind::List | Kind::Link) {
                let no = if op == "!=" { "!" } else { "" };
                return Ok(format!("{no}{name}.contains({})", quoted(typed)));
            }
            let value = match properties::read(kind, typed)? {
                Value::Number(n) => n.replace(',', "."),
                Value::Check(b) => b.to_string(),
                Value::Date(d) => format!("date({})", quoted(&d)),
                _ => quoted(typed),
            };
            format!("{name} {op} {value}")
        }
    })
}

/// Una condición como se lee, si es de las que hacen los botones; si no, tal cual.
fn readable(filter: &str) -> String {
    let name = |key: &str| {
        let key = key.trim();
        let inner = key
            .strip_prefix("note[\"")
            .and_then(|k| k.strip_suffix("\"]"));
        inner
            .or_else(|| key.strip_prefix("note."))
            .unwrap_or(key)
            .to_owned()
    };
    let value = |text: &str| {
        let text = text.trim();
        let text = text
            .strip_prefix("date(")
            .and_then(|t| t.strip_suffix(')'))
            .unwrap_or(text);
        match text {
            "true" => return Some("sí".to_owned()),
            "false" => return Some("no".to_owned()),
            _ => {}
        }
        let plain = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
        let plain = plain.unwrap_or(text);
        // Una expresión con más cosas dentro se deja como está.
        (!plain.contains(['"', '(', '&', '|'])).then(|| plain.to_owned())
    };
    let read = || {
        let (no, rest) = match filter.trim().strip_prefix('!') {
            Some(rest) => (true, rest),
            None => (false, filter.trim()),
        };
        if let Some(key) = rest.strip_suffix(".isEmpty()") {
            let what = if no { "tiene valor" } else { "está vacía" };
            return Some(format!("{} {what}", name(key)));
        }
        let call = rest.strip_suffix(')').and_then(|r| r.split_once('('));
        // `entrega < date("…")` también acaba en paréntesis, pero compara.
        if let Some((key, inside)) = call.filter(|(key, _)| !key.contains(' ') || key.contains('['))
        {
            let value = value(inside)?;
            if let Some((_, label)) = ABOUT.iter().find(|(k, _)| *k == key) {
                let what = if no { "no es" } else { "es" };
                return Some(format!("{label} {what} {value}"));
            }
            let key = key.strip_suffix(".contains")?;
            let what = if no { "no contiene" } else { "contiene" };
            return Some(format!("{} {what} {value}", name(key)));
        }
        let (op, label) = OPS
            .iter()
            .filter(|(op, _)| !op.starts_with(char::is_alphabetic))
            .find(|(op, _)| rest.contains(&format!(" {op} ")))?;
        let (key, right) = rest.split_once(&format!(" {op} "))?;
        (!no && !key.contains(['(', '&', '|']))
            .then(|| Some(format!("{} {label} {}", name(key), value(right)?)))?
    };
    read().unwrap_or_else(|| filter.to_owned())
}

fn chip(id: impl Into<ElementId>, label: SharedString, on: bool, t: &Theme) -> Stateful<Div> {
    let ring = t.text;
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .aria_selected(on)
        .flex_none()
        .h(px(26.))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(5.))
        .rounded(t.round(999.))
        .border_1()
        .border_color(if on { t.accent } else { t.line })
        .text_size(px(12.5))
        .text_color(if on { t.text } else { t.muted })
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(move |s| s.border_color(ring))
        .hover(|s| s.bg(t.hover))
        .child(label)
}

fn caption(text: &'static str, t: &Theme) -> Div {
    div()
        .flex_none()
        .w(px(92.))
        .pt(px(5.))
        .text_size(px(12.5))
        .text_color(t.faint)
        .child(text)
}

fn line(title: &'static str, items: impl IntoIterator<Item = AnyElement>, t: &Theme) -> Div {
    div().flex().gap(px(8.)).child(caption(title, t)).child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .children(items),
    )
}

impl BasesView {
    /// Abre un panel, o lo cierra si ya estaba.
    pub(super) fn toggle(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        if self.tools.as_ref().is_some_and(|t| t.panel == panel) {
            self.close_tools(window, cx);
            return;
        }
        self.problem = None;
        let field = |hint: &'static str, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut field = input::with_name(cx, String::new());
                field.placeholder = hint.into();
                field
            })
        };
        let new = matches!(panel, Panel::New { .. });
        let name = field(
            if new {
                "Nombre de la hoja"
            } else {
                "Nombre de la fórmula"
            },
            cx,
        );
        let value = field(
            if panel == Panel::Columns {
                "precio * cantidad"
            } else {
                "Valor"
            },
            cx,
        );
        if new {
            window.focus(&name.read(cx).focus_handle(cx), cx);
        }
        let reads = matches!(panel, Panel::Columns | Panel::Filters | Panel::View);
        let read = reads.then(|| {
            let root = self.root.clone();
            let job = cx.background_executor().spawn(async move {
                let mut keys = properties::summary(&root);
                keys.sort_by_key(|k| std::cmp::Reverse(k.notes));
                keys.truncate(KEYS);
                keys.into_iter()
                    .map(|k| (k.key, k.kind))
                    .collect::<Vec<_>>()
            });
            cx.spawn(async move |this, cx| {
                let keys = job.await;
                this.update(cx, |view, cx| {
                    if let Some(tools) = &mut view.tools {
                        tools.keys = keys;
                        cx.notify();
                    }
                })
                .ok();
            })
        });
        self.tools = Some(Tools {
            panel,
            keys: Vec::new(),
            _read: read,
            key: ABOUT[0].0.to_owned(),
            op: 0,
            name,
            value,
        });
        cx.notify();
    }

    pub(super) fn close_tools(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tools.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// El YAML nuevo, o por qué no se pudo cambiar. La tabla se repite ya, sin la pausa de
    /// cuando se teclea.
    pub(super) fn rewrite(&mut self, new: Result<String, String>, cx: &mut Context<Self>) {
        match new {
            Ok(text) => {
                self.problem = None;
                if text != self.text.as_ref() {
                    self.text = text.clone().into();
                    cx.emit(BaseEvent::Rewrite(text));
                    if self.query.is_some() {
                        self.stale = true;
                    } else {
                        self.run(cx);
                    }
                }
            }
            Err(why) => self.problem = Some(why),
        }
        cx.notify();
    }

    /// Cambia una clave de la vista que se ve.
    pub(super) fn set_key(
        &mut self,
        key: &str,
        value: Option<serde_json::Value>,
        cx: &mut Context<Self>,
    ) {
        let new = edit::set_view(&self.text, self.view.as_deref(), key, value.as_ref());
        self.rewrite(new, cx);
    }

    /// Pone una columna al final, o la quita si ya estaba.
    fn toggle_column(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(table) = &self.table else { return };
        let mut keys: Vec<&str> = table.columns.iter().map(|c| c.key.as_str()).collect();
        match keys.iter().position(|k| *k == key) {
            // El nombre abre la hoja: siempre queda.
            Some(0) => return,
            Some(i) => {
                keys.remove(i);
            }
            None => keys.push(key),
        }
        let order = json!(keys);
        self.set_key("order", Some(order), cx);
    }

    fn add_formula(&mut self, cx: &mut Context<Self>) {
        let (Some(tools), Some(table)) = (&self.tools, &self.table) else {
            return;
        };
        let name = tools.name.read(cx).content.trim().to_owned();
        let source = tools.value.read(cx).content.trim().to_owned();
        if name.is_empty() || source.is_empty() {
            self.problem = Some("Una fórmula lleva un nombre y una cuenta.".into());
            cx.notify();
            return;
        }
        let key = format!("formula.{name}");
        let mut keys: Vec<&str> = table.columns.iter().map(|c| c.key.as_str()).collect();
        if !keys.contains(&key.as_str()) {
            keys.push(&key);
        }
        let order = json!(keys);
        let new = edit::set_formula(&self.text, &name, &source)
            .and_then(|t| edit::set_view(&t, self.view.as_deref(), "order", Some(&order)));
        if new.is_ok() {
            for field in [tools.name.clone(), tools.value.clone()] {
                field.update(cx, |f, cx| f.sync("".into(), cx));
            }
        }
        self.rewrite(new, cx);
    }

    /// El tipo de una propiedad: el de la columna, si está, o el que más sale en la rama.
    fn kind(&self, key: &str) -> Kind {
        let column = self.table.as_ref().and_then(|t| {
            let c = t.columns.iter().find(|c| c.key == key)?;
            Some(c.kind)
        });
        let read = || {
            let tools = self.tools.as_ref()?;
            Some(tools.keys.iter().find(|(k, _)| k == key)?.1)
        };
        column.or_else(read).unwrap_or(Kind::Text)
    }

    fn add_filter(&mut self, cx: &mut Context<Self>) {
        let Some(tools) = &self.tools else { return };
        let (value, op) = (tools.value.clone(), OPS[tools.op].0);
        let new = condition(
            &tools.key,
            self.kind(&tools.key),
            op,
            &value.read(cx).content,
        )
        .and_then(|c| edit::add_filter(&self.text, self.view.as_deref(), &c));
        if new.is_ok() {
            value.update(cx, |f, cx| f.sync("".into(), cx));
        }
        self.rewrite(new, cx);
    }

    fn set_summary(
        &mut self,
        column: &str,
        summary: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = self.view.as_deref();
        // Sin `order` las columnas se ponen solas: se fijan para saber de cuál es el resumen.
        let order = self.table.as_ref().map(|t| {
            let keys: Vec<&str> = t.columns.iter().map(|c| c.key.as_str()).collect();
            json!(keys)
        });
        let new = edit::set_view(&self.text, view, "order", order.as_ref())
            .and_then(|text| edit::set_summary(&text, view, column, summary));
        self.close_tools(window, cx);
        self.rewrite(new, cx);
    }

    /// Crea una hoja que cumpla los filtros, en la columna o el día donde se pidió.
    fn add_note(&mut self, cx: &mut Context<Self>) {
        let (Some(tools), Some(table)) = (&self.tools, &self.table) else {
            return;
        };
        let Panel::New { group, day } = &tools.panel else {
            return;
        };
        let name = tools.name.read(cx).content.trim().to_owned();
        if name.is_empty() {
            self.problem = Some("Escribe el nombre de la hoja.".into());
            cx.notify();
            return;
        }
        let mut props = table.demands.clone();
        let mut put = |key: &str, value: Value| {
            props.retain(|(k, _)| k != key);
            props.push((key.to_owned(), value));
        };
        if let (Some(value), Some(column)) = (group.as_deref(), &table.group)
            && column.movable
            && !value.is_empty()
        {
            match properties::read(column.kind, value) {
                Ok(value) => put(&column.key, value),
                Err(why) => {
                    self.problem = Some(why);
                    cx.notify();
                    return;
                }
            }
        }
        if let (Some(day), Some(key)) = (day, &table.date) {
            put(key, Value::Date(day.clone()));
        }
        let dir = table.scope.clone();
        cx.emit(BaseEvent::New { dir, name, props });
    }

    /// Lo que pasó al crear la hoja: el campo queda listo para otra.
    pub(in crate::workspace) fn created(
        &mut self,
        result: Result<(), String>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(()) => {
                self.problem = None;
                if let Some(tools) = &self.tools {
                    tools.name.update(cx, |f, cx| f.sync("".into(), cx));
                }
                self.later(cx);
            }
            Err(why) => self.problem = Some(why),
        }
        cx.notify();
    }

    /// El panel abierto, bajo la barra.
    pub(super) fn panel(&self, t: &'static Theme, cx: &Context<Self>) -> Option<Div> {
        let tools = self.tools.as_ref()?;
        let table = self.table.as_ref();
        let columns = table.map_or(&[][..], |t| &t.columns);
        let has = |key: &str| columns.iter().any(|c| c.key == key);
        let field = |f: &Entity<input::TextInput>, wide: f32| {
            div()
                .w(px(wide))
                .flex_none()
                .child(f.clone())
                .into_any_element()
        };
        let body = match &tools.panel {
            Panel::Columns => {
                let on = columns.iter().enumerate().map(|(i, c)| {
                    let key = c.key.clone();
                    chip(("base-col-on", i), c.title.clone().into(), true, t)
                        .when(i > 0, |d| {
                            d.child(ui::icon("close", 11., t.faint))
                                .on_click(cx.listener(move |v, _, _, cx| v.toggle_column(&key, cx)))
                        })
                        .into_any_element()
                });
                let file = FILE.iter().map(|(k, l)| ((*k).to_owned(), (*l).to_owned()));
                let more = tools
                    .keys
                    .iter()
                    .map(|(k, _)| (k.clone(), k.clone()))
                    .chain(file)
                    .filter(|(k, _)| !has(k))
                    .enumerate()
                    .map(|(i, (key, label))| {
                        chip(("base-col-off", i), label.into(), false, t)
                            .on_click(cx.listener(move |v, _, _, cx| v.toggle_column(&key, cx)))
                            .into_any_element()
                    });
                let formula = [
                    field(&tools.name, 180.),
                    field(&tools.value, 300.),
                    chip("base-formula", "Añadir".into(), false, t)
                        .on_click(cx.listener(|v, _, _, cx| v.add_formula(cx)))
                        .into_any_element(),
                ];
                vec![
                    line("Se ven", on, t),
                    line("Añadir", more, t),
                    line("Fórmula", formula, t),
                ]
            }
            Panel::Filters => {
                let set = edit::filters(&self.text, self.view.as_deref());
                let none = set.is_empty();
                let set = set.into_iter().enumerate().map(|(i, text)| {
                    chip(("base-filter", i), readable(&text).into(), true, t)
                        .child(ui::icon("close", 11., t.faint))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            let new = edit::remove_filter(&v.text, v.view.as_deref(), i);
                            v.rewrite(new, cx)
                        }))
                        .into_any_element()
                });
                let about = ABOUT
                    .iter()
                    .map(|(k, l)| ((*k).to_owned(), (*l).to_owned()));
                let calculated = columns
                    .iter()
                    .filter(|c| c.key.starts_with("formula."))
                    .map(|c| (c.key.clone(), c.title.clone()));
                let keys = about
                    .chain(calculated)
                    .chain(tools.keys.iter().map(|(k, _)| (k.clone(), k.clone())))
                    .enumerate()
                    .map(|(i, (key, label))| {
                        chip(("base-filter-key", i), label.into(), key == tools.key, t)
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if let Some(tools) = &mut v.tools {
                                    tools.key = key.clone();
                                    tools.op = 0;
                                }
                                cx.notify()
                            }))
                            .into_any_element()
                    });
                let about = ABOUT.iter().any(|(k, _)| *k == tools.key);
                let ops = OPS
                    .iter()
                    .enumerate()
                    .take(if about { 2 } else { OPS.len() })
                    .map(|(i, (_, label))| {
                        chip(("base-filter-op", i), (*label).into(), i == tools.op, t)
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if let Some(tools) = &mut v.tools {
                                    tools.op = i;
                                }
                                cx.notify()
                            }))
                            .into_any_element()
                    });
                let asks = !matches!(OPS[tools.op].0, "empty" | "filled");
                let end = asks
                    .then(|| field(&tools.value, 260.))
                    .into_iter()
                    .chain([chip("base-filter-add", "Añadir filtro".into(), true, t)
                        .on_click(cx.listener(|v, _, _, cx| v.add_filter(cx)))
                        .into_any_element()]);
                let mut rows = Vec::new();
                if !none {
                    rows.push(line("Filtros", set, t));
                }
                rows.extend([
                    line("Solo hojas cuya", keys, t),
                    line("", ops, t),
                    line("Valor", end, t),
                ]);
                rows
            }
            Panel::View => {
                let mut rows = Vec::new();
                let by = |id: &'static str, key: &'static str, now: Option<&str>, date: bool| {
                    tools
                        .keys
                        .iter()
                        .filter(|(_, kind)| (*kind == Kind::Date) == date)
                        .enumerate()
                        .map(|(i, (name, _))| {
                            let pick = name.clone();
                            chip((id, i), name.clone().into(), now == Some(name), t)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.set_key(key, Some(json!(pick)), cx)
                                }))
                                .into_any_element()
                        })
                        .collect::<Vec<_>>()
                };
                match table.map(|t| (t.kind.as_str(), t)) {
                    Some(("kanban", table)) => {
                        let now = table.group.as_ref().map(|g| g.key.as_str());
                        rows.push(line(
                            "Columnas por",
                            by("base-by", "groupBy", now, false),
                            t,
                        ));
                    }
                    Some(("calendar", table)) => {
                        let now = table.date.as_deref();
                        rows.push(line("Días por", by("base-date", "date", now, true), t));
                    }
                    _ => {}
                }
                rows
            }
            Panel::Summary(column) => {
                let now = table.and_then(|t| {
                    let i = t.columns.iter().position(|c| c.key == *column)?;
                    Some(t.sums.get(i)?.as_ref()?.key.clone())
                });
                let all = SUMMARIES
                    .iter()
                    .map(|(k, l)| (Some(*k), *l))
                    .chain([(None, "Ninguno")])
                    .enumerate()
                    .map(|(i, (key, label))| {
                        let column = column.clone();
                        chip(("base-sum-pick", i), label.into(), now.as_deref() == key, t)
                            .on_click(
                                cx.listener(move |v, _, w, cx| v.set_summary(&column, key, w, cx)),
                            )
                            .into_any_element()
                    });
                vec![line("Resumen", all, t)]
            }
            Panel::New { group, day } => {
                let place = match (group, day) {
                    (Some(g), _) if g.is_empty() => "sin valor en esa propiedad".to_owned(),
                    (Some(g), _) => format!("en «{g}»"),
                    (_, Some(day)) => format!("el {day}"),
                    _ => "con lo que piden los filtros".to_owned(),
                };
                let items = [
                    field(&tools.name, 300.),
                    chip("base-new-add", "Crear".into(), false, t)
                        .on_click(cx.listener(|v, _, _, cx| v.add_note(cx)))
                        .into_any_element(),
                    div()
                        .text_size(px(12.5))
                        .text_color(t.faint)
                        .child(place)
                        .into_any_element(),
                ];
                vec![line("Hoja nueva", items, t)]
            }
        };
        Some(
            div()
                .flex_none()
                .w_full()
                .px(px(input::GUTTER))
                .py(px(10.))
                .border_b_1()
                .border_color(t.line)
                .bg(t.raised)
                .on_key_down(cx.listener(|v, e: &KeyDownEvent, w, cx| {
                    match e.keystroke.key.as_str() {
                        "escape" => v.close_tools(w, cx),
                        "enter" => {
                            // Solo desde un campo: en un botón, ↩ es pulsarlo.
                            let Some(tools) = &v.tools else { return };
                            let typing = [&tools.name, &tools.value]
                                .iter()
                                .any(|f| f.read(cx).focus_handle(cx).is_focused(w));
                            match tools.panel {
                                Panel::New { .. } if typing => v.add_note(cx),
                                Panel::Columns if typing => v.add_formula(cx),
                                Panel::Filters if typing => v.add_filter(cx),
                                _ => return,
                            }
                        }
                        _ => return,
                    }
                    cx.stop_propagation();
                }))
                .child(
                    div()
                        .id("base-panel")
                        .max_h(px(220.))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .children(body),
                ),
        )
    }

    /// El pie de la tabla: el resumen de cada columna, o dónde pedirlo.
    pub(super) fn sums(&self, table: &Table, t: &Theme, cx: &Context<Self>) -> Div {
        let cells = table.columns.iter().enumerate().map(|(i, column)| {
            let sum = table.sums.get(i).and_then(Option::as_ref);
            let label = sum.map(|sum| {
                let name = SUMMARIES
                    .iter()
                    .find(|(k, _)| *k == sum.key)
                    .map_or(sum.key.as_str(), |(_, l)| l);
                format!("{name}: {}", sum.value)
            });
            let key = column.key.clone();
            div()
                .id(("base-sum", i))
                .role(Role::Button)
                .aria_label(SharedString::from(match &label {
                    Some(label) => format!("{}: {label}", column.title),
                    None => format!("Resumir {}", column.title),
                }))
                .when(i == 0, |d| d.flex_none().w(px(NAME)))
                .when(i != 0, |d| d.flex_1().min_w_0())
                .px(px(10.))
                .truncate()
                .cursor_pointer()
                .hover(|s| s.text_color(t.text))
                .on_click(
                    cx.listener(move |v, _, w, cx| v.toggle(Panel::Summary(key.clone()), w, cx)),
                )
                .map(|d| match label {
                    Some(label) => d.child(label),
                    None => d.child(
                        div()
                            .invisible()
                            .group_hover("base-sums", |s| s.visible())
                            .child("Resumir"),
                    ),
                })
        });
        div()
            .group("base-sums")
            .flex_none()
            .h(px(ROW))
            .px(px(input::GUTTER - 10.))
            .flex()
            .items_center()
            .border_t_1()
            .border_color(t.line_strong)
            .text_size(px(12.5))
            .text_color(t.muted)
            .children(cells)
    }
}

#[cfg(test)]
mod tests {
    use super::{ABOUT, OPS, condition, readable};
    use crate::{bases::expr::Expr, properties::Kind};

    #[test]
    fn conditions_read_like_the_buttons() {
        let read = |key, kind, op, typed| readable(&condition(key, kind, op, typed).unwrap());
        assert_eq!(read("estado", Kind::Text, "==", "leer"), "estado es leer");
        assert_eq!(
            read("con espacio", Kind::Text, "!=", "x"),
            "con espacio no es x"
        );
        assert_eq!(read("horas", Kind::Number, ">", "3,5"), "horas más que 3.5");
        assert_eq!(
            read("entrega", Kind::Date, "<", "2026-03-01"),
            "entrega menos que 2026-03-01"
        );
        assert_eq!(read("hecho", Kind::Check, "==", "sí"), "hecho es sí");
        assert_eq!(read("autor", Kind::Text, "filled", ""), "autor tiene valor");
        assert_eq!(
            read("file.inFolder", Kind::Text, "!=", "Libros"),
            "Carpeta no es Libros"
        );
        assert_eq!(read("tags", Kind::List, "==", "a"), "tags contiene a");
        for odd in ["a == 1 && b == 2", "if(a, 1, 2) > 3", "a == \"x\" || b"] {
            assert_eq!(readable(odd), odd);
        }
    }

    /// Todo lo que se puede montar con los botones es una expresión que se entiende.
    #[test]
    fn every_condition_from_the_buttons_parses() {
        let typed = |kind| match kind {
            Kind::Number => "3,5",
            Kind::Date => "2026-03-01",
            Kind::Check => "sí",
            _ => "dice \"hola\" \\ y",
        };
        let kinds = [
            Kind::Text,
            Kind::Number,
            Kind::Date,
            Kind::Check,
            Kind::List,
            Kind::Link,
        ];
        for key in [
            "estado",
            "con espacio",
            "9 vidas",
            "file",
            "ñ\"x",
            "formula.total",
        ] {
            for kind in kinds {
                for (op, _) in OPS {
                    let c = condition(key, kind, op, typed(kind)).unwrap();
                    Expr::parse(&c).unwrap_or_else(|e| panic!("{key} {op}: {c}: {e}"));
                }
            }
        }
        for (key, _) in ABOUT {
            let c = condition(key, Kind::Text, "!=", "a \"b\"").unwrap();
            assert!(c.starts_with('!') && Expr::parse(&c).is_ok(), "{c}");
        }
        assert!(condition("x", Kind::Text, "==", " ").is_err());
        assert!(condition("x", Kind::Date, "==", "ayer").is_err());
        assert_eq!(
            condition("horas", Kind::Number, ">", "3,5").unwrap(),
            "horas > 3.5"
        );
    }
}

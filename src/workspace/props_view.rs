//! Propiedades bajo el título de la nota: una fila por clave, con su tipo, que se edita en su
//! sitio. Todo cambio es una edición del principio YAML (`crate::properties`).
use super::*;
use crate::properties::{self, Kind, Prop, Value};

const KINDS: [Kind; 6] = [
    Kind::Text,
    Kind::Number,
    Kind::Date,
    Kind::Check,
    Kind::List,
    Kind::Link,
];

/// Una propiedad que se está escribiendo. Sin clave, una nueva («clave: valor»).
pub(super) struct PropEdit {
    pub tab: usize,
    pub key: Option<String>,
    pub kind: Kind,
    pub field: Entity<input::TextInput>,
    pub error: Option<SharedString>,
}

impl Workspace {
    fn tab_editor(&self, tab: usize) -> Option<Entity<input::TextInput>> {
        self.panes
            .tabs()
            .find(|t| t.id == tab)
            .and_then(|t| t.editor.clone())
    }

    /// Cambia una propiedad de la nota abierta: deshacible como cualquier escritura.
    fn put_prop(
        &mut self,
        tab: usize,
        key: &str,
        value: Option<&Value>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let editor = self.tab_editor(tab).ok_or("La hoja ya no está abierta.")?;
        let text = properties::set(&editor.read(cx).content, key, value)?;
        editor.update(cx, |editor, cx| editor.rewrite(text, window, cx));
        Ok(())
    }

    pub(super) fn edit_prop(
        &mut self,
        tab: usize,
        prop: Option<&Prop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (key, kind, text) = match prop {
            Some(p) => (Some(p.key.clone()), p.value.kind(), p.value.plain()),
            None => (None, Kind::Text, String::new()),
        };
        let field = cx.new(|cx| {
            let mut field = input::with_name(cx, text);
            // El marco lo pone el bloque de propiedades: sin el suyo no hay dos bordes.
            field.bare = true;
            field.placeholder = match (&key, kind) {
                (None, _) => "nombre: valor".into(),
                (_, Kind::Date) => "AAAA-MM-DD".into(),
                (_, Kind::List) => "uno, dos, tres".into(),
                (_, Kind::Link) => "Nombre de la hoja".into(),
                _ => "Vacío".into(),
            };
            field
        });
        window.focus(&field.read(cx).focus_handle(cx), cx);
        self.editing.prop = Some(PropEdit {
            tab,
            key,
            kind,
            field,
            error: None,
        });
        cx.notify();
    }

    /// Guarda lo escrito. Si no vale para su tipo, el campo sigue abierto con el motivo.
    pub(super) fn commit_prop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.editing.prop.as_ref() else {
            return;
        };
        let typed = edit.field.read(cx).content.to_string();
        let (tab, kind) = (edit.tab, edit.kind);
        let parsed = match &edit.key {
            Some(key) if typed.trim().is_empty() => Ok((key.clone(), None)),
            Some(key) => properties::read(kind, &typed).map(|v| (key.clone(), Some(v))),
            None => match typed.split_once(':') {
                _ if typed.trim().is_empty() => Ok((String::new(), None)),
                Some((key, value)) => Ok((key.trim().to_owned(), {
                    let value = value.trim();
                    Some(match properties::infer(value) {
                        // «a, b» se escribe así a mano; «[a, b]» también vale.
                        Value::Text(t) if t.contains(", ") => {
                            Value::List(t.split(',').map(|s| s.trim().to_owned()).collect())
                        }
                        other => other,
                    })
                })),
                None => Err("Escribe el nombre, dos puntos y el valor: «estado: hecho».".into()),
            },
        };
        let result = parsed.and_then(|(key, value)| {
            if key.is_empty() {
                return Ok(());
            }
            let editor = self.tab_editor(tab).ok_or("La hoja ya no está abierta.")?;
            let exists = properties::get(&editor.read(cx).content, &key).is_some();
            // Un campo de su tipo que se deja vacío sigue sin escribirse.
            if !exists && typed.trim().is_empty() {
                return Ok(());
            }
            if self.editing.prop.as_ref().is_some_and(|e| e.key.is_none()) && exists {
                return Err(format!("Ya hay una propiedad «{key}»."));
            }
            self.put_prop(tab, &key, value.as_ref(), window, cx)
        });
        match result {
            Ok(()) => self.leave_prop(window, cx),
            Err(why) => {
                if let Some(edit) = self.editing.prop.as_mut() {
                    edit.error = Some(why.into());
                }
                cx.notify();
            }
        }
    }

    pub(super) fn leave_prop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.prop.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// El siguiente tipo en el que el valor se puede leer. Una casilla no se pasa a fecha.
    fn next_kind(&mut self, tab: usize, prop: &Prop, window: &mut Window, cx: &mut Context<Self>) {
        let at = KINDS
            .iter()
            .position(|k| *k == prop.value.kind())
            .unwrap_or(0);
        let plain = prop.value.plain();
        let next = (1..KINDS.len())
            .map(|i| KINDS[(at + i) % KINDS.len()])
            .find_map(|kind| properties::read(kind, &plain).ok());
        if let Some(value) = next
            && let Err(why) = self.put_prop(tab, &prop.key, Some(&value), window, cx)
        {
            self.announce(why, cx);
        }
    }

    /// Las filas de propiedades de la nota, con el botón para añadir otra.
    pub(super) fn props_block(&self, tab: usize, text: &str, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        // En la vista avanzada el estado tiene su propio botón bajo el título.
        let advanced = theme::advanced(cx);
        let props: Vec<_> = properties::shown(text)
            .into_iter()
            .filter(|p| !(advanced && p.key == crate::status::KEY))
            .collect();
        let edit = self.editing.prop.as_ref().filter(|e| e.tab == tab);
        let field_of = |edit: &PropEdit| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .on_mouse_down_out(cx.listener(|v, _, w, cx| v.commit_prop(w, cx)))
                .child(
                    div()
                        .px(px(6.))
                        .rounded(t.round(6.))
                        .border_1()
                        .border_color(t.accent)
                        .child(edit.field.clone()),
                )
                .children(edit.error.clone().map(|e| ui::problem(e, t)))
        };
        let mut list = div()
            .w_full()
            .flex()
            .flex_col()
            .mb(px(10.))
            .text_size(px(13.5));
        // Las de la nota activa se recorren con las flechas (F6 llega a ellas).
        let pane = &self.panes.items[&self.panes.active];
        let mine = pane.tabs.get(pane.current).is_some_and(|t| t.id == tab);
        if let Some(focus) = self.keys.props.as_ref().filter(|_| mine) {
            list = list.track_focus(focus).tab_group();
        }
        let ring = move |d: Stateful<Div>| {
            d.tab_index(0)
                .focus_visible(move |s| s.bg(t.active).text_color(t.text))
        };
        for prop in props {
            let key = prop.key.clone();
            let kind = prop.value.kind();
            let editing = edit.filter(|e| e.key.as_deref() == Some(key.as_str()));
            let id = SharedString::from(format!("prop-{key}"));
            let value: AnyElement = match (&prop.value, editing) {
                (_, Some(edit)) => field_of(edit).into_any_element(),
                (Value::Check(on), None) => {
                    let (on, key) = (*on, key.clone());
                    div()
                        .id(SharedString::from(format!("prop-check-{key}")))
                        .role(Role::CheckBox)
                        .aria_label(SharedString::from(key.clone()))
                        .size(px(16.))
                        .rounded(t.round(4.))
                        .border_1()
                        .border_color(if on { t.accent } else { t.line_strong })
                        .when(on, |d| d.bg(t.accent))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .map(ring)
                        .when(on, |d| d.child(ui::icon("check", 12., t.on_accent)))
                        .on_click(cx.listener(move |v, _, w, cx| {
                            if let Err(why) = v.put_prop(tab, &key, Some(&Value::Check(!on)), w, cx)
                            {
                                v.announce(why, cx);
                            }
                        }))
                        .into_any_element()
                }
                (value, None) => {
                    let shown = value.plain();
                    let empty = shown.is_empty();
                    let prop = prop.clone();
                    let content: AnyElement = match value {
                        Value::List(items) if !items.is_empty() => div()
                            .flex()
                            .flex_wrap()
                            .gap(px(4.))
                            .children(items.iter().map(|i| {
                                div()
                                    .px(px(6.))
                                    .rounded(t.round(6.))
                                    .bg(t.hover)
                                    .child(i.clone())
                            }))
                            .into_any_element(),
                        Value::Link(name) => {
                            let target = name.clone();
                            div()
                                .id(SharedString::from(format!("prop-link-{key}")))
                                .text_color(t.accent_text)
                                .underline()
                                .cursor_pointer()
                                .child(name.clone())
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    cx.stop_propagation();
                                    let Some(from) = v.panes.current().path().map(Path::to_owned)
                                    else {
                                        return;
                                    };
                                    let link = input::NoteLink {
                                        target: target.clone(),
                                        open: true,
                                    };
                                    v.follow_link(from, &link, w, cx);
                                }))
                                .into_any_element()
                        }
                        _ => div()
                            .when(empty, |d| d.text_color(t.faint))
                            .child(if empty { "Vacío".to_owned() } else { shown })
                            .into_any_element(),
                    };
                    div()
                        .id(id.clone())
                        .flex_1()
                        .min_w_0()
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(t.round(6.))
                        .cursor_text()
                        .map(ring)
                        .child(motion::hover(t.hover, 6.))
                        .child(content)
                        .on_click(
                            cx.listener(move |v, _, w, cx| v.edit_prop(tab, Some(&prop), w, cx)),
                        )
                        .into_any_element()
                }
            };
            let row_group = SharedString::from(format!("prop-row-{key}"));
            let for_kind = prop.clone();
            let gone = key.clone();
            list = list.child(
                div()
                    .group(row_group.clone())
                    .flex()
                    .items_start()
                    .gap(px(8.))
                    .min_h(px(28.))
                    .py(px(2.))
                    .child(
                        div()
                            .id(SharedString::from(format!("prop-kind-{key}")))
                            .role(Role::Button)
                            .aria_label(SharedString::from(format!(
                                "Tipo: {}. Pulsa para cambiarlo",
                                kind.name()
                            )))
                            .flex_none()
                            .w(px(150.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .pt(px(3.))
                            .text_color(t.muted)
                            .cursor_pointer()
                            .child(ui::icon(kind.icon(), 14., t.faint))
                            .child(div().truncate().child(key.clone()))
                            .on_click(
                                cx.listener(move |v, _, w, cx| v.next_kind(tab, &for_kind, w, cx)),
                            ),
                    )
                    .child(value)
                    .child(
                        div()
                            .id(SharedString::from(format!("prop-remove-{key}")))
                            .role(Role::Button)
                            .aria_label(SharedString::from(format!("Quitar {key}")))
                            .flex_none()
                            .mt(px(3.))
                            .opacity(0.)
                            .group_hover(row_group, |s| s.opacity(1.))
                            .cursor_pointer()
                            .child(ui::icon("close", 13., t.faint))
                            .on_click(cx.listener(move |v, _, w, cx| {
                                if let Err(why) = v.put_prop(tab, &gone, None, w, cx) {
                                    v.announce(why, cx);
                                }
                            })),
                    ),
            );
        }
        // Los campos de sus tipos que la nota aún no tiene: vacíos, para rellenarlos.
        for field in self.missing_fields(text) {
            let key = field.key.clone();
            let editing = edit.filter(|e| e.key.as_deref() == Some(key.as_str()));
            let empty = Prop {
                key: key.clone(),
                value: match field.kind {
                    Kind::Number => Value::Number(String::new()),
                    Kind::Date => Value::Date(String::new()),
                    Kind::Check => Value::Check(false),
                    Kind::List => Value::List(Vec::new()),
                    Kind::Link => Value::Link(String::new()),
                    Kind::Text => Value::Text(String::new()),
                },
                lines: 0..0,
            };
            let required = field.required;
            let value: AnyElement = match editing {
                Some(edit) => field_of(edit).into_any_element(),
                None => div()
                    .id(SharedString::from(format!("type-field-{key}")))
                    .role(Role::Button)
                    .aria_label(SharedString::from(format!(
                        "{key}: {}. Pulsa para rellenarlo",
                        if required {
                            "obligatorio, vacío"
                        } else {
                            "vacío"
                        }
                    )))
                    .flex_1()
                    .min_w_0()
                    .px(px(6.))
                    .py(px(2.))
                    .rounded(t.round(6.))
                    .cursor_text()
                    .text_color(if required { t.danger } else { t.faint })
                    .map(ring)
                    .child(motion::hover(t.hover, 6.))
                    .child(if required { "Obligatorio" } else { "Vacío" })
                    .on_click(cx.listener(move |v, _, w, cx| {
                        if field.kind == Kind::Check {
                            let key = empty.key.clone();
                            if let Err(why) =
                                v.put_prop(tab, &key, Some(&Value::Check(true)), w, cx)
                            {
                                v.announce(why, cx);
                            }
                        } else {
                            v.edit_prop(tab, Some(&empty), w, cx);
                        }
                    }))
                    .into_any_element(),
            };
            list = list.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.))
                    .min_h(px(28.))
                    .py(px(2.))
                    .child(
                        div()
                            .flex_none()
                            .w(px(150.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .pt(px(3.))
                            .text_color(t.faint)
                            .child(ui::icon(field.kind.icon(), 14., t.faint))
                            .child(div().truncate().child(key)),
                    )
                    .child(value),
            );
        }
        match edit.filter(|e| e.key.is_none()) {
            Some(edit) => list.child(div().flex().pl(px(158.)).child(field_of(edit))),
            None => list,
        }
    }

    /// «Propiedades de la bóveda»: se leen fuera de la interfaz y se eligen en la paleta.
    pub(super) fn start_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Del índice de la memoria si ya está leído; si no, del disco, fuera de la interfaz.
        let root = self.vault.path.clone();
        let graph = self.links.graph().cloned();
        let job = cx.background_executor().spawn(async move {
            match graph {
                Some(graph) => graph.properties(),
                None => properties::summary(&root),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let keys = job.await;
            this.update_in(cx, |view, window, cx| {
                if keys.is_empty() {
                    view.announce("Ninguna hoja de la rama tiene propiedades todavía.", cx);
                } else {
                    let keys = std::rc::Rc::new(keys);
                    view.open_pick(super::reshaping::Pick::Properties(keys), window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Cambia el nombre de una propiedad en todas las notas que la tienen. Las que ya tienen
    /// el nombre nuevo no se tocan.
    pub(super) fn rename_property(
        &mut self,
        from: String,
        to: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.vault.path.clone();
        let key = from.clone();
        let graph = self.links.graph().cloned();
        let job = cx.background_executor().spawn(async move {
            match graph {
                Some(graph) => graph
                    .with_property(&key)
                    .iter()
                    .map(|id| crate::links::path(&root, id))
                    .collect(),
                None => properties::with_key(&root, &key),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let paths = job.await;
            this.update_in(cx, |view, window, cx| {
                let (mut done, mut skipped) = (0, 0);
                for path in paths {
                    let Ok(text) = view.note_text(&path, cx) else {
                        skipped += 1;
                        continue;
                    };
                    let saved = properties::rename(&text, &from, &to)
                        .is_some_and(|new| view.put_text(&path, &text, new, window, cx).is_ok());
                    if saved {
                        done += 1;
                    } else {
                        skipped += 1;
                    }
                }
                let mut message = format!(
                    "«{from}» se llama ahora «{to}» en {done} {}.",
                    if done == 1 { "hoja" } else { "hojas" }
                );
                if skipped > 0 {
                    message.push_str(&format!(
                        " {skipped} no se tocaron: ya tenían «{to}» o no se pudieron leer."
                    ));
                }
                view.announce(message, cx);
            })
            .ok();
        })
        .detach();
    }

    /// El botón «Añadir propiedad», junto a los de icono y cabecera.
    pub(super) fn add_prop_chip(&self, tab: usize, cx: &Context<Self>) -> Stateful<Div> {
        let t = theme::of(cx);
        div()
            .id("add-prop")
            .role(Role::Button)
            .aria_label("Añadir propiedad")
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(28.))
            .px(px(8.))
            .rounded(t.round(6.))
            .cursor_pointer()
            .text_size(px(13.))
            .text_color(t.muted)
            .child(motion::hover(t.hover, 6.))
            .child(ui::icon("plus", 15., t.muted))
            .child("Añadir propiedad")
            .on_click(cx.listener(move |v, _, w, cx| v.edit_prop(tab, None, w, cx)))
    }
}

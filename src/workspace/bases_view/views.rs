//! Las vistas de una Base como pestañas: añadir, renombrar, duplicar, cambiar de tipo, mover y
//! eliminar; la barra de botones con su nombre, y lo que se enseña cuando aún no hay nada.
use super::*;
use crate::bases::edit;
use serde_json::json;

/// Los tipos de vista: clave, icono, nombre y para qué sirve.
pub(super) const KINDS: [(&str, &str, &str, &str); 4] = [
    (
        "table",
        "table",
        "Tabla",
        "Una fila por hoja, con sus propiedades",
    ),
    (
        "kanban",
        "kanban",
        "Kanban",
        "Tarjetas que se arrastran entre columnas",
    ),
    (
        "cards",
        "image",
        "Tarjetas",
        "Una tarjeta por hoja, con su portada",
    ),
    (
        "calendar",
        "calendar",
        "Calendario",
        "Cada hoja en el día de su fecha",
    ),
];

/// La propiedad y las columnas con las que empieza un kanban si no hay otra cosa.
const STATUS: &str = "estado";
const STEPS: [&str; 3] = ["Por hacer", "En curso", "Hecho"];

pub(super) fn kind_icon(kind: &str) -> &'static str {
    KINDS
        .iter()
        .find(|(k, ..)| *k == kind)
        .map_or("table", |(_, icon, ..)| icon)
}

/// El menú abierto bajo las pestañas.
pub(super) enum Menu {
    /// Los tipos de vista que se pueden añadir.
    Add,
    View {
        name: String,
        /// El nombre nuevo, mientras se escribe.
        rename: Option<Entity<input::TextInput>>,
        /// Se pidió eliminarla y falta confirmarlo.
        asking: bool,
    },
}

impl BasesView {
    fn open_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.menu = Some(menu);
        cx.notify();
    }

    pub(super) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// Una vista nueva, que ya sirve sin configurar nada: un kanban sale con sus columnas y un
    /// calendario con su fecha.
    fn add_view(&mut self, kind: &'static str, title: &'static str, cx: &mut Context<Self>) {
        self.menu = None;
        cx.notify();
        self.with_start(kind, cx, move |view, start, cx| {
            let new = edit::add_view(&view.text, kind, title)
                .and_then(|(text, name)| Ok((fill(text, &name, start)?, name)));
            view.show_new(new, cx);
        });
    }

    /// Cambia el tipo de una vista, con lo que le falte para verse.
    fn turn_view(&mut self, name: String, kind: &'static str, cx: &mut Context<Self>) {
        self.menu = None;
        cx.notify();
        self.with_start(kind, cx, move |view, start, cx| {
            let new = edit::set_view(&view.text, Some(&name), "type", Some(&json!(kind)))
                .and_then(|text| fill(text, &name, start));
            view.show_new(new.map(|text| (text, name)), cx);
        });
    }

    /// Da columnas a un kanban que no las tenía.
    fn start_kanban(&mut self, cx: &mut Context<Self>) {
        if let Some(table) = &self.table {
            self.turn_view(table.view.clone(), "kanban", cx);
        }
    }

    /// Averigua en segundo plano con qué propiedad empieza una vista de ese tipo.
    fn with_start(
        &mut self,
        kind: &'static str,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Vec<(&'static str, serde_json::Value)>, &mut Context<Self>)
        + 'static,
    ) {
        let root = self.root.clone();
        let job = cx.background_executor().spawn(async move {
            if !matches!(kind, "kanban" | "calendar") {
                return Vec::new();
            }
            let keys: Vec<(String, Kind)> = properties::summary(&root)
                .into_iter()
                .map(|k| (k.key, k.kind))
                .collect();
            start(kind, &keys)
        });
        cx.spawn(async move |this, cx| {
            let start = job.await;
            this.update(cx, |view, cx| then(view, start, cx)).ok();
        })
        .detach();
    }

    fn show_new(&mut self, new: Result<(String, String), String>, cx: &mut Context<Self>) {
        match new {
            Ok((text, name)) => {
                self.view = Some(name);
                self.sort = None;
                self.rewrite(Ok(text), cx);
            }
            Err(why) => self.rewrite(Err(why), cx),
        }
    }

    fn copy_view(&mut self, name: &str, cx: &mut Context<Self>) {
        self.menu = None;
        let new = edit::copy_view(&self.text, name);
        self.show_new(new, cx);
    }

    fn move_view(&mut self, name: &str, by: isize, cx: &mut Context<Self>) {
        let new = edit::move_view(&self.text, name, by).map(|text| (text, name.to_owned()));
        self.show_new(new, cx);
    }

    fn remove_view(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let new = edit::remove_view(&self.text, name);
        self.close_menu(window, cx);
        if new.is_ok() && self.shown_view().is_none_or(|shown| shown == name) {
            // Se queda en la de al lado.
            let at = self.views.iter().position(|(n, _)| n == name).unwrap_or(0);
            let next = if at == 0 { 1 } else { at - 1 };
            self.view = self.views.get(next).map(|(n, _)| n.clone());
            self.sort = None;
        }
        self.rewrite(new, cx);
    }

    fn start_rename(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| input::with_name(cx, name.clone()));
        window.focus(&field.read(cx).focus_handle(cx), cx);
        self.open_menu(
            Menu::View {
                name,
                rename: Some(field),
                asking: false,
            },
            cx,
        );
    }

    fn rename_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Menu::View {
            name,
            rename: Some(field),
            ..
        }) = &self.menu
        else {
            return;
        };
        let (old, new) = (name.clone(), field.read(cx).content.trim().to_owned());
        let text = edit::rename_view(&self.text, &old, &new);
        if text.is_ok() {
            self.close_menu(window, cx);
            if self.shown_view().is_some_and(|shown| shown == old) {
                self.view = Some(new);
            }
        }
        self.rewrite(text, cx);
    }

    /// El nombre de la vista que se ve.
    fn shown_view(&self) -> Option<&str> {
        let table = self.table.as_ref().map(|t| t.view.as_str());
        self.view
            .as_deref()
            .or(table)
            .or_else(|| Some(self.views.first()?.0.as_str()))
    }

    // ------------------------------------------------------------------ Las columnas

    fn ask_column(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| {
            let mut field = input::new(cx);
            field.placeholder = "Nombre de la columna".into();
            field
        });
        window.focus(&field.read(cx).focus_handle(cx), cx);
        self.column = Some(field);
        cx.notify();
    }

    fn add_column(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.column.take() else {
            return;
        };
        let name = field.read(cx).content.trim().to_owned();
        window.focus(&self.focus, cx);
        cx.notify();
        let Some(group) = self.table.as_ref().and_then(|t| t.group.as_ref()) else {
            return;
        };
        let mut groups: Vec<String> = group.values.clone();
        groups.retain(|g| !g.is_empty());
        if name.is_empty() || groups.iter().any(|g| g.eq_ignore_ascii_case(&name)) {
            return;
        }
        groups.push(name);
        self.set_key("groups", Some(json!(groups)), cx);
    }

    /// Quita una columna vacía del kanban.
    pub(super) fn remove_column(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(group) = self.table.as_ref().and_then(|t| t.group.as_ref()) else {
            return;
        };
        let groups: Vec<&String> = (group.values.iter())
            .filter(|g| !g.is_empty() && *g != name)
            .collect();
        let groups = (!groups.is_empty()).then(|| json!(groups));
        self.set_key("groups", groups, cx);
    }

    /// El hueco al final del kanban para añadir una columna.
    pub(super) fn new_column(&self, t: &Theme, cx: &Context<Self>) -> Div {
        let place = div().flex_none().w(px(200.));
        match &self.column {
            Some(field) => place
                .on_key_down(cx.listener(|v, e: &KeyDownEvent, w, cx| {
                    match e.keystroke.key.as_str() {
                        "enter" => v.add_column(w, cx),
                        "escape" => {
                            v.column = None;
                            w.focus(&v.focus, cx);
                            cx.notify();
                        }
                        _ => return,
                    }
                    cx.stop_propagation();
                }))
                .on_mouse_down_out(cx.listener(|v, _, w, cx| v.add_column(w, cx)))
                .child(field.clone()),
            None => place.child(
                tool("base-column-add", "plus", "Añadir columna", false, t)
                    .on_click(cx.listener(|v, _, w, cx| v.ask_column(w, cx))),
            ),
        }
    }

    // ------------------------------------------------------------------ Lo que se pinta

    /// Las pestañas de las vistas, con el menú de cada una y el botón de añadir.
    pub(super) fn tabs(&self, t: &'static Theme, cx: &Context<Self>) -> Stateful<Div> {
        let shown = self.shown_view();
        let tabs = self.views.iter().enumerate().map(|(i, (name, kind))| {
            let on = Some(name.as_str()) == shown;
            let (pick, menu, side) = (name.clone(), name.clone(), name.clone());
            let open = matches!(&self.menu, Some(Menu::View { name: n, .. }) if n == name);
            let closed = move |name: &String| Menu::View {
                name: name.clone(),
                rename: None,
                asking: false,
            };
            div()
                .id(("base-view", i))
                .role(Role::Tab)
                .aria_label(SharedString::from(name.clone()))
                .aria_selected(on)
                .flex_none()
                .relative()
                .h(px(30.))
                .pl(px(10.))
                .pr(px(if on { 4. } else { 10. }))
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(t.round(7.))
                .cursor_pointer()
                .text_size(px(13.))
                .when(on, |d| {
                    d.bg(t.active)
                        .text_color(t.text)
                        .font_weight(FontWeight::MEDIUM)
                })
                .when(!on, |d| d.text_color(t.muted).hover(|s| s.bg(t.hover)))
                .on_click(cx.listener(move |v, _, _, cx| v.choose(pick.clone(), cx)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.open_menu(closed(&side), cx)
                    }),
                )
                .child(ui::icon(kind_icon(kind), 14., t.muted))
                .child(name.clone())
                .when(on, |d| {
                    d.child(
                        ui::icon_button(
                            ("base-view-menu", i),
                            "chevron-down",
                            "Renombrar, duplicar o eliminar la vista",
                            None,
                            t,
                        )
                        .size(px(22.))
                        .on_click(cx.listener(move |v, _, w, cx| {
                            cx.stop_propagation();
                            if v.menu.is_some() {
                                v.close_menu(w, cx);
                            } else {
                                v.open_menu(closed(&menu), cx);
                            }
                        })),
                    )
                })
                .when(open, |d| d.child(self.popup(self.view_menu(t, cx), cx)))
        });
        let add = div()
            .relative()
            .flex_none()
            .child(
                tool("base-view-add", "plus", "Vista", false, t).on_click(cx.listener(
                    |v, _, w, cx| match v.menu {
                        Some(_) => v.close_menu(w, cx),
                        None => v.open_menu(Menu::Add, cx),
                    },
                )),
            )
            .when(matches!(self.menu, Some(Menu::Add)), |d| {
                d.child(self.popup(self.add_menu(t, cx), cx))
            });
        div()
            .id("base-tabs")
            .flex_1()
            .min_w_0()
            .overflow_x_scroll()
            .flex()
            .items_center()
            .gap(px(4.))
            .children(tabs)
            .child(add)
    }

    /// Un menú colgado de su botón, por encima de lo demás.
    fn popup(&self, menu: Div, cx: &Context<Self>) -> Div {
        div().absolute().left_0().top(px(34.)).child(
            deferred(
                anchored().snap_to_window_with_margin(px(8.)).child(
                    menu.id("base-menu")
                        // Lo que se pulsa en el menú no llega a la pestaña de la que cuelga.
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down_out(cx.listener(|v, _, w, cx| v.close_menu(w, cx)))
                        .on_key_down(cx.listener(|v, e: &KeyDownEvent, w, cx| {
                            match e.keystroke.key.as_str() {
                                "escape" => v.close_menu(w, cx),
                                "enter"
                                    if matches!(
                                        &v.menu,
                                        Some(Menu::View {
                                            rename: Some(_),
                                            ..
                                        })
                                    ) =>
                                {
                                    v.rename_view(w, cx)
                                }
                                _ => return,
                            }
                            cx.stop_propagation();
                        })),
                ),
            )
            .with_priority(1),
        )
    }

    fn add_menu(&self, t: &Theme, cx: &Context<Self>) -> Div {
        let kinds = KINDS
            .iter()
            .enumerate()
            .map(|(i, &(kind, icon, title, what))| {
                div()
                    .id(("base-view-new", i))
                    .role(Role::MenuItem)
                    .aria_label(SharedString::from(format!("{title}. {what}")))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(9.))
                    .py(px(7.))
                    .rounded(t.round(8.))
                    .cursor_pointer()
                    .child(motion::hover(t.hover, 8.))
                    .child(ui::icon(icon, 17., t.accent_text))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(title)
                            .child(div().text_size(px(12.)).text_color(t.muted).child(what)),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| v.add_view(kind, title, cx)))
            });
        ui::menu(t)
            .w(px(300.))
            .child(ui::menu_label("Ver estas hojas como…", t))
            .children(kinds)
    }

    fn view_menu(&self, t: &Theme, cx: &Context<Self>) -> Div {
        let menu = ui::menu(t).w(px(260.));
        let Some(Menu::View {
            name,
            rename,
            asking,
        }) = &self.menu
        else {
            return menu;
        };
        if let Some(field) = rename {
            return menu
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(field.clone())
                .child(
                    div().flex().justify_end().child(
                        ui::button("base-rename-save", "Guardar", ui::Kind::Primary, true, t)
                            .h(px(28.))
                            .on_click(cx.listener(|v, _, w, cx| v.rename_view(w, cx))),
                    ),
                );
        }
        if *asking {
            let own = name.clone();
            return menu
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!("¿Eliminar la vista «{name}»?")),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(t.muted)
                        .child("Las hojas no se borran: solo esta manera de verlas."),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            ui::button("base-view-keep", "Cancelar", ui::Kind::Plain, true, t)
                                .h(px(28.))
                                .on_click(cx.listener(|v, _, w, cx| v.close_menu(w, cx))),
                        )
                        .child(
                            ui::button("base-view-drop", "Eliminar", ui::Kind::Danger, true, t)
                                .h(px(28.))
                                .on_click(
                                    cx.listener(move |v, _, w, cx| v.remove_view(&own, w, cx)),
                                ),
                        ),
                );
        }
        let at = self.views.iter().position(|(n, _)| n == name).unwrap_or(0);
        let now = self.views.get(at).map_or("", |(_, kind)| kind);
        let (last, only) = (at + 1 == self.views.len(), self.views.len() < 2);
        let own = || name.clone();
        let (renamed, copied, asked) = (own(), own(), own());
        let turns = KINDS
            .iter()
            .enumerate()
            .filter(|(_, (kind, ..))| *kind != now)
            .map(|(i, &(kind, icon, title, _))| {
                let own = own();
                ui::menu_item(("base-view-turn", i), icon, title, t)
                    .on_click(cx.listener(move |v, _, _, cx| v.turn_view(own.clone(), kind, cx)))
            });
        let step = |id: &'static str, icon, label: &'static str, by: isize| {
            let own = own();
            ui::menu_item(id, icon, label, t)
                .on_click(cx.listener(move |v, _, _, cx| v.move_view(&own, by, cx)))
        };
        menu.child(
            ui::menu_item("base-view-rename", "pencil", "Renombrar", t)
                .on_click(cx.listener(move |v, _, w, cx| v.start_rename(renamed.clone(), w, cx))),
        )
        .child(
            ui::menu_item("base-view-copy", "copy", "Duplicar", t)
                .on_click(cx.listener(move |v, _, _, cx| v.copy_view(&copied, cx))),
        )
        .when(at > 0, |d| {
            d.child(step("base-view-left", "left", "Mover a la izquierda", -1))
        })
        .when(!last, |d| {
            d.child(step("base-view-right", "right", "Mover a la derecha", 1))
        })
        .child(ui::separator(t))
        .child(ui::menu_label("Cambiar a", t))
        .children(turns)
        // La última vista no se puede quitar: la Base se quedaría sin nada que enseñar.
        .when(!only, |d| {
            d.child(ui::separator(t)).child(
                ui::tinted_menu_item("base-view-remove", "trash", t.danger, "Eliminar vista", t)
                    .text_color(t.danger)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.open_menu(
                            Menu::View {
                                name: asked.clone(),
                                rename: None,
                                asking: true,
                            },
                            cx,
                        )
                    })),
            )
        })
    }

    /// Los botones de la vista, cada uno con su nombre.
    pub(super) fn buttons(&self, t: &Theme, cx: &Context<Self>) -> Div {
        let open = self.tools.as_ref().map(|t| &t.panel);
        let one = |id: &'static str, icon, label: String, panel: Panel| {
            let on = open == Some(&panel);
            tool(id, icon, label, on, t)
                .on_click(cx.listener(move |v, _, w, cx| v.toggle(panel.clone(), w, cx)))
        };
        let filters = match edit::filters(&self.text, self.view.as_deref()).len() {
            0 => "Filtros".to_owned(),
            n => format!("Filtros · {n}"),
        };
        let by = self.table.as_ref().and_then(|table| {
            let (what, key) = match table.kind.as_str() {
                "kanban" => (
                    "Columnas por",
                    table.group.as_ref().map(|g| g.title.as_str()),
                ),
                "calendar" => ("Días por", table.date.as_deref()),
                _ => return None,
            };
            Some(format!("{what}: {}", key.unwrap_or("elegir…")))
        });
        div()
            .flex_none()
            .flex()
            .gap(px(4.))
            .children(by.map(|label| one("base-by", "shuffle", label, Panel::View)))
            .child(one("base-filters", "search", filters, Panel::Filters))
            .child(one(
                "base-columns",
                "list",
                "Propiedades".into(),
                Panel::Columns,
            ))
    }

    /// Crear una hoja que cumpla lo que pide la vista.
    pub(super) fn new_button(&self, t: &Theme, cx: &Context<Self>) -> Stateful<Div> {
        ui::button("base-new", "Nueva hoja", ui::Kind::Primary, true, t)
            .h(px(28.))
            .px(px(12.))
            .text_size(px(12.5))
            .on_click(cx.listener(|v, _, w, cx| {
                let panel = Panel::New {
                    group: None,
                    day: None,
                };
                v.toggle(panel, w, cx)
            }))
    }

    /// Un kanban que no sabe de qué hacer sus columnas.
    pub(super) fn kanban_guide(&self, t: &Theme, cx: &Context<Self>) -> Div {
        let start = ui::button(
            "base-kanban-start",
            "Empezar con Por hacer, En curso y Hecho",
            ui::Kind::Primary,
            true,
            t,
        )
        .on_click(cx.listener(|v, _, _, cx| v.start_kanban(cx)));
        let other = ui::button(
            "base-kanban-other",
            "Elegir otra propiedad",
            ui::Kind::Plain,
            true,
            t,
        )
        .on_click(cx.listener(|v, _, w, cx| v.toggle(Panel::View, w, cx)));
        guide(
            "kanban",
            "A este kanban le faltan las columnas",
            "Cada columna es un valor de una propiedad de tus hojas, como el estado. Al arrastrar \
             una tarjeta a otra columna, cambia esa propiedad en su hoja.",
            t,
        )
        .child(div().flex().gap(px(8.)).child(start).child(other))
    }

    /// Una vista sin hojas: por qué, y qué se puede hacer.
    pub(super) fn empty_guide(&self, t: &Theme, cx: &Context<Self>) -> Div {
        let filtered = !edit::filters(&self.text, self.view.as_deref()).is_empty();
        guide(
            "table",
            "Aquí no hay hojas todavía",
            if filtered {
                "Ninguna hoja cumple los filtros de esta vista. Quita alguno o crea una hoja: ya \
                 saldrá con lo que piden."
            } else {
                "Una Base reúne hojas y las enseña como tabla, kanban, tarjetas o calendario. Crea \
                 la primera y aparecerá aquí."
            },
            t,
        )
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(
                    ui::button("base-empty-new", "Nueva hoja", ui::Kind::Primary, true, t)
                        .on_click(cx.listener(|v, _, w, cx| {
                            let panel = Panel::New {
                                group: None,
                                day: None,
                            };
                            v.toggle(panel, w, cx)
                        })),
                )
                .when(filtered, |d| {
                    d.child(
                        ui::button(
                            "base-empty-filters",
                            "Ver filtros",
                            ui::Kind::Plain,
                            true,
                            t,
                        )
                        .on_click(cx.listener(|v, _, w, cx| v.toggle(Panel::Filters, w, cx))),
                    )
                }),
        )
    }
}

/// Un botón de la barra: icono y nombre.
fn tool(
    id: &'static str,
    icon: &'static str,
    label: impl Into<SharedString>,
    on: bool,
    t: &Theme,
) -> Stateful<Div> {
    let label = label.into();
    let active = t.active;
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .flex_none()
        .h(px(28.))
        .px(px(9.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(t.round(7.))
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(move |s| s.bg(active))
        .text_size(px(13.))
        .text_color(if on { t.text } else { t.muted })
        .when(on, |d| d.bg(t.active))
        .child(motion::hover(t.hover, 7.))
        .child(ui::icon(icon, 14., t.muted))
        .child(label)
}

fn guide(icon: &'static str, title: &'static str, text: &'static str, t: &Theme) -> Div {
    div()
        .flex_1()
        .p(px(24.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .child(ui::icon(icon, 30., t.faint))
        .child(ui::heading(title))
        .child(
            div()
                .max_w(px(460.))
                .text_center()
                .text_size(px(13.5))
                .text_color(t.muted)
                .child(text),
        )
}

/// Lo que se escribe en una vista nueva para que se vea sin configurarla: la propiedad de
/// estado o de fecha que ya se use en la rama o, si no hay ninguna, una de serie.
fn start(kind: &str, keys: &[(String, Kind)]) -> Vec<(&'static str, serde_json::Value)> {
    match kind {
        "kanban" => {
            let known = ["estado", "status"].iter().find_map(|want| {
                let found = keys.iter().find(|(k, _)| k.eq_ignore_ascii_case(want));
                found.map(|(k, _)| k.clone())
            });
            match known {
                Some(key) => vec![("groupBy", json!(key))],
                None => vec![("groupBy", json!(STATUS)), ("groups", json!(STEPS))],
            }
        }
        "calendar" => {
            let date = keys.iter().find(|(_, kind)| *kind == Kind::Date);
            let key = date.map_or("fecha", |(k, _)| k);
            vec![("date", json!(key))]
        }
        _ => Vec::new(),
    }
}

/// Pone en la vista `name` las claves de `start` que no tenga ya.
fn fill(
    mut text: String,
    name: &str,
    mut start: Vec<(&'static str, serde_json::Value)>,
) -> Result<String, String> {
    let base = Base::parse(&text)?;
    if start.iter().any(|(key, _)| *key == "groupBy") {
        // Otro kanban de la misma Base ya dice por qué se agrupa y en qué orden.
        let twin = (base.views.iter()).find(|v| v.name != name && !v.groups.is_empty());
        if let Some((view, by)) = twin.and_then(|v| Some((v, v.group.as_ref()?))) {
            start = vec![("groupBy", json!(by)), ("groups", json!(view.groups))];
        }
    }
    let has = |key: &str| {
        base.view(Some(name)).is_some_and(|view| match key {
            "groupBy" | "groups" => view.group.is_some(),
            "date" => view.date.is_some(),
            _ => false,
        })
    };
    for (key, value) in start {
        if !has(key) {
            text = edit::set_view(&text, Some(name), key, Some(&value))?;
        }
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::{Base, Kind, edit, fill, start};

    #[test]
    fn a_new_kanban_already_has_columns() {
        let (text, name) = edit::add_view("", "kanban", "Kanban").unwrap();
        let text = fill(text, &name, start("kanban", &[])).unwrap();
        let base = Base::parse(&text).unwrap();
        assert_eq!(base.views[0].group.as_deref(), Some("estado"));
        assert_eq!(base.views[0].groups, ["Por hacer", "En curso", "Hecho"]);
        // Lo que ya se eligió no se toca.
        let again = fill(
            text.clone(),
            &name,
            start("kanban", &[("Status".into(), Kind::Text)]),
        );
        assert_eq!(again.unwrap(), text);
        // Un segundo kanban sale con las columnas del primero, en su orden.
        let (two, second) = edit::add_view(&text, "kanban", "Kanban").unwrap();
        let two = fill(
            two,
            &second,
            start("kanban", &[("estado".into(), Kind::Text)]),
        )
        .unwrap();
        let base = Base::parse(&two).unwrap();
        assert_eq!(base.views[1].groups, base.views[0].groups);
        // Si la rama ya usa un estado, sus valores son las columnas.
        let own = start("kanban", &[("Estado".into(), Kind::Text)]);
        assert_eq!(own, [("groupBy", serde_json::json!("Estado"))]);
        let day = start("calendar", &[("entrega".into(), Kind::Date)]);
        assert_eq!(day, [("date", serde_json::json!("entrega"))]);
    }
}

//! Lo que los plugins ponen en la app: secciones bajo «Notas», botones en la barra de
//! la pestaña, órdenes de la paleta, entradas de menú y vistas propias. Nada de esto
//! lanza un proceso hasta que el usuario lo pide.
use super::*;
use crate::plugins::{
    host::HostError,
    manifest::{Place, Target},
    protocol::{FromPlugin, NotifyKind, ToPlugin},
    registry::Registry,
    ui::{self as tree, Node},
    view::{self, PluginEvent},
};
use crate::theme::Theme;
use serde_json::{Value, json};
use std::collections::HashSet;

/// Ajuste con las secciones desplegadas, por `<plugin>/<sección>`.
const OPEN: &str = "plugin_sections_open";

/// Lo que se ve de una sección o una vista de un plugin.
pub(super) enum Content {
    Loading,
    Ready(Node),
    Failed(String),
}

#[derive(Default)]
pub(super) struct PluginState {
    /// Secciones desplegadas; `None` hasta leer el ajuste.
    open: Option<HashSet<String>>,
    sections: HashMap<String, Content>,
}

/// Una pestaña que enseña una vista de un plugin.
pub(super) struct PluginTab {
    pub plugin: String,
    pub view: String,
    pub title: String,
    pub args: Value,
    pub content: Content,
}

/// Dónde ocurrió un evento, para saber qué volver a pedir.
#[derive(Clone)]
enum Origin {
    Section(String, String),
    View(usize),
}

fn key(plugin: &str, section: &str) -> String {
    format!("{plugin}/{section}")
}

/// Un árbol de componentes, o el motivo por el que no se puede dibujar.
fn content(result: Result<Value, String>) -> Content {
    match result {
        Ok(value) => match tree::parse(&value) {
            Ok(node) => Content::Ready(node),
            Err(e) => Content::Failed(e),
        },
        Err(e) => Content::Failed(e),
    }
}

/// Botón de icono con nombre e icono que vienen del plugin.
pub(super) fn plugin_button(
    id: impl Into<ElementId>,
    icon: &str,
    label: &str,
    t: &Theme,
) -> Stateful<Div> {
    let icon = if crate::assets::exists(icon) {
        icon
    } else {
        "spark"
    };
    let (hover, active) = (t.hover, t.active);
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(SharedString::from(label.to_owned()))
        .flex_none()
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .cursor_pointer()
        .child(motion::hover(hover, 6.))
        .active(move |s| s.bg(active))
        .tooltip(ui::hint(label.to_owned(), None))
        .child(
            svg()
                .path(SharedString::from(icon.to_owned()))
                .size(px(17.))
                .flex_none()
                .text_color(t.muted),
        )
}

impl Workspace {
    fn opened_sections(&mut self) -> &mut HashSet<String> {
        self.plugins.open.get_or_insert_with(|| {
            storage::setting(OPEN)
                .and_then(|value| serde_json::from_value(value).ok())
                .unwrap_or_default()
        })
    }

    /// Envía un mensaje a un plugin y, al llegar la respuesta, atiende sus avisos y
    /// llama a `done` con el resultado.
    fn ask_plugin(
        &mut self,
        plugin: &str,
        msg: ToPlugin,
        window: &mut Window,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<Value, String>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(registry) = cx.try_global::<Registry>() else {
            return;
        };
        let task = registry.send(plugin, msg, self.vault.path.clone(), cx);
        let plugin = plugin.to_owned();
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |view, window, cx| {
                let result = match result {
                    Ok((value, notices)) => {
                        view.plugin_notices(&plugin, notices, window, cx);
                        Ok(value)
                    }
                    Err(HostError::Plugin(text)) => Err(text),
                    Err(e) => Err(e.to_string()),
                };
                done(view, result, window, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Lo que el plugin pidió por el camino: refrescar, avisar o abrir una vista.
    fn plugin_notices(
        &mut self,
        plugin: &str,
        notices: Vec<FromPlugin>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for notice in notices {
            match notice {
                FromPlugin::Refresh { target } => self.refresh_plugin(plugin, &target, window, cx),
                FromPlugin::Notify { text, kind } => {
                    let text = match kind {
                        NotifyKind::Info => text,
                        NotifyKind::Error => format!("⚠ {text}"),
                    };
                    self.announce(text, cx);
                }
                FromPlugin::OpenView { view, args, title } => {
                    self.open_plugin_view(plugin.to_owned(), view, args, title, window, cx)
                }
                _ => {}
            }
        }
    }

    /// Vuelve a pedir lo que se ve de `target`: una sección o una vista del plugin.
    fn refresh_plugin(
        &mut self,
        plugin: &str,
        target: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.opened_sections().contains(&key(plugin, target)) {
            self.fetch_section(plugin.to_owned(), target.to_owned(), window, cx);
        }
        let views: Vec<usize> = self
            .panes
            .tabs()
            .filter(|tab| {
                tab.plugin
                    .as_ref()
                    .is_some_and(|p| p.plugin == plugin && p.view == target)
            })
            .map(|tab| tab.id)
            .collect();
        for id in views {
            self.fetch_view(id, window, cx);
        }
    }

    /// Pide las secciones desplegadas que aún no tienen contenido (al abrir la app).
    pub(super) fn plugin_upkeep(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(registry) = cx.try_global::<Registry>() else {
            return;
        };
        let sections = registry.sections();
        let open = self.opened_sections().clone();
        for (plugin, section) in sections {
            let k = key(&plugin, &section.id);
            if open.contains(&k) && !self.plugins.sections.contains_key(&k) {
                self.fetch_section(plugin, section.id, window, cx);
            }
        }
    }

    fn fetch_section(
        &mut self,
        plugin: String,
        section: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let k = key(&plugin, &section);
        self.plugins
            .sections
            .entry(k.clone())
            .or_insert(Content::Loading);
        let msg = ToPlugin::SidebarChildren {
            section,
            node: None,
        };
        self.ask_plugin(&plugin, msg, window, cx, move |view, result, _, _| {
            view.plugins.sections.insert(k, content(result));
        });
    }

    fn toggle_section(
        &mut self,
        plugin: String,
        section: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let k = key(&plugin, &section);
        let open = self.opened_sections();
        let opening = open.insert(k.clone());
        if !opening {
            open.remove(&k);
        }
        let mut list: Vec<_> = open.iter().cloned().collect();
        list.sort();
        storage::remember(cx, OPEN, json!(list));
        if opening {
            self.fetch_section(plugin, section, window, cx);
        } else {
            self.plugins.sections.remove(&k);
        }
        cx.notify();
    }

    /// Un clic o un cambio en un componente del plugin.
    fn plugin_event(
        &mut self,
        plugin: String,
        origin: Origin,
        event: PluginEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = match &origin {
            Origin::Section(_, section) => section.clone(),
            Origin::View(id) => self
                .panes
                .tabs()
                .find(|tab| tab.id == *id)
                .and_then(|tab| tab.plugin.as_ref())
                .map(|p| p.view.clone())
                .unwrap_or_default(),
        };
        let msg = ToPlugin::Event {
            target,
            id: event.id,
            value: event.value,
        };
        self.ask_plugin(&plugin, msg, window, cx, move |view, result, window, cx| {
            // Si el plugin contesta con un árbol, ese es el contenido nuevo; si no, se
            // vuelve a pedir lo que se ve.
            let tree = match &result {
                Ok(value) if value.get("type").is_some() => Some(content(result)),
                Ok(_) => None,
                Err(e) => {
                    view.announce(e.clone(), cx);
                    return;
                }
            };
            match (origin, tree) {
                (Origin::Section(plugin, section), Some(tree)) => {
                    view.plugins.sections.insert(key(&plugin, &section), tree);
                }
                (Origin::Section(plugin, section), None) => {
                    view.fetch_section(plugin, section, window, cx)
                }
                (Origin::View(id), Some(tree)) => {
                    if let Some(tab) = view.panes.tabs_mut().find(|tab| tab.id == id)
                        && let Some(p) = &mut tab.plugin
                    {
                        p.content = tree;
                    }
                }
                (Origin::View(id), None) => view.fetch_view(id, window, cx),
            }
        });
    }

    /// Ejecuta una orden o un botón del plugin. `context` dice sobre qué.
    pub(super) fn run_plugin_command(
        &mut self,
        plugin: String,
        id: String,
        context: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let msg = ToPlugin::CommandRun { id, context };
        self.ask_plugin(&plugin, msg, window, cx, |view, result, _, cx| {
            if let Err(e) = result {
                view.announce(e, cx);
            }
        });
    }

    /// Lo que la app sabe de la nota de la pestaña activa, para las órdenes.
    pub(super) fn plugin_context(&self) -> Value {
        let path = self.panes.items[&self.panes.active].tab().shown();
        let path = path.map(|path| crate::mcp::inside(&self.vault.path, path));
        json!({ "path": path })
    }

    /// Abre una vista del plugin en la pestaña activa, o en una nueva si esa está ocupada.
    pub(super) fn open_plugin_view(
        &mut self,
        plugin: String,
        view: String,
        args: Value,
        detail: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = cx
            .try_global::<Registry>()
            .and_then(|r| r.plugin(&plugin))
            .and_then(|p| p.manifest.as_ref().ok())
            .and_then(|m| m.contributes.views.iter().find(|v| v.id == view))
            .map_or_else(|| view.clone(), |v| v.title.clone());
        let title = match detail.filter(|d| !d.trim().is_empty()) {
            Some(detail) => format!("{title} · {}", detail.trim()),
            None => title,
        };
        // La misma vista con los mismos datos ya abierta: se enseña esa pestaña.
        let open = |tab: &super::panes::Tab| {
            tab.plugin
                .as_ref()
                .is_some_and(|p| p.plugin == plugin && p.view == view && p.args == args)
        };
        if self.panes.reveal(open) {
            window.focus(&self.focus, cx);
            cx.notify();
            return;
        }
        let active = self.panes.active;
        let current = self.panes.items[&active].tab();
        if current.shown().is_some()
            || current.map.is_some()
            || current.journal.is_some()
            || current.tables.is_some()
            || current.plugin.is_some()
        {
            self.panes.add(active);
        }
        let tab = self.panes.current();
        tab.plugin = Some(PluginTab {
            plugin,
            view,
            title,
            args,
            content: Content::Loading,
        });
        let id = tab.id;
        window.focus(&self.focus, cx);
        self.fetch_view(id, window, cx);
        cx.notify();
    }

    /// Un archivo que abre un plugin, en vez de leerlo como nota.
    pub(super) fn open_claimed(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((plugin, view)) = cx.try_global::<Registry>().and_then(|r| r.view_for(path))
        else {
            return false;
        };
        let relative = crate::mcp::inside(&self.vault.path, path);
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        self.open_plugin_view(plugin, view, json!({ "path": relative }), name, window, cx);
        true
    }

    fn fetch_view(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.panes.tabs_mut().find(|tab| tab.id == id) else {
            return;
        };
        let Some(p) = &mut tab.plugin else { return };
        let msg = ToPlugin::ViewRender {
            view: p.view.clone(),
            args: p.args.clone(),
        };
        let plugin = p.plugin.clone();
        self.ask_plugin(&plugin, msg, window, cx, move |view, result, _, _| {
            if let Some(tab) = view.panes.tabs_mut().find(|tab| tab.id == id)
                && let Some(p) = &mut tab.plugin
            {
                p.content = content(result);
            }
        });
    }

    fn draw_content(
        &self,
        plugin: &str,
        origin: Origin,
        content: Option<&Content>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let t = theme::of(cx);
        match content {
            None | Some(Content::Loading) => div()
                .px(px(8.))
                .py(px(4.))
                .text_size(px(12.5))
                .text_color(t.muted)
                .child("Cargando…")
                .into_any_element(),
            Some(Content::Failed(e)) => div()
                .px(px(8.))
                .py(px(4.))
                .child(ui::problem(e.clone(), t))
                .into_any_element(),
            Some(Content::Ready(node)) => {
                let this = cx.entity().downgrade();
                let plugin = plugin.to_owned();
                let on: view::On = std::rc::Rc::new(move |event, window, cx| {
                    let (plugin, origin) = (plugin.clone(), origin.clone());
                    this.update(cx, |view, cx| {
                        view.plugin_event(plugin, origin, event, window, cx)
                    })
                    .ok();
                });
                view::render(node, t, on, cx)
            }
        }
    }

    /// Las secciones de los plugins, bajo el árbol de notas.
    pub(super) fn plugin_sections(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let Some(registry) = cx.try_global::<Registry>() else {
            return Vec::new();
        };
        let t = theme::of(cx);
        let open = self.plugins.open.clone().unwrap_or_default();
        registry
            .sections()
            .into_iter()
            .enumerate()
            .map(|(i, (plugin, section))| {
                let k = key(&plugin, &section.id);
                let expanded = open.contains(&k);
                let (p, s) = (plugin.clone(), section.id.clone());
                let header = div()
                    .id(("plugin-section", i))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .h(px(30.))
                    .px(px(8.))
                    .mt(px(10.))
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover))
                    .child(ui::icon(
                        if expanded {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        14.,
                        t.faint,
                    ))
                    .child(
                        svg()
                            .path(SharedString::from(section.icon.clone()))
                            .size(px(15.))
                            .flex_none()
                            .text_color(t.muted),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.muted)
                            .child(section.title.clone()),
                    )
                    .children(section.actions.iter().enumerate().map(|(n, action)| {
                        let (plugin, id) = (plugin.clone(), action.id.clone());
                        let target = section.id.clone();
                        plugin_button(
                            SharedString::from(format!("plugin-action-{i}-{n}")),
                            &action.icon,
                            &action.label,
                            t,
                        )
                        .on_click(cx.listener(move |v, _, w, cx| {
                            cx.stop_propagation();
                            let event = PluginEvent {
                                id: id.clone(),
                                value: Value::Null,
                            };
                            let origin = Origin::Section(plugin.clone(), target.clone());
                            v.plugin_event(plugin.clone(), origin, event, w, cx);
                        }))
                    }))
                    .on_click(cx.listener(move |v, _, w, cx| {
                        v.toggle_section(p.clone(), s.clone(), w, cx)
                    }));
                let body = expanded.then(|| {
                    div().pl(px(8.)).py(px(4.)).child(self.draw_content(
                        &plugin,
                        Origin::Section(plugin.clone(), section.id.clone()),
                        self.plugins.sections.get(&k),
                        cx,
                    ))
                });
                div()
                    .flex()
                    .flex_col()
                    .child(header)
                    .children(body)
                    .into_any_element()
            })
            .collect()
    }

    /// El contenido de una pestaña con una vista de plugin.
    pub(super) fn plugin_tab_view(
        &self,
        tab: &panes::Tab,
        cx: &Context<Self>,
    ) -> Option<Stateful<Div>> {
        let p = tab.plugin.as_ref()?;
        Some(
            div()
                .id(("plugin-view", tab.id))
                .relative()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px(px(28.))
                .py(px(20.))
                .child(self.draw_content(&p.plugin, Origin::View(tab.id), Some(&p.content), cx)),
        )
    }

    /// Entradas de los plugins en el menú contextual de una nota.
    pub(super) fn plugin_note_items(&self, path: &Path, cx: &Context<Self>) -> Vec<Stateful<Div>> {
        let Some(registry) = cx.try_global::<Registry>() else {
            return Vec::new();
        };
        let t = theme::of(cx);
        let relative = crate::mcp::inside(&self.vault.path, path);
        registry
            .context(Target::Note)
            .into_iter()
            .enumerate()
            .map(|(n, (plugin, item))| {
                let (id, relative) = (item.id.clone(), relative.clone());
                ui::menu_item(("plugin-note", n), "spark", item.label, t).on_click(cx.listener(
                    move |v, _, w, cx| {
                        v.explorer.context = None;
                        let context = json!({ "path": relative });
                        v.run_plugin_command(plugin.clone(), id.clone(), context, w, cx);
                    },
                ))
            })
            .collect()
    }

    /// Botones de los plugins para la barra de una pestaña de nota o de SQL.
    pub(super) fn plugin_tools(
        &self,
        place: Place,
        tab: usize,
        cx: &Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let Some(registry) = cx.try_global::<Registry>() else {
            return Vec::new();
        };
        let t = theme::of(cx);
        registry
            .toolbar(place)
            .into_iter()
            .enumerate()
            .map(|(n, (plugin, button))| {
                let id = button.id.clone();
                plugin_button(
                    SharedString::from(format!("plugin-tool-{tab}-{n}")),
                    &button.icon,
                    &button.label,
                    t,
                )
                .on_click(cx.listener(move |v, _, w, cx| {
                    let context = v.plugin_context();
                    v.run_plugin_command(plugin.clone(), id.clone(), context, w, cx)
                }))
            })
            .collect()
    }
}

//! Agentes en la barra lateral de la vista avanzada: los que están conectados por MCP y lo
//! último que hicieron en la bóveda, con un clic que lleva al cambio. Se mira cada pocos
//! segundos mientras la vista avanzada está puesta; el historial solo se relee cuando cambia su
//! carpeta, y todo se suelta al volver a la vista simple.
use super::*;
use crate::{
    agents::{self, Agent},
    history::{self, Brief},
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Cada cuánto se mira quién está conectado.
const EVERY: Duration = Duration::from_secs(4);
/// Cambios que se enseñan como mucho.
const MAX_CHANGES: usize = 12;

#[derive(Default)]
pub(super) struct Agents {
    /// La sección está abierta. Plegada, solo se ve su título.
    open: bool,
    connected: Vec<Agent>,
    recent: Option<Vec<Brief>>,
    /// Cuándo cambió el historial la última vez que se leyó.
    stamp: Option<SystemTime>,
    /// De qué bóveda es `recent`.
    vault: PathBuf,
    watch: Option<Task<()>>,
    /// La línea a la que llevar cuando se abra la nota del cambio.
    reveal: Option<(PathBuf, String)>,
}

impl Agents {
    /// Vista simple: deja de mirar y suelta lo que tenía.
    pub(super) fn rest(&mut self) {
        if self.watch.is_some() {
            *self = Self {
                open: self.open,
                ..Self::default()
            };
        }
    }

    /// Otra bóveda: sus cambios son otros.
    pub(super) fn forget_vault(&mut self) {
        self.recent = None;
        self.stamp = None;
        self.reveal = None;
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

impl Workspace {
    /// Empieza a mirar quién está conectado, si aún no lo hacía.
    pub(super) fn watch_agents(&mut self, cx: &mut Context<Self>) {
        if self.agents.watch.is_some() {
            return;
        }
        self.agents.watch = Some(cx.spawn(async move |this, cx| {
            let mut ticks = 0u32;
            loop {
                let Ok((root, known)) = this.update(cx, |view, _| {
                    let state = &view.agents;
                    let same = state.vault == view.vault.path && state.recent.is_some();
                    (
                        view.vault.path.clone(),
                        same.then_some(state.stamp).flatten(),
                    )
                }) else {
                    break;
                };
                let job = cx.background_executor().spawn({
                    let root = root.clone();
                    async move {
                        let Ok(data) = storage::data() else {
                            return (Vec::new(), None, None);
                        };
                        let stamp = history::stamp(&data);
                        let recent = (known.is_none() || known != stamp)
                            .then(|| history::recent(&data, &root, MAX_CHANGES));
                        (agents::connected(&data), stamp, recent)
                    }
                });
                let (connected, stamp, recent) = job.await;
                ticks = ticks.wrapping_add(1);
                let alive = this.update(cx, |view, cx| {
                    let state = &mut view.agents;
                    if view.vault.path != root {
                        return;
                    }
                    let mut changed = state.connected != connected;
                    state.connected = connected;
                    if let Some(recent) = recent {
                        changed |= state.recent.as_ref() != Some(&recent);
                        state.recent = Some(recent);
                        state.stamp = stamp;
                        state.vault = root;
                    }
                    // Las horas («hace 3 min») avanzan solas: se repinta cada minuto.
                    if changed || (state.open && ticks.is_multiple_of(15)) {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
                cx.background_executor().timer(EVERY).await;
            }
        }));
    }

    /// La sección «Agentes». Plegada, solo ocupa su título; un punto dice si alguno trabaja.
    pub(super) fn agents_section(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let dark = theme::dark(cx);
        let state = &self.agents;
        let now = now_ms();
        let busy = state.connected.iter().any(|a| a.busy(now));
        let green = crate::status::Status::Done.color(dark);
        let open = state.open;
        let mut section = div().flex().flex_col().pb(px(8.)).child(
            div()
                .id("agents-head")
                .role(Role::Button)
                .aria_label(format!("Agentes, {} conectados", state.connected.len()))
                .aria_expanded(open)
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(8.))
                .py(px(4.))
                .rounded(t.round(6.))
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .text_size(px(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.muted)
                .child(ui::icon("spark", 13., t.muted))
                .child(div().flex_1().child("Agentes"))
                .when(busy, |d| {
                    d.child(div().size(px(7.)).rounded_full().bg(green))
                })
                .child(
                    div()
                        .text_color(t.faint)
                        .child(state.connected.len().to_string()),
                )
                .child(ui::icon(
                    if open {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    12.,
                    t.faint,
                ))
                .on_click(cx.listener(|view, _, _, cx| {
                    view.agents.open = !view.agents.open;
                    cx.notify();
                })),
        );
        if !open {
            return section;
        }
        let note = |text: &'static str| {
            div()
                .px(px(8.))
                .py(px(4.))
                .text_size(px(12.))
                .text_color(t.faint)
                .child(text)
        };
        if state.connected.is_empty() {
            section = section.child(note("Ningún agente conectado ahora."));
        }
        for (i, agent) in state.connected.iter().enumerate() {
            let working = agent.busy(now);
            let when = if working {
                advanced::ago(now / 1000, agent.last / 1000)
            } else {
                "conectado".into()
            };
            let hint = if agent.tool.is_empty() {
                format!("{}: conectado, sin usar herramientas aún", agent.who)
            } else {
                format!("{}: usó {} {}", agent.who, agent.tool, when)
            };
            section = section.child(
                div()
                    .id(("agent", i))
                    .aria_label(hint.clone())
                    .tooltip(ui::hint(hint, None))
                    .flex_none()
                    .h(px(28.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().size(px(7.)).rounded_full().bg(if working {
                        green
                    } else {
                        t.line_strong
                    }))
                    .child(div().flex_1().min_w_0().truncate().child(agent.who.clone()))
                    .child(div().text_size(px(12.)).text_color(t.faint).child(when)),
            );
        }
        section = section.child(
            div()
                .px(px(8.))
                .pt(px(8.))
                .pb(px(2.))
                .text_size(px(11.))
                .text_color(t.faint)
                .child("Últimos cambios en esta bóveda"),
        );
        match &state.recent {
            None => section.child(note("Leyendo…")),
            Some(recent) if recent.is_empty() => {
                section.child(note("Ningún agente ha cambiado nada aquí todavía."))
            }
            Some(recent) => {
                for (i, change) in recent.iter().enumerate() {
                    let shown = change.to.as_deref().unwrap_or(&change.path);
                    let name = shown
                        .rsplit('/')
                        .next()
                        .unwrap_or(shown)
                        .trim_end_matches(".md")
                        .to_owned();
                    let (id, path, gone) = (
                        change.id.clone(),
                        shown.to_owned(),
                        change.action == history::Action::Delete,
                    );
                    let who = if change.who.is_empty() {
                        "IA"
                    } else {
                        &change.who
                    };
                    let mut meta =
                        format!("{who} · {}", advanced::ago(now / 1000, change.when / 1000));
                    if change.undone {
                        meta.push_str(" · deshecho");
                    }
                    section = section.child(
                        div()
                            .id(("agent-change", i))
                            .role(Role::Button)
                            .aria_label(format!("{} «{name}», {meta}", change.action.label()))
                            .flex_none()
                            .h(px(40.))
                            .px(px(8.))
                            .flex()
                            .flex_col()
                            .justify_center()
                            .rounded(t.round(6.))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.hover))
                            .child(
                                div()
                                    .truncate()
                                    .when(change.undone, |d| d.text_color(t.muted))
                                    .child(format!("{} «{name}»", change.action.label())),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.5))
                                    .text_color(t.faint)
                                    .child(meta),
                            )
                            .on_click(cx.listener(move |view, _, w, cx| {
                                view.open_change(id.clone(), &path, gone, w, cx)
                            })),
                    );
                }
                section
            }
        }
    }

    /// Abre la nota de un cambio y resalta la primera línea que cambió.
    fn open_change(
        &mut self,
        id: String,
        path: &str,
        gone: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut file = self.vault.path.clone();
        file.extend(path.split('/'));
        if gone || !file.is_file() {
            self.announce("Esa nota ya no está en la bóveda.", cx);
            return;
        }
        let job = cx.background_executor().spawn(async move {
            let data = storage::data().ok()?;
            let change = history::get(&data, &id).ok()?;
            history::changed_line(change.before.as_deref(), change.after.as_deref())
        });
        cx.spawn_in(window, async move |this, cx| {
            let line = job.await;
            this.update_in(cx, |view, window, cx| {
                view.agents.reveal = line.map(|line| (file.clone(), line));
                if view.panes.current().path() == Some(&file) {
                    view.reveal_change(&file, window, cx);
                }
                view.navigate(Navigation::Open(file.clone()), window, cx);
                // Ya abierta en otra pestaña: no se vuelve a cargar, así que se lleva ahora.
                if view.panes.current().path() == Some(&file) {
                    view.reveal_change(&file, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// La nota del cambio ya está abierta: lleva a la línea que cambió, si sigue ahí. Mientras
    /// la nota aún no tiene texto (se está cargando), la petición espera.
    pub(super) fn reveal_change(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((wanted, line)) = &self.agents.reveal else {
            return;
        };
        let Some(editor) = self.panes.current().editor.clone() else {
            return;
        };
        if wanted != path || editor.read(cx).content.is_empty() {
            return;
        }
        let line = line.clone();
        self.agents.reveal = None;
        editor.update(cx, |field, cx| {
            if let Some(at) = field.content.find(line.as_str()) {
                field.highlight_fragment(at..at + line.len(), window, cx);
            }
        });
    }
}

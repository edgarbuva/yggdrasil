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
    pub(super) open: bool,
    connected: Vec<Agent>,
    recent: Option<Vec<Brief>>,
    /// Cuándo cambió el historial la última vez que se leyó.
    pub(super) stamp: Option<SystemTime>,
    /// De qué bóveda es `recent`.
    vault: PathBuf,
    watch: Option<Task<()>>,
    /// La línea a la que llevar cuando se abra la nota del cambio.
    reveal: Option<(PathBuf, String)>,
    /// El diálogo con los cambios de la IA en detalle, mientras está abierto.
    pub(super) review: Option<super::agent_review::Review>,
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

pub(super) fn now_ms() -> u64 {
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

    /// La sección «Agentes». Plegada, solo ocupa su título; un punto dice si alguno trabaja. El
    /// botón de la cabecera abre los cambios en detalle en cuanto hay historial, aunque ahora no
    /// haya ningún agente conectado.
    pub(super) fn agents_card(&self, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let dark = theme::dark(cx);
        let state = &self.agents;
        let now = now_ms();
        let busy = state.connected.iter().any(|a| a.busy(now));
        let green = crate::status::Status::Done.color(dark);
        let mut head = sections::Head::count(state.connected.len());
        head.dot = busy.then_some(green);
        let history = state.recent.as_ref().is_some_and(|r| !r.is_empty());
        if history {
            // Con texto, no solo un icono: que se entienda qué abre sin pasar el ratón.
            head = head.action(
                div()
                    .id("agents-review")
                    .role(Role::Button)
                    .aria_label("Ver los cambios de la IA en detalle")
                    .tooltip(ui::hint("Ver los cambios de la IA en detalle", None))
                    .flex_none()
                    .h(px(22.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .rounded(t.round(6.))
                    .border_1()
                    .border_color(t.line_strong)
                    .bg(t.raised)
                    .cursor_pointer()
                    .text_size(px(11.5))
                    .text_color(t.text)
                    .hover(|s| s.bg(t.hover))
                    .child(ui::icon("maximize", 11., t.muted))
                    .child("Ver cambios")
                    .on_click(cx.listener(|view, _, w, cx| view.open_review(None, w, cx))),
            );
        }
        self.section_card(
            sections::Section::Agents,
            head,
            || self.agents_rows(now, cx),
            cx,
        )
    }

    fn agents_rows(&self, now: u64, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = theme::of(cx);
        let dark = theme::dark(cx);
        let state = &self.agents;
        let green = crate::status::Status::Done.color(dark);
        let note = |text: &'static str| self.section_note(text, cx);
        let mut rows: Vec<AnyElement> = Vec::new();
        if state.connected.is_empty() {
            rows.push(note("Ningún agente conectado ahora."));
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
            rows.push(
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
                    .child(if working {
                        motion::pulse(
                            ("agent-dot", i),
                            div().size(px(7.)).rounded_full().bg(green),
                        )
                        .into_any_element()
                    } else {
                        div()
                            .size(px(7.))
                            .rounded_full()
                            .bg(t.line_strong)
                            .into_any_element()
                    })
                    .child(div().flex_1().min_w_0().truncate().child(agent.who.clone()))
                    .child(div().text_size(px(12.)).text_color(t.faint).child(when))
                    .into_any_element(),
            );
        }
        rows.push(
            div()
                .px(px(8.))
                .pt(px(8.))
                .pb(px(2.))
                .text_size(px(11.))
                .text_color(t.faint)
                .child("Últimos cambios en esta rama")
                .into_any_element(),
        );
        match &state.recent {
            None => rows.push(note("Leyendo…")),
            Some(recent) if recent.is_empty() => {
                rows.push(note("Ningún agente ha cambiado nada aquí todavía."))
            }
            Some(recent) => {
                for (i, change) in recent.iter().enumerate() {
                    let name = change_name(change);
                    let (id, path, gone) = (
                        change.id.clone(),
                        change.to.as_deref().unwrap_or(&change.path).to_owned(),
                        change.action == history::Action::Delete,
                    );
                    let meta = change_meta(change, now);
                    rows.push(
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
                            .child(motion::hover(t.hover, 6.))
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
                            }))
                            .into_any_element(),
                    );
                }
            }
        }
        rows
    }

    /// Abre la nota de un cambio y resalta la primera línea que cambió.
    pub(super) fn open_change(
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
            self.announce("Esa hoja ya no está en la rama.", cx);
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

/// El nombre de la hoja de un cambio, sin carpetas ni extensión.
pub(super) fn change_name(change: &Brief) -> String {
    let shown = change.to.as_deref().unwrap_or(&change.path);
    shown
        .rsplit('/')
        .next()
        .unwrap_or(shown)
        .trim_end_matches(".md")
        .to_owned()
}

/// Quién y cuándo: «claude · hace 3 min · deshecho».
pub(super) fn change_meta(change: &Brief, now_ms: u64) -> String {
    let who = if change.who.is_empty() {
        "IA"
    } else {
        &change.who
    };
    let mut meta = format!(
        "{who} · {}",
        advanced::ago(now_ms / 1000, change.when / 1000)
    );
    if change.undone {
        meta.push_str(" · deshecho");
    }
    meta
}

//! Las secciones de la barra lateral avanzada: todas en una tarjeta del mismo tono neutro que
//! las separa unas de otras, con una cabecera que se pulsa para plegarla o desplegarla.
//!
//! Plegar una sección solo deja de pintar su contenido: lo que lee (el historial de los
//! agentes, la papelera) sigue sus propias reglas para soltar la memoria.
use super::*;
use std::time::Duration;

/// Una sección de la barra lateral avanzada, de arriba abajo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Section {
    Branches,
    Status,
    Bookmarks,
    Tags,
    Canvas,
    Agents,
}

impl Section {
    pub(super) const COUNT: usize = 6;

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Branches => "Ramas",
            Self::Status => "Estados",
            Self::Bookmarks => "Marcadores",
            Self::Tags => "Etiquetas",
            Self::Canvas => "Canvas",
            Self::Agents => "Agentes",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Branches => "vault",
            Self::Status => "status-active",
            Self::Bookmarks => "bookmark",
            Self::Tags => "hash",
            Self::Canvas => "canvas",
            Self::Agents => "spark",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Branches => "branches",
            Self::Status => "status",
            Self::Bookmarks => "bookmarks",
            Self::Tags => "tags",
            Self::Canvas => "canvas",
            Self::Agents => "agents",
        }
    }
}

/// Lo que va a la derecha del título: un número, un botón o nada.
pub(super) struct Head {
    pub count: Option<usize>,
    /// Botones propios de la sección (añadir, ver más…). Pulsarlos no la pliega.
    pub actions: Vec<AnyElement>,
    /// Un punto de color junto al título: algo está pasando dentro.
    pub dot: Option<Hsla>,
}

impl Head {
    pub(super) fn count(count: usize) -> Self {
        Self {
            count: Some(count),
            actions: Vec::new(),
            dot: None,
        }
    }

    pub(super) fn bare() -> Self {
        Self {
            count: None,
            actions: Vec::new(),
            dot: None,
        }
    }

    pub(super) fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl Workspace {
    /// La sección está desplegada.
    pub(super) fn section_open(&self, section: Section) -> bool {
        match section {
            Section::Tags => self.tagging.open,
            Section::Agents => self.agents.open,
            other => !self.advanced.folded.contains(&other),
        }
    }

    pub(super) fn fold_section(&mut self, section: Section, cx: &mut Context<Self>) {
        match section {
            Section::Tags => self.tagging.open = !self.tagging.open,
            Section::Agents => self.agents.open = !self.agents.open,
            other => {
                if !self.advanced.folded.remove(&other) {
                    self.advanced.folded.insert(other);
                }
            }
        }
        // Cada apertura estrena la animación de entrada de su contenido, y solo del suyo.
        let unfolds = &mut self.advanced.unfolds[section as usize];
        *unfolds = unfolds.wrapping_add(1);
        cx.notify();
    }

    /// Una sección entera: su tarjeta, su cabecera y, si está desplegada, `body`.
    pub(super) fn section_card(
        &self,
        section: Section,
        head: Head,
        body: impl FnOnce() -> Vec<AnyElement>,
        cx: &Context<Self>,
    ) -> Div {
        let t = theme::of(cx);
        let open = self.section_open(section);
        let card = div()
            .flex_none()
            .flex()
            .flex_col()
            .mt(px(8.))
            .p(px(3.))
            .rounded(t.round(9.))
            .bg(t.text.opacity(0.035))
            .border_1()
            .border_color(t.line)
            .child(self.section_head(section, head, open, cx));
        if !open {
            return card;
        }
        let rows = body();
        let unfolds = self.advanced.unfolds[section as usize] as usize;
        card.child(motion::rise(
            (
                SharedString::from(format!("{}-body", section.key())),
                unfolds,
            ),
            200,
            6.,
            div()
                .flex()
                .flex_col()
                .gap(px(1.))
                .pb(px(2.))
                .children(rows),
        ))
    }

    fn section_head(
        &self,
        section: Section,
        head: Head,
        open: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let t = theme::of(cx);
        let title = section.title();
        let label = match head.count {
            Some(n) => format!("{title}, {n}"),
            None => title.to_owned(),
        };
        // El chevrón gira de su posición anterior a la nueva: el id cambia con el estado, así
        // que la animación vuelve a empezar en cada pulsación.
        let chevron = ui::icon("chevron-down", 12., t.faint).with_animation(
            (
                SharedString::from(format!("{}-chevron", section.key())),
                open as usize,
            ),
            Animation::new(Duration::from_millis(180)).with_easing(motion::ease),
            move |icon, p| {
                let quarter = std::f32::consts::FRAC_PI_2;
                let angle = if open {
                    -quarter * (1. - p)
                } else {
                    -quarter * p
                };
                icon.with_transformation(Transformation::rotate(radians(angle)))
            },
        );
        let toggle = div()
            .id(SharedString::from(format!("{}-head", section.key())))
            .role(Role::Button)
            .aria_label(label)
            .aria_expanded(open)
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap(px(7.))
            .pl(px(5.))
            .cursor_pointer()
            .child(
                div()
                    .flex_none()
                    .size(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(t.round(5.))
                    .bg(t.hover)
                    .child(ui::icon(section.icon(), 12., t.muted)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.muted)
                    .child(title),
            )
            .children(head.dot.map(|dot| {
                motion::pulse(
                    SharedString::from(format!("{}-dot", section.key())),
                    div().flex_none().size(px(7.)).rounded_full().bg(dot),
                )
            }))
            .children(head.count.map(|n| {
                div()
                    .flex_none()
                    .px(px(6.))
                    .h(px(17.))
                    .flex()
                    .items_center()
                    .rounded(t.round(9.))
                    .bg(t.hover)
                    .text_size(px(11.))
                    .text_color(t.faint)
                    .child(n.to_string())
            }))
            .child(chevron)
            .on_click(cx.listener(move |v, _, _, cx| v.fold_section(section, cx)));
        // Con id propio: el resplandor guarda su estado bajo él, y sin id todas las cabeceras
        // compartirían uno y se encenderían a la vez.
        div()
            .id(SharedString::from(format!("{}-row", section.key())))
            .flex_none()
            .h(px(30.))
            .flex()
            .items_center()
            .gap(px(2.))
            .pr(px(3.))
            .rounded(t.round(6.))
            .child(motion::hover(t.hover, 6.))
            .child(toggle)
            .children(head.actions)
    }
}

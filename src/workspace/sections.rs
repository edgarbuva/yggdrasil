//! Las secciones de la barra lateral avanzada: cada una con su color, en una tarjeta clara que
//! la separa de las demás, y con una cabecera que se pulsa para plegarla o desplegarla.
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
    Trash,
}

impl Section {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Branches => "Ramas",
            Self::Status => "Estados",
            Self::Bookmarks => "Marcadores",
            Self::Tags => "Etiquetas",
            Self::Canvas => "Canvas",
            Self::Agents => "Agentes",
            Self::Trash => "Papelera",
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
            Self::Trash => "trash",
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
            Self::Trash => "trash",
        }
    }

    /// El color que la distingue. Más claro en el tema oscuro, para que se lea igual.
    pub(super) fn hue(self, dark: bool) -> Hsla {
        let hex = match (self, dark) {
            (Self::Branches, false) => 0x2f7d43,
            (Self::Branches, true) => 0x5fbf74,
            (Self::Status, false) => 0xa86a00,
            (Self::Status, true) => 0xe5a33d,
            (Self::Bookmarks, false) => 0x2f6fca,
            (Self::Bookmarks, true) => 0x6aa3f0,
            (Self::Tags, false) => 0x7a4fc4,
            (Self::Tags, true) => 0xb08cf0,
            (Self::Canvas, false) => 0xc0561a,
            (Self::Canvas, true) => 0xf0955a,
            (Self::Agents, false) => 0x12808a,
            (Self::Agents, true) => 0x4fc4c9,
            (Self::Trash, false) => 0x8a5462,
            (Self::Trash, true) => 0xd2949f,
        };
        rgb(hex).into()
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

    fn fold_section(&mut self, section: Section, cx: &mut Context<Self>) {
        match section {
            Section::Tags => self.tagging.open = !self.tagging.open,
            Section::Agents => self.agents.open = !self.agents.open,
            other => {
                if !self.advanced.folded.remove(&other) {
                    self.advanced.folded.insert(other);
                }
            }
        }
        // Cada apertura estrena la animación de entrada del contenido.
        self.advanced.unfolds = self.advanced.unfolds.wrapping_add(1);
        cx.notify();
    }

    /// Una sección entera: la tarjeta de su color, su cabecera y, si está desplegada, `body`.
    pub(super) fn section_card(
        &self,
        section: Section,
        head: Head,
        body: impl FnOnce() -> Vec<AnyElement>,
        cx: &Context<Self>,
    ) -> Div {
        let t = theme::of(cx);
        let dark = theme::dark(cx);
        let hue = section.hue(dark);
        let open = self.section_open(section);
        let card = div()
            .flex_none()
            .flex()
            .flex_col()
            .mt(px(8.))
            .p(px(3.))
            .rounded(t.round(9.))
            .bg(hue.opacity(if dark { 0.075 } else { 0.055 }))
            .border_1()
            .border_color(hue.opacity(if dark { 0.2 } else { 0.16 }))
            .child(self.section_head(section, head, open, cx));
        if !open {
            return card;
        }
        let rows = body();
        let unfolds = self.advanced.unfolds;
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

    fn section_head(&self, section: Section, head: Head, open: bool, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let hue = section.hue(theme::dark(cx));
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
                    .bg(hue.opacity(0.16))
                    .child(ui::icon(section.icon(), 12., hue)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hue)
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
                    .bg(hue.opacity(0.12))
                    .text_size(px(11.))
                    .text_color(hue)
                    .child(n.to_string())
            }))
            .child(chevron)
            .on_click(cx.listener(move |v, _, _, cx| v.fold_section(section, cx)));
        div()
            .flex_none()
            .h(px(30.))
            .flex()
            .items_center()
            .gap(px(2.))
            .pr(px(3.))
            .rounded(t.round(6.))
            .child(motion::hover(hue.opacity(0.1), 6.))
            .child(toggle)
            .children(head.actions)
    }
}

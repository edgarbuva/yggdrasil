//! Piezas compartidas: un solo vocabulario de botones, menús, diálogos y avisos.
use crate::theme::{self, Mode, Theme};
use gpui::{prelude::*, *};
use std::time::Duration;

pub const BAR: f32 = 44.;
/// Hueco que ocupan los botones de ventana de macOS cuando la barra es propia.
pub const LIGHTS: f32 = if cfg!(target_os = "macos") { 78. } else { 0. };

pub fn mono() -> &'static str {
    if cfg!(target_os = "macos") {
        "Menlo"
    } else if cfg!(windows) {
        "Consolas"
    } else {
        "DejaVu Sans Mono"
    }
}

/// Escribe un atajo como lo muestra cada plataforma.
pub fn keys(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌘{}", key.replace("Mayús+", "⇧"))
    } else {
        format!("Ctrl+{key}")
    }
}

pub fn titlebar(title: String) -> TitlebarOptions {
    TitlebarOptions {
        title: Some(title.into()),
        appears_transparent: cfg!(target_os = "macos"),
        traffic_light_position: Some(point(px(16.), px(15.))),
    }
}

/// Convierte una zona vacía en asidero de la ventana.
pub fn drag_region<E: InteractiveElement>(area: E) -> E {
    if !cfg!(target_os = "macos") {
        return area;
    }
    area.on_mouse_down(MouseButton::Left, |event, window, _| {
        if event.click_count == 2 {
            window.titlebar_double_click()
        } else {
            window.start_window_move()
        }
    })
}

pub fn icon(name: &'static str, side: f32, color: Hsla) -> Svg {
    svg()
        .path(name)
        .size(px(side))
        .flex_none()
        .text_color(color)
}

struct Hint {
    label: SharedString,
    keys: Option<String>,
}

impl Render for Hint {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        surface(t)
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded_md()
            .text_xs()
            .text_color(t.text)
            .child(self.label.clone())
            .children(
                self.keys
                    .clone()
                    .map(|k| div().text_color(t.muted).child(k)),
            )
    }
}

pub fn hint(
    label: impl Into<SharedString>,
    keys: Option<String>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let label = label.into();
    move |_, cx| {
        let (label, keys) = (label.clone(), keys.clone());
        cx.new(|_| Hint { label, keys }).into()
    }
}

/// Botón de icono. No roba el foco al editor, y su nombre llega a tecnologías de asistencia.
pub fn icon_button(
    id: impl Into<ElementId>,
    name: &'static str,
    label: &'static str,
    shortcut: Option<String>,
    t: &Theme,
) -> Stateful<Div> {
    let (hover, active) = (t.hover, t.active);
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .flex_none()
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(active))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .tooltip(hint(label, shortcut))
        .child(icon(name, 17., t.muted))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Plain,
    Danger,
}

pub fn button(
    id: &'static str,
    label: &'static str,
    kind: Kind,
    enabled: bool,
    t: &Theme,
) -> Stateful<Div> {
    let (fill, ink) = match kind {
        Kind::Primary => (t.accent, t.on_accent),
        Kind::Plain => (t.hover, t.text),
        Kind::Danger => (t.danger_fill, white()),
    };
    let ring = t.text;
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .gap_2()
        .h(px(34.))
        .px(px(14.))
        .rounded_lg()
        .border_1()
        .border_color(transparent_black())
        .bg(fill)
        .text_color(ink)
        .text_size(px(13.5))
        .font_weight(FontWeight::MEDIUM)
        .child(label)
        .when(enabled, |d| {
            d.tab_index(0)
                .cursor_pointer()
                .hover(|s| s.opacity(0.88))
                .active(|s| s.opacity(0.76))
                .focus_visible(move |s| s.border_color(ring))
        })
        .when(!enabled, |d| d.opacity(0.45).cursor_default())
}

fn lift(t: &Theme, far: f32) -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.), px(far / 3.), t.shadow).blur_radius(px(far)),
        BoxShadow::new(px(0.), px(1.), t.shadow.opacity(0.6)).blur_radius(px(2.)),
    ]
}

pub fn surface(t: &Theme) -> Div {
    div()
        .bg(t.raised)
        .border_1()
        .border_color(t.line)
        .shadow(lift(t, 18.))
}

pub fn menu(t: &Theme) -> Div {
    surface(t)
        .occlude()
        .p(px(5.))
        .rounded_lg()
        .text_size(px(13.5))
        .text_color(t.text)
}

pub fn menu_item(
    id: impl Into<ElementId>,
    name: &'static str,
    label: impl Into<SharedString>,
    t: &Theme,
) -> Stateful<Div> {
    let hover = t.hover;
    let label = label.into();
    div()
        .id(id)
        .role(Role::MenuItem)
        .aria_label(label.clone())
        .flex()
        .items_center()
        .gap(px(10.))
        .h(px(32.))
        .px(px(9.))
        .rounded_md()
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(icon(name, 16., t.muted))
        .child(div().flex_1().min_w_0().truncate().child(label))
}

pub fn separator(t: &Theme) -> Div {
    div().my(px(5.)).mx(px(4.)).h(px(1.)).bg(t.line)
}

pub fn kbd(text: impl Into<SharedString>, t: &Theme) -> Div {
    div()
        .flex_none()
        .px(px(6.))
        .py(px(1.))
        .rounded_sm()
        .bg(t.hover)
        .text_xs()
        .text_color(t.muted)
        .child(text.into())
}

pub fn problem(text: impl Into<SharedString>, t: &Theme) -> Div {
    div()
        .flex()
        .items_start()
        .gap_2()
        .text_size(px(13.))
        .text_color(t.danger)
        .child(icon("alert", 16., t.danger).mt(px(2.)))
        .child(div().flex_1().min_w_0().child(text.into()))
}

/// Tarjeta modal. Aparece con un gesto breve y bloquea lo que queda detrás.
pub fn modal(id: &'static str, label: &'static str, card: Div, t: &Theme) -> Div {
    let card = card
        .id(id)
        .role(Role::Dialog)
        .aria_label(label)
        .w(px(440.))
        .max_w_full()
        .p(px(22.))
        .rounded_xl()
        .bg(t.raised)
        .border_1()
        .border_color(t.line)
        .shadow(lift(t, 42.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .text_size(px(13.5))
        .text_color(t.text);
    div()
        .absolute()
        .inset_0()
        .occlude()
        .bg(t.scrim)
        .flex()
        .items_center()
        .justify_center()
        .p_4()
        .child(enter(id, card))
}

pub fn enter<E: IntoElement + Styled + 'static>(
    id: &'static str,
    element: E,
) -> AnimationElement<E> {
    element.with_animation(
        id,
        Animation::new(Duration::from_millis(170)).with_easing(ease_out_quint()),
        |element, progress| {
            element
                .opacity(0.3 + 0.7 * progress)
                .mt(px(8. * (1. - progress)))
        },
    )
}

pub fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(17.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

/// Selector de tema: sistema, claro u oscuro.
pub fn theme_switch(cx: &App) -> Div {
    let t = theme::of(cx);
    let current = theme::mode(cx);
    let mut group = div().flex().flex_none().gap(px(2.));
    for mode in Mode::ALL {
        let on = mode == current;
        group = group.child(
            icon_button(mode.label(), mode.icon(), mode.label(), None, t)
                .aria_selected(on)
                .when(on, |d| d.bg(t.active))
                .on_click(move |_, _, cx| theme::set(mode, cx)),
        );
    }
    group
}

/// Sustituye la carpeta personal por «~» para que la ruta quepa y se lea.
pub fn short_path(path: &std::path::Path) -> String {
    if let Some(home) = dirs::home_dir()
        && let Ok(rest) = path.strip_prefix(&home)
    {
        if rest.as_os_str().is_empty() {
            return "~".into();
        }
        return std::path::Path::new("~").join(rest).display().to_string();
    }
    path.display().to_string()
}

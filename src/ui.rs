//! Piezas compartidas: un solo vocabulario de botones, menús, diálogos y avisos.
use crate::motion::{self, enter};
use crate::theme::{self, Mode, Theme};
use gpui::{prelude::*, *};

pub const BAR: f32 = 44.;
/// Hueco que ocupan los botones de ventana de macOS cuando la barra es propia.
pub const LIGHTS: f32 = if cfg!(target_os = "macos") { 78. } else { 0. };
/// En Windows la aplicación dibuja los suyos, arriba a la derecha.
const CONTROL: f32 = 42.;

pub fn mono() -> &'static str {
    if cfg!(target_os = "macos") {
        "Menlo"
    } else if cfg!(windows) {
        "Consolas"
    } else {
        "DejaVu Sans Mono"
    }
}

/// Medida de un panel flotante: deja margen alrededor y no pasa de `most`, pero nunca es
/// mayor que la ventana, por pequeña que sea.
pub fn fit(window: f32, most: f32) -> f32 {
    let room = (window - 16.).max(160.);
    (window - 48.).clamp(room.min(320.), most.max(room.min(320.)))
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
        appears_transparent: cfg!(any(target_os = "macos", windows)),
        traffic_light_position: Some(point(px(16.), px(15.))),
    }
}

/// Convierte una zona vacía en asidero de la ventana.
pub fn drag_region<E: InteractiveElement>(area: E) -> E {
    if cfg!(windows) {
        // El sistema mueve la ventana, la acopla y la maximiza con doble clic.
        return area.window_control_area(WindowControlArea::Drag);
    }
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

/// Sitio para los botones de ventana, con un margen del que siempre se puede arrastrar
/// aunque las pestañas llenen la barra.
pub fn controls_room() -> Div {
    drag_region(div().flex_none().h_full().w(px(CONTROL * 3. + 20.)))
}

/// Minimizar, maximizar y cerrar en Windows. Solo se dibujan: el sistema reconoce cada
/// zona, así que cerrar pasa por el aviso de siempre y maximizar ofrece los acoples.
/// Van por encima de todo para seguir a mano con un diálogo abierto.
pub fn window_controls(window: &Window, t: &Theme) -> Deferred {
    let button = |name: &'static str, icon: &'static str, label: &'static str, area| {
        let close = matches!(area, WindowControlArea::Close);
        let (fill, press, ink) = if close {
            (t.danger_fill, t.danger_fill.opacity(0.85), white())
        } else {
            (t.hover, t.active, t.text)
        };
        div()
            .id(name)
            .role(Role::Button)
            .aria_label(label)
            .group(name)
            .window_control_area(area)
            .w(px(CONTROL))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |s| s.bg(fill))
            .active(move |s| s.bg(press))
            .child(self::icon(icon, 16., t.muted).group_hover(name, move |s| s.text_color(ink)))
    };
    let (icon, label) = if window.is_maximized() {
        ("restore", "Restaurar")
    } else {
        ("maximize", "Maximizar")
    };
    deferred(
        div()
            .absolute()
            .top_0()
            .right_0()
            .h(px(BAR - 1.))
            .flex()
            // Sin esto, la zona de arrastre de debajo se quedaría con los clics.
            .occlude()
            .child(button(
                "window-min",
                "minimize",
                "Minimizar",
                WindowControlArea::Min,
            ))
            .child(button("window-max", icon, label, WindowControlArea::Max))
            .child(button(
                "window-close",
                "close",
                "Cerrar",
                WindowControlArea::Close,
            )),
    )
    .with_priority(10)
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
            .rounded(t.round(6.))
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
        .rounded(t.round(6.))
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(move |s| s.bg(active))
        .child(motion::hover(hover, 6.))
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
    label: impl Into<SharedString>,
    kind: Kind,
    enabled: bool,
    t: &Theme,
) -> Stateful<Div> {
    let label = label.into();
    let (fill, ink) = match kind {
        Kind::Primary => (t.accent, t.on_accent),
        Kind::Plain => (t.hover, t.text),
        Kind::Danger => (t.danger_fill, white()),
    };
    let ring = t.text;
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .gap_2()
        .h(px(34.))
        .px(px(16.))
        .rounded(t.round(999.))
        .overflow_hidden()
        .border_1()
        .border_color(transparent_black())
        .bg(fill)
        .text_color(ink)
        .text_size(px(13.5))
        .font_weight(FontWeight::MEDIUM)
        .when(enabled, |d| d.child(motion::hover(ink.opacity(0.1), 999.)))
        .child(label)
        .when(enabled, |d| {
            d.tab_index(0)
                .cursor_pointer()
                .active(|s| s.opacity(0.76))
                .focus_visible(move |s| s.border_color(ring))
        })
        .when(!enabled, |d| d.opacity(0.45).cursor_default())
}

pub fn lift(t: &Theme, far: f32) -> Vec<BoxShadow> {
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
        .rounded(t.round(12.))
        .text_size(px(13.5))
        .text_color(t.text)
}

/// Un menú que se recorre con las flechas. `focus` es su punto de entrada: enfocarlo y pedir
/// el siguiente lleva a la primera opción, porque las opciones forman un grupo propio.
pub fn keyboard_menu(id: &'static str, focus: Option<&FocusHandle>, t: &Theme) -> Stateful<Div> {
    let menu = menu(t).id(id);
    match focus {
        Some(focus) => menu.track_focus(focus).tab_group(),
        None => menu,
    }
}

/// Pasa a la opción siguiente o a la anterior de lo que hay bajo `focus`, sin salir: tras la
/// última vuelve a la primera. Desde fuera, entra en la primera.
pub fn walk(focus: &FocusHandle, down: bool, window: &mut Window, cx: &mut App) {
    if focus.contains_focused(window, cx) {
        if down {
            window.focus_next(cx);
        } else {
            window.focus_prev(cx);
        }
        if focus.contains_focused(window, cx) && !focus.is_focused(window) {
            return;
        }
    }
    window.focus(focus, cx);
    window.focus_next(cx);
}

/// Un menú que atiende él mismo a las flechas. Lo demás (Escape, Intro) sigue su camino.
pub fn arrows(menu: Stateful<Div>, focus: &FocusHandle) -> Stateful<Div> {
    let own = focus.clone();
    menu.track_focus(focus)
        .tab_group()
        .on_key_down(move |event, window, cx| {
            let key = &event.keystroke;
            if key.modifiers.modified() || !matches!(key.key.as_str(), "up" | "down") {
                return;
            }
            walk(&own, key.key == "down", window, cx);
            cx.stop_propagation();
            window.prevent_default();
        })
}

/// Título de un grupo dentro de un menú: separa por tema sin gastar una línea de más.
pub fn menu_label(text: impl Into<SharedString>, t: &Theme) -> Div {
    div()
        .px(px(9.))
        .pt(px(6.))
        .pb(px(2.))
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.faint)
        .child(text.into())
}

pub fn menu_item(
    id: impl Into<ElementId>,
    name: &'static str,
    label: impl Into<SharedString>,
    t: &Theme,
) -> Stateful<Div> {
    tinted_menu_item(id, name, t.muted, label, t)
}

/// Una opción de menú con el icono de un color propio, como los estados de una nota.
pub fn tinted_menu_item(
    id: impl Into<ElementId>,
    name: &'static str,
    tint: Hsla,
    label: impl Into<SharedString>,
    t: &Theme,
) -> Stateful<Div> {
    let (hover, active) = (t.hover, t.active);
    let label = label.into();
    div()
        .id(id)
        .role(Role::MenuItem)
        .tab_index(0)
        .focus_visible(move |s| s.bg(active))
        // Pulsar con el ratón no le quita el foco a lo que lo tenía.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .aria_label(label.clone())
        .flex()
        .items_center()
        .gap(px(9.))
        .h(px(30.))
        .px(px(9.))
        .rounded(t.round(8.))
        .cursor_pointer()
        .active(move |s| s.bg(active))
        .child(motion::hover(hover, 8.))
        .child(icon(name, 16., tint))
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
        .rounded(t.round(4.))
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

/// Capa flotante sobre toda la ventana. Se pinta aparte y por encima de las asas y los
/// menús de debajo, así que ni su hover ni su cursor de redimensionar llegan al ratón
/// mientras está abierta. `scrim` es el fondo a pantalla completa, con `.occlude()`.
pub fn layer(scrim: Div) -> Div {
    div()
        .absolute()
        .inset_0()
        .child(deferred(scrim.absolute().inset_0().occlude()).with_priority(1))
}

/// Brillo suave en el borde de arriba: da a un panel el aire de un cristal. `height` es lo
/// que baja antes de apagarse.
pub fn sheen(t: &Theme, height: f32) -> Div {
    // Con el tema claro un velo blanco no se vería: ahí el brillo lleva un toque de savia.
    let top = if t.text.l < 0.5 {
        t.accent.opacity(0.1)
    } else {
        hsla(0., 0., 1., 0.07)
    };
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(height))
        .bg(linear_gradient(
            180.,
            linear_color_stop(top, 0.),
            linear_color_stop(top.opacity(0.), 1.),
        ))
}

/// Tarjeta flotante: esquinas amplias, borde nítido y un brillo arriba.
pub fn float_card(t: &Theme) -> Div {
    div()
        .relative()
        .occlude()
        .overflow_hidden()
        .rounded(t.round(24.))
        .bg(t.raised)
        .border_1()
        .border_color(t.line_strong)
        .shadow(lift(t, 48.))
        .text_color(t.text)
        .child(sheen(t, 96.))
}

/// Tarjeta modal. Aparece con un gesto breve y bloquea lo que queda detrás.
pub fn modal(id: &'static str, label: &'static str, card: Div, t: &Theme) -> Div {
    let card = float_card(t)
        .id(id)
        .role(Role::Dialog)
        .aria_label(label)
        .w(px(440.))
        .max_w_full()
        .child(
            card.p(px(24.))
                .flex()
                .flex_col()
                .gap(px(14.))
                .text_size(px(13.5)),
        );
    layer(
        div()
            .child(motion::glow("scrim", t.scrim, 0., true).entering())
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .child(motion::pop(id, card)),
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
                .child(motion::glow("on", t.active, 6., on))
                .on_click(move |_, _, cx| theme::set(mode, cx)),
        );
    }
    group
}

/// Con una actualización disponible lleva un punto de color.
pub fn settings_button(cx: &App) -> Stateful<Div> {
    let t = theme::of(cx);
    let fresh = matches!(crate::update::state(cx), crate::update::State::Available(_));
    let label = if fresh {
        "Configuración · hay una actualización"
    } else {
        "Configuración"
    };
    icon_button("settings", "settings", label, Some(keys(",")), t)
        .relative()
        .when(fresh, |b| {
            b.child(
                div()
                    .absolute()
                    .top(px(4.))
                    .right(px(4.))
                    .size(px(7.))
                    .rounded(t.round(999.))
                    .bg(t.accent),
            )
        })
        .on_click(|_, _, cx| crate::settings::open(cx))
}

/// Sustituye la carpeta personal por «~» para que la ruta quepa y se lea.
pub fn short_path(path: &std::path::Path) -> String {
    // Windows antepone `\\?\` a las rutas completas; a la persona no le dice nada.
    let plain = path
        .to_str()
        .and_then(|text| text.strip_prefix(r"\\?\"))
        .filter(|text| !text.starts_with("UNC"));
    let path = plain.map_or(path, std::path::Path::new);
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

/// Aviso flotante de actualización. Al pulsarlo se baja la nueva versión; al terminar,
/// la app se cierra, se instala y vuelve a abrirse sola.
pub fn update_notice(cx: &App) -> Option<Div> {
    use crate::update::{self, Shown};
    let t = theme::of(cx);
    let shown = update::notice(cx)?;
    let (title, detail): (SharedString, SharedString) = match &shown {
        Shown::Available(version) => (
            format!("Hay una versión nueva: la {version}").into(),
            "Pulsa para bajarla. La app se reiniciará sola.".into(),
        ),
        Shown::Installing(version) => (
            format!("Bajando la {version}…").into(),
            "La app se cerrará para instalarla y volverá a abrirse.".into(),
        ),
        Shown::Failed(error) => ("No se pudo actualizar".into(), error.clone().into()),
    };
    let ready = matches!(shown, Shown::Available(_));
    let icon_name = if matches!(shown, Shown::Failed(_)) {
        "alert"
    } else {
        "down"
    };
    let card = surface(t)
        .id("update-notice")
        .occlude()
        .flex()
        .items_center()
        .gap(px(12.))
        .w(px(340.))
        .px(px(14.))
        .py(px(11.))
        .rounded(t.round(8.))
        .child(icon(icon_name, 17., t.accent_text))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().font_weight(FontWeight::MEDIUM).child(title))
                .child(div().text_xs().text_color(t.muted).child(detail)),
        )
        .when(ready, |d| {
            d.cursor_pointer()
                .child(motion::hover(t.hover, 8.))
                .on_click(|_, _, cx| update::install(cx))
        })
        .when(!matches!(shown, Shown::Installing(_)), |d| {
            d.child(
                icon_button("update-dismiss", "close", "Cerrar aviso", None, t).on_click(
                    |_, _, cx| {
                        cx.stop_propagation();
                        update::dismiss(cx);
                    },
                ),
            )
        });
    Some(
        div()
            .absolute()
            .bottom(px(24.))
            .right(px(24.))
            .child(enter("update-notice", card)),
    )
}

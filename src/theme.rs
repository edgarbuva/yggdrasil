//! Fresno y savia: neutros de corteza y un único acento ámbar.
use crate::storage;
use gpui::{App, Global, Hsla, WindowAppearance, rgb, rgba};
use std::sync::LazyLock;

pub struct Theme {
    pub dark: bool,
    /// Superficie del documento.
    pub canvas: Hsla,
    /// Barra lateral y tira de pestañas.
    pub side: Hsla,
    /// Menús, diálogos y campos.
    pub raised: Hsla,
    pub hover: Hsla,
    pub active: Hsla,
    pub line: Hsla,
    pub line_strong: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    /// Relleno de la acción principal y del cursor.
    pub accent: Hsla,
    pub on_accent: Hsla,
    /// Acento legible como texto o icono.
    pub accent_text: Hsla,
    pub accent_soft: Hsla,
    pub danger: Hsla,
    pub danger_fill: Hsla,
    pub code: Hsla,
    pub selection: Hsla,
    pub scrim: Hsla,
    pub shadow: Hsla,
}

static DARK: LazyLock<Theme> = LazyLock::new(|| Theme {
    dark: true,
    canvas: rgb(0x161817).into(),
    side: rgb(0x1c1f1d).into(),
    raised: rgb(0x262a28).into(),
    hover: rgba(0xffffff0f).into(),
    active: rgba(0xffffff1a).into(),
    line: rgba(0xffffff14).into(),
    line_strong: rgba(0xffffff33).into(),
    text: rgb(0xe8ebe9).into(),
    muted: rgb(0xabb2ad).into(),
    faint: rgb(0x8b938e).into(),
    accent: rgb(0xe5a33d).into(),
    on_accent: rgb(0x231703).into(),
    accent_text: rgb(0xebb258).into(),
    accent_soft: rgba(0xe5a33d29).into(),
    danger: rgb(0xf29a8c).into(),
    danger_fill: rgb(0xb3402f).into(),
    code: rgb(0x212523).into(),
    selection: rgba(0xe5a33d55).into(),
    scrim: rgba(0x00000080).into(),
    shadow: rgba(0x00000073).into(),
});

static LIGHT: LazyLock<Theme> = LazyLock::new(|| Theme {
    dark: false,
    canvas: rgb(0xffffff).into(),
    side: rgb(0xf2f4f2).into(),
    raised: rgb(0xffffff).into(),
    hover: rgba(0x1d211f0f).into(),
    active: rgba(0x1d211f1a).into(),
    line: rgba(0x1d211f1a).into(),
    line_strong: rgba(0x1d211f3d).into(),
    text: rgb(0x1d211f).into(),
    muted: rgb(0x535b56).into(),
    faint: rgb(0x646c67).into(),
    accent: rgb(0xe5a33d).into(),
    on_accent: rgb(0x231703).into(),
    accent_text: rgb(0x875000).into(),
    accent_soft: rgba(0xe5a33d38).into(),
    danger: rgb(0xa83222).into(),
    danger_fill: rgb(0xb3402f).into(),
    code: rgb(0xf2f4f2).into(),
    selection: rgba(0xe5a33d66).into(),
    scrim: rgba(0x1d211f4d).into(),
    shadow: rgba(0x1d211f2e).into(),
});

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    System,
    Light,
    Dark,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::System, Mode::Light, Mode::Dark];

    fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Tema del sistema",
            Self::Light => "Tema claro",
            Self::Dark => "Tema oscuro",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Self::System => "monitor",
            Self::Light => "sun",
            Self::Dark => "moon",
        }
    }
    fn parse(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|mode| mode.key() == key)
            .unwrap_or(Self::System)
    }
}

struct Current {
    mode: Mode,
    dark: bool,
}
impl Global for Current {}

pub fn of(cx: &App) -> &'static Theme {
    if cx.global::<Current>().dark {
        &DARK
    } else {
        &LIGHT
    }
}

pub fn mode(cx: &App) -> Mode {
    cx.global::<Current>().mode
}

pub fn init(cx: &mut App) {
    let saved = storage::setting("theme");
    let mode = Mode::parse(saved.as_ref().and_then(|v| v.as_str()).unwrap_or_default());
    cx.set_global(Current { mode, dark: true });
    apply(mode, cx);
}

/// Cambia el tema y lo recuerda para la próxima sesión.
pub fn set(mode: Mode, cx: &mut App) {
    apply(mode, cx);
    storage::remember(cx, "theme", mode.key().into());
}

pub fn toggle(cx: &mut App) {
    let next = if of(cx).dark { Mode::Light } else { Mode::Dark };
    set(next, cx);
}

fn apply(mode: Mode, cx: &mut App) {
    cx.set_window_appearance(match mode {
        Mode::System => None,
        Mode::Light => Some(WindowAppearance::Light),
        Mode::Dark => Some(WindowAppearance::Dark),
    });
    cx.global_mut::<Current>().mode = mode;
    sync(cx);
}

/// Vuelve a leer la apariencia del sistema cuando la ventana avisa de un cambio.
pub fn sync(cx: &mut App) {
    let dark = match mode(cx) {
        Mode::Light => false,
        Mode::Dark => true,
        Mode::System => matches!(
            cx.window_appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    };
    cx.global_mut::<Current>().dark = dark;
    cx.refresh_windows();
}

#[cfg(test)]
pub fn sample() -> &'static Theme {
    &DARK
}

#[cfg(test)]
mod tests {
    use super::{DARK, LIGHT, Theme};
    use gpui::{Hsla, Rgba};

    fn luminance(color: Rgba) -> f32 {
        let f = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(color.r) + 0.7152 * f(color.g) + 0.0722 * f(color.b)
    }

    fn contrast(front: Hsla, back: Hsla) -> f32 {
        let (a, b) = (luminance(front.into()), luminance(back.into()));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_meets_wcag_aa_on_every_surface() {
        let check = |t: &Theme| {
            for surface in [t.canvas, t.side, t.raised, t.code] {
                let hovered = surface.blend(t.active);
                for back in [surface, hovered] {
                    for (name, ink) in [
                        ("text", t.text),
                        ("muted", t.muted),
                        ("accent_text", t.accent_text),
                        ("danger", t.danger),
                    ] {
                        let ratio = contrast(ink, back);
                        assert!(ratio >= 4.5, "{name} dark={} {ratio}", t.dark);
                    }
                }
                let ratio = contrast(t.faint, surface);
                assert!(ratio >= 4.5, "faint dark={} {ratio}", t.dark);
            }
            assert!(contrast(t.on_accent, t.accent) >= 4.5);
            assert!(contrast(gpui::white(), t.danger_fill) >= 4.5);
        };
        check(&DARK);
        check(&LIGHT);
    }
}

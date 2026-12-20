//! Fresno y savia: neutros de corteza y un único acento ámbar.
use crate::storage;
use gpui::{
    App, Global, Hsla, Length, Pixels, Rgba, SharedString, Task, WindowAppearance,
    WindowBackgroundAppearance, px, relative, rgb, rgba, transparent_black,
};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone)]
pub struct Theme {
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
    /// Cuánto se redondean las esquinas: 1, lo normal; 0, rectas.
    pub radius: f32,
    /// La letra de la app; sin ella, la del sistema.
    pub font: Option<SharedString>,
}

impl Theme {
    /// Un radio de esquina según el tema.
    pub fn round(&self, radius: f32) -> Pixels {
        px(radius * self.radius)
    }
}

pub(crate) static DARK: LazyLock<Theme> = LazyLock::new(|| Theme {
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
    radius: 1.,
    font: None,
});

pub(crate) static LIGHT: LazyLock<Theme> = LazyLock::new(|| Theme {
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
    radius: 1.,
    font: None,
});

/// Tonos intermedios entre los dos temas. Son fijos para que `of` siga dando `'static`.
const SHADES: usize = 16;
const FADE: Duration = Duration::from_millis(240);

/// Los tonos de un tema, del claro al oscuro.
struct Ramps {
    solid: Vec<Theme>,
    /// Con el documento y la barra lateral translúcidos, para que se vea el escritorio. Menús,
    /// diálogos y bloques de código siguen opacos: ahí se lee.
    glass: Vec<Theme>,
}

impl Ramps {
    fn new(light: &Theme, dark: &Theme) -> Self {
        let shade = |i: usize| between(light, dark, i as f32 / SHADES as f32);
        Self {
            solid: (0..=SHADES).map(shade).collect(),
            glass: (0..=SHADES)
                .map(|i| {
                    let mut theme = shade(i);
                    // El oscuro aguanta menos transparencia antes de que el texto pierda
                    // contraste.
                    let p = i as f32 / SHADES as f32;
                    theme.canvas = theme.canvas.opacity(0.74 + 0.08 * p);
                    // La barra lateral se pinta encima del documento: solo lo tiñe.
                    theme.side = theme.side.opacity(0.4);
                    theme
                })
                .collect(),
        }
    }
}

static FACTORY: LazyLock<Ramps> = LazyLock::new(|| Ramps::new(&LIGHT, &DARK));

fn mix(a: Hsla, b: Hsla, p: f32) -> Hsla {
    // Los extremos se devuelven tal cual, sin redondeos de conversión.
    if p <= 0. {
        return a;
    }
    if p >= 1. {
        return b;
    }
    let (a, b) = (Rgba::from(a), Rgba::from(b));
    let f = |a: f32, b: f32| a + (b - a) * p;
    Rgba {
        r: f(a.r, b.r),
        g: f(a.g, b.g),
        b: f(a.b, b.b),
        a: f(a.a, b.a),
    }
    .into()
}

fn between(a: &Theme, b: &Theme, p: f32) -> Theme {
    let f = |pick: fn(&Theme) -> Hsla| mix(pick(a), pick(b), p);
    // El texto cruza deprisa en el centro: si fuera al paso del fondo, ambos coincidirían
    // en el mismo gris y las letras desaparecerían.
    let quick = ((p - 0.4) / 0.2).clamp(0., 1.);
    let ink = |pick: fn(&Theme) -> Hsla| mix(pick(a), pick(b), quick);
    Theme {
        canvas: f(|t| t.canvas),
        side: f(|t| t.side),
        raised: f(|t| t.raised),
        hover: f(|t| t.hover),
        active: f(|t| t.active),
        line: f(|t| t.line),
        line_strong: f(|t| t.line_strong),
        text: ink(|t| t.text),
        muted: ink(|t| t.muted),
        faint: ink(|t| t.faint),
        accent: f(|t| t.accent),
        on_accent: ink(|t| t.on_accent),
        accent_text: ink(|t| t.accent_text),
        accent_soft: f(|t| t.accent_soft),
        danger: ink(|t| t.danger),
        danger_fill: f(|t| t.danger_fill),
        code: f(|t| t.code),
        selection: f(|t| t.selection),
        scrim: f(|t| t.scrim),
        shadow: f(|t| t.shadow),
        radius: a.radius + (b.radius - a.radius) * p,
        font: if p < 0.5 { &a.font } else { &b.font }.clone(),
    }
}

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
    /// Tono que se está mostrando; solo difiere de `dark` durante el fundido.
    shade: usize,
    fade: Option<Task<()>>,
    ramps: &'static Ramps,
    /// Tema propio elegido y el texto del que salió, para notar si el archivo cambia.
    custom: Option<(String, String)>,
}
impl Global for Current {}

pub fn of(cx: &App) -> &'static Theme {
    let current = cx.global::<Current>();
    if glass(cx) {
        &current.ramps.glass[current.shade]
    } else {
        &current.ramps.solid[current.shade]
    }
}

/// Si el tema que se ve es el oscuro.
pub fn dark(cx: &App) -> bool {
    cx.global::<Current>().dark
}

pub fn mode(cx: &App) -> Mode {
    cx.global::<Current>().mode
}

pub fn init(cx: &mut App) {
    let saved = storage::setting("theme");
    let mode = Mode::parse(saved.as_ref().and_then(|v| v.as_str()).unwrap_or_default());
    cx.set_global(Current {
        mode,
        dark: true,
        shade: SHADES,
        fade: None,
        ramps: &FACTORY,
        custom: None,
    });
    apply(mode, cx);
    // Al arrancar no hay nada que fundir.
    let current = cx.global_mut::<Current>();
    current.fade = None;
    current.shade = if current.dark { SHADES } else { 0 };
    let wide = storage::setting(WIDE)
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    cx.set_global(Wide(wide));
    let advanced = storage::setting(LAYOUT).and_then(|v| v.as_str().map(|v| v == ADVANCED));
    cx.set_global(Advanced(advanced.unwrap_or(false)));
    let glass = storage::setting(GLASS_KEY)
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    cx.set_global(Glass(glass));
    // Un tema que ya no está o no se entiende deja el de fábrica, sin molestar al arrancar.
    refresh_custom(cx).ok();
}

/// Tema propio elegido, por su `id`. Sin él, el de fábrica.
const CUSTOM: &str = "theme_file";

pub fn custom(cx: &App) -> Option<&str> {
    cx.global::<Current>()
        .custom
        .as_ref()
        .map(|(id, _)| id.as_str())
}

/// Los tonos de cada tema propio usado en esta sesión. `of` da referencias `'static`, así que
/// no se pueden soltar: son unos 11 KB por tema distinto, y volver a uno no gasta otros.
fn ramps(text: &str) -> Result<&'static Ramps, String> {
    static MADE: LazyLock<Mutex<HashMap<String, &'static Ramps>>> = LazyLock::new(Mutex::default);
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(ramps) = made.get(text) {
        return Ok(ramps);
    }
    let pair = crate::themes::parse(text)?;
    let ramps: &'static Ramps = Box::leak(Box::new(Ramps::new(&pair.light, &pair.dark)));
    made.insert(text.to_owned(), ramps);
    Ok(ramps)
}

fn wear(entry: &crate::themes::Entry, cx: &mut App) -> Result<(), String> {
    let text = crate::themes::text(&entry.path)?;
    if cx.global::<Current>().custom.as_ref() == Some(&(entry.id.clone(), text.clone())) {
        return Ok(());
    }
    let ramps = ramps(&text)?;
    let current = cx.global_mut::<Current>();
    current.ramps = ramps;
    current.custom = Some((entry.id.clone(), text));
    cx.refresh_windows();
    Ok(())
}

/// Elige un tema propio, o el de fábrica con `None`, y lo recuerda.
pub fn set_custom(entry: Option<&crate::themes::Entry>, cx: &mut App) -> Result<(), String> {
    match entry {
        Some(entry) => wear(entry, cx)?,
        None => {
            let current = cx.global_mut::<Current>();
            current.ramps = &FACTORY;
            current.custom = None;
            cx.refresh_windows();
        }
    }
    storage::remember(cx, CUSTOM, entry.map(|e| e.id.clone()).into());
    Ok(())
}

/// Vuelve a leer el tema elegido, por si su archivo cambió o su plugin acaba de cargarse.
pub fn refresh_custom(cx: &mut App) -> Result<(), String> {
    let Some(id) = storage::setting(CUSTOM).and_then(|v| v.as_str().map(str::to_owned)) else {
        return Ok(());
    };
    let data = storage::data().map_err(|e| e.to_string())?;
    let all = crate::themes::list(&data, &crate::themes::plugins(cx));
    match all.iter().find(|entry| entry.id == id) {
        Some(entry) => wear(entry, cx),
        None => Err(format!("El tema «{id}» ya no está.")),
    }
}

/// Si las ventanas dejan ver el escritorio a través del fondo.
struct Glass(bool);
impl Global for Glass {}

const GLASS_KEY: &str = "glass";

pub fn glass(cx: &App) -> bool {
    cx.try_global::<Glass>().is_some_and(|g| g.0)
}

/// Fondo con el que se abre cada ventana.
pub fn background(cx: &App) -> WindowBackgroundAppearance {
    if glass(cx) {
        WindowBackgroundAppearance::Blurred
    } else {
        WindowBackgroundAppearance::Opaque
    }
}

/// Relleno de un panel que ya está sobre el fondo de la ventana. En modo translúcido no
/// pinta nada, para no apilar capas que tapen el escritorio.
pub fn pane(cx: &App) -> Hsla {
    if glass(cx) {
        transparent_black()
    } else {
        of(cx).canvas
    }
}

/// Activa o quita la transparencia en todas las ventanas abiertas y lo recuerda.
pub fn set_glass(on: bool, cx: &mut App) {
    cx.set_global(Glass(on));
    storage::remember(cx, GLASS_KEY, on.into());
    let appearance = background(cx);
    for handle in cx.windows() {
        handle
            .update(cx, |_, window, _| {
                window.set_background_appearance(appearance)
            })
            .ok();
    }
    cx.refresh_windows();
}

/// Si la nota ocupa todo el ancho de la ventana en vez de una columna de lectura.
struct Wide(bool);
impl Global for Wide {}

const WIDE: &str = "wide";
/// Ancho de la columna de lectura cuando el contenido no ocupa toda la ventana.
const COLUMN: f32 = 760.;

pub fn wide(cx: &App) -> bool {
    cx.global::<Wide>().0
}

/// Cambia el ancho del contenido y lo recuerda para la próxima sesión.
pub fn set_wide(on: bool, cx: &mut App) {
    cx.set_global(Wide(on));
    storage::remember(cx, WIDE, on.into());
    cx.refresh_windows();
}

/// La vista avanzada: todas las bóvedas, una lista de notas y más control. Sin ella, la simple.
struct Advanced(bool);
impl Global for Advanced {}

const LAYOUT: &str = "layout";
const ADVANCED: &str = "advanced";

pub fn advanced(cx: &App) -> bool {
    cx.global::<Advanced>().0
}

/// Cambia de vista al momento y lo recuerda para la próxima sesión.
pub fn set_advanced(on: bool, cx: &mut App) {
    cx.set_global(Advanced(on));
    let key = if on { ADVANCED } else { "simple" };
    storage::remember(cx, LAYOUT, key.into());
    cx.refresh_windows();
}

/// Ancho máximo de la nota, su cabecera y lo que va debajo.
pub fn column(cx: &App) -> Length {
    if wide(cx) {
        Length::Definite(relative(1.))
    } else {
        Length::Definite(px(COLUMN).into())
    }
}

/// Cambia el tema y lo recuerda para la próxima sesión.
pub fn set(mode: Mode, cx: &mut App) {
    apply(mode, cx);
    storage::remember(cx, "theme", mode.key().into());
}

pub fn toggle(cx: &mut App) {
    let next = if cx.global::<Current>().dark {
        Mode::Light
    } else {
        Mode::Dark
    };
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
    let current = cx.global_mut::<Current>();
    let goal = if dark { SHADES } else { 0 };
    if current.dark == dark && (current.shade == goal || current.fade.is_some()) {
        cx.refresh_windows();
        return;
    }
    current.dark = dark;
    let from = current.shade as f32;
    let start = Instant::now();
    // Al sustituir la tarea, un cambio a mitad de camino sigue desde el tono actual.
    let task = cx.spawn(async move |cx| {
        loop {
            let p = start.elapsed().as_secs_f32() / FADE.as_secs_f32();
            let smooth = p.min(1.) * p.min(1.) * (3. - 2. * p.min(1.));
            let shade = (from + (goal as f32 - from) * smooth).round() as usize;
            cx.update(|cx| {
                if cx.global::<Current>().shade != shade {
                    cx.global_mut::<Current>().shade = shade;
                    cx.refresh_windows();
                }
            });
            if p >= 1. {
                break;
            }
            cx.background_executor()
                .timer(Duration::from_millis(12))
                .await;
        }
        cx.update(|cx| cx.global_mut::<Current>().fade = None);
    });
    cx.global_mut::<Current>().fade = Some(task);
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
    fn the_fade_starts_and_ends_on_the_exact_themes() {
        let ramp = &super::FACTORY.solid;
        assert_eq!(ramp.len(), super::SHADES + 1);
        for (shade, theme) in [(&ramp[0], &*LIGHT), (&ramp[super::SHADES], &*DARK)] {
            assert_eq!(shade.canvas, theme.canvas);
            assert_eq!(shade.text, theme.text);
            assert_eq!(shade.accent_soft, theme.accent_soft);
        }
    }

    #[test]
    fn text_meets_wcag_aa_on_every_surface() {
        let check = |kind: &str, t: &Theme| {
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
                        assert!(ratio >= 4.5, "{name} {kind} {ratio}");
                    }
                }
                let ratio = contrast(t.faint, surface);
                assert!(ratio >= 4.5, "faint {kind} {ratio}");
            }
            assert!(contrast(t.on_accent, t.accent) >= 4.5);
            assert!(contrast(gpui::white(), t.danger_fill) >= 4.5);
        };
        check("dark", &DARK);
        check("light", &LIGHT);
    }
}

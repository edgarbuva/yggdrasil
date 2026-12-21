//! Movimiento: breve, con una función concreta y siempre interrumpible.
//! Con «Reducir movimiento» los desplazamientos desaparecen y quedan los fundidos.
use gpui::{prelude::*, *};
use std::time::{Duration, Instant};

/// Desaceleración natural: sale rápido y llega suave.
pub fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(4)
}

/// Resorte: sobrepasa un poco el destino y vuelve. Para lo que aparece con presencia,
/// como un panel; lo corriente usa `ease`.
pub fn spring(t: f32) -> f32 {
    let u = t.clamp(0., 1.) - 1.;
    1. + 2.1 * u * u * u + 1.1 * u * u
}

/// Lee la preferencia del sistema; GPUI no lo hace por su cuenta.
pub fn sync(cx: &mut App) {
    let reduce = reduced();
    cx.set_reduce_motion(reduce);
}

#[cfg(target_os = "macos")]
fn reduced() -> bool {
    use objc2::{class, msg_send, runtime::AnyObject};
    // SAFETY: ambos selectores son públicos en AppKit y se llaman desde el hilo principal.
    unsafe {
        let shared: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        !shared.is_null() && msg_send![shared, accessibilityDisplayShouldReduceMotion]
    }
}

#[cfg(not(target_os = "macos"))]
fn reduced() -> bool {
    false
}

/// Recorrido entre dos valores. Al cambiar de destino sigue desde donde está.
#[derive(Clone, Copy)]
pub struct Slide {
    from: f32,
    to: f32,
    start: Instant,
    time: Duration,
}

impl Slide {
    pub fn at(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            start: Instant::now(),
            time: Duration::ZERO,
        }
    }

    pub fn go(&mut self, to: f32, millis: u64) {
        let now = Instant::now();
        *self = Self {
            from: self.value(now),
            to,
            start: now,
            time: Duration::from_millis(millis),
        };
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= self.time
    }

    pub fn value(&self, now: Instant) -> f32 {
        if self.done(now) {
            return self.to;
        }
        let passed = now.saturating_duration_since(self.start).as_secs_f32();
        self.from + (self.to - self.from) * ease(passed / self.time.as_secs_f32())
    }
}

enum Cue {
    /// Aparece mientras el puntero está encima de su contenedor.
    Hover,
    State(bool),
}

/// Fondo que se enciende y se apaga con un fundido. Va como primer hijo del elemento
/// al que acompaña: lo cubre entero sin ocupar sitio ni interceptar el ratón.
pub struct Glow {
    id: ElementId,
    color: Hsla,
    radius: Pixels,
    cue: Cue,
    from_zero: bool,
}

pub fn hover(color: Hsla, radius: f32) -> Glow {
    Glow {
        id: "hover".into(),
        color,
        radius: px(radius),
        cue: Cue::Hover,
        from_zero: true,
    }
}

pub fn glow(id: &'static str, color: Hsla, radius: f32, on: bool) -> Glow {
    Glow {
        id: id.into(),
        color,
        radius: px(radius),
        cue: Cue::State(on),
        from_zero: false,
    }
}

impl Glow {
    /// Al montarse parte de cero en vez de mostrarse ya encendido.
    pub fn entering(mut self) -> Self {
        self.from_zero = true;
        self
    }
}

struct Level {
    value: f32,
    moved: Option<Instant>,
}

/// Avanza hacia el destino: encender tarda 110 ms y apagar 190 ms.
fn advance(level: &mut Level, on: bool, now: Instant) {
    let to = if on { 1. } else { 0. };
    if level.value == to {
        level.moved = None;
        return;
    }
    // Tras un rato en reposo el primer paso no debe saltar al final.
    let passed = level.moved.map_or(Duration::from_millis(8), |at| {
        now.saturating_duration_since(at)
    });
    let step = passed.as_secs_f32() / if on { 0.11 } else { 0.19 };
    level.value = if on {
        (level.value + step).min(1.)
    } else {
        (level.value - step).max(0.)
    };
    level.moved = Some(now);
}

impl Element for Glow {
    type RequestLayoutState = ();
    type PrepaintState = Option<Hitbox>;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style {
            position: Position::Absolute,
            ..Default::default()
        };
        style.inset = Edges::all(px(0.).into());
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Option<Hitbox> {
        matches!(self.cue, Cue::Hover).then(|| window.insert_hitbox(bounds, HitboxBehavior::Normal))
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Option<Hitbox>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let on = match (&self.cue, hitbox.as_ref()) {
            (Cue::State(on), _) => *on,
            (Cue::Hover, Some(hitbox)) => !cx.has_active_drag() && hitbox.is_hovered(window),
            (Cue::Hover, None) => false,
        };
        let start = if on && !self.from_zero { 1. } else { 0. };
        let value = window.with_element_state(id.unwrap(), |state: Option<Level>, window| {
            let mut level = state.unwrap_or(Level {
                value: start,
                moved: None,
            });
            advance(&mut level, on, Instant::now());
            if level.moved.is_some() {
                window.request_animation_frame();
            }
            (level.value, level)
        });
        if value > 0. {
            let smooth = value * value * (3. - 2. * value);
            // Nunca más redondo que la mitad del lado corto: así sigue la forma de una píldora
            // (radio 999) en vez de asomar esquinas cuadradas por fuera.
            let radius = (self.radius * crate::theme::of(cx).radius)
                .min(bounds.size.width.min(bounds.size.height) / 2.);
            window.paint_quad(
                fill(bounds, self.color.opacity(smooth)).corner_radii(Corners::all(radius)),
            );
        }
        if let Some(hitbox) = hitbox.clone() {
            let view = window.current_view();
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && !cx.has_active_drag()
                    && hitbox.is_hovered(window) != on
                {
                    cx.notify(view);
                }
            });
        }
    }
}

/// Un elemento que entra: aparece y recorre los últimos píxeles hasta su sitio.
/// Usa un desplazamiento relativo, así que no empuja a sus vecinos.
pub fn enter<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    element: E,
) -> AnimationElement<E> {
    rise(id, 170, 8., element)
}

pub fn rise<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    millis: u64,
    distance: f32,
    element: E,
) -> AnimationElement<E> {
    element.with_animation(
        id,
        Animation::new(Duration::from_millis(millis)).with_easing(ease),
        move |element, p| element.relative().opacity(p).top(px(distance * (1. - p))),
    )
}

/// Un panel que se abre: sube con un resorte suave mientras se aclara.
pub fn pop<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    element: E,
) -> AnimationElement<E> {
    element.with_animation(
        id,
        Animation::new(Duration::from_millis(280)).with_easing(spring),
        |element, p| {
            element
                .relative()
                .opacity((p * 1.6).min(1.))
                .top(px(18. * (1. - p)))
        },
    )
}

/// Lo contrario de `pop`: se aparta y se apaga deprisa.
pub fn fall<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    element: E,
) -> AnimationElement<E> {
    element.with_animation(
        id,
        Animation::new(Duration::from_millis(160)).with_easing(ease),
        |element, p| element.relative().opacity(1. - p).top(px(10. * p)),
    )
}

/// Latido de lo que sigue cargando. Empieza opaco: una espera corta no parpadea.
pub fn pulse<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    element: E,
) -> AnimationElement<E> {
    element.with_animation(
        id,
        Animation::new(Duration::from_millis(1300)).repeat(),
        |element, p| element.opacity(0.7 + 0.3 * (p * std::f32::consts::TAU).cos()),
    )
}

#[cfg(test)]
mod tests {
    use super::{Duration, Instant, Level, Slide, advance};

    #[test]
    fn a_slide_turns_back_from_where_it_is() {
        let mut slide = Slide::at(0.);
        assert!(slide.done(Instant::now()));
        slide.go(1., 10_000);
        slide.start = Instant::now() - Duration::from_millis(1500);
        let middle = slide.value(Instant::now());
        assert!(middle > 0.2 && middle < 0.9, "{middle}");
        slide.go(0., 10_000);
        assert!((slide.value(slide.start) - middle).abs() < 0.02);
        assert_eq!(slide.value(slide.start + Duration::from_secs(10)), 0.);
    }

    #[test]
    fn a_glow_fades_after_resting_and_then_stops() {
        let mut level = Level {
            value: 0.,
            moved: None,
        };
        let mut now = Instant::now();
        advance(&mut level, true, now);
        assert!(level.value > 0. && level.value < 0.2);
        for _ in 0..20 {
            now += Duration::from_millis(16);
            advance(&mut level, true, now);
        }
        assert_eq!(level.value, 1.);
        assert!(level.moved.is_none());
    }
}

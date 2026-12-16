//! Efectos de texto: el editor coloca las letras como siempre y aquí se vuelven a pintar,
//! movidas, encima del hueco que dejan. Así el cursor y la selección no se enteran.
use super::visual::Effect;
use gpui::{Hsla, Pixels, Point, point, px};
use std::ops::Range;
use std::time::Duration;

/// Cuánto dura una pasada del efecto.
pub(super) const PLAY: Duration = Duration::from_millis(900);
/// Pausa antes de que el puntero pueda volver a lanzarlo.
pub(super) const REST: Duration = Duration::from_millis(300);

/// Tramo con efecto dentro del texto de un trozo, ya partido por líneas.
#[derive(Clone, Debug)]
pub(super) struct Run {
    /// Bytes del texto que se muestra.
    pub range: Range<usize>,
    pub effect: Effect,
    /// El color que tendría sin efecto; `None` es el del texto.
    pub color: Option<Hsla>,
    /// Dónde empieza la línea de `range` en el texto del trozo.
    pub line: usize,
    /// Lo que dice: identifica el tramo aunque se escriba más arriba.
    pub key: String,
}

/// Desplazamiento de la letra `n` cuando han pasado `t` segundos.
pub(super) fn offset(effect: Effect, t: f32, _n: usize) -> Point<Pixels> {
    let play = PLAY.as_secs_f32();
    if !(0. ..play).contains(&t) {
        return point(px(0.), px(0.));
    }
    match effect {
        Effect::Shake => {
            // Sacudida lateral de todo el tramo que se apaga.
            let fade = (1. - t / play).powi(2);
            let x = 4. * (t * 7. * std::f32::consts::TAU).sin() * fade;
            point(px(x), px(0.))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shake_moves_sideways_and_settles() {
        let moved = (1..9)
            .map(|i| offset(Effect::Shake, i as f32 * 0.03, 0))
            .collect::<Vec<_>>();
        assert!(moved.iter().any(|p| f32::from(p.x).abs() > 2.));
        assert!(moved.iter().all(|p| p.y == px(0.)));
        assert_eq!(
            offset(Effect::Shake, PLAY.as_secs_f32(), 0),
            point(px(0.), px(0.))
        );
        assert_eq!(offset(Effect::Shake, -0.1, 0), point(px(0.), px(0.)));
        let late = f32::from(offset(Effect::Shake, PLAY.as_secs_f32() - 0.05, 0).x).abs();
        assert!(late < 0.1);
    }
}

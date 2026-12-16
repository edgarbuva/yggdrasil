//! Efectos de texto: el editor coloca las letras como siempre y aquí se vuelven a pintar,
//! movidas, encima del hueco que dejan. Así el cursor y la selección no se enteran.
use super::visual::Effect;
use gpui::{Hsla, Pixels, Point, point, px};
use std::f32::consts::{PI, TAU};
use std::ops::Range;
use std::time::Duration;

/// Cuánto dura una pasada del efecto.
pub(super) const PLAY: Duration = Duration::from_millis(1100);
/// Pausa antes de que el puntero pueda volver a lanzarlo.
pub(super) const REST: Duration = Duration::from_millis(300);
/// Lo que tarda cada letra en los efectos que recorren el tramo.
const WAVE: f32 = 0.45;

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

/// Cómo se ve una letra en un instante: desplazada y, si crece, con otro tamaño.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pose {
    pub shift: Point<Pixels>,
    pub scale: f32,
}

impl Pose {
    pub const REST: Self = Self {
        shift: point(px(0.), px(0.)),
        scale: 1.,
    };
}

/// La letra `n` de `count` cuando han pasado `t` segundos.
pub(super) fn pose(effect: Effect, t: f32, n: usize, count: usize) -> Pose {
    let play = PLAY.as_secs_f32();
    if !(0. ..play).contains(&t) {
        return Pose::REST;
    }
    // Se apaga hacia el final, para llegar quieto.
    let fade = (1. - t / play).powi(2);
    // En los que recorren el tramo, cada letra empieza un poco después que la anterior y
    // la última termina a tiempo, sea el tramo largo o corto.
    let step = if count > 1 {
        ((play - WAVE) / (count - 1) as f32).min(0.05)
    } else {
        0.
    };
    let local = t - n as f32 * step;
    let bump = if (0. ..WAVE).contains(&local) {
        (PI * local / WAVE).sin()
    } else {
        0.
    };
    let at = |x: f32, y: f32| Pose {
        shift: point(px(x), px(y)),
        scale: 1.,
    };
    match effect {
        // Todo el tramo, de lado a lado.
        Effect::Shake => at(4. * (t * 7. * TAU).sin() * fade, 0.),
        // Todo el tramo, arriba y abajo, como quien dice que sí.
        Effect::Nod => at(0., 3.5 * (t * 3.5 * TAU).sin() * fade),
        // Cada letra salta a su aire, como si tuviera frío.
        Effect::Jitter => {
            let frame = (t * 30.) as u32;
            let x = noise(n as u32, frame, 1) * 2.2 * fade;
            let y = noise(n as u32, frame, 2) * 2.2 * fade;
            at(x, y)
        }
        // Una ola que levanta las letras una tras otra.
        Effect::Ripple => at(0., -5. * bump),
        // Las letras crecen una tras otra y vuelven a su tamaño.
        Effect::Bloom => Pose {
            shift: point(px(0.), px(0.)),
            scale: 1. + 0.45 * bump,
        },
    }
}

/// Número entre -1 y 1 que parece al azar pero es siempre el mismo para lo mismo.
fn noise(n: u32, frame: u32, axis: u32) -> f32 {
    let mut h = n
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(frame.wrapping_mul(0x85EB_CA6B))
        .wrapping_add(axis.wrapping_mul(0xC2B2_AE35));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 32_767.5 - 1.
}

#[cfg(test)]
mod tests {
    use super::*;

    fn x(p: Pose) -> f32 {
        f32::from(p.shift.x)
    }
    fn y(p: Pose) -> f32 {
        f32::from(p.shift.y)
    }
    fn times() -> impl Iterator<Item = f32> {
        (0..36).map(|i| i as f32 * 0.03)
    }

    #[test]
    fn every_effect_moves_and_then_rests() {
        let end = PLAY.as_secs_f32();
        for effect in Effect::ALL {
            let moved = times().any(|t| pose(effect, t, 2, 6) != Pose::REST);
            assert!(moved, "{effect:?} no se mueve");
            assert_eq!(pose(effect, end, 2, 6), Pose::REST);
            assert_eq!(pose(effect, -0.1, 2, 6), Pose::REST);
            let late = pose(effect, end - 0.02, 5, 6);
            assert!(x(late).abs() < 0.2 && y(late).abs() < 0.2 && (late.scale - 1.).abs() < 0.05);
        }
    }

    #[test]
    fn each_effect_moves_the_way_its_name_says() {
        // Sacudir: solo de lado; asentir: solo arriba y abajo; todas las letras igual.
        assert!(times().all(|t| y(pose(Effect::Shake, t, 0, 4)) == 0.));
        assert!(times().all(|t| x(pose(Effect::Nod, t, 0, 4)) == 0.));
        assert!(times().all(|t| pose(Effect::Nod, t, 0, 4) == pose(Effect::Nod, t, 3, 4)));
        // Temblar: cada letra por su lado.
        assert!(times().any(|t| pose(Effect::Jitter, t, 0, 4) != pose(Effect::Jitter, t, 1, 4)));
        // Ondear: las letras suben, y la primera antes que la última.
        let peak = |n| {
            times()
                .min_by(|a, b| {
                    y(pose(Effect::Ripple, *a, n, 8)).total_cmp(&y(pose(Effect::Ripple, *b, n, 8)))
                })
                .unwrap()
        };
        assert!(peak(0) < peak(7));
        assert!(times().all(|t| y(pose(Effect::Ripple, t, 3, 8)) <= 0.));
        // Florecer: crece sin moverse.
        assert!(times().any(|t| pose(Effect::Bloom, t, 1, 4).scale > 1.2));
        assert!(times().all(|t| pose(Effect::Bloom, t, 1, 4).shift == point(px(0.), px(0.))));
    }

    #[test]
    fn a_long_wave_still_ends_in_time() {
        let end = PLAY.as_secs_f32();
        let last = times()
            .map(|t| pose(Effect::Ripple, t, 199, 200))
            .collect::<Vec<_>>();
        assert!(last.iter().any(|p| y(*p) < -1.));
        assert!(y(pose(Effect::Ripple, end - 0.001, 199, 200)).abs() < 0.1);
    }
}

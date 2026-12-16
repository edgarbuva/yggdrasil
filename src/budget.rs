//! Cuánta memoria puede usar la app a cambio de rapidez y detalle. «Ahorro» es para equipos
//! con poca memoria; «Rápido» dibuja con más detalle y guarda más cosas a mano.
use crate::storage;
use gpui::{App, Global};

const KEY: &str = "performance";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Saver,
    Fast,
}

impl Mode {
    fn key(self) -> &'static str {
        match self {
            Self::Saver => "saver",
            Self::Fast => "fast",
        }
    }

    fn parse(key: &str) -> Self {
        if key == "fast" {
            Self::Fast
        } else {
            Self::Saver
        }
    }
}

struct Current(Mode);
impl Global for Current {}

pub fn init(cx: &mut App) {
    let saved = storage::setting(KEY);
    let mode = Mode::parse(saved.as_ref().and_then(|v| v.as_str()).unwrap_or_default());
    cx.set_global(Current(mode));
}

pub fn mode(cx: &App) -> Mode {
    cx.try_global::<Current>().map_or(Mode::Saver, |c| c.0)
}

/// Cambia el modo en todas las ventanas y lo recuerda.
pub fn set(mode: Mode, cx: &mut App) {
    cx.set_global(Current(mode));
    storage::remember(cx, KEY, mode.key().into());
    cx.refresh_windows();
}

/// Píxeles de la imagen del mapa por píxel de pantalla. En ahorro, uno: en una pantalla
/// Retina la imagen ocupa la cuarta parte.
pub fn map_scale(mode: Mode, screen: f32) -> f32 {
    match mode {
        Mode::Saver => 1.,
        Mode::Fast => screen.max(1.),
    }
}

/// Nombres de nota que el mapa escribe a la vez.
pub fn map_labels(mode: Mode) -> usize {
    match mode {
        Mode::Saver => 150,
        Mode::Fast => 400,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_or_missing_values_save_memory() {
        assert_eq!(Mode::parse(""), Mode::Saver);
        assert_eq!(Mode::parse("rapido"), Mode::Saver);
        assert_eq!(Mode::parse(Mode::Fast.key()), Mode::Fast);
        assert_eq!(map_scale(Mode::Saver, 2.), 1.);
        assert_eq!(map_scale(Mode::Fast, 2.), 2.);
    }
}

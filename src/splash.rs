//! Pantalla de arranque: las nueve facetas del logo llegan desde fuera y se ensamblan con
//! un resorte y aparece el nombre. Dura menos de dos
//! segundos y no deja pasar clics mientras dura.
use crate::{motion, theme};
use gpui::{prelude::*, *};
use std::time::Duration;

/// Lo que dura entera, con la salida incluida.
pub const TOTAL: Duration = Duration::from_millis(2100);
/// Con «Reducir movimiento»: solo un fundido corto con el logo ya montado.
pub const CALM: Duration = Duration::from_millis(700);

/// Lado del lienzo en el que se definen las facetas, igual que el logo original.
const GRID: f32 = 640.;
const LOGO: f32 = 168.;

/// Cada faceta: sus vértices y por dónde se parte en luz y sombra.
/// Coinciden con las del logo de `assets/brand/logo.png`.
const SHARDS: [&[(f32, f32)]; 9] = [
    // Hoja de arriba.
    &[(320., 35.), (383., 157.), (320., 275.), (257., 157.)],
    // Hojas altas.
    &[(88., 118.), (207., 152.), (248., 268.), (163., 237.)],
    &[(552., 118.), (433., 152.), (392., 268.), (477., 237.)],
    // Hojas medias.
    &[(55., 260.), (160., 270.), (278., 349.), (137., 342.)],
    &[(585., 260.), (480., 270.), (362., 349.), (503., 342.)],
    // Hojas bajas.
    &[(88., 563.), (165., 468.), (278., 428.), (232., 517.)],
    &[(552., 563.), (475., 468.), (362., 428.), (408., 517.)],
    // Tronco.
    &[
        (207., 152.),
        (320., 277.),
        (433., 152.),
        (360., 355.),
        (360., 432.),
        (320., 470.),
        (280., 432.),
        (280., 355.),
    ],
    // Raíz.
    &[(320., 445.), (353., 490.), (320., 555.), (287., 490.)],
];

/// Verdes del logo, de la luz a la sombra.
const LIGHT: u32 = 0x6fe0b4;
const MID: u32 = 0x33b083;
const DARK: u32 = 0x1c7a5c;

fn smooth(p: f32, from: f32, to: f32) -> f32 {
    ((p - from) / (to - from)).clamp(0., 1.)
}

fn polygon(points: &[Point<Pixels>], color: Hsla, window: &mut Window) {
    let mut path = PathBuilder::fill();
    for (n, point) in points.iter().enumerate() {
        if n == 0 {
            path.move_to(*point);
        } else {
            path.line_to(*point);
        }
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Dibuja las facetas en el instante `p` (0 a 1) de la animación.
fn paint(bounds: Bounds<Pixels>, p: f32, window: &mut Window) {
    let side = f32::from(bounds.size.width.min(bounds.size.height));
    let scale = side / GRID;
    let origin = bounds.origin;
    let middle = (GRID / 2., GRID / 2.);
    let at = |x: f32, y: f32| point(origin.x + px(x * scale), origin.y + px(y * scale));

    // Las facetas llegan escalonadas: primero el tronco, luego las hojas de abajo arriba.
    const ORDER: [usize; 9] = [7, 8, 5, 6, 3, 4, 1, 2, 0];
    for (turn, index) in ORDER.into_iter().enumerate() {
        let shard = SHARDS[index];
        let start = 0.04 + turn as f32 * 0.045;
        let q = motion::spring(smooth(p, start, start + 0.34));
        let appear = smooth(p, start, start + 0.14);
        let centroid = shard
            .iter()
            .fold((0., 0.), |sum, v| (sum.0 + v.0, sum.1 + v.1));
        let centroid = (
            centroid.0 / shard.len() as f32,
            centroid.1 / shard.len() as f32,
        );
        // Parte desde más lejos del centro y más chica, y se asienta con rebote.
        let away = (centroid.0 - middle.0, centroid.1 - middle.1);
        let travel = 1. - q;
        let place = |v: &(f32, f32)| {
            let shrink = 0.35 + 0.65 * q;
            let x = centroid.0 + (v.0 - centroid.0) * shrink + away.0 * 0.9 * travel;
            let y = centroid.1 + (v.1 - centroid.1) * shrink + away.1 * 0.9 * travel;
            at(x, y)
        };
        let points: Vec<_> = shard.iter().map(place).collect();
        // Cada faceta se parte por su diagonal: un lado recibe la luz y el otro no.
        let cut = points.len() / 2 + 1;
        let left: Vec<_> = points[..=cut.min(points.len() - 1)].to_vec();
        let mut right: Vec<_> = points[cut.min(points.len() - 1)..].to_vec();
        right.push(points[0]);
        polygon(&left, Hsla::from(rgb(MID)).opacity(appear), window);
        polygon(&right, Hsla::from(rgb(DARK)).opacity(appear), window);
        // Un filo de luz en el borde superior da el aire de cristal tallado.
        let edge: Vec<_> = vec![points[0], points[1], place(&centroid)];
        polygon(&edge, Hsla::from(rgb(LIGHT)).opacity(appear * 0.85), window);
    }
}

/// La pantalla entera. Se monta encima de la ventana y la tapa hasta que se desvanece.
/// Con `calm` el logo ya está montado y solo hay un fundido.
pub fn view(cx: &App, calm: bool) -> impl IntoElement {
    let t = theme::of(cx);
    // El fondo es siempre opaco: con ventanas translúcidas taparía menos de lo debido.
    let base = Hsla { a: 1., ..t.canvas };
    let (ink, muted) = (t.text, t.muted);
    let duration = if calm { CALM } else { TOTAL };
    div()
        .id("splash")
        .absolute()
        .inset_0()
        .occlude()
        .bg(base)
        .with_animation("splash", Animation::new(duration), move |root, p| {
            // Sale con un fundido al final.
            let fade_out = 1. - smooth(p, 0.88, 1.);
            let logo = if calm { 1. } else { p };
            // El nombre llega cuando el logo ya casi está armado.
            let name = if calm { 1. } else { smooth(p, 0.5, 0.78) };
            root.opacity(fade_out).child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(26.))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                paint(bounds, logo, window);
                            },
                        )
                        .size(px(LOGO)),
                    )
                    .child(
                        div()
                            .relative()
                            .top(px(10. * (1. - motion::ease(name))))
                            .opacity(name)
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(30.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ink)
                                    .child("Yggdrasil"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(muted)
                                    .child("Notas que crecen contigo"),
                            ),
                    ),
            )
        })
}

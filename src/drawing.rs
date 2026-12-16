//! Pinta una escena en pantalla con GPUI, con los colores del tema.
use crate::scene::{self, Anchor, Paint, Scene, Shape};
use crate::theme::{self, Theme};
use gpui::{
    App, Bounds, FontWeight, Hsla, IntoElement, PathBuilder, Pixels, Point, Styled, TextAlign,
    TextRun, Window, canvas, fill, point, px, rgb,
};

/// Un lienzo del ancho disponible y `height` de alto. `compose` recibe el tamaño real.
pub fn view(
    height: f32,
    compose: impl FnOnce(f32, f32) -> Scene + 'static,
    cx: &App,
) -> impl IntoElement {
    let t = theme::of(cx);
    let dark = theme::dark(cx);
    canvas(
        move |bounds, _, _| compose(bounds.size.width.into(), bounds.size.height.into()),
        move |bounds, scene, window, cx| paint(&scene, bounds, t, dark, window, cx),
    )
    .w_full()
    .h(px(height))
}

pub fn color(paint: Paint, t: &Theme, dark: bool) -> Hsla {
    match paint {
        Paint::Series(_) => {
            let (r, g, b) = scene::color(paint, dark);
            rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)).into()
        }
        Paint::Text => t.text,
        Paint::Muted => t.muted,
        Paint::Grid => t.line,
        Paint::Axis => t.line_strong,
        Paint::Surface => t.canvas,
        Paint::Node => t.raised,
        Paint::Border => t.line_strong,
    }
}

fn paint(
    scene: &Scene,
    bounds: Bounds<Pixels>,
    t: &Theme,
    dark: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let at = |(x, y): (f32, f32)| -> Point<Pixels> { bounds.origin + point(px(x), px(y)) };
    for shape in &scene.shapes {
        match shape {
            Shape::Rect {
                x,
                y,
                w,
                h,
                radius,
                paint,
            } => {
                let rect = Bounds::new(at((*x, *y)), gpui::size(px(*w), px(*h)));
                window.paint_quad(fill(rect, color(*paint, t, dark)).corner_radii(px(*radius)));
            }
            Shape::Line {
                points,
                width,
                paint,
            } => {
                let mut path = PathBuilder::stroke(px(*width));
                for (n, p) in points.iter().enumerate() {
                    if n == 0 {
                        path.move_to(at(*p));
                    } else {
                        path.line_to(at(*p));
                    }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color(*paint, t, dark));
                }
            }
            Shape::Polygon {
                points,
                paint,
                opacity,
            } => {
                let mut path = PathBuilder::fill();
                for (n, p) in points.iter().enumerate() {
                    if n == 0 {
                        path.move_to(at(*p));
                    } else {
                        path.line_to(at(*p));
                    }
                }
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, color(*paint, t, dark).opacity(*opacity));
                }
            }
            Shape::Text {
                x,
                y,
                text,
                size,
                anchor,
                paint,
                bold,
            } => {
                let mut font = window.text_style().font();
                if *bold {
                    font.weight = FontWeight::BOLD;
                }
                let run = TextRun {
                    len: text.len(),
                    font,
                    color: color(*paint, t, dark),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line =
                    window
                        .text_system()
                        .shape_line(text.clone().into(), px(*size), &[run], None);
                let width: f32 = line.width.into();
                let left = match anchor {
                    Anchor::Start => *x,
                    Anchor::Middle => x - width / 2.,
                    Anchor::End => x - width,
                };
                // La escena da la línea base; GPUI pinta desde lo alto de la línea.
                let height = size * 1.25;
                let top = y - size * 0.8 - (height - size) / 2.;
                let _ = line.paint(
                    at((left, top)),
                    px(height),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
        }
    }
}

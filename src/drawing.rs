//! Pinta una escena en pantalla con GPUI, con los colores del tema.
use crate::scene::{self, Anchor, Paint, Scene, Shape};
use crate::theme::{self, Theme};
use gpui::{
    App, Bounds, Corners, FontWeight, Hsla, IntoElement, PathBuilder, Pixels, Point, RenderImage,
    Rgba, Styled, TextAlign, TextRun, Window, canvas, fill, point, px, rgb,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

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

/// Como `view`, para lo que no cambia mientras se lee: dibujos, diagramas y gráficos.
///
/// Las formas se pintan una sola vez en una imagen, que se reutiliza mientras no cambien
/// `key`, el tamaño, la escala de la pantalla ni el tema. Así, al desplazar la nota, la
/// gráfica solo mueve una imagen en vez de volver a teselar cada trazo en cada cuadro.
/// Los textos se siguen pintando con GPUI, encima, para que se lean nítidos.
pub fn still(
    height: f32,
    key: u64,
    compose: impl Fn(f32, f32) -> Scene + 'static,
    cx: &App,
) -> impl IntoElement {
    let t = theme::of(cx);
    let dark = theme::dark(cx);
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            let scale = window.scale_factor();
            let (w, h): (f32, f32) = (bounds.size.width.into(), bounds.size.height.into());
            let id = Still {
                key,
                window: window.window_handle().window_id().as_u64(),
                width: (w * scale).round() as u32,
                height: (h * scale).round() as u32,
                theme: std::ptr::from_ref(t) as usize,
                dark,
            };
            let (image, words) = remember(id, window, || {
                let scene = compose(w, h);
                let image = rasterize(&scene, scale, id.width, id.height, t, dark);
                let words = Scene {
                    shapes: scene
                        .shapes
                        .into_iter()
                        .filter(|s| matches!(s, Shape::Text { .. }))
                        .collect(),
                    ..scene
                };
                (image, Rc::new(words))
            });
            if let Some(image) = image {
                let _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
            }
            paint(&words, bounds, t, dark, window, cx);
        },
    )
    .w_full()
    .h(px(height))
}

/// Qué imagen se pintó: si algo cambia, se pinta otra.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Still {
    key: u64,
    window: u64,
    width: u32,
    height: u32,
    theme: usize,
    dark: bool,
}

type Picture = (Option<Arc<RenderImage>>, Rc<Scene>);
/// Reloj de uso y, por imagen, cuándo se vio por última vez.
type Cache = (u64, HashMap<Still, (Picture, u64)>);

/// Imágenes que se pueden ver a la vez sin rehacerlas.
const KEEP: usize = 48;

thread_local! {
    static PICTURES: RefCell<Cache> = RefCell::new((0, HashMap::new()));
}

fn remember(id: Still, window: &mut Window, make: impl FnOnce() -> Picture) -> Picture {
    PICTURES.with(|cache| {
        let mut cache = cache.borrow_mut();
        let (clock, pictures) = &mut *cache;
        *clock += 1;
        if let Some((picture, used)) = pictures.get_mut(&id) {
            *used = *clock;
            return picture.clone();
        }
        let picture = make();
        pictures.insert(id, (picture.clone(), *clock));
        // Lo que lleva más tiempo sin verse en esta ventana sale de la memoria de la gráfica.
        let mine: Vec<_> = pictures
            .iter()
            .filter(|(k, _)| k.window == id.window)
            .map(|(k, (_, used))| (*used, *k))
            .collect();
        if mine.len() > KEEP {
            let oldest = mine
                .iter()
                .min_by_key(|(used, _)| *used)
                .map(|(_, k)| *k)
                .unwrap();
            if let Some(((Some(image), _), _)) = pictures.remove(&oldest) {
                let _ = window.drop_image(image);
            }
        }
        picture
    })
}

/// Las formas de la escena, sin los textos, en una imagen de `width × height` píxeles.
fn rasterize(
    scene: &Scene,
    scale: f32,
    width: u32,
    height: u32,
    t: &Theme,
    dark: bool,
) -> Option<Arc<RenderImage>> {
    use resvg::tiny_skia as sk;
    let mut pixmap = sk::Pixmap::new(width, height)?;
    let zoom = sk::Transform::from_scale(scale, scale);
    let ink = |paint: Paint, opacity: f32| {
        let c = Rgba::from(color(paint, t, dark));
        let mut out = sk::Paint::default();
        out.set_color(sk::Color::from_rgba(
            c.r,
            c.g,
            c.b,
            (c.a * opacity).clamp(0., 1.),
        )?);
        out.anti_alias = true;
        Some(out)
    };
    let outline = |points: &[(f32, f32)], close: bool| {
        let mut path = sk::PathBuilder::new();
        for (n, &(x, y)) in points.iter().enumerate() {
            if n == 0 {
                path.move_to(x, y);
            } else {
                path.line_to(x, y);
            }
        }
        if close {
            path.close();
        }
        path.finish()
    };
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
                let Some(fill) = ink(*paint, 1.) else {
                    continue;
                };
                if let Some(path) = rounded(*x, *y, *w, *h, *radius) {
                    pixmap.fill_path(&path, &fill, sk::FillRule::Winding, zoom, None);
                }
            }
            Shape::Line {
                points,
                width,
                paint,
            } => {
                let (Some(stroke), Some(path)) = (ink(*paint, 1.), outline(points, false)) else {
                    continue;
                };
                let pen = sk::Stroke {
                    width: *width,
                    line_cap: sk::LineCap::Round,
                    line_join: sk::LineJoin::Round,
                    ..Default::default()
                };
                pixmap.stroke_path(&path, &stroke, &pen, zoom, None);
            }
            Shape::Polygon {
                points,
                paint,
                opacity,
            } => {
                let (Some(fill), Some(path)) = (ink(*paint, *opacity), outline(points, true))
                else {
                    continue;
                };
                pixmap.fill_path(&path, &fill, sk::FillRule::Winding, zoom, None);
            }
            Shape::Text { .. } => {}
        }
    }
    let mut px = pixmap.take();
    crate::raster::unpremultiply(&mut px);
    let frame = image::RgbaImage::from_raw(width, height, px)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(frame)])))
}

/// Rectángulo con las esquinas redondeadas.
fn rounded(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<resvg::tiny_skia::Path> {
    use resvg::tiny_skia as sk;
    let r = radius.min(w / 2.).min(h / 2.).max(0.);
    if r == 0. {
        return Some(sk::PathBuilder::from_rect(sk::Rect::from_xywh(x, y, w, h)?));
    }
    // Un cuarto de círculo se aproxima bien con una cúbica de brazo 0,5523·r.
    let k = r * 0.552_284_8;
    let mut p = sk::PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x + w - r, y);
    p.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    p.line_to(x + w, y + h - r);
    p.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h);
    p.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    p.close();
    p.finish()
}

/// Huella de un texto, para usarla como `key` de `still`.
pub fn key(parts: &[&str]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut hasher);
    hasher.finish()
}

/// Suelta las imágenes de esta ventana: se vuelven a pintar si hacen falta.
pub fn forget(window: &mut Window) {
    let me = window.window_handle().window_id().as_u64();
    let images: Vec<_> = PICTURES.with(|cache| {
        let mut cache = cache.borrow_mut();
        let mine: Vec<_> = cache.1.keys().filter(|k| k.window == me).copied().collect();
        mine.into_iter()
            .filter_map(|k| cache.1.remove(&k))
            .filter_map(|((image, _), _)| image)
            .collect()
    });
    for image in images {
        let _ = window.drop_image(image);
    }
}

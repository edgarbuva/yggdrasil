//! Dibuja el mapa de nodos en una imagen propia, en segundo plano.
//!
//! GPUI reparte cada trazo en mosaicos antes de pintarlo, y miles de enlaces largos que
//! cruzan la pantalla llegaban a ocupar más de un gigabyte. Aquí la memoria es la de la
//! imagen, la misma con cien enlaces que con cincuenta mil.
use crate::map::{Model, Point, radius};

/// Qué parte del mundo se dibuja y a qué tamaño.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub center: Point,
    pub zoom: f32,
    /// En píxeles de la imagen.
    pub width: u32,
    pub height: u32,
    /// Píxeles de la imagen por píxel de pantalla.
    pub scale: f32,
}

/// Colores en RGBA sin premultiplicar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub line: [u8; 4],
    pub series: [[u8; 3]; 8],
}

/// Píxeles RGBA premultiplicados, mientras se dibuja.
struct Canvas<'a> {
    px: &'a mut [u8],
    w: usize,
    h: usize,
}

impl Canvas<'_> {
    /// Pone `color` encima con la cobertura dada.
    fn blend(&mut self, x: i32, y: i32, color: [u8; 4], cover: f32) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h || cover <= 0. {
            return;
        }
        let a = color[3] as f32 / 255. * cover.min(1.);
        let at = (y as usize * self.w + x as usize) * 4;
        let dst = &mut self.px[at..at + 4];
        let keep = 1. - a;
        for c in 0..3 {
            dst[c] = (color[c] as f32 * a + dst[c] as f32 * keep + 0.5) as u8;
        }
        dst[3] = (255. * a + dst[3] as f32 * keep + 0.5) as u8;
    }

    /// Recorta el segmento al lienzo (Liang–Barsky). `None` si queda fuera.
    fn clip(&self, a: (f32, f32), b: (f32, f32)) -> Option<((f32, f32), (f32, f32))> {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let (mut t0, mut t1) = (0f32, 1f32);
        let (lo, hx, hy) = (-1., self.w as f32, self.h as f32);
        for (p, q) in [
            (-dx, a.0 - lo),
            (dx, hx - a.0),
            (-dy, a.1 - lo),
            (dy, hy - a.1),
        ] {
            if p == 0. {
                if q < 0. {
                    return None;
                }
                continue;
            }
            let r = q / p;
            if p < 0. {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
            if t0 > t1 {
                return None;
            }
        }
        Some((
            (a.0 + dx * t0, a.1 + dy * t0),
            (a.0 + dx * t1, a.1 + dy * t1),
        ))
    }

    /// Línea suavizada de un píxel (Xiaolin Wu).
    fn line(&mut self, a: (f32, f32), b: (f32, f32), color: [u8; 4]) {
        if !(a.0.is_finite() && a.1.is_finite() && b.0.is_finite() && b.1.is_finite()) {
            return;
        }
        let Some(((mut x0, mut y0), (mut x1, mut y1))) = self.clip(a, b) else {
            return;
        };
        let steep = (y1 - y0).abs() > (x1 - x0).abs();
        if steep {
            (x0, y0, x1, y1) = (y0, x0, y1, x1);
        }
        if x0 > x1 {
            (x0, y0, x1, y1) = (x1, y1, x0, y0);
        }
        let dx = x1 - x0;
        let gradient = if dx == 0. { 1. } else { (y1 - y0) / dx };
        let mut y = y0 + gradient * (x0.round() - x0);
        for x in x0.round() as i32..=x1.round() as i32 {
            let base = y.floor();
            let f = y - base;
            let (p, q) = (base as i32, base as i32 + 1);
            if steep {
                self.blend(p, x, color, 1. - f);
                self.blend(q, x, color, f);
            } else {
                self.blend(x, p, color, 1. - f);
                self.blend(x, q, color, f);
            }
            y += gradient;
        }
    }

    /// Círculo relleno con el borde suavizado.
    fn dot(&mut self, c: (f32, f32), r: f32, color: [u8; 4]) {
        if !(c.0.is_finite() && c.1.is_finite()) {
            return;
        }
        let (x0, x1) = ((c.0 - r - 1.).floor() as i32, (c.0 + r + 1.).ceil() as i32);
        let (y0, y1) = ((c.1 - r - 1.).floor() as i32, (c.1 + r + 1.).ceil() as i32);
        if x1 < 0 || y1 < 0 || x0 >= self.w as i32 || y0 >= self.h as i32 {
            return;
        }
        for y in y0.max(0)..=y1.min(self.h as i32 - 1) {
            for x in x0.max(0)..=x1.min(self.w as i32 - 1) {
                let d = ((x as f32 + 0.5 - c.0).powi(2) + (y as f32 + 0.5 - c.1).powi(2)).sqrt();
                self.blend(x, y, color, r + 0.5 - d);
            }
        }
    }
}

/// Dibuja enlaces y notas en `px`, que acaba con `width × height` píxeles BGRA sin
/// premultiplicar, el orden que espera GPUI. Reutiliza la memoria que ya tenga `px`.
pub fn draw(model: &Model, pos: &[Point], view: View, ink: &Ink, px: &mut Vec<u8>) {
    let (w, h) = (view.width as usize, view.height as usize);
    px.clear();
    px.resize(w * h * 4, 0);
    let mut canvas = Canvas { px, w, h };
    let k = view.zoom * view.scale;
    let (cx, cy) = (w as f32 / 2., h as f32 / 2.);
    let spot = |p: Point| {
        (
            (p[0] - view.center[0]) * k + cx,
            (p[1] - view.center[1]) * k + cy,
        )
    };
    for &(a, b) in &model.edges {
        if let (Some(&pa), Some(&pb)) = (pos.get(a as usize), pos.get(b as usize)) {
            canvas.line(spot(pa), spot(pb), ink.line);
        }
    }
    for (n, &p) in pos.iter().enumerate().take(model.len()) {
        let [r, g, b] = ink.series[model.tint[n] as usize % ink.series.len()];
        let size = radius(model.degree[n], view.zoom) * view.scale;
        canvas.dot(spot(p), size, [r, g, b, 255]);
    }
    unpremultiply(px);
}

/// De RGBA premultiplicado a BGRA sin premultiplicar, el orden que espera GPUI.
pub fn unpremultiply(px: &mut [u8]) {
    let (pixels, _) = px.as_chunks_mut::<4>();
    for pixel in pixels {
        let a = pixel[3];
        if a == 0 {
            continue;
        }
        let un = |c: u8| ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
        let (r, g, b) = (un(pixel[0]), un(pixel[1]), un(pixel[2]));
        pixel[0] = b;
        pixel[1] = g;
        pixel[2] = r;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links::Id;

    fn ink() -> Ink {
        Ink {
            line: [255, 255, 255, 128],
            series: [[0, 0, 255]; 8],
        }
    }

    fn view(width: u32, height: u32) -> View {
        View {
            center: [0., 0.],
            zoom: 1.,
            width,
            height,
            scale: 1.,
        }
    }

    fn at(px: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * w + x) * 4) as usize;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    }

    #[test]
    fn draws_notes_and_links_and_leaves_the_rest_transparent() {
        let model = Model::from_parts(vec![Id::from("a"), Id::from("b")], vec![(0, 1)]);
        let pos = [[-30., 0.], [30., 0.]];
        let mut px = vec![];
        draw(&model, &pos, view(100, 40), &ink(), &mut px);
        assert_eq!(px.len(), 100 * 40 * 4);
        // La nota es azul, y en BGRA el azul va primero.
        assert_eq!(at(&px, 100, 20, 20), [255, 0, 0, 255]);
        // El enlace pasa por el centro: blanco medio transparente.
        let mid = at(&px, 100, 50, 20);
        assert!(mid[3] > 40 && mid[0] > 200, "{mid:?}");
        assert_eq!(at(&px, 100, 2, 2), [0; 4]);
    }

    #[test]
    fn lines_far_outside_cost_nothing_and_do_not_panic() {
        let model = Model::from_parts(
            vec![Id::from("a"), Id::from("b"), Id::from("c")],
            vec![(0, 1), (1, 2)],
        );
        let pos = [[-1e7, -1e7], [1e7, 1e7], [f32::NAN, 0.]];
        let mut px = vec![1; 8];
        draw(&model, &pos, view(10, 10), &ink(), &mut px);
        assert_eq!(px.len(), 400);
        // La diagonal enorme cruza la imagen: se ve, recortada.
        assert!(at(&px, 10, 5, 5)[3] > 0);
    }

    #[test]
    fn a_zoomed_retina_view_scales_positions_and_sizes() {
        let model = Model::from_parts(vec![Id::from("a")], vec![]);
        let mut px = vec![];
        let v = View {
            center: [10., 0.],
            zoom: 2.,
            width: 80,
            height: 80,
            scale: 2.,
        };
        draw(&model, &[[15., 0.]], v, &ink(), &mut px);
        // (15 - 10) × 2 × 2 + 40 = 60.
        assert_eq!(at(&px, 80, 60, 40)[3], 255);
        assert_eq!(at(&px, 80, 40, 40)[3], 0);
    }
}

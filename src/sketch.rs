//! Dibujos a mano alzada. Se guardan en la nota como un bloque de código que otras apps
//! enseñan como texto y Yggdrasil pinta:
//!
//! ```text
//! ```sketch
//! {"width":640,"height":320,"strokes":[{"color":0,"width":3,"points":[10,20,14,26]}]}
//! ```
//! ```
//!
//! Los puntos van en pares `x, y` dentro de un lienzo de `ancho` × `alto`. El color 0 es el
//! del texto; del 1 en adelante, los de la paleta de los gráficos.
use crate::scene::{Paint, Scene, Shape};
use serde::{Deserialize, Serialize};

/// Lenguaje del bloque de código.
pub const LANGUAGE: &str = "sketch";
/// Colores que ofrece el lápiz: el del texto y los de la paleta.
pub const COLORS: usize = 6;
/// Grosores que ofrece el lápiz.
pub const WIDTHS: [f32; 3] = [2., 4., 8.];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    #[serde(default)]
    pub color: usize,
    #[serde(default = "normal")]
    pub width: f32,
    /// `x, y, x, y…`, redondeados a enteros para que el texto no crezca.
    #[serde(default)]
    pub points: Vec<i32>,
}

fn normal() -> f32 {
    WIDTHS[1]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sketch {
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub strokes: Vec<Stroke>,
}

impl Default for Sketch {
    fn default() -> Self {
        Self {
            width: 640,
            height: 320,
            strokes: vec![],
        }
    }
}

impl Stroke {
    pub fn pairs(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        self.points
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[x, y]| (*x as f32, *y as f32))
    }

    /// Añade un punto, si se separa lo bastante del anterior.
    pub fn push(&mut self, (x, y): (f32, f32)) {
        let (x, y) = (x.round() as i32, y.round() as i32);
        if let [.., px, py] = self.points[..]
            && (px - x).abs() + (py - y).abs() < 2
        {
            return;
        }
        self.points.extend([x, y]);
    }

    /// Si pasa a menos de `radius` del punto.
    pub fn near(&self, (x, y): (f32, f32), radius: f32) -> bool {
        let pairs: Vec<_> = self.pairs().collect();
        if pairs.len() == 1 {
            let (a, b) = pairs[0];
            return (a - x).hypot(b - y) <= radius + self.width / 2.;
        }
        pairs
            .windows(2)
            .any(|w| distance((x, y), w[0], w[1]) <= radius + self.width / 2.)
    }
}

/// Distancia de `p` al segmento `a`–`b`.
fn distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len == 0. {
        0.
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len).clamp(0., 1.)
    };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

/// Un dibujo leído, o por qué no se entiende.
pub type Made = std::rc::Rc<Result<Sketch, String>>;

thread_local! {
    static CACHE: std::cell::RefCell<Vec<(u64, Made)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Olvida lo leído: se vuelve a leer la próxima vez que se pida.
pub fn forget() {
    CACHE.with(|cache| *cache.borrow_mut() = Vec::new());
}

/// `parse` con memoria: el editor lo pide en cada cuadro.
pub fn cached(source: &str) -> Made {
    use std::{hash::Hash, hash::Hasher, rc::Rc};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    let key = hasher.finish();
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(hit) = cache.iter().find(|(k, _)| *k == key) {
            return hit.1.clone();
        }
        let made = Rc::new(parse(source));
        if cache.len() >= 16 {
            cache.remove(0);
        }
        cache.push((key, made.clone()));
        made
    })
}

pub fn parse(source: &str) -> Result<Sketch, String> {
    let source = source.trim();
    if source.is_empty() {
        return Ok(Sketch::default());
    }
    let sketch: Sketch =
        serde_json::from_str(source).map_err(|e| format!("El dibujo no se entiende. {e}"))?;
    if sketch.width == 0 || sketch.height == 0 || sketch.width > 4000 || sketch.height > 4000 {
        return Err("El dibujo tiene un tamaño imposible.".into());
    }
    Ok(sketch)
}

/// El dibujo como texto del bloque, en una sola línea.
pub fn write(sketch: &Sketch) -> String {
    serde_json::to_string(sketch).unwrap_or_default()
}

pub fn paint(color: usize) -> Paint {
    match color {
        0 => Paint::Text,
        n => Paint::Series(n - 1),
    }
}

/// Curva suave que pasa por los puntos (Catmull-Rom), para que el trazo no se vea a picos.
pub fn smooth(points: &[(f32, f32)]) -> Vec<(f32, f32)> {
    if points.len() < 3 {
        return points.to_vec();
    }
    const STEPS: usize = 4;
    let mut out = Vec::with_capacity(points.len() * STEPS);
    let at = |i: isize| points[i.clamp(0, points.len() as isize - 1) as usize];
    for i in 0..points.len() as isize - 1 {
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for s in 0..STEPS {
            let t = s as f32 / STEPS as f32;
            let (t2, t3) = (t * t, t * t * t);
            let f = |a: f32, b: f32, c: f32, d: f32| {
                0.5 * (2. * b
                    + (c - a) * t
                    + (2. * a - 5. * b + 4. * c - d) * t2
                    + (3. * b - a - 3. * c + d) * t3)
            };
            out.push((f(p0.0, p1.0, p2.0, p3.0), f(p0.1, p1.1, p2.1, p3.1)));
        }
    }
    out.push(*points.last().unwrap());
    out
}

/// Escena de un trazo, también del que se está dibujando.
pub fn stroke_shape(stroke: &Stroke) -> Option<Shape> {
    let mut points: Vec<_> = stroke.pairs().collect();
    match points.len() {
        0 => return None,
        // Un punto suelto se ve como un punto.
        1 => points.push((points[0].0 + 0.5, points[0].1 + 0.5)),
        _ => {}
    }
    Some(Shape::Line {
        points: smooth(&points),
        width: stroke.width,
        paint: paint(stroke.color),
    })
}

/// El dibujo a su tamaño natural.
pub fn scene(sketch: &Sketch) -> Scene {
    Scene {
        width: sketch.width as f32,
        height: sketch.height as f32,
        shapes: sketch.strokes.iter().filter_map(stroke_shape).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sketch_survives_the_round_trip() {
        let mut stroke = Stroke {
            color: 2,
            width: 4.,
            points: vec![],
        };
        stroke.push((10.2, 20.7));
        stroke.push((10.4, 20.9));
        stroke.push((30., 40.));
        assert_eq!(stroke.points, vec![10, 21, 30, 40]);
        let sketch = Sketch {
            strokes: vec![stroke],
            ..Default::default()
        };
        let text = write(&sketch);
        assert!(text.starts_with("{\"width\":640,\"height\":320,\"strokes\":[{\"color\":2"));
        assert_eq!(parse(&text), Ok(sketch.clone()));
        assert_eq!(scene(&sketch).shapes.len(), 1);
        assert_eq!(parse(""), Ok(Sketch::default()));
        assert!(parse("{").is_err());
        assert!(parse("{\"width\":0,\"height\":10}").is_err());
    }

    #[test]
    fn the_curve_passes_through_the_points() {
        let points = [(0., 0.), (10., 10.), (20., 0.), (30., 10.)];
        let curve = smooth(&points);
        assert!(curve.len() > points.len());
        assert_eq!(curve.first(), Some(&(0., 0.)));
        assert_eq!(curve.last(), Some(&(30., 10.)));
        assert!(curve.contains(&(10., 10.)));
    }

    #[test]
    fn the_eraser_finds_strokes_nearby() {
        let stroke = Stroke {
            color: 0,
            width: 2.,
            points: vec![0, 0, 100, 0],
        };
        assert!(stroke.near((50., 5.), 6.));
        assert!(!stroke.near((50., 30.), 6.));
    }
}

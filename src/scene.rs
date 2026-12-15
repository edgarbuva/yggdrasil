//! Escena de dibujo común: rectángulos, líneas, polígonos y textos. Los gráficos la
//! componen una vez y cada salida la pinta: GPUI en pantalla, SVG y PDF al exportar.
use std::fmt::Write;

/// Color con significado. Cada salida lo traduce según su tema.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Series(usize),
    Text,
    Muted,
    Grid,
    Axis,
    /// El fondo: separa piezas que se tocan, como las porciones de un círculo.
    Surface,
    /// Relleno y borde de las cajas de los diagramas.
    Node,
    Border,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        paint: Paint,
    },
    Line {
        points: Vec<(f32, f32)>,
        width: f32,
        paint: Paint,
    },
    Polygon {
        points: Vec<(f32, f32)>,
        paint: Paint,
        opacity: f32,
    },
    /// `y` es la línea base.
    Text {
        x: f32,
        y: f32,
        text: String,
        size: f32,
        anchor: Anchor,
        paint: Paint,
        bold: bool,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub width: f32,
    pub height: f32,
    pub shapes: Vec<Shape>,
}

impl Scene {
    /// La misma escena a otra escala: piezas, grosores y letra.
    pub fn scaled(mut self, factor: f32) -> Scene {
        let at = |(x, y): (f32, f32)| (x * factor, y * factor);
        self.width *= factor;
        self.height *= factor;
        for shape in &mut self.shapes {
            match shape {
                Shape::Rect {
                    x, y, w, h, radius, ..
                } => {
                    (*x, *y, *w, *h, *radius) = (
                        *x * factor,
                        *y * factor,
                        *w * factor,
                        *h * factor,
                        *radius * factor,
                    );
                }
                Shape::Line { points, width, .. } => {
                    points.iter_mut().for_each(|p| *p = at(*p));
                    *width = (*width * factor).max(0.75);
                }
                Shape::Polygon { points, .. } => points.iter_mut().for_each(|p| *p = at(*p)),
                Shape::Text { x, y, size, .. } => {
                    (*x, *y, *size) = (*x * factor, *y * factor, *size * factor);
                }
            }
        }
        self
    }

    /// Reduce la escena hasta `width` si es más ancha; nunca la agranda.
    pub fn fit(self, width: f32) -> Scene {
        if self.width > width && self.width > 0. {
            let factor = width / self.width;
            self.scaled(factor)
        } else {
            self
        }
    }

    /// Desplaza todas las piezas.
    pub fn shift(&mut self, dx: f32, dy: f32) {
        let at = |(x, y): &mut (f32, f32)| {
            *x += dx;
            *y += dy;
        };
        for shape in &mut self.shapes {
            match shape {
                Shape::Rect { x, y, .. } | Shape::Text { x, y, .. } => {
                    *x += dx;
                    *y += dy;
                }
                Shape::Line { points, .. } | Shape::Polygon { points, .. } => {
                    points.iter_mut().for_each(at)
                }
            }
        }
    }
}

pub type Rgb = (u8, u8, u8);

/// Colores que se distinguen entre sí y con el fondo, también para quien confunde rojo y
/// verde: tonos de la paleta de Okabe e Ito, más oscuros en claro y más vivos en oscuro.
const LIGHT: [Rgb; 8] = [
    (0x1f, 0x6f, 0xd1),
    (0xd5, 0x5e, 0x00),
    (0x00, 0x8a, 0x6a),
    (0xcc, 0x3d, 0x8f),
    (0x6e, 0x4b, 0xc9),
    (0x9a, 0x7b, 0x00),
    (0x2a, 0x9d, 0xc4),
    (0x8a, 0x8f, 0x96),
];
const DARK: [Rgb; 8] = [
    (0x5c, 0xa8, 0xff),
    (0xff, 0x9a, 0x3c),
    (0x3c, 0xd0, 0xa4),
    (0xf0, 0x7c, 0xc0),
    (0xa8, 0x8c, 0xff),
    (0xe8, 0xc5, 0x47),
    (0x6c, 0xd2, 0xf0),
    (0xb5, 0xba, 0xc1),
];

/// Color de cada pintura, en tema claro o oscuro.
pub fn color(paint: Paint, dark: bool) -> Rgb {
    match (paint, dark) {
        (Paint::Series(i), false) => LIGHT[i % LIGHT.len()],
        (Paint::Series(i), true) => DARK[i % DARK.len()],
        (Paint::Text, false) => (0x1f, 0x23, 0x28),
        (Paint::Text, true) => (0xe6, 0xe6, 0xe6),
        (Paint::Muted, false) => (0x59, 0x63, 0x6e),
        (Paint::Muted, true) => (0x9d, 0xa5, 0xae),
        (Paint::Grid, false) => (0xe6, 0xe8, 0xeb),
        (Paint::Grid, true) => (0x34, 0x38, 0x3e),
        (Paint::Axis, false) => (0xb8, 0xbe, 0xc6),
        (Paint::Axis, true) => (0x5a, 0x60, 0x68),
        (Paint::Surface, false) => (0xff, 0xff, 0xff),
        (Paint::Surface, true) => (0x1e, 0x1e, 0x1e),
        (Paint::Node, false) => (0xf3, 0xf5, 0xf7),
        (Paint::Node, true) => (0x26, 0x2a, 0x28),
        (Paint::Border, false) => (0x9a, 0xa3, 0xad),
        (Paint::Border, true) => (0x6b, 0x73, 0x6e),
    }
}

/// Ancho aproximado de un texto: basta para repartir el sitio antes de pintarlo.
pub fn estimate(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * 0.56
}

/// La escena como SVG, en tema claro: es lo que se imprime o se manda.
pub fn svg(scene: &Scene) -> String {
    let hex = |p: Paint| {
        let (r, g, b) = color(p, false);
        format!("#{r:02x}{g:02x}{b:02x}")
    };
    let points = |list: &[(f32, f32)]| {
        list.iter()
            .map(|(x, y)| format!("{x:.1},{y:.1}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {w:.1} {h:.1}\" \
font-family=\"Helvetica Neue, Helvetica, Segoe UI, Arial, sans-serif\">",
        w = scene.width,
        h = scene.height
    );
    for shape in &scene.shapes {
        let _ = match shape {
            Shape::Rect {
                x,
                y,
                w,
                h,
                radius,
                paint,
            } => write!(
                out,
                "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" rx=\"{radius:.1}\" fill=\"{}\"/>",
                hex(*paint)
            ),
            Shape::Line {
                points: list,
                width,
                paint,
            } => write!(
                out,
                "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width:.1}\" stroke-linejoin=\"round\" stroke-linecap=\"round\"/>",
                points(list),
                hex(*paint)
            ),
            Shape::Polygon {
                points: list,
                paint,
                opacity,
            } => write!(
                out,
                "<polygon points=\"{}\" fill=\"{}\" fill-opacity=\"{opacity:.2}\"/>",
                points(list),
                hex(*paint)
            ),
            Shape::Text {
                x,
                y,
                text,
                size,
                anchor,
                paint,
                bold,
            } => {
                let anchor = match anchor {
                    Anchor::Start => "start",
                    Anchor::Middle => "middle",
                    Anchor::End => "end",
                };
                let weight = if *bold { " font-weight=\"bold\"" } else { "" };
                write!(
                    out,
                    "<text x=\"{x:.1}\" y=\"{y:.1}\" font-size=\"{size:.1}\" text-anchor=\"{anchor}\" fill=\"{}\"{weight}>{}</text>",
                    hex(*paint),
                    crate::export::escape(text)
                )
            }
        };
    }
    out.push_str("</svg>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_svg_escapes_its_texts() {
        let scene = Scene {
            width: 100.,
            height: 50.,
            shapes: vec![Shape::Text {
                x: 1.,
                y: 2.,
                text: "<a & b>".into(),
                size: 10.,
                anchor: Anchor::End,
                paint: Paint::Text,
                bold: true,
            }],
        };
        let svg = svg(&scene);
        assert!(svg.contains("&lt;a &amp; b&gt;"));
        assert!(svg.contains("text-anchor=\"end\""));
    }

    #[test]
    fn series_colors_differ_in_both_themes() {
        for dark in [false, true] {
            let colors: Vec<_> = (0..8).map(|i| color(Paint::Series(i), dark)).collect();
            for (i, a) in colors.iter().enumerate() {
                for b in &colors[i + 1..] {
                    assert_ne!(a, b);
                }
            }
        }
    }
}

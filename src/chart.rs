//! Gráficos a partir de tablas. Un comentario justo encima de la tabla dice cuál:
//! `<!-- gráfico: barras -->`. Otros editores no lo muestran y la tabla sigue siendo tabla.
//! La primera columna da las etiquetas y las demás, las series.
use crate::scene::{Anchor, Paint, Scene, Shape, estimate};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Bars,
    Lines,
    Areas,
    Pie,
    /// No es un gráfico: la tabla se ve como un tablero de tarjetas (`crate::board`).
    Board,
}

impl Kind {
    #[cfg(test)]
    pub const ALL: [Kind; 5] = [Kind::Bars, Kind::Lines, Kind::Areas, Kind::Pie, Kind::Board];

    /// Como se escribe en el comentario.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Bars => "barras",
            Kind::Lines => "líneas",
            Kind::Areas => "áreas",
            Kind::Pie => "circular",
            Kind::Board => "kanban",
        }
    }
}

/// Minúsculas y sin tildes, para entender el comentario se escriba como se escriba.
fn plain(text: &str) -> String {
    text.chars()
        .map(|c| match c.to_lowercase().next().unwrap_or(c) {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' => 'u',
            c => c,
        })
        .collect()
}

/// El gráfico que pide un comentario HTML, si es uno de los nuestros.
pub fn kind(comment: &str) -> Option<Kind> {
    let inner = comment
        .trim()
        .strip_prefix("<!--")?
        .strip_suffix("-->")?
        .trim();
    let inner = plain(inner);
    if matches!(inner.as_str(), "kanban" | "tablero") {
        return Some(Kind::Board);
    }
    let rest = inner.strip_prefix("grafico")?.trim_start();
    let word = rest.strip_prefix(':').unwrap_or(rest).trim();
    match word {
        "barras" | "barra" => Some(Kind::Bars),
        "lineas" | "linea" => Some(Kind::Lines),
        "areas" | "area" => Some(Kind::Areas),
        "circular" | "tarta" | "pastel" | "sectores" => Some(Kind::Pie),
        _ => None,
    }
}

pub fn comment(kind: Kind) -> String {
    match kind {
        Kind::Board => format!("<!-- {} -->", kind.word()),
        _ => format!("<!-- gráfico: {} -->", kind.word()),
    }
}

/// La línea de encima de la tabla que empieza en `start`, si es un comentario de gráfico.
pub fn above(text: &str, start: usize) -> Option<(Range<usize>, Kind)> {
    let before = text[..start].strip_suffix('\n')?;
    let before = before.strip_suffix('\r').unwrap_or(before);
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let found = kind(&before[line_start..])?;
    Some((line_start..start, found))
}

/// Pone, cambia o quita el gráfico de la tabla que empieza en `start`. Devuelve el texto
/// nuevo y cuánto se ha movido la tabla.
pub fn set(text: &str, start: usize, want: Option<Kind>) -> Option<(String, isize)> {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let new = want.map(|kind| format!("{}{eol}", comment(kind)));
    let (range, new) = match (above(text, start), new) {
        (Some((range, now)), new) if Some(now) != want => (range, new.unwrap_or_default()),
        (None, Some(new)) => (start..start, new),
        _ => return None,
    };
    let shift = new.len() as isize - range.len() as isize;
    let out = format!("{}{new}{}", &text[..range.start], &text[range.end..]);
    Some((out, shift))
}

// --- Números ---------------------------------------------------------------------------

/// Unidad común de una serie: lo que va delante y detrás de cada número.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unit {
    pub prefix: String,
    pub suffix: String,
}

const CURRENCY: &[char] = &['$', '€', '£', '¥', '₹', '₩', '₽', '¢', '₡', '₲', '₱'];

/// Lee un número escrito a mano: `1.234,56`, `1,234.56`, `12 %`, `$ 3,50`, `(4)`.
/// Devuelve también lo que lo acompañaba, para repetirlo en los ejes.
pub fn number(cell: &str) -> Option<(f64, Unit)> {
    let cell: String = cell
        .chars()
        .filter(|c| !matches!(c, '*' | '_' | '`' | '~' | '\\'))
        .collect();
    let mut text = cell.trim();
    let mut negative = false;
    if let Some(inner) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        negative = true;
        text = inner.trim();
    }
    let mut unit = Unit::default();
    let mut body = String::new();
    let chars: Vec<char> = text.chars().collect();
    // Lo de detrás conserva el espacio con que se escribió: `12 %` o `12%`.
    let spaced = |i: usize, sign: &str| {
        let gap = i > 0 && (chars[i - 1].is_whitespace() || chars[i - 1] == '\u{a0}');
        format!("{}{sign}", if gap { " " } else { "" })
    };
    let mut seen_digit = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_digit() || (seen_digit && matches!(c, '.' | ',' | '\'')) {
            seen_digit |= c.is_ascii_digit();
            body.push(c);
        } else if matches!(c, '.' | ',') && chars.get(i + 1).is_some_and(char::is_ascii_digit) {
            body.push(c);
        } else if matches!(c, '-' | '−') && !seen_digit {
            negative = !negative;
        } else if c == '+' && !seen_digit || c.is_whitespace() || c == '\u{a0}' {
        } else if c == '%' && seen_digit {
            unit.suffix = spaced(i, "%");
        } else if CURRENCY.contains(&c) {
            if seen_digit {
                unit.suffix = spaced(i, &c.to_string());
            } else {
                unit.prefix = c.to_string();
            }
        } else if c.is_ascii_uppercase() {
            // Códigos de moneda como USD o MXN, delante o detrás.
            let code: String = chars[i..]
                .iter()
                .take_while(|c| c.is_ascii_uppercase())
                .collect();
            if code.len() != 3 {
                return None;
            }
            if seen_digit {
                unit.suffix = format!(" {code}");
            } else {
                unit.prefix = format!("{code} ");
            }
            i += 3;
            continue;
        } else {
            return None;
        }
        i += 1;
    }
    if !seen_digit {
        return None;
    }
    let body = body.replace('\'', "");
    let value = decimal(&body)?;
    Some((if negative { -value } else { value }, unit))
}

/// Decide qué separador es el decimal.
fn decimal(body: &str) -> Option<f64> {
    let dots = body.matches('.').count();
    let commas = body.matches(',').count();
    let normal = match (dots, commas) {
        (0, 0) => body.to_owned(),
        // Con los dos, el último es el decimal.
        (_, _) if dots > 0 && commas > 0 => {
            let last = body.rfind(['.', ',']).unwrap_or(0);
            let thousands = if body[last..].starts_with('.') {
                ','
            } else {
                '.'
            };
            let decimal = if thousands == ',' { '.' } else { ',' };
            body.replace(thousands, "").replace(decimal, ".")
        }
        // Repetido, es de millares.
        (d, c) if d > 1 || c > 1 => body.replace(['.', ','], ""),
        _ => {
            let at = body.find(['.', ',']).unwrap_or(0);
            let (whole, rest) = (&body[..at], &body[at + 1..]);
            // `1.234` o `12,500` son millares; `1,5`, `0.250` o `3,14` no.
            if rest.len() == 3 && !whole.is_empty() && whole != "0" && whole.len() <= 3 {
                format!("{whole}{rest}")
            } else {
                format!("{whole}.{rest}")
            }
        }
    };
    normal.parse().ok()
}

// --- Datos -----------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub name: String,
    pub values: Vec<Option<f64>>,
    pub unit: Unit,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Data {
    pub labels: Vec<String>,
    pub series: Vec<Series>,
}

/// Texto de una celda sin las marcas de Markdown.
pub fn cell_text(cell: &str) -> String {
    let mut out = String::new();
    let mut chars = cell.trim().chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            '*' | '_' | '`' | '~' => {}
            c => out.push(c),
        }
    }
    out
}

/// Datos de una tabla, con la cabecera en la primera fila. Las columnas sin ningún número
/// no son series.
pub fn data(rows: &[Vec<String>]) -> Data {
    let Some((head, body)) = rows.split_first() else {
        return Data::default();
    };
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let labels = body
        .iter()
        .map(|row| row.first().map(|c| cell_text(c)).unwrap_or_default())
        .collect();
    let mut series = Vec::new();
    for c in 1..width {
        let read: Vec<Option<(f64, Unit)>> = body
            .iter()
            .map(|row| row.get(c).and_then(|cell| number(cell)))
            .collect();
        if read.iter().all(Option::is_none) {
            continue;
        }
        // La unidad, solo si todas las celdas con número la comparten.
        let mut units = read.iter().flatten().map(|(_, unit)| unit);
        let first = units.next().cloned().unwrap_or_default();
        let unit = if units.all(|u| *u == first) {
            first
        } else {
            Unit::default()
        };
        series.push(Series {
            name: head.get(c).map(|c| cell_text(c)).unwrap_or_default(),
            values: read.into_iter().map(|v| v.map(|(n, _)| n)).collect(),
            unit,
        });
    }
    Data { labels, series }
}

// --- Escena ----------------------------------------------------------------------------

const SMALL: f32 = 11.;

/// Un número para los ejes y las leyendas, a la manera española: `1.234,5`.
pub fn format(value: f64, unit: &Unit) -> String {
    let rounded = (value * 100.).round() / 100.;
    let negative = rounded < 0.;
    let whole = rounded.abs().trunc() as u64;
    let cents = ((rounded.abs() - whole as f64) * 100.).round() as u64;
    let digits = whole.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(c);
    }
    if cents > 0 {
        let decimals = format!("{cents:02}");
        grouped.push(',');
        grouped.push_str(decimals.trim_end_matches('0'));
    }
    let sign = if negative { "−" } else { "" };
    format!("{sign}{}{grouped}{}", unit.prefix, unit.suffix)
}

/// Escala redonda que cubre `low..high`: unas cinco marcas en números como 1, 2 o 5.
pub fn ticks(low: f64, high: f64) -> Vec<f64> {
    let (low, high) = if (high - low).abs() < f64::EPSILON {
        if high == 0. {
            (0., 1.)
        } else {
            (low.min(0.), high.max(0.))
        }
    } else {
        (low, high)
    };
    let raw = (high - low) / 5.;
    let power = 10f64.powf(raw.log10().floor());
    let step = [1., 2., 2.5, 5., 10.]
        .iter()
        .map(|m| m * power)
        .find(|s| *s >= raw)
        .unwrap_or(10. * power);
    let start = (low / step).floor() * step;
    let mut out = Vec::new();
    let mut value = start;
    while value <= high + step * 0.001 && out.len() < 20 {
        out.push(if value.abs() < step * 1e-6 { 0. } else { value });
        value += step;
    }
    if out.last().is_some_and(|last| *last < high) {
        out.push(value);
    }
    out
}

/// Compone el gráfico en un espacio de `width` por `height`.
pub fn scene(kind: Kind, data: &Data, width: f32, height: f32) -> Scene {
    let mut scene = Scene {
        width,
        height,
        shapes: Vec::new(),
    };
    if data.series.is_empty() || data.labels.is_empty() || width < 60. || height < 60. {
        scene.shapes.push(Shape::Text {
            x: width / 2.,
            y: height / 2.,
            text: "La tabla no tiene números que dibujar".into(),
            size: 13.,
            anchor: Anchor::Middle,
            paint: Paint::Muted,
            bold: false,
        });
        return scene;
    }
    match kind {
        Kind::Pie => pie(&mut scene, data),
        _ => cartesian(&mut scene, kind, data),
    }
    scene
}

fn legend(scene: &mut Scene, names: &[(String, Paint)], x: f32, y: f32, width: f32) -> f32 {
    // Las entradas van seguidas y bajan de línea cuando no caben.
    let (mut at_x, mut at_y) = (x, y);
    for (name, paint) in names {
        let wide = 16. + estimate(name, SMALL) + 16.;
        if at_x > x && at_x + wide > x + width {
            at_x = x;
            at_y += 18.;
        }
        scene.shapes.push(Shape::Rect {
            x: at_x,
            y: at_y - 9.,
            w: 10.,
            h: 10.,
            radius: 2.,
            paint: *paint,
        });
        scene.shapes.push(Shape::Text {
            x: at_x + 15.,
            y: at_y,
            text: name.clone(),
            size: SMALL,
            anchor: Anchor::Start,
            paint: Paint::Text,
            bold: false,
        });
        at_x += wide;
    }
    at_y + 10.
}

fn cartesian(scene: &mut Scene, kind: Kind, data: &Data) {
    let (width, height) = (scene.width, scene.height);
    let mut top = 8.;
    if data.series.len() > 1 {
        let names: Vec<_> = data
            .series
            .iter()
            .enumerate()
            .map(|(i, s)| (s.name.clone(), Paint::Series(i)))
            .collect();
        top = legend(scene, &names, 0., 14., width) + 4.;
    }
    let values = data.series.iter().flat_map(|s| s.values.iter().flatten());
    let (low, high) = values.fold((0f64, 0f64), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let marks = ticks(low, high);
    let (low, high) = (marks[0], *marks.last().unwrap_or(&1.));
    let unit = &data.series[0].unit;
    let labels: Vec<String> = marks.iter().map(|v| format(*v, unit)).collect();
    let left = labels.iter().map(|l| estimate(l, SMALL)).fold(0., f32::max) + 10.;
    let bottom = height - 22.;
    let plot = (left, top + 6., width - left - 6., bottom - top - 6.);
    let y_of = |v: f64| plot.1 + plot.3 * (1. - ((v - low) / (high - low)) as f32);
    for (mark, label) in marks.iter().zip(&labels) {
        let y = y_of(*mark);
        let paint = if *mark == 0. {
            Paint::Axis
        } else {
            Paint::Grid
        };
        scene.shapes.push(Shape::Line {
            points: vec![(plot.0, y), (plot.0 + plot.2, y)],
            width: 1.,
            paint,
        });
        scene.shapes.push(Shape::Text {
            x: plot.0 - 8.,
            y: y + 4.,
            text: label.clone(),
            size: SMALL,
            anchor: Anchor::End,
            paint: Paint::Muted,
            bold: false,
        });
    }
    let count = data.labels.len();
    let band = plot.2 / count as f32;
    let center = |i: usize| plot.0 + band * (i as f32 + 0.5);
    // Etiquetas de abajo: si no caben todas, una de cada tantas.
    let widest = data
        .labels
        .iter()
        .map(|l| estimate(l, SMALL))
        .fold(0., f32::max)
        + 8.;
    let every = (widest / band).ceil().max(1.) as usize;
    for (i, label) in data.labels.iter().enumerate() {
        if i % every != 0 {
            continue;
        }
        scene.shapes.push(Shape::Text {
            x: center(i),
            y: height - 6.,
            text: label.clone(),
            size: SMALL,
            anchor: Anchor::Middle,
            paint: Paint::Muted,
            bold: false,
        });
    }
    let zero = y_of(0f64.clamp(low, high));
    match kind {
        Kind::Bars => {
            let n = data.series.len() as f32;
            let group = band * 0.72;
            let bar = group / n;
            for (s, series) in data.series.iter().enumerate() {
                for (i, value) in series.values.iter().enumerate() {
                    let Some(value) = value else { continue };
                    let x = center(i) - group / 2. + bar * s as f32;
                    let y = y_of(*value);
                    scene.shapes.push(Shape::Rect {
                        x: x + bar * 0.06,
                        y: y.min(zero),
                        w: bar * 0.88,
                        h: (zero - y).abs().max(0.5),
                        radius: (bar * 0.15).min(3.),
                        paint: Paint::Series(s),
                    });
                }
            }
        }
        Kind::Lines | Kind::Areas => {
            for (s, series) in data.series.iter().enumerate() {
                // Un hueco en la tabla corta la línea.
                let mut runs: Vec<Vec<(f32, f32)>> = vec![Vec::new()];
                for (i, value) in series.values.iter().enumerate() {
                    match value {
                        Some(v) => runs.last_mut().unwrap().push((center(i), y_of(*v))),
                        None if !runs.last().unwrap().is_empty() => runs.push(Vec::new()),
                        None => {}
                    }
                }
                for run in runs.into_iter().filter(|r| !r.is_empty()) {
                    if kind == Kind::Areas && run.len() > 1 {
                        let mut area = run.clone();
                        area.push((run.last().unwrap().0, zero));
                        area.push((run[0].0, zero));
                        scene.shapes.push(Shape::Polygon {
                            points: area,
                            paint: Paint::Series(s),
                            opacity: 0.22,
                        });
                    }
                    for (x, y) in &run {
                        scene.shapes.push(Shape::Rect {
                            x: x - 3.,
                            y: y - 3.,
                            w: 6.,
                            h: 6.,
                            radius: 3.,
                            paint: Paint::Series(s),
                        });
                    }
                    if run.len() > 1 {
                        scene.shapes.push(Shape::Line {
                            points: run,
                            width: 2.,
                            paint: Paint::Series(s),
                        });
                    }
                }
            }
        }
        Kind::Pie | Kind::Board => {}
    }
}

fn pie(scene: &mut Scene, data: &Data) {
    let series = &data.series[0];
    let slices: Vec<(usize, f64)> = series
        .values
        .iter()
        .enumerate()
        .filter_map(|(i, v)| v.filter(|v| *v > 0.).map(|v| (i, v)))
        .collect();
    let total: f64 = slices.iter().map(|(_, v)| v).sum();
    if total <= 0. {
        scene.shapes.push(Shape::Text {
            x: scene.width / 2.,
            y: scene.height / 2.,
            text: "Un gráfico circular necesita valores positivos".into(),
            size: 13.,
            anchor: Anchor::Middle,
            paint: Paint::Muted,
            bold: false,
        });
        return;
    }
    let radius = ((scene.height - 16.) / 2.).min(scene.width * 0.25);
    let (cx, cy) = (radius + 8., scene.height / 2.);
    let mut angle = -std::f64::consts::FRAC_PI_2;
    let mut edges = Vec::new();
    for (n, (_, value)) in slices.iter().enumerate() {
        let sweep = value / total * std::f64::consts::TAU;
        let steps = ((sweep / 0.04).ceil() as usize).max(2);
        let mut points = vec![(cx, cy)];
        for k in 0..=steps {
            let a = angle + sweep * k as f64 / steps as f64;
            points.push((cx + radius * a.cos() as f32, cy + radius * a.sin() as f32));
        }
        scene.shapes.push(Shape::Polygon {
            points,
            paint: Paint::Series(n),
            opacity: 1.,
        });
        edges.push(angle);
        angle += sweep;
    }
    // Un filo del color del fondo separa las porciones.
    if slices.len() > 1 {
        for a in edges {
            scene.shapes.push(Shape::Line {
                points: vec![
                    (cx, cy),
                    (cx + radius * a.cos() as f32, cy + radius * a.sin() as f32),
                ],
                width: 1.5,
                paint: Paint::Surface,
            });
        }
    }
    let x = cx + radius + 28.;
    // Sin sitio para la leyenda, solo el círculo.
    if x + 60. > scene.width {
        return;
    }
    let mut y = (cy - slices.len() as f32 * 10.).max(16.);
    for (n, (i, value)) in slices.iter().enumerate() {
        let share = value / total * 100.;
        let amount = format(*value, &series.unit);
        // Si ya son porcentajes, no se repiten.
        let name = if series.unit.suffix.trim() == "%" {
            format!("{} · {amount}", data.labels[*i])
        } else {
            let unit = Unit {
                prefix: String::new(),
                suffix: " %".into(),
            };
            format!("{} · {amount} ({})", data.labels[*i], format(share, &unit))
        };
        legend(scene, &[(name, Paint::Series(n))], x, y, scene.width - x);
        y += 20.;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_comment_is_read_however_it_is_written() {
        assert_eq!(kind("<!-- gráfico: barras -->"), Some(Kind::Bars));
        assert_eq!(kind("<!--GRAFICO lineas-->"), Some(Kind::Lines));
        assert_eq!(kind("<!-- Gráfico: Áreas -->"), Some(Kind::Areas));
        assert_eq!(kind("<!-- gráfico: circular -->"), Some(Kind::Pie));
        assert_eq!(kind("<!-- nota -->"), None);
        assert_eq!(kind("<!-- gráfico: radar -->"), None);
        for k in Kind::ALL {
            assert_eq!(kind(&comment(k)), Some(k));
        }
    }

    #[test]
    fn numbers_are_read_as_people_write_them() {
        let n = |s: &str| number(s).map(|(v, _)| v);
        assert_eq!(n("1.234,56"), Some(1234.56));
        assert_eq!(n("1,234.56"), Some(1234.56));
        assert_eq!(n("1,20"), Some(1.2));
        assert_eq!(n("0,95"), Some(0.95));
        assert_eq!(n("12.500"), Some(12500.));
        assert_eq!(n("1.000.000"), Some(1_000_000.));
        assert_eq!(n("2.75"), Some(2.75));
        assert_eq!(n("0.250"), Some(0.25));
        assert_eq!(n("-5"), Some(-5.));
        assert_eq!(n("(4)"), Some(-4.));
        assert_eq!(n("**7**"), Some(7.));
        assert_eq!(n(",5"), Some(0.5));
        assert_eq!(number("12 %").map(|(_, u)| u.suffix), Some(" %".into()));
        assert_eq!(number("12%").map(|(_, u)| u.suffix), Some("%".into()));
        assert_eq!(number("$ 3,50").map(|(_, u)| u.prefix), Some("$".into()));
        assert_eq!(number("45 €").map(|(_, u)| u.suffix), Some(" €".into()));
        assert_eq!(
            number("USD 10").map(|(v, u)| (v, u.prefix)),
            Some((10., "USD ".into()))
        );
        for word in ["", "fila 23", "Manzana", "a|b", "1-2", "Q1"] {
            assert_eq!(n(word), None, "{word}");
        }
    }

    fn rows(table: &[&[&str]]) -> Vec<Vec<String>> {
        table
            .iter()
            .map(|r| r.iter().map(|c| c.to_string()).collect())
            .collect()
    }

    #[test]
    fn columns_without_numbers_are_not_series() {
        let data = data(&rows(&[
            &["Mes", "Ventas", "Notas", "Gastos"],
            &["Enero", "1.200 €", "bien", "800 €"],
            &["**Febrero**", "", "", "950 €"],
        ]));
        assert_eq!(data.labels, ["Enero", "Febrero"]);
        assert_eq!(data.series.len(), 2);
        assert_eq!(data.series[0].values, [Some(1200.), None]);
        assert_eq!(data.series[1].name, "Gastos");
        assert_eq!(data.series[1].unit.suffix, " €");
    }

    #[test]
    fn the_scale_is_round_and_covers_everything() {
        assert_eq!(ticks(0., 95.), [0., 20., 40., 60., 80., 100.]);
        assert_eq!(ticks(-3., 7.), [-4., -2., 0., 2., 4., 6., 8.]);
        assert_eq!(ticks(0., 0.), [0., 0.2, 0.4, 0.6000000000000001, 0.8, 1.]);
        assert_eq!(format(1234.5, &Unit::default()), "1.234,5");
        assert_eq!(
            format(
                -0.25,
                &Unit {
                    prefix: "$".into(),
                    suffix: "".into()
                }
            ),
            "−$0,25"
        );
    }

    #[test]
    fn the_chart_comment_is_added_changed_and_removed() {
        let text = "Antes\n\n| a | b |\n|---|---|\n| x | 1 |\n";
        let start = text.find('|').unwrap();
        let (with, shift) = set(text, start, Some(Kind::Bars)).unwrap();
        assert_eq!(
            with,
            "Antes\n\n<!-- gráfico: barras -->\n| a | b |\n|---|---|\n| x | 1 |\n"
        );
        let start = (start as isize + shift) as usize;
        assert_eq!(above(&with, start).map(|(_, k)| k), Some(Kind::Bars));
        let (pie, shift2) = set(&with, start, Some(Kind::Pie)).unwrap();
        assert!(pie.contains("<!-- gráfico: circular -->\n| a"));
        let start = (start as isize + shift2) as usize;
        assert_eq!(set(&pie, start, Some(Kind::Pie)), None);
        let (back, _) = set(&pie, start, None).unwrap();
        assert_eq!(back, text);
    }

    #[test]
    fn every_chart_fits_its_space() {
        let data = data(&rows(&[
            &["Mes", "A", "B"],
            &["Enero", "10", "-4"],
            &["Febrero", "", "7,5"],
            &["Marzo", "30", "12"],
        ]));
        for kind in Kind::ALL {
            for (w, h) in [(640., 260.), (200., 120.), (61., 61.)] {
                let scene = scene(kind, &data, w, h);
                assert!(!scene.shapes.is_empty());
                for shape in &scene.shapes {
                    let points: Vec<(f32, f32)> = match shape {
                        Shape::Rect { x, y, w, h, .. } => vec![(*x, *y), (x + w, y + h)],
                        Shape::Line { points, .. } | Shape::Polygon { points, .. } => {
                            points.clone()
                        }
                        Shape::Text { x, y, .. } => vec![(*x, *y)],
                    };
                    for (x, y) in points {
                        assert!(x.is_finite() && y.is_finite());
                        assert!((-1.0..=w + 1.).contains(&x), "{kind:?} {x} de {w}");
                        assert!((-1.0..=h + 1.).contains(&y), "{kind:?} {y} de {h}");
                    }
                }
            }
        }
        let empty = scene(Kind::Bars, &Data::default(), 300., 200.);
        assert!(matches!(&empty.shapes[0], Shape::Text { text, .. } if text.contains("números")));
    }
}

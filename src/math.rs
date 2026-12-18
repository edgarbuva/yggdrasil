//! Fórmulas matemáticas escritas en LaTeX: dónde están en el texto y cómo se componen.
//!
//! La sintaxis es la de Obsidian, Typora y GitHub: `$…$` dentro del texto, `$$…$$` en su
//! propio párrafo y el bloque de código ```` ```math ````. En el archivo queda el LaTeX tal
//! cual, para que otras aplicaciones lo lean igual.
//!
//! La composición la hace `latex-rust`, que sigue el algoritmo de TeX, con la fuente
//! New Computer Modern Math, la misma familia que usa LaTeX. El resultado es un SVG con
//! los glifos como trazos: no hace falta la fuente para pintarlo ni para exportarlo.
use std::cell::RefCell;
use std::ops::Range;

/// Fuente matemática incluida (GUST Font License, en `assets/fonts`). Va dentro del
/// ejecutable: el sistema la trae a memoria solo cuando se compone la primera fórmula.
static FONT: &[u8] = include_bytes!("../assets/fonts/NewCMMath-Regular.otf");

/// Tamaño de la letra de las fórmulas en puntos, antes de ajustarlo al del texto.
pub const SIZE: i64 = 12;

/// Computer Modern tiene la x más baja que la letra de la interfaz: a igual tamaño, las
/// fórmulas se verían pequeñas junto al texto. Es el mismo ajuste que hace KaTeX.
pub const MATCH: f32 = 1.21;

/// Una fórmula compuesta. Las medidas van en puntos, para `SIZE`.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    pub svg: String,
    pub width: f32,
    pub height: f32,
    /// Distancia desde arriba hasta la línea base, para alinearla con el texto.
    pub baseline: f32,
}

thread_local! {
    /// La fuente leída. Se suelta con `forget` y se vuelve a leer al hacer falta.
    static READ: RefCell<Option<latex_rust::MathFont>> = const { RefCell::new(None) };
}

/// Compone `latex`. `display` es el estilo de bloque: límites encima y debajo, fracciones
/// a tamaño completo. `color` es el de la tinta, en `0xRRGGBB`.
pub fn compose(latex: &str, display: bool, color: u32) -> Result<Formula, String> {
    use latex_rust::{Color, Dim, MathStyle, SvgOptions};
    let latex = latex.trim();
    if latex.is_empty() {
        return Err("La fórmula está vacía.".into());
    }
    READ.with(|read| {
        let mut read = read.borrow_mut();
        if read.is_none() {
            *read = Some(latex_rust::MathFont::from_bytes(FONT).map_err(spanish)?);
        }
        let font = read.as_ref().unwrap();
        let ast = latex_rust::parse(latex).map_err(|e| spanish(e.into()))?;
        let style = if display {
            MathStyle::Display
        } else {
            MathStyle::Text
        };
        let size = Dim::from_i64(SIZE);
        let tree = latex_rust::layout_with_em_size_pt(&ast, font, style, &size).map_err(spanish)?;
        let options = SvgOptions {
            font_size_pt: size,
            color: Color::rgb((color >> 16) as u8, (color >> 8) as u8, color as u8),
            display,
        };
        let image = latex_rust::render_svg_with_metrics(&tree, font, &options).map_err(spanish)?;
        Ok(Formula {
            svg: image.svg,
            width: points(&image.width_pt),
            height: points(&image.height_pt),
            baseline: points(&image.baseline_pt),
        })
    })
}

/// Suelta la fuente leída y lo que guarda el motor. Se vuelve a leer si hace falta.
pub fn forget() {
    READ.with(|read| read.borrow_mut().take());
}

fn points(dim: &latex_rust::Dim) -> f32 {
    dim.to_dec_string().parse().unwrap_or(0.)
}

/// El error del motor, dicho en español y sin jerga de Rust.
fn spanish(error: latex_rust::Error) -> String {
    use latex_rust::{Error, FontError, ParseError};
    match error {
        Error::Parse(e) => match e {
            ParseError::TrailingBackslash => "Sobra una «\\» al final.".into(),
            ParseError::Unknown(name) => format!("No se conoce la orden {}.", command(&name)),
            ParseError::Unsupported(name) => {
                format!("La orden {} todavía no se puede componer.", command(&name))
            }
            ParseError::Malformed(what) => format!("La fórmula está mal escrita: {what}."),
            ParseError::UnmatchedDelimiter => {
                "Falta la pareja de un \\left o de un \\right.".into()
            }
            ParseError::RowBreakOutside => {
                "«\\\\» solo cambia de fila dentro de una matriz, cases o aligned.".into()
            }
            other => format!("La fórmula está mal escrita: {other}."),
        },
        Error::Font(FontError::MissingGlyph { ch }) => {
            format!("La fuente matemática no tiene el carácter «{ch}».")
        }
        Error::Font(_) => "No se pudo leer la fuente matemática.".into(),
        Error::Unsupported { what } => format!("Todavía no se puede componer: {what}."),
        Error::Malformed { what } => format!("La fórmula está mal escrita: {what}."),
        other => format!("No se pudo componer: {other}."),
    }
}

fn command(name: &str) -> String {
    if name.starts_with('\\') {
        name.to_owned()
    } else {
        format!("\\{name}")
    }
}

/// Fórmulas `$…$` de una línea de texto, con sus `$`. Sigue la regla de Pandoc para que
/// los precios no se rompan: tras el `$` que abre no puede haber un espacio, antes del
/// que cierra tampoco, y el que cierra no puede ir seguido de una cifra. `\$` es un
/// dólar escrito, y lo que va entre comillas invertidas es código.
pub fn inline(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'`' => {
                let ticks = bytes[at..].iter().take_while(|&&b| b == b'`').count();
                let fence = &text[at..at + ticks];
                at = match text[at + ticks..].find(fence) {
                    Some(end) => at + ticks + end + ticks,
                    None => at + ticks,
                };
            }
            b'$' if bytes.get(at + 1) == Some(&b'$') => {
                // `$$…$$` dentro de una línea también es una fórmula, en estilo de bloque.
                match text[at + 2..].find("$$") {
                    Some(end) if end > 0 => {
                        found.push(at..at + 2 + end + 2);
                        at += 2 + end + 2;
                    }
                    _ => at += 2,
                }
            }
            b'$' => {
                let opens = bytes.get(at + 1).is_some_and(|b| !b.is_ascii_whitespace());
                match opens.then(|| close(bytes, at + 1)).flatten() {
                    Some(end) => {
                        found.push(at..end + 1);
                        at = end + 1;
                    }
                    None => at += 1,
                }
            }
            _ => at += 1,
        }
    }
    found
}

/// El `$` que cierra la fórmula que empieza en `from`.
fn close(bytes: &[u8], from: usize) -> Option<usize> {
    let mut at = from;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'\n' => return None,
            b'$' => {
                let before = bytes[at - 1];
                let after = bytes.get(at + 1);
                if at > from
                    && !before.is_ascii_whitespace()
                    && !after.is_some_and(u8::is_ascii_digit)
                {
                    return Some(at);
                }
                at += 1;
            }
            _ => at += 1,
        }
    }
    None
}

/// LaTeX de una fórmula hallada por `inline`, sin los `$`, y si es de bloque.
pub fn source(formula: &str) -> (&str, bool) {
    match formula
        .strip_prefix("$$")
        .and_then(|f| f.strip_suffix("$$"))
    {
        Some(inner) => (inner, true),
        None => (
            formula
                .strip_prefix('$')
                .and_then(|f| f.strip_suffix('$'))
                .unwrap_or(formula),
            false,
        ),
    }
}

/// Si un párrafo entero es una fórmula de bloque `$$…$$`, dónde está su LaTeX.
pub fn block(paragraph: &str) -> Option<Range<usize>> {
    let start = paragraph.len() - paragraph.trim_start().len();
    let trimmed = paragraph.trim();
    let inner = trimmed.strip_prefix("$$")?.strip_suffix("$$")?;
    (!inner.trim().is_empty() && !inner.contains("$$")).then(|| start + 2..start + 2 + inner.len())
}

/// Lenguaje del bloque de código que se compone como fórmula.
pub const LANGUAGE: &str = "math";

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<&str> {
        inline(text).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn prices_and_escaped_dollars_are_not_formulas() {
        assert_eq!(found("cuesta $5 y $10"), Vec::<&str>::new());
        assert_eq!(found("de $ 5 a $ 6"), Vec::<&str>::new());
        assert_eq!(found(r"un \$ suelto y $x$"), vec!["$x$"]);
        assert_eq!(found("$x$5"), Vec::<&str>::new());
        assert_eq!(found("`$x$` es código"), Vec::<&str>::new());
    }

    #[test]
    fn inline_and_display_formulas_are_found() {
        assert_eq!(found("sea $a^2+b^2=c^2$ y ya"), vec!["$a^2+b^2=c^2$"]);
        assert_eq!(found("$a$ y $b$"), vec!["$a$", "$b$"]);
        assert_eq!(found(r"$\$5$"), vec![r"$\$5$"]);
        assert_eq!(found("ver $$x$$ aquí"), vec!["$$x$$"]);
        assert_eq!(source("$$x$$"), ("x", true));
        assert_eq!(source("$x$"), ("x", false));
    }

    #[test]
    fn a_paragraph_of_dollars_is_a_block() {
        let text = "$$\n\\int_0^1 x\\,dx\n$$";
        let inner = block(text).unwrap();
        assert_eq!(&text[inner], "\n\\int_0^1 x\\,dx\n");
        assert_eq!(block("$$ $$"), None);
        assert_eq!(block("$$a$$ y $$b$$"), None);
        assert_eq!(block("texto $$a$$"), None);
    }

    #[test]
    fn formulas_compose_with_their_baseline() {
        let f = compose(r"\frac{1}{2}", true, 0x112233).unwrap();
        assert!(f.svg.contains("<svg") && f.svg.contains("#112233"));
        assert!(f.width > 0. && f.height > f.baseline && f.baseline > 0.);
        let inline = compose("x", false, 0).unwrap();
        assert!(inline.height < f.height);
        forget();
        assert!(compose(r"\sum_{i=1}^n i", true, 0).is_ok());
    }

    #[test]
    fn what_is_not_understood_is_said_in_spanish() {
        let unknown = compose(r"\nocomando{x}", false, 0).unwrap_err();
        assert!(unknown.contains("\\nocomando"), "{unknown}");
        assert!(compose(r"\left( x", false, 0).is_err());
        assert_eq!(
            compose("  ", false, 0).unwrap_err(),
            "La fórmula está vacía."
        );
    }

    #[test]
    fn the_battery_composes() {
        for latex in [
            r"e^{i\pi}+1=0",
            r"\sqrt[3]{x^2+y}",
            r"\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}",
            r"\lim_{x\to 0}\frac{\sin x}{x}=1",
            r"\begin{pmatrix}a & b\\ c & d\end{pmatrix}",
            r"\begin{bmatrix}1 & 0\\ 0 & 1\end{bmatrix}",
            r"f(x)=\begin{cases}x & x\ge 0\\ -x & x<0\end{cases}",
            r"\mathbb{R}^n \subseteq \mathcal{F}",
            r"\mathfrak{g} \oplus \mathfrak{h}",
            r"\boldsymbol{\nabla}\cdot\mathbf{E}=\frac{\rho}{\varepsilon_0}",
            r"\operatorname{tr}(AB)=\operatorname{tr}(BA)",
            r"x \xrightarrow{f} y",
            r"\left(\frac{a}{b}\right)^2",
            r"\binom{n}{k}",
            r"\text{si } x>0",
            r"\overbrace{a+b}^{n}",
            r"\oint_C \vec{F}\cdot d\vec{r}",
            r"\color{red}{x}+y",
            r"\begin{aligned} a &= b + c \\ d &= e - f \end{aligned}",
        ] {
            assert!(compose(latex, true, 0).is_ok(), "{latex}");
        }
    }
}

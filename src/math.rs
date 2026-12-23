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

mod markup;
mod notation;
pub use markup::{mathml, omml};
pub use notation::{Notation, VAULT_MACROS, displays, formulas, vault_macros};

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

/// El LaTeX con sus macros puestas, y el primer número de sus ecuaciones.
fn prepared(latex: &str) -> Result<(usize, String), String> {
    let (start, latex) = numbered(latex);
    let expanded = if notation::has_definitions(latex) || notation::uses_builtins(latex) {
        Notation::default().expand(latex)?
    } else {
        latex.to_owned()
    };
    Ok((start, expanded.trim().to_owned()))
}

/// Compone `latex`. `display` es el estilo de bloque: límites encima y debajo, fracciones
/// a tamaño completo. `color` es el de la tinta, en `0xRRGGBB`. Las macros que define la
/// propia fórmula valen para ella; las de la nota y la bóveda las pone antes
/// `Notation::apply`, que también dice desde qué número se cuentan sus ecuaciones.
pub fn compose(latex: &str, display: bool, color: u32) -> Result<Formula, String> {
    use latex_rust::{Color, Dim, MathStyle, NumberingConfig, NumberingState, SvgOptions};
    let defines = notation::has_definitions(numbered(latex).1);
    let (start, latex) = prepared(latex)?;
    let latex = latex.as_str();
    if latex.is_empty() {
        // Una fórmula que solo define macros no se ve.
        if defines {
            return Ok(Formula {
                svg: String::new(),
                width: 0.,
                height: 0.,
                baseline: 0.,
            });
        }
        return Err("La fórmula está vacía.".into());
    }
    READ.with(|read| {
        let mut read = read.borrow_mut();
        if read.is_none() {
            *read = Some(latex_rust::MathFont::from_bytes(FONT).map_err(spanish)?);
        }
        let font = read.as_ref().unwrap();
        let cells = relations_after_ampersands(latex);
        let ast = latex_rust::parse(&cells).map_err(|e| spanish(e.into()))?;
        let style = if display {
            MathStyle::Display
        } else {
            MathStyle::Text
        };
        let size = Dim::from_i64(SIZE);
        let mut numbering = NumberingState::new(NumberingConfig {
            start,
            ..Default::default()
        });
        let tree = latex_rust::layout_with_numbering_and_em_size_pt(
            &ast,
            font,
            style,
            &mut numbering,
            &size,
        )
        .map_err(spanish)?;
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

/// Como hace `amsmath`, una celda de `align` que empieza por una relación (`&= b`) tiene
/// su espacio también a la izquierda. `amsmath` pone un grupo vacío delante, pero el
/// motor lo descarta: se pone el espacio de una relación, `\;`, que mide lo mismo.
fn relations_after_ampersands(latex: &str) -> std::borrow::Cow<'_, str> {
    const RELATIONS: [&str; 18] = [
        "=",
        "<",
        ">",
        ":=",
        "\\le",
        "\\ge",
        "\\ne",
        "\\approx",
        "\\equiv",
        "\\sim",
        "\\to",
        "\\in",
        "\\subset",
        "\\Rightarrow",
        "\\Leftrightarrow",
        "\\iff",
        "\\cong",
        "\\propto",
    ];
    let aligned = ["align", "split", "eqnarray"]
        .iter()
        .any(|env| latex.contains(&format!("{{{env}")));
    if !aligned || !latex.contains('&') {
        return std::borrow::Cow::Borrowed(latex);
    }
    let mut out = String::with_capacity(latex.len() + 16);
    let mut escaped = false;
    for (i, c) in latex.char_indices() {
        out.push(c);
        if c == '&' && !escaped {
            let next = latex[i + 1..].trim_start();
            if RELATIONS.iter().any(|r| next.starts_with(r)) {
                out.push_str("\\;");
            }
        }
        escaped = c == '\\' && !escaped;
    }
    std::borrow::Cow::Owned(out)
}

/// El primer número de las ecuaciones, si `Notation::apply` lo puso delante, y el LaTeX.
fn numbered(latex: &str) -> (usize, &str) {
    let mark = notation::START;
    let found = latex.strip_prefix(mark).and_then(|rest| {
        let (number, rest) = rest.split_once(mark)?;
        Some((number.parse().ok()?, rest))
    });
    found.unwrap_or((1, latex))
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

    /// Cien fórmulas de libros y de la documentación de AMS. Todas tienen que componerse:
    /// la que deja de hacerlo es una regresión.
    const BATTERY: &[&str] = &[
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
        r"x = \frac{-b \pm \sqrt{b^2-4ac}}{2a}",
        r"\sum_{i=1}^{n} i = \frac{n(n+1)}{2}",
        r"\prod_{p\text{ primo}} \frac{1}{1-p^{-s}} = \zeta(s)",
        r"\frac{d}{dx}\left( \int_{a}^{x} f(t)\,dt \right) = f(x)",
        r"\nabla \times \mathbf{B} = \mu_0 \mathbf{J} + \mu_0\varepsilon_0 \frac{\partial \mathbf{E}}{\partial t}",
        r"\hat{H}\psi = E\psi",
        r"i\hbar\frac{\partial}{\partial t}\Psi = \hat{H}\Psi",
        r"\langle \phi | \psi \rangle",
        r"\|x\|_2 = \sqrt{\sum_i x_i^2}",
        r"|x| = \begin{cases} x & x \geq 0 \\ -x & \text{en otro caso} \end{cases}",
        r"\det\begin{vmatrix} a & b \\ c & d \end{vmatrix} = ad - bc",
        r"\begin{Vmatrix} x \end{Vmatrix}",
        r"\begin{Bmatrix} 1 & 2 \\ 3 & 4 \end{Bmatrix}",
        r"\begin{matrix} a & b \\ c & d \end{matrix}",
        r"A = \begin{pmatrix} a_{11} & \cdots & a_{1n} \\ \vdots & \ddots & \vdots \\ a_{m1} & \cdots & a_{mn} \end{pmatrix}",
        r"\begin{array}{c|c} 1 & 2 \\ \hline 3 & 4 \end{array}",
        r"\begin{gathered} a = b \\ c = d \end{gathered}",
        r"\begin{split} a &= b \\ &= c \end{split}",
        r"\begin{align} x &= 1 \\ y &= 2 \end{align}",
        r"\begin{equation} E = mc^2 \end{equation}",
        r"\begin{gather} a \\ b \end{gather}",
        r"\begin{multline} a + b + c \\ + d + e \end{multline}",
        r"x^{2^{3}}",
        r"a_{i_{j}}",
        r"{}^{14}_{6}\mathrm{C}",
        r"\frac{1}{1+\frac{1}{1+\frac{1}{x}}}",
        r"\dfrac{a}{b} + \tfrac{c}{d}",
        r"\cfrac{1}{1+\cfrac{1}{2}}",
        r"\sqrt{\sqrt{\sqrt{x}}}",
        r"\overline{z} = a - bi",
        r"\underline{x}",
        r"\widehat{abc} + \widetilde{xyz}",
        r"\dot{x} + \ddot{y}",
        r"\bar{x} + \tilde{y} + \check{z} + \breve{w} + \acute{a} + \grave{b}",
        r"\overrightarrow{AB} + \overleftarrow{CD}",
        r"\underbrace{1+\cdots+1}_{n}",
        r"\stackrel{\text{def}}{=}",
        r"\overset{!}{=} \quad \underset{x}{\max}",
        r"\xleftarrow[abajo]{arriba}",
        r"A \Rightarrow B \Leftrightarrow C \to D \mapsto E",
        r"\forall \varepsilon > 0\ \exists \delta > 0",
        r"\neg (p \land q) \equiv \neg p \lor \neg q",
        r"A \cup B \cap C \setminus D",
        r"\emptyset \subset A \subsetneq B",
        r"x \in \mathbb{N} \notin \mathbb{Q}",
        r"a \leq b \geq c \neq d \approx e \sim f \simeq g \cong h",
        r"a \ll b \gg c \prec d \succ e",
        r"\alpha\beta\gamma\delta\epsilon\zeta\eta\theta\iota\kappa\lambda\mu",
        r"\nu\xi\pi\rho\sigma\tau\upsilon\phi\chi\psi\omega",
        r"\Gamma\Delta\Theta\Lambda\Xi\Pi\Sigma\Upsilon\Phi\Psi\Omega",
        r"\varphi \vartheta \varrho \varsigma \varpi",
        r"\aleph_0 < 2^{\aleph_0}",
        r"\infty \partial \nabla \hbar \ell \wp \Re \Im",
        r"\int\!\!\int_D f\,dA = \iint_D f\,dA",
        r"\iiint_V \rho\,dV",
        r"\bigcup_{i=1}^\infty A_i \quad \bigcap_{i} B_i",
        r"\bigoplus_{k} V_k \otimes W",
        r"\coprod_{i} X_i",
        r"\limsup_{n\to\infty} a_n \quad \liminf_{n} b_n",
        r"\sup_{x \in S} f(x) \quad \inf_x g(x)",
        r"\max_{1\le i\le n} x_i \quad \min_i y_i",
        r"\arg\max_{\theta} L(\theta)",
        r"\log_2 n + \ln x + \exp(x) + \sin^2\theta + \cos^2\theta = 1 + \log_2 n + \ln x + \exp x",
        r"\tan\alpha \cot\beta \sec\gamma \csc\delta \arcsin x \arccos y \arctan z",
        r"\sinh x \cosh y \tanh z",
        r"\gcd(a,b) \cdot \operatorname{lcm}(a,b) = ab",
        r"a \equiv b \pmod{n}",
        r"a \bmod b",
        r"\Pr(A \mid B) = \frac{\Pr(B \mid A)\Pr(A)}{\Pr(B)}",
        r"\mathbb{E}[X] = \sum_x x\,p(x)",
        r"\mathrm{Var}(X) = \mathbb{E}[X^2] - (\mathbb{E}[X])^2",
        r"f(x) = \frac{1}{\sigma\sqrt{2\pi}} e^{-\frac{(x-\mu)^2}{2\sigma^2}}",
        r"\left\{ x \in \mathbb{R} : x^2 < 2 \right\}",
        r"\left\langle u, v \right\rangle",
        r"\left\lfloor x \right\rfloor + \left\lceil y \right\rceil",
        r"\bigl( \Bigl( \biggl( \Biggl( x \Biggr) \biggr) \Bigr) \bigr)",
        r"\left. \frac{df}{dx} \right|_{x=0}",
        r"\mathbf{v} = v_x\,\mathbf{i} + v_y\,\mathbf{j}",
        r"\mathit{velocidad} \mathsf{sans} \mathtt{mono}",
        r"\textbf{negrita} \textit{cursiva}",
        r"a\,b\:c\;d\quad e\qquad f\!g",
        r"\phantom{x} y \hphantom{z}",
        r"\cancel{x} + \bcancel{y}",
        r"\boxed{E = mc^2}",
        r"\colorbox{yellow}{x}",
        r"\textcolor{blue}{y}",
        r"\substack{0 \le i \le m \\ 0 < j < n}",
        r"\sum_{\substack{i<n \\ i \text{ par}}} i",
        r"\lim_{h \to 0} \frac{f(x+h)-f(x)}{h}",
        r"\frac{\partial^2 u}{\partial t^2} = c^2 \nabla^2 u",
        r"\oint_{\partial \Sigma} \mathbf{E} \cdot d\boldsymbol{\ell} = -\frac{d}{dt}\iint_\Sigma \mathbf{B}\cdot d\mathbf{S}",
        r"e = \lim_{n\to\infty} \left(1+\frac{1}{n}\right)^n",
        r"\zeta(s) = \sum_{n=1}^\infty \frac{1}{n^s}",
        r"\Gamma(z) = \int_0^\infty t^{z-1}e^{-t}\,dt",
        r"\begin{pmatrix} n \\ k \end{pmatrix} = \frac{n!}{k!(n-k)!}",
        r"x \dots y \ldots z \cdots w",
        r"a' + b'' + f'(x)",
        r"\mathbb{1}_{A}",
        r"\top \bot \vdash \models",
        r"\uparrow \downarrow \Uparrow \Downarrow \leftrightarrow \longrightarrow",
        r"\circ \bullet \star \ast \dagger \ddagger",
        r"\triangle \square \diamond \angle",
        r"\%\ \$\ \#\ \&\ \_\ \{\ \}",
    ];

    #[test]
    fn the_battery_composes() {
        assert!(BATTERY.len() >= 100, "{}", BATTERY.len());
        let failed: Vec<_> = BATTERY
            .iter()
            .filter_map(|latex| {
                compose(latex, true, 0)
                    .err()
                    .map(|e| format!("{latex}: {e}"))
            })
            .collect();
        assert!(failed.is_empty(), "{failed:#?}");
    }

    #[test]
    fn a_relation_in_an_align_cell_keeps_its_space() {
        let cells = relations_after_ampersands(r"\begin{align}a &= b \\ c &\le d \& e\end{align}");
        assert_eq!(
            cells,
            r"\begin{align}a &\;= b \\ c &\;\le d \& e\end{align}"
        );
        // En una matriz, `&` separa columnas y no se toca.
        assert_eq!(
            relations_after_ampersands(r"\begin{pmatrix}a&=\end{pmatrix}"),
            r"\begin{pmatrix}a&=\end{pmatrix}"
        );
    }

    #[test]
    fn macros_and_numbers_reach_the_engine() {
        // Las macros que define la fórmula valen para ella; si solo define, no se ve.
        let own = compose(r"\newcommand{\R}{\mathbb{R}} \R^n", false, 0).unwrap();
        assert!(own.width > 0.);
        let only = compose(r"\newcommand{\R}{\mathbb{R}}", false, 0).unwrap();
        assert_eq!(only.width, 0.);
        // El motor no pone límites debajo de un operador propio: van al lado.
        assert!(
            compose(
                r"\DeclareMathOperator*{\argmax}{arg\,max} \argmax_x f",
                true,
                0
            )
            .is_ok()
        );
        // El número que pone `Notation::apply` sale en la ecuación: el 12 es más ancho que el 1.
        let one = compose(r"\begin{equation}x\end{equation}", true, 0).unwrap();
        let twelve = compose("\u{1}12\u{1}\\begin{equation}x\\end{equation}", true, 0).unwrap();
        assert!(twelve.width > one.width);
    }
}

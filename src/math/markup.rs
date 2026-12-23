//! Una fórmula como ecuación de Word (OMML), que se puede editar, y como MathML, que leen los
//! lectores de pantalla y copian otros programas. Parte del mismo árbol que compone la imagen.
//! Lo que no tenga un equivalente fiel no se aproxima: no hay traducción y se queda la imagen.
use super::prepared;
use latex_rust::{
    AccentKind, AtomKind, ColSpec, Delimiter, EnvRow, EqNumber, IntegralKind, MathNode,
    MatrixStyle, SpaceKind, TextItem, TextRun, TextStyle, glyph_char, styled_char,
};
use std::fmt::Write;

const DEEP: usize = 60;

#[derive(Debug, PartialEq)]
enum Part {
    Row(Vec<Part>),
    /// Variables y números; `true` si van rectos.
    Letters(String, bool),
    Sign(String),
    Text(String),
    /// En cuadratines.
    Space(f32),
    Frac(Box<Part>, Box<Part>),
    Root(Option<Box<Part>>, Box<Part>),
    Script(Box<Part>, Option<Box<Part>>, Option<Box<Part>>),
    /// Debajo y encima.
    Stack(Box<Part>, Option<Box<Part>>, Option<Box<Part>>),
    /// Sumas, integrales…: signo, desde, hasta, lo que abarca y si los límites van al lado.
    Big(char, Option<Box<Part>>, Option<Box<Part>>, Box<Part>, bool),
    Accent(Box<Part>, char),
    /// Una raya entera, encima si es `true`.
    Bar(Box<Part>, bool),
    /// Una llave o flecha a todo lo ancho, encima si es `true`.
    Group(Box<Part>, char, bool),
    Fence(Option<char>, Box<Part>, Option<char>),
    Table(Vec<Vec<Part>>, Vec<char>),
    Boxed(Box<Part>),
}

fn read(latex: &str) -> Option<Part> {
    let (start, latex) = prepared(latex).ok()?;
    let tree = latex_rust::parse(&latex).ok()?;
    Reader { next: start }.node(&tree, 0)
}

/// La ecuación de Word, sin el párrafo. Solo si se puede decir todo.
pub fn omml(latex: &str, display: bool) -> Option<String> {
    let mut out = String::new();
    word(&read(latex)?, &mut out);
    Some(if display {
        format!("<m:oMathPara><m:oMath>{out}</m:oMath></m:oMathPara>")
    } else {
        format!("<m:oMath>{out}</m:oMath>")
    })
}

/// La fórmula en MathML, con su LaTeX dentro.
pub fn mathml(latex: &str, source: &str, display: bool) -> Option<String> {
    let mut out = String::new();
    web(&read(latex)?, &mut out);
    let block = if display { " display=\"block\"" } else { "" };
    Some(format!(
        "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"{block}><semantics><mrow>{out}</mrow>\
<annotation encoding=\"application/x-tex\">{}</annotation></semantics></math>",
        crate::export::escape(source)
    ))
}

struct Reader {
    next: usize,
}

fn row(mut parts: Vec<Part>) -> Part {
    match parts.len() {
        1 => parts.remove(0),
        _ => Part::Row(parts),
    }
}

/// Los signos que se leen como letra: el resto son operadores.
fn letter(c: char) -> bool {
    c.is_alphanumeric() || "∞∂∇ℏℓ℘ℜℑℵ∅∅ıȷ".contains(c)
}

fn upright(c: char) -> bool {
    // Como en LaTeX: las cifras y las griegas mayúsculas van rectas.
    !c.is_alphabetic() || ('Α'..='Ω').contains(&c) || !c.is_ascii() && !('α'..='ω').contains(&c)
}

impl Reader {
    fn some(&mut self, node: &Option<Box<MathNode>>, deep: usize) -> Option<Option<Box<Part>>> {
        match node {
            Some(node) => self.boxed(node, deep).map(Some),
            None => Some(None),
        }
    }

    fn boxed(&mut self, node: &MathNode, deep: usize) -> Option<Box<Part>> {
        self.node(node, deep).map(Box::new)
    }

    fn node(&mut self, node: &MathNode, deep: usize) -> Option<Part> {
        if deep > DEEP {
            return None;
        }
        let deep = deep + 1;
        Some(match node {
            MathNode::Atom(c, _) if letter(*c) => Part::Letters(c.to_string(), upright(*c)),
            MathNode::Atom('-', _) => Part::Sign("−".into()),
            MathNode::Atom(c, _) => Part::Sign(c.to_string()),
            MathNode::Symbol(name) => self.symbol(name)?,
            MathNode::Operator(name, _) => match glyph_char(name) {
                Some(c) => Part::Sign(c.to_string()),
                None => Part::Letters(name.clone(), true),
            },
            MathNode::Row(nodes) => self.row(nodes, deep)?,
            MathNode::Fraction(_, a, b) => Part::Frac(self.boxed(a, deep)?, self.boxed(b, deep)?),
            MathNode::Radical(index, body) => {
                Part::Root(self.some(index, deep)?, self.boxed(body, deep)?)
            }
            MathNode::Superscript(base, up) => match self.big(base, None, Some(up), &[], deep)? {
                Some(big) => big,
                None => Part::Script(self.boxed(base, deep)?, None, Some(self.boxed(up, deep)?)),
            },
            MathNode::Subscript(base, low) => match self.big(base, Some(low), None, &[], deep)? {
                Some(big) => big,
                None => Part::Script(self.boxed(base, deep)?, Some(self.boxed(low, deep)?), None),
            },
            MathNode::SubSup(base, low, up) => {
                match self.big(base, Some(low), Some(up), &[], deep)? {
                    Some(big) => big,
                    None => Part::Script(
                        self.boxed(base, deep)?,
                        Some(self.boxed(low, deep)?),
                        Some(self.boxed(up, deep)?),
                    ),
                }
            }
            MathNode::Sum(..) | MathNode::Product(..) | MathNode::Integral(..) => {
                self.big(node, None, None, &[], deep)??
            }
            MathNode::Limit(under) => {
                let base = Box::new(Part::Letters("lim".into(), true));
                match self.some(under, deep)? {
                    None => *base,
                    under => Part::Stack(base, under, None),
                }
            }
            MathNode::Delimited(open, body, close) => {
                Part::Fence(fence(open)?, self.boxed(body, deep)?, fence(close)?)
            }
            MathNode::SizedDelim(mark, _, _) => {
                Part::Sign(fence(mark)?.map(String::from).unwrap_or_default())
            }
            MathNode::OverUnder(base, over, under) => Part::Stack(
                self.boxed(base, deep)?,
                self.some(under, deep)?,
                self.some(over, deep)?,
            ),
            MathNode::Accent(base, kind) => self.accent(base, *kind, deep)?,
            MathNode::Text(run, style) => self.text(run, *style, deep)?,
            MathNode::Space(kind) => Part::Space(match kind {
                SpaceKind::Thin => 0.167,
                SpaceKind::Medium => 0.222,
                SpaceKind::Thick => 0.278,
                SpaceKind::NegThin => 0.,
                SpaceKind::Quad => 1.,
                SpaceKind::Qquad => 2.,
                SpaceKind::ControlSpace => 0.25,
                SpaceKind::Hspace(_) => return None,
            }),
            MathNode::Matrix(style, columns, rows) => self.matrix(*style, columns, rows, deep)?,
            MathNode::Substack(rows) => {
                let rows: Option<Vec<_>> = rows
                    .iter()
                    .map(|r| self.node(r, deep).map(|p| vec![p]))
                    .collect();
                Part::Table(rows?, vec!['c'])
            }
            MathNode::Label(_) | MathNode::NoNumber => Part::Row(vec![]),
            // Colores, cajas, huecos medidos y referencias: solo la imagen los dice bien.
            _ => return None,
        })
    }

    fn row(&mut self, nodes: &[MathNode], deep: usize) -> Option<Part> {
        let mut out: Vec<Part> = Vec::new();
        let mut at = 0;
        while let Some(node) = nodes.get(at) {
            at += 1;
            // Una suma abarca lo que la sigue, hasta la próxima relación o coma.
            let rest = &nodes[at..];
            let far = rest.iter().position(ends).unwrap_or(rest.len());
            let (base, low, up) = match node {
                MathNode::Subscript(base, low) => (&**base, Some(&**low), None),
                MathNode::Superscript(base, up) => (&**base, None, Some(&**up)),
                MathNode::SubSup(base, low, up) => (&**base, Some(&**low), Some(&**up)),
                node => (node, None, None),
            };
            if let Some(big) = self.big(base, low, up, &rest[..far], deep)? {
                out.push(big);
                at += far;
                continue;
            }
            let part = self.node(node, deep)?;
            // «12.5» es un número, no cuatro signos.
            let digit = |c: char| c.is_ascii_digit() || c == '.' || c == ',';
            if let (Some(Part::Letters(before, true)), Some(c)) = (out.last_mut(), single(&part))
                && before.chars().all(digit)
                && (c.is_ascii_digit()
                    || matches!(c, '.' | ',')
                        && matches!(nodes.get(at), Some(MathNode::Atom(d, _)) if d.is_ascii_digit()))
            {
                before.push(c);
                continue;
            }
            out.push(part);
        }
        Some(row(out))
    }

    /// Un signo grande con sus límites, y `rest` como lo que abarca. Nada si `base` no lo es.
    fn big(
        &mut self,
        base: &MathNode,
        low: Option<&MathNode>,
        up: Option<&MathNode>,
        rest: &[MathNode],
        deep: usize,
    ) -> Option<Option<Part>> {
        let (sign, own_low, own_up, side) = match base {
            MathNode::Sum(a, b) => ('∑', a, b, false),
            MathNode::Product(a, b) => ('∏', a, b, false),
            MathNode::Integral(kind, a, b) => {
                let sign = match kind {
                    IntegralKind::Int => '∫',
                    IntegralKind::Iint => '∬',
                    IntegralKind::Iiint => '∭',
                    IntegralKind::Oint => '∮',
                    IntegralKind::Oiint => '∯',
                };
                (sign, a, b, true)
            }
            MathNode::Operator(name, true) if glyph_char(name).is_some() => {
                (glyph_char(name)?, &None, &None, false)
            }
            _ => return Some(None),
        };
        let mut limit = |node: Option<&MathNode>| match node {
            Some(node) => self.boxed(node, deep).map(Some),
            None => Some(None),
        };
        let low = limit(low.or(own_low.as_deref()))?;
        let up = limit(up.or(own_up.as_deref()))?;
        let body = Box::new(self.row(rest, deep + 1)?);
        Some(Some(Part::Big(sign, low, up, body, side)))
    }

    fn symbol(&self, name: &str) -> Option<Part> {
        if name == "neq" {
            return Some(Part::Sign("≠".into()));
        }
        let c = glyph_char(name)?;
        Some(if letter(c) {
            Part::Letters(c.to_string(), upright(c))
        } else {
            Part::Sign(c.to_string())
        })
    }

    fn accent(&mut self, base: &MathNode, kind: AccentKind, deep: usize) -> Option<Part> {
        let body = self.boxed(base, deep)?;
        let mark = match kind {
            AccentKind::Hat | AccentKind::WideHat => '\u{302}',
            AccentKind::Check => '\u{30c}',
            AccentKind::Breve => '\u{306}',
            AccentKind::Acute => '\u{301}',
            AccentKind::Grave => '\u{300}',
            AccentKind::Tilde | AccentKind::WideTilde => '\u{303}',
            AccentKind::Vec | AccentKind::Overrightarrow => '\u{20d7}',
            AccentKind::Overleftarrow => '\u{20d6}',
            AccentKind::Overleftrightarrow => '\u{20e1}',
            AccentKind::Dot => '\u{307}',
            AccentKind::Ddot => '\u{308}',
            AccentKind::Dddot => '\u{20db}',
            AccentKind::Ddddot => '\u{20dc}',
            AccentKind::Ring => '\u{30a}',
            _ => '\0',
        };
        if mark != '\0' {
            return Some(Part::Accent(body, mark));
        }
        Some(match kind {
            AccentKind::Bar | AccentKind::Overline => Part::Bar(body, true),
            AccentKind::Underline => Part::Bar(body, false),
            AccentKind::Overbrace => Part::Group(body, '⏞', true),
            AccentKind::Underbrace => Part::Group(body, '⏟', false),
            AccentKind::Boxed => Part::Boxed(body),
            AccentKind::Not => match *body {
                Part::Sign(sign) if sign.chars().count() == 1 => Part::Sign(match sign.as_str() {
                    "=" => "≠".into(),
                    "∈" => "∉".into(),
                    "≡" => "≢".into(),
                    "⊂" => "⊄".into(),
                    "∃" => "∄".into(),
                    "<" => "≮".into(),
                    ">" => "≯".into(),
                    other => format!("{other}\u{338}"),
                }),
                _ => return None,
            },
            _ => return None,
        })
    }

    fn text(&mut self, run: &TextRun, style: TextStyle, deep: usize) -> Option<Part> {
        let mut parts: Vec<Part> = Vec::new();
        let words = matches!(style, TextStyle::Text);
        for item in run.items() {
            let piece = match item {
                TextItem::Str(text) if words => text.clone(),
                TextItem::Str(text) => text.chars().map(|c| styled_char(c, style)).collect(),
                TextItem::Space | TextItem::ControlSpace => " ".into(),
                TextItem::NoBreakSpace => "\u{a0}".into(),
                TextItem::Symbol(name) => styled_char(glyph_char(name)?, style).to_string(),
                TextItem::Nested(style, run) => {
                    parts.push(self.text(run, *style, deep + 1).filter(|_| deep < DEEP)?);
                    continue;
                }
                TextItem::Math(node) => {
                    parts.push(self.node(node, deep)?);
                    continue;
                }
            };
            match parts.last_mut() {
                Some(Part::Text(before)) if words => before.push_str(&piece),
                Some(Part::Letters(before, _)) if !words => before.push_str(&piece),
                _ if words => parts.push(Part::Text(piece)),
                _ => parts.push(Part::Letters(piece, true)),
            }
        }
        Some(row(parts))
    }

    fn matrix(
        &mut self,
        style: MatrixStyle,
        columns: &[ColSpec],
        rows: &[EnvRow],
        deep: usize,
    ) -> Option<Part> {
        let numbered = matches!(
            style,
            MatrixStyle::Align
                | MatrixStyle::Gather
                | MatrixStyle::Equation
                | MatrixStyle::Multline
        );
        let mut table: Vec<Vec<Part>> = Vec::new();
        let mut marks: Vec<Option<Part>> = Vec::new();
        for (i, line) in rows.iter().enumerate() {
            // Las rayas y los textos entre filas no tienen sitio en la tabla de una ecuación.
            let EnvRow::Cells { cells, number, .. } = line else {
                return None;
            };
            let mut out = Vec::new();
            for cell in cells {
                out.push(self.node(cell, deep)?);
            }
            // De un `multline` solo se numera el final.
            let counts = numbered && (style != MatrixStyle::Multline || i + 1 == rows.len());
            marks.push(match number {
                EqNumber::Default if counts => {
                    self.next += 1;
                    Some(Part::Text(format!("({})", self.next - 1)))
                }
                EqNumber::Tag { star, body } => {
                    let body = self.node(body, deep)?;
                    Some(if *star {
                        body
                    } else {
                        let side = |c: &str| Part::Text(c.into());
                        Part::Row(vec![side("("), body, side(")")])
                    })
                }
                _ => None,
            });
            table.push(out);
        }
        let wide = table.iter().map(Vec::len).max().unwrap_or(0);
        if wide == 0 {
            return None;
        }
        let paired = matches!(
            style,
            MatrixStyle::Align | MatrixStyle::Aligned | MatrixStyle::Split
        );
        let mut sides: Vec<char> = (0..wide)
            .map(|i| match style {
                _ if paired && i % 2 == 0 => 'r',
                MatrixStyle::Cases => 'l',
                _ if paired => 'l',
                _ => 'c',
            })
            .collect();
        if columns.contains(&ColSpec::VRule) {
            return None;
        }
        for (side, column) in sides.iter_mut().zip(columns) {
            *side = match column {
                ColSpec::Left => 'l',
                ColSpec::Right => 'r',
                _ => 'c',
            };
        }
        let any = marks.iter().any(Option::is_some);
        for (line, mark) in table.iter_mut().zip(marks) {
            line.resize_with(wide, || Part::Row(vec![]));
            if any {
                let mark = mark.unwrap_or(Part::Row(vec![]));
                line.push(Part::Row(vec![Part::Space(2.), mark]));
            }
        }
        if any {
            sides.push('r');
        }
        let body = if table.len() == 1 && !matches!(style, MatrixStyle::Array) && (any || paired) {
            Part::Row(table.remove(0))
        } else {
            Part::Table(table, sides)
        };
        let (open, close) = match style {
            MatrixStyle::Pmatrix => ('(', Some(')')),
            MatrixStyle::Bmatrix => ('[', Some(']')),
            MatrixStyle::BBmatrix => ('{', Some('}')),
            MatrixStyle::Vmatrix => ('|', Some('|')),
            MatrixStyle::VVmatrix => ('‖', Some('‖')),
            MatrixStyle::Cases => ('{', None),
            _ => return Some(body),
        };
        Some(Part::Fence(Some(open), Box::new(body), close))
    }
}

fn single(part: &Part) -> Option<char> {
    match part {
        Part::Letters(text, _) | Part::Sign(text) => {
            let mut chars = text.chars();
            chars.next().filter(|_| chars.next().is_none())
        }
        _ => None,
    }
}

/// Dónde deja de abarcar una suma.
fn ends(node: &MathNode) -> bool {
    match node {
        MathNode::Atom(_, kind) => {
            matches!(kind, AtomKind::Rel | AtomKind::Punct | AtomKind::Close)
        }
        MathNode::Symbol(name) => {
            matches!(
                latex_rust::symbol_atom_kind(name),
                AtomKind::Rel | AtomKind::Close
            ) || name == "neq"
        }
        MathNode::Space(SpaceKind::Quad | SpaceKind::Qquad) => true,
        MathNode::SizedDelim(_, _, kind) => *kind == AtomKind::Close,
        MathNode::OverUnder(base, ..) | MathNode::Accent(base, AccentKind::Not) => ends(base),
        _ => false,
    }
}

fn fence(mark: &Delimiter) -> Option<Option<char>> {
    match mark {
        Delimiter::Empty => Some(None),
        Delimiter::Char(c) => Some(Some(*c)),
        Delimiter::Named(name) => glyph_char(name).map(Some),
    }
}

fn run(out: &mut String, text: &str, upright: bool) {
    let style = if upright {
        "<m:rPr><m:sty m:val=\"p\"/></m:rPr>"
    } else {
        ""
    };
    let _ = write!(
        out,
        "<m:r>{style}<w:rPr><w:rFonts w:ascii=\"Cambria Math\" w:hAnsi=\"Cambria Math\"/></w:rPr>\
<m:t xml:space=\"preserve\">{}</m:t></m:r>",
        crate::export::escape(text)
    );
}

/// Escribe `<m:tag>…</m:tag>` con la parte dentro.
fn inside(out: &mut String, tag: &str, part: &Part) {
    let _ = write!(out, "<m:{tag}>");
    word(part, out);
    let _ = write!(out, "</m:{tag}>");
}

fn word(part: &Part, out: &mut String) {
    match part {
        Part::Row(parts) => parts.iter().for_each(|p| word(p, out)),
        Part::Letters(text, upright) => run(out, text, *upright),
        Part::Sign(text) => run(out, text, true),
        Part::Text(text) => {
            let _ = write!(
                out,
                "<m:r><m:rPr><m:nor/></m:rPr><m:t xml:space=\"preserve\">{}</m:t></m:r>",
                crate::export::escape(text)
            );
        }
        Part::Space(wide) => {
            // Word no mide huecos en una ecuación: tiene espacios de varios anchos.
            let space = match wide {
                w if *w <= 0. => return,
                w if *w < 0.2 => "\u{2009}",
                w if *w < 0.25 => "\u{205f}",
                w if *w < 0.5 => "\u{2004}",
                w if *w < 1.5 => "\u{2003}",
                _ => "\u{2003}\u{2003}",
            };
            run(out, space, true);
        }
        Part::Frac(a, b) => {
            out.push_str("<m:f>");
            inside(out, "num", a);
            inside(out, "den", b);
            out.push_str("</m:f>");
        }
        Part::Root(index, body) => {
            out.push_str("<m:rad>");
            match index {
                Some(index) => inside(out, "deg", index),
                None => out.push_str("<m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/>"),
            }
            inside(out, "e", body);
            out.push_str("</m:rad>");
        }
        Part::Script(base, low, up) => {
            let tag = match (low, up) {
                (Some(_), Some(_)) => "sSubSup",
                (Some(_), None) => "sSub",
                _ => "sSup",
            };
            let _ = write!(out, "<m:{tag}>");
            inside(out, "e", base);
            if let Some(low) = low {
                inside(out, "sub", low);
            }
            if let Some(up) = up {
                inside(out, "sup", up);
            }
            let _ = write!(out, "</m:{tag}>");
        }
        Part::Stack(base, under, over) => {
            if over.is_some() {
                out.push_str("<m:limUpp><m:e>");
            }
            if let Some(under) = under {
                out.push_str("<m:limLow>");
                inside(out, "e", base);
                inside(out, "lim", under);
                out.push_str("</m:limLow>");
            } else {
                word(base, out);
            }
            if let Some(over) = over {
                out.push_str("</m:e>");
                inside(out, "lim", over);
                out.push_str("</m:limUpp>");
            }
        }
        Part::Big(sign, low, up, body, side) => {
            let place = if *side { "subSup" } else { "undOvr" };
            let hide = |tag: &str, limit: &Option<Box<Part>>| match limit {
                Some(_) => String::new(),
                None => format!("<m:{tag}Hide m:val=\"1\"/>"),
            };
            let _ = write!(
                out,
                "<m:nary><m:naryPr><m:chr m:val=\"{sign}\"/><m:limLoc m:val=\"{place}\"/>{}{}\
</m:naryPr>",
                hide("sub", low),
                hide("sup", up)
            );
            for (tag, limit) in [("sub", low), ("sup", up)] {
                match limit {
                    Some(limit) => inside(out, tag, limit),
                    None => {
                        let _ = write!(out, "<m:{tag}/>");
                    }
                }
            }
            inside(out, "e", body);
            out.push_str("</m:nary>");
        }
        Part::Accent(base, mark) => {
            let _ = write!(out, "<m:acc><m:accPr><m:chr m:val=\"{mark}\"/></m:accPr>");
            inside(out, "e", base);
            out.push_str("</m:acc>");
        }
        Part::Bar(base, top) => {
            let place = if *top { "top" } else { "bot" };
            let _ = write!(out, "<m:bar><m:barPr><m:pos m:val=\"{place}\"/></m:barPr>");
            inside(out, "e", base);
            out.push_str("</m:bar>");
        }
        Part::Group(base, mark, top) => {
            let (place, other) = if *top { ("top", "bot") } else { ("bot", "top") };
            let _ = write!(
                out,
                "<m:groupChr><m:groupChrPr><m:chr m:val=\"{mark}\"/><m:pos m:val=\"{place}\"/>\
<m:vertJc m:val=\"{other}\"/></m:groupChrPr>"
            );
            inside(out, "e", base);
            out.push_str("</m:groupChr>");
        }
        Part::Fence(open, body, close) => {
            let side = |c: &Option<char>| c.map(|c| crate::export::escape(&c.to_string()));
            let _ = write!(
                out,
                "<m:d><m:dPr><m:begChr m:val=\"{}\"/><m:endChr m:val=\"{}\"/></m:dPr>",
                side(open).unwrap_or_default(),
                side(close).unwrap_or_default()
            );
            inside(out, "e", body);
            out.push_str("</m:d>");
        }
        Part::Table(rows, sides) => {
            out.push_str("<m:m><m:mPr><m:mcs>");
            for side in sides {
                let side = match side {
                    'l' => "left",
                    'r' => "right",
                    _ => "center",
                };
                let _ = write!(
                    out,
                    "<m:mc><m:mcPr><m:count m:val=\"1\"/><m:mcJc m:val=\"{side}\"/></m:mcPr></m:mc>"
                );
            }
            out.push_str("</m:mcs></m:mPr>");
            for row in rows {
                out.push_str("<m:mr>");
                row.iter().for_each(|cell| inside(out, "e", cell));
                out.push_str("</m:mr>");
            }
            out.push_str("</m:m>");
        }
        Part::Boxed(body) => {
            out.push_str("<m:borderBox>");
            inside(out, "e", body);
            out.push_str("</m:borderBox>");
        }
    }
}

fn mrow(out: &mut String, part: &Part) {
    out.push_str("<mrow>");
    web(part, out);
    out.push_str("</mrow>");
}

fn web(part: &Part, out: &mut String) {
    let escape = |text: &str| crate::export::escape(text);
    // Sus hijos cuentan por posición: cada uno va en su grupo.
    let tagged = |out: &mut String, tag: &str, parts: &[&Part]| {
        let _ = write!(out, "<{tag}>");
        parts.iter().for_each(|p| mrow(out, p));
        let _ = write!(out, "</{tag}>");
    };
    match part {
        Part::Row(parts) => parts.iter().for_each(|p| web(p, out)),
        Part::Letters(text, upright) => {
            let number = text
                .chars()
                .all(|c| c.is_ascii_digit() || c == '.' || c == ',');
            let _ = match (number, *upright && text.chars().count() == 1) {
                (true, _) => write!(out, "<mn>{}</mn>", escape(text)),
                (_, true) => write!(out, "<mi mathvariant=\"normal\">{}</mi>", escape(text)),
                _ => write!(out, "<mi>{}</mi>", escape(text)),
            };
        }
        Part::Sign(text) => {
            let _ = write!(out, "<mo>{}</mo>", escape(text));
        }
        Part::Text(text) => {
            // Los espacios de los bordes se perderían.
            let _ = write!(
                out,
                "<mtext>{}</mtext>",
                escape(&text.replace(' ', "\u{a0}"))
            );
        }
        Part::Space(wide) => {
            let _ = write!(out, "<mspace width=\"{wide}em\"/>");
        }
        Part::Frac(a, b) => tagged(out, "mfrac", &[a, b]),
        Part::Root(Some(index), body) => tagged(out, "mroot", &[body, index]),
        Part::Root(None, body) => tagged(out, "msqrt", &[body]),
        Part::Script(base, low, up) => match (low, up) {
            (Some(low), Some(up)) => tagged(out, "msubsup", &[base, low, up]),
            (Some(low), None) => tagged(out, "msub", &[base, low]),
            (None, Some(up)) => tagged(out, "msup", &[base, up]),
            _ => web(base, out),
        },
        Part::Stack(base, under, over) => match (under, over) {
            (Some(under), Some(over)) => tagged(out, "munderover", &[base, under, over]),
            (Some(under), None) => tagged(out, "munder", &[base, under]),
            (None, Some(over)) => tagged(out, "mover", &[base, over]),
            _ => web(base, out),
        },
        Part::Big(sign, low, up, body, side) => {
            let sign = Part::Sign(sign.to_string());
            match (low, up, side) {
                (Some(low), Some(up), true) => tagged(out, "msubsup", &[&sign, low, up]),
                (Some(low), None, true) => tagged(out, "msub", &[&sign, low]),
                (None, Some(up), true) => tagged(out, "msup", &[&sign, up]),
                (Some(low), Some(up), _) => tagged(out, "munderover", &[&sign, low, up]),
                (Some(low), None, _) => tagged(out, "munder", &[&sign, low]),
                (None, Some(up), _) => tagged(out, "mover", &[&sign, up]),
                _ => web(&sign, out),
            }
            web(body, out);
        }
        Part::Accent(base, mark) => {
            let mark = match mark {
                '\u{302}' => '^',
                '\u{30c}' => 'ˇ',
                '\u{306}' => '˘',
                '\u{301}' => '´',
                '\u{300}' => '`',
                '\u{303}' => '~',
                '\u{20d7}' => '→',
                '\u{20d6}' => '←',
                '\u{20e1}' => '↔',
                '\u{307}' => '˙',
                '\u{308}' => '¨',
                '\u{20db}' => '⃛',
                '\u{20dc}' => '⃜',
                '\u{30a}' => '˚',
                other => *other,
            };
            out.push_str("<mover accent=\"true\">");
            mrow(out, base);
            let _ = write!(out, "<mo>{mark}</mo></mover>");
        }
        Part::Bar(base, top) => over(out, base, '‾', *top),
        Part::Group(base, mark, top) => over(out, base, *mark, *top),
        Part::Fence(open, body, close) => {
            let side = |out: &mut String, c: &Option<char>| {
                if let Some(c) = c {
                    let c = escape(&c.to_string());
                    let _ = write!(out, "<mo stretchy=\"true\">{c}</mo>");
                }
            };
            out.push_str("<mrow>");
            side(out, open);
            mrow(out, body);
            side(out, close);
            out.push_str("</mrow>");
        }
        Part::Table(rows, sides) => {
            let sides: Vec<_> = sides
                .iter()
                .map(|side| match side {
                    'l' => "left",
                    'r' => "right",
                    _ => "center",
                })
                .collect();
            let _ = write!(out, "<mtable columnalign=\"{}\">", sides.join(" "));
            for row in rows {
                out.push_str("<mtr>");
                for cell in row {
                    out.push_str("<mtd>");
                    web(cell, out);
                    out.push_str("</mtd>");
                }
                out.push_str("</mtr>");
            }
            out.push_str("</mtable>");
        }
        Part::Boxed(body) => {
            out.push_str("<menclose notation=\"box\">");
            web(body, out);
            out.push_str("</menclose>");
        }
    }
}

fn over(out: &mut String, base: &Part, mark: char, top: bool) {
    let tag = if top { "mover" } else { "munder" };
    let _ = write!(out, "<{tag}>");
    mrow(out, base);
    let _ = write!(out, "<mo stretchy=\"true\">{mark}</mo></{tag}>");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lo que se lee en la ecuación, sin etiquetas.
    fn seen(xml: &str) -> String {
        let mut out = String::new();
        for piece in xml.split('<').skip(1) {
            out += piece.split_once('>').map_or("", |(_, text)| text);
        }
        out
    }

    fn sound(xml: &str) {
        let mut reader = quick_xml::Reader::from_str(xml);
        reader.config_mut().check_end_names = true;
        loop {
            match reader.read_event() {
                Ok(quick_xml::events::Event::Eof) => return,
                Ok(_) => {}
                Err(e) => panic!("{e}: {xml}"),
            }
        }
    }

    #[test]
    fn common_formulas_have_both_forms() {
        for (latex, text) in [
            ("\\frac{a}{b}", "ab"),
            ("E=mc^2", "E=mc2"),
            ("\\sum_{i=1}^n x_i = 12.5", "∑i=1nxi=12.5"),
            ("\\sqrt[3]{x} \\le \\alpha", "3x≤α"),
            ("\\left\\{ x \\right.", "x"),
            ("\\begin{pmatrix}a&b\\\\c&d\\end{pmatrix}", "abcd"),
            ("\\lim_{x\\to 0} \\sin x", "limx→0sinx"),
            ("\\mathbb{R} \\text{ si } \\hat{x} < 1", "ℝ si x<1"),
            ("f' \\not= \\overline{AB}", "f′≠AB"),
            ("\\underset{x}{\\max} \\overbrace{y}^{n}", "maxxyn"),
            ("\\binom{n}{k}", "nk"),
        ] {
            for display in [true, false] {
                let word = omml(latex, display).expect(latex);
                sound(&word);
                let read = seen(&word).replace("&lt;", "<");
                let same = |s: &str| {
                    let mut all: Vec<char> = s.chars().filter(|c| *c != '∑').collect();
                    all.sort();
                    all
                };
                assert_eq!(same(&read), same(text), "{latex}: {word}");
                let web = mathml(latex, latex, display).expect(latex);
                sound(&web);
            }
        }
    }

    #[test]
    fn a_sum_covers_what_follows_until_the_relation() {
        let word = omml("\\sum_{i} a_i b = c", true).unwrap();
        let (inner, after) = word.split_once("</m:nary>").unwrap();
        assert!(
            seen(inner).ends_with("aib") && seen(after) == "=c",
            "{word}"
        );
        assert!(word.contains("<m:supHide m:val=\"1\"/>") && word.contains("m:oMathPara"));
        let side = omml("\\int_0^1 f\\,dx", false).unwrap();
        assert!(side.contains("subSup") && !side.contains("oMathPara"));
    }

    #[test]
    fn numbers_continue_and_what_cannot_be_said_is_left_out() {
        let rows = "\\begin{align}a&=b\\\\c&=d\\end{align}";
        let numbered = super::super::Notation::read(rows, "");
        let applied = numbered.apply(rows, Some(0));
        let word = omml(&applied, true).unwrap();
        assert!(seen(&word).contains("(1)") && seen(&word).contains("(2)"));
        for latex in [
            "\\color{red}{x}",
            "\\frac{",
            "\\begin{array}{c|c}a&b\\end{array}",
        ] {
            assert_eq!(omml(latex, true), None, "{latex}");
        }
        assert!(omml(&"{".repeat(3000), true).is_none());
    }
}

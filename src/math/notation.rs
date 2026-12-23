//! Lo que comparten las fórmulas de una nota: macros propias y numeración de ecuaciones.
//!
//! Las macros se escriben como en LaTeX (`\newcommand`, `\renewcommand`, `\def`,
//! `\DeclareMathOperator`) en cualquier fórmula de la nota, y valen para todas. Las de
//! `.yggdrasil/macros.tex` valen para toda la bóveda. Se aplican sobre el texto antes de
//! componer, así que el motor solo ve LaTeX corriente.
//!
//! Las ecuaciones de `equation`, `align`, `gather` y `multline` se numeran a lo largo de
//! la nota, y `\eqref{…}` y `\ref{…}` citan las que llevan `\label{…}`, estén antes o
//! después.
use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;

/// Archivo de macros de la bóveda, desde su raíz.
pub const VAULT_MACROS: &str = ".yggdrasil/macros.tex";

/// Órdenes de LaTeX que el motor no tiene y se escriben con las que sí tiene.
const BUILTINS: [(&str, usize, &str); 3] = [
    ("pmod", 1, "\\quad(\\operatorname{mod}\\ #1)"),
    ("bmod", 0, "\\;\\operatorname{mod}\\;"),
    // El motor le pone la raya de una fracción.
    (
        "binom",
        2,
        "\\left(\\begin{matrix}#1\\\\#2\\end{matrix}\\right)",
    ),
];

/// Si `latex` usa alguna orden de `BUILTINS` que hay que escribir de otro modo.
pub(super) fn uses_builtins(latex: &str) -> bool {
    BUILTINS
        .iter()
        .any(|(name, _, _)| latex.contains(&format!("\\{name}")))
}

/// Las vueltas que se dan expandiendo antes de rendirse: una macro que se llama a sí
/// misma no cuelga la app.
const ROUNDS: usize = 32;

/// Lo más largo que puede quedar una fórmula expandida.
const LONGEST: usize = 64 * 1024;

/// Marca con que `apply` le dice a `compose` el primer número de la fórmula. No puede
/// aparecer en un LaTeX escrito.
pub(super) const START: char = '\u{1}';

#[derive(Clone, Debug, PartialEq)]
struct Macro {
    params: usize,
    /// Valor del primer argumento si es opcional (`\newcommand{\x}[2][0]{…}`).
    default: Option<String>,
    body: String,
}

/// Macros y numeración de una nota. La vacía no cambia nada.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notation {
    macros: HashMap<String, Macro>,
    /// `\label` → número ya escrito, con sus paréntesis: `(3)`.
    labels: HashMap<String, String>,
    /// Dónde está cada fórmula de bloque numerada y su primer número.
    starts: Vec<(Range<usize>, usize)>,
}

impl Notation {
    /// Lee las macros de la bóveda (el texto de `.yggdrasil/macros.tex`) y las de las
    /// fórmulas de `text`, y numera sus ecuaciones.
    pub fn read(text: &str, vault: &str) -> Self {
        let mut notation = Self::default();
        define(vault, &mut notation.macros);
        if !text.contains('$') && !text.contains("```") {
            return notation;
        }
        let formulas = found(text);
        for (_, latex, _) in &formulas {
            define(latex, &mut notation.macros);
        }
        if !formulas.iter().any(|(_, latex, _)| numbers(latex)) {
            return notation;
        }
        let mut next = 1;
        for (range, latex, display) in formulas {
            if !display || !numbers(&latex) {
                continue;
            }
            let Ok(expanded) = notation.expand(&latex) else {
                continue;
            };
            let Ok(ast) = latex_rust::parse(expanded.trim()) else {
                continue;
            };
            let config = latex_rust::NumberingConfig {
                start: next,
                ..Default::default()
            };
            let mut state = latex_rust::NumberingState::new(config);
            state.collect(&ast);
            for key in labels(&ast) {
                if let Some(number) = state.label(&key) {
                    notation.labels.insert(key, number.to_owned());
                }
            }
            notation.starts.push((range, next));
            next += autos(&ast);
        }
        notation
    }

    /// Si no cambia nada: ni macros ni numeración.
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.macros.is_empty() && self.labels.is_empty() && self.starts.is_empty()
    }

    /// `latex` listo para componer: sin las definiciones, con las macros expandidas, las
    /// citas resueltas y, si es la fórmula de bloque que hay en `at`, su primer número.
    pub fn apply<'a>(&self, latex: &'a str, at: Option<usize>) -> Cow<'a, str> {
        let cites = latex.contains("ref");
        let defines = has_definitions(latex);
        let start = at
            .and_then(|at| self.starts.iter().find(|(r, _)| r.contains(&at)))
            .map(|(_, start)| *start)
            .filter(|start| *start > 1);
        let builtins = uses_builtins(latex);
        if self.macros.is_empty() && !cites && !defines && !builtins && start.is_none() {
            return Cow::Borrowed(latex);
        }
        let mut out = match self.expand(latex) {
            Ok(text) => text,
            // El error sale al componer: la macro sin fin queda tal cual y se dice.
            Err(_) => return Cow::Borrowed(latex),
        };
        if out.trim().is_empty() && defines {
            // Solo define: `compose` la reconoce así y no pinta nada.
            return Cow::Borrowed(latex);
        }
        if out.contains("ref") {
            out = self.cite(&out);
        }
        if let Some(start) = start {
            out = format!("{START}{start}{START}{out}");
        }
        Cow::Owned(out)
    }

    /// Quita las definiciones y expande las macros, las de la nota y las de la fórmula.
    pub(super) fn expand(&self, latex: &str) -> Result<String, String> {
        let mut own = HashMap::new();
        define(latex, &mut own);
        let text = strip_definitions(latex);
        let all: Cow<HashMap<String, Macro>> = if own.is_empty() {
            Cow::Borrowed(&self.macros)
        } else {
            let mut all = self.macros.clone();
            all.extend(own);
            Cow::Owned(all)
        };
        expand(&text, &all)
    }

    /// Cambia cada `\eqref{k}` y `\ref{k}` por el número de su ecuación.
    fn cite(&self, latex: &str) -> String {
        let mut out = String::with_capacity(latex.len());
        let mut rest = latex;
        while let Some(at) = rest.find('\\') {
            out.push_str(&rest[..at]);
            let after = &rest[at + 1..];
            let name_len = after.bytes().take_while(u8::is_ascii_alphabetic).count();
            let name = &after[..name_len];
            if (name == "eqref" || name == "ref")
                && let Some((key, used)) = group(&after[name_len..])
            {
                let number = self.labels.get(key.trim()).map(String::as_str);
                let shown = match (name, number) {
                    ("eqref", Some(n)) => n.to_owned(),
                    (_, Some(n)) => n
                        .strip_prefix('(')
                        .and_then(|n| n.strip_suffix(')'))
                        .unwrap_or(n)
                        .to_owned(),
                    ("eqref", None) => "(??)".to_owned(),
                    _ => "??".to_owned(),
                };
                let safe: String = shown
                    .chars()
                    .filter(|c| !matches!(c, '\\' | '{' | '}' | '$' | '%' | '#' | '&'))
                    .collect();
                out.push_str(&format!("\\text{{{safe}}}"));
                rest = &after[name_len + used..];
                continue;
            }
            // Una orden cualquiera, o `\\`: se copia entera para no partirla.
            let len = if name_len > 0 {
                name_len
            } else {
                after.chars().next().map_or(0, char::len_utf8)
            };
            out.push('\\');
            out.push_str(&after[..len]);
            rest = &after[len..];
        }
        out.push_str(rest);
        out
    }
}

/// El texto de `.yggdrasil/macros.tex` de la bóveda, o nada si no lo hay.
pub fn vault_macros(root: &Path) -> String {
    std::fs::read_to_string(root.join(VAULT_MACROS)).unwrap_or_default()
}

/// Dónde empieza cada fórmula de bloque de `text`, en orden.
pub fn displays(text: &str) -> Vec<usize> {
    found(text)
        .into_iter()
        .filter(|(_, _, display)| *display)
        .map(|(range, _, _)| range.start)
        .collect()
}

/// Las fórmulas de `text` en orden, con su sitio, su LaTeX y si son de bloque.
pub fn formulas(text: &str) -> Vec<(Range<usize>, String, bool)> {
    found(text)
}

fn found(text: &str) -> Vec<(Range<usize>, String, bool)> {
    use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
    let mut out = Vec::new();
    let mut code: Option<(usize, String)> = None;
    for (event, range) in Parser::new_ext(text, Options::ENABLE_MATH).into_offset_iter() {
        match event {
            Event::InlineMath(latex) => out.push((range, latex.into_string(), false)),
            Event::DisplayMath(latex) => out.push((range, latex.into_string(), true)),
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(lang)))
                if lang.trim() == super::LANGUAGE =>
            {
                code = Some((range.start, String::new()));
            }
            Event::Text(part) => {
                if let Some((_, body)) = code.as_mut() {
                    body.push_str(&part);
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some((start, body)) = code.take() {
                    out.push((start..range.end, body, true));
                }
            }
            _ => {}
        }
    }
    out
}

/// Si la fórmula puede llevar número o etiquetas.
fn numbers(latex: &str) -> bool {
    [
        "equation", "align", "gather", "multline", "\\label", "\\tag",
    ]
    .iter()
    .any(|word| latex.contains(word))
}

/// Las etiquetas de las filas de los entornos de la fórmula.
fn labels(ast: &latex_rust::MathNode) -> Vec<String> {
    top(ast)
        .flat_map(|(_, rows)| rows.iter())
        .filter_map(|row| match row {
            latex_rust::EnvRow::Cells { labels, .. } => Some(labels.iter().cloned()),
            _ => None,
        })
        .flatten()
        .collect()
}

/// Cuántos números automáticos pone la fórmula, como `NumberingState` al recorrerla.
fn autos(ast: &latex_rust::MathNode) -> usize {
    use latex_rust::{EnvRow, EqNumber};
    top(ast)
        .map(|(style, rows)| {
            let mut numbers = rows.iter().filter_map(|row| match row {
                EnvRow::Cells { number, .. } => Some(number),
                _ => None,
            });
            if style.numbers_rows() {
                numbers.filter(|n| matches!(n, EqNumber::Default)).count()
            } else if style.numbers_once() {
                // Lleva número salvo que alguna fila ponga otro o lo quite.
                usize::from(numbers.all(|n| matches!(n, EqNumber::Default)))
            } else {
                0
            }
        })
        .sum()
}

/// Los entornos del primer nivel de la fórmula, que son los que se numeran.
fn top(
    ast: &latex_rust::MathNode,
) -> impl Iterator<Item = (latex_rust::MatrixStyle, &[latex_rust::EnvRow])> {
    use latex_rust::MathNode;
    let items: &[MathNode] = match ast {
        MathNode::Row(items) => items,
        other => std::slice::from_ref(other),
    };
    items.iter().filter_map(|node| match node {
        MathNode::Matrix(style, _, rows) => Some((*style, rows.as_slice())),
        _ => None,
    })
}

const DEFINERS: [&str; 6] = [
    "newcommand",
    "renewcommand",
    "providecommand",
    "def",
    "DeclareMathOperator",
    "DeclareRobustCommand",
];

pub(super) fn has_definitions(latex: &str) -> bool {
    DEFINERS.iter().any(|d| latex.contains(&format!("\\{d}")))
}

/// Una definición hallada en `text`: dónde está y qué define.
fn definitions(text: &str) -> Vec<(Range<usize>, String, Macro)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(found) = text[at..].find('\\') {
        let start = at + found;
        let after = &text[start + 1..];
        let len = after.bytes().take_while(u8::is_ascii_alphabetic).count();
        let word = &after[..len];
        // Tras `\é` o un `\` final, se avanza por caracteres enteros.
        at = start
            + 1
            + if len == 0 {
                after.chars().next().map_or(0, char::len_utf8)
            } else {
                len
            };
        if !DEFINERS.contains(&word) {
            continue;
        }
        let mut rest = &after[len..];
        let star = rest.trim_start().starts_with('*');
        if star {
            rest = &rest.trim_start()[1..];
        }
        let Some((name, used)) = name(rest) else {
            continue;
        };
        rest = &rest[used..];
        let definition = if word == "DeclareMathOperator" {
            let Some((text, used)) = group(rest) else {
                continue;
            };
            rest = &rest[used..];
            // El motor no tiene `\operatorname*`: con estrella, los límites van al lado.
            let _ = star;
            Macro {
                params: 0,
                default: None,
                body: format!("\\operatorname{{{text}}}"),
            }
        } else {
            let mut params = 0;
            let mut default = None;
            if word == "def" {
                // `\def\x#1#2{…}`: los parámetros van antes del cuerpo.
                let head = rest.find('{').unwrap_or(0);
                params = rest[..head].matches('#').count();
                if params > 9 {
                    continue;
                }
                rest = &rest[head..];
            } else {
                if let Some((n, used)) = bracket(rest) {
                    params = n.trim().parse().unwrap_or(0).min(9);
                    rest = &rest[used..];
                    if let Some((d, used)) = bracket(rest) {
                        default = Some(d.to_owned());
                        rest = &rest[used..];
                    }
                }
            }
            let Some((body, used)) = group(rest) else {
                continue;
            };
            rest = &rest[used..];
            Macro {
                params,
                default,
                body: body.to_owned(),
            }
        };
        let end = text.len() - rest.len();
        out.push((start..end, name, definition));
        at = end;
    }
    out
}

/// Guarda en `macros` lo que define `text`. `\providecommand` no pisa lo que ya hay.
fn define(text: &str, macros: &mut HashMap<String, Macro>) {
    if !has_definitions(text) {
        return;
    }
    for (range, name, definition) in definitions(text) {
        let keep = text[range].contains("providecommand") && macros.contains_key(&name);
        if !keep {
            macros.insert(name, definition);
        }
    }
}

/// `text` sin sus definiciones.
fn strip_definitions(text: &str) -> Cow<'_, str> {
    if !has_definitions(text) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (range, _, _) in definitions(text) {
        out.push_str(&text[last..range.start]);
        last = range.end;
    }
    out.push_str(&text[last..]);
    Cow::Owned(out)
}

/// El nombre que se define: `{\x}` o `\x`. Devuelve también lo que ocupa.
fn name(text: &str) -> Option<(String, usize)> {
    let skip = text.len() - text.trim_start().len();
    let rest = &text[skip..];
    if let Some((inner, used)) = group(rest) {
        let inner = inner.trim().strip_prefix('\\')?;
        return Some((inner.to_owned(), skip + used));
    }
    let rest = rest.strip_prefix('\\')?;
    let len = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
    let len = if len == 0 {
        rest.chars().next()?.len_utf8()
    } else {
        len
    };
    Some((rest[..len].to_owned(), skip + 1 + len))
}

/// Un grupo `{…}` con llaves equilibradas al principio de `text` (tras espacios): su
/// interior y lo que ocupa.
fn group(text: &str) -> Option<(&str, usize)> {
    let skip = text.len() - text.trim_start().len();
    let rest = &text[skip..];
    if !rest.starts_with('{') {
        return None;
    }
    let mut depth = 0usize;
    let mut escaped = false;
    for (i, c) in rest.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&rest[1..i], skip + i + 1));
                }
            }
            _ => {}
        }
    }
    None
}

/// Un argumento opcional `[…]` al principio de `text`.
fn bracket(text: &str) -> Option<(&str, usize)> {
    let skip = text.len() - text.trim_start().len();
    let rest = &text[skip..];
    let rest = rest.strip_prefix('[')?;
    let end = rest.find(']')?;
    Some((&rest[..end], skip + 1 + end + 1))
}

/// Un argumento obligatorio: un grupo o una sola pieza (`x`, `\alpha`).
fn argument(text: &str) -> Option<(String, usize)> {
    if let Some((inner, used)) = group(text) {
        return Some((inner.to_owned(), used));
    }
    let skip = text.len() - text.trim_start().len();
    let rest = &text[skip..];
    let mut chars = rest.chars();
    let first = chars.next()?;
    if first == '\\' {
        let len = rest[1..]
            .bytes()
            .take_while(u8::is_ascii_alphabetic)
            .count();
        let len = if len == 0 {
            rest[1..].chars().next().map_or(0, char::len_utf8)
        } else {
            len
        };
        return Some((rest[..1 + len].to_owned(), skip + 1 + len));
    }
    Some((first.to_string(), skip + first.len_utf8()))
}

/// Expande las macros de `text` hasta que no quede ninguna.
fn expand(text: &str, macros: &HashMap<String, Macro>) -> Result<String, String> {
    let mut text = text.to_owned();
    if macros.is_empty() && !uses_builtins(&text) {
        return Ok(text);
    }
    for _ in 0..ROUNDS {
        let Some((next, changed)) = expand_once(&text, macros) else {
            break;
        };
        if !changed {
            return Ok(text);
        }
        text = next;
    }
    Err("Una macro se llama a sí misma sin fin.".into())
}

/// Una vuelta de expansión. `None` si el resultado pasaría de `LONGEST`: el tope se mira
/// mientras se escribe, para no reservar antes lo que luego se tira.
fn expand_once(text: &str, macros: &HashMap<String, Macro>) -> Option<(String, bool)> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut changed = false;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let len = after.bytes().take_while(u8::is_ascii_alphabetic).count();
        if len == 0 {
            // `\\`, `\{`, `\,`…: se copia sin mirar.
            let len = after.chars().next().map_or(0, char::len_utf8);
            out.push('\\');
            out.push_str(&after[..len]);
            rest = &after[len..];
            continue;
        }
        let name = &after[..len];
        let builtin = BUILTINS
            .iter()
            .find(|(n, _, _)| *n == name)
            .map(|(_, params, body)| Macro {
                params: *params,
                default: None,
                body: (*body).to_owned(),
            });
        let Some(definition) = macros.get(name).or(builtin.as_ref()) else {
            out.push('\\');
            out.push_str(name);
            rest = &after[len..];
            continue;
        };
        let mut tail = &after[len..];
        let mut args = Vec::with_capacity(definition.params);
        for i in 0..definition.params {
            if i == 0
                && let Some(default) = &definition.default
            {
                match bracket(tail) {
                    Some((given, used)) => {
                        args.push(given.to_owned());
                        tail = &tail[used..];
                    }
                    None => args.push(default.clone()),
                }
                continue;
            }
            match argument(tail) {
                Some((arg, used)) => {
                    args.push(arg);
                    tail = &tail[used..];
                }
                None => args.push(String::new()),
            }
        }
        let start = out.len();
        fill(&mut out, &definition.body, &args)?;
        let body = &out[start..];
        // `\R x` no puede quedar `\mathbb{R}x` mal, pero `\al x` sí podría pegarse: si la
        // macro acaba en una orden y sigue una letra, va un espacio.
        let ends_in_word = body
            .rsplit_once('\\')
            .is_some_and(|(_, w)| !w.is_empty() && w.bytes().all(|b| b.is_ascii_alphabetic()));
        if ends_in_word && tail.starts_with(|c: char| c.is_ascii_alphabetic()) {
            out.push(' ');
        }
        rest = tail;
        changed = true;
    }
    if out.len() + rest.len() > LONGEST {
        return None;
    }
    out.push_str(rest);
    Some((out, changed))
}

/// Escribe en `out` el cuerpo de una macro con `#1`…`#9` cambiados por sus argumentos,
/// en una sola pasada: lo que trae un argumento no se vuelve a sustituir. `None` si `out`
/// pasaría de `LONGEST`.
fn fill(out: &mut String, body: &str, args: &[String]) -> Option<()> {
    let mut rest = body;
    while let Some(at) = rest.find('#') {
        let piece = &rest[..at];
        let slot = rest[at + 1..]
            .bytes()
            .next()
            .filter(u8::is_ascii_digit)
            .map(|d| usize::from(d - b'0'))
            .filter(|&n| (1..=args.len()).contains(&n));
        let (pasted, used) = match slot {
            Some(n) => (args[n - 1].as_str(), 2),
            None => ("#", 1),
        };
        if out.len() + piece.len() + pasted.len() > LONGEST {
            return None;
        }
        out.push_str(piece);
        out.push_str(pasted);
        rest = &rest[at + used..];
    }
    if out.len() + rest.len() > LONGEST {
        return None;
    }
    out.push_str(rest);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn applied(note: &str, latex: &str) -> String {
        Notation::read(note, "").apply(latex, None).into_owned()
    }

    #[test]
    fn macros_of_the_note_and_the_vault_are_expanded() {
        let note = "$\\newcommand{\\R}{\\mathbb{R}}$ y $\\R^n$";
        assert_eq!(applied(note, "\\R^n"), "\\mathbb{R}^n");
        // Si solo define, queda tal cual: `compose` la reconoce y no pinta nada.
        assert_eq!(
            applied(note, "\\newcommand{\\R}{\\mathbb{R}}"),
            "\\newcommand{\\R}{\\mathbb{R}}"
        );
        let n = Notation::read("", "\\newcommand\\abs[1]{\\left|#1\\right|}\n");
        assert_eq!(
            n.apply("\\abs{x}+\\abs y", None),
            "\\left|x\\right|+\\left|y\\right|"
        );
        let n = Notation::read("", "\\newcommand{\\e}[1][2]{e^{#1}}");
        assert_eq!(n.apply("\\e + \\e[5]", None), "e^{2} + e^{5}");
        let n = Notation::read("", "\\DeclareMathOperator{\\tr}{tr}\\def\\al{\\alpha}");
        assert_eq!(
            n.apply("\\tr A + \\al x", None),
            "\\operatorname{tr} A + \\alpha x"
        );
        // Las órdenes que se parecen no se tocan.
        assert_eq!(n.apply("\\trace + \\alpha", None), "\\trace + \\alpha");
    }

    #[test]
    fn odd_backslashes_in_definitions_do_not_panic() {
        // Un `\` al final o delante de una letra de varios bytes no rompe la lectura.
        let n = Notation::read("", "\\newcommand{\\R}{x} \\é \\");
        assert_eq!(n.apply("\\R", None), "x");
        let n = Notation::read("", "\\é\\def\\al{y}\\newcommand\\");
        assert_eq!(n.apply("\\al", None), "y");
    }

    #[test]
    fn a_macro_that_grows_too_much_in_one_round_stops() {
        let body = "#1".repeat(4000);
        let n = Notation::read("", &format!("\\newcommand\\a[1]{{{body}}}"));
        let arg = "x".repeat(40_000);
        assert!(n.expand(&format!("\\a{{{arg}}}")).is_err());
    }

    #[test]
    fn def_takes_at_most_nine_parameters() {
        // Con diez no es una definición de TeX: se ignora.
        let n = Notation::read("", "\\def\\x#1#2#3#4#5#6#7#8#9#10{z}");
        assert_eq!(n.expand("\\x").unwrap(), "\\x");
        let n = Notation::read("", "\\def\\w#1#2#3#4#5#6#7#8#9{#9#1}");
        assert_eq!(n.expand("\\w abcdefghi").unwrap(), "ia");
        // Un argumento con `#2` no se vuelve a sustituir.
        let n = Notation::read("", "\\newcommand\\v[2]{#1-#2}");
        assert_eq!(n.expand("\\v{\\#2}{b}").unwrap(), "\\#2-b");
        let n = Notation::read("", "\\def\\y#1{#1#1}");
        assert_eq!(n.expand("\\y z").unwrap(), "zz");
    }

    #[test]
    fn a_macro_that_calls_itself_does_not_hang() {
        let n = Notation::read("", "\\newcommand{\\x}{\\x\\x}");
        assert!(n.expand("\\x").is_err());
        // `apply` deja el texto tal cual: el motor dirá que no conoce la orden.
        assert_eq!(n.apply("\\x", None), "\\x");
    }

    #[test]
    fn equations_are_numbered_along_the_note_and_cited() {
        let note = "Ver $\\eqref{b}$.\n\n\
                    $$\\begin{equation}a=1\\label{a}\\end{equation}$$\n\n\
                    $$x+y$$\n\n\
                    ```math\n\\begin{align}b&=2\\label{b}\\\\c&=3\\nonumber\\\\d&=4\\end{align}\n```\n\n\
                    $$\\begin{equation}e=5\\end{equation}$$\n";
        let n = Notation::read(note, "");
        assert_eq!(n.apply("\\eqref{b}", None), "\\text{(2)}");
        assert_eq!(
            n.apply("\\ref{a} y \\eqref{z}", None),
            "\\text{1} y \\text{(??)}"
        );
        let at = |s: &str| note.find(s).unwrap();
        assert_eq!(n.apply("x", Some(at("\\begin{equation}a"))), "x");
        assert!(
            n.apply("y", Some(at("\\begin{align}")))
                .starts_with("\u{1}2\u{1}")
        );
        assert!(
            n.apply("z", Some(at("\\begin{equation}e")))
                .starts_with("\u{1}4\u{1}")
        );
        // La fórmula sin numerar no lleva marca.
        assert_eq!(n.apply("x+y", Some(at("x+y"))), "x+y");
    }

    #[test]
    fn a_note_without_formulas_costs_nothing() {
        assert!(Notation::read("Texto sin fórmulas.", "").is_empty());
        let n = Notation::read("$x$", "");
        assert!(matches!(n.apply("x", None), Cow::Borrowed(_)));
    }
}

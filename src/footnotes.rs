//! Notas al pie: `[^1]` en el texto y `[^1]: texto` en su propia línea, como en Obsidian,
//! GitHub y Pandoc. Funciones puras sobre el Markdown que comparten el editor, la exportación
//! y el servidor MCP, para que todos numeren y escriban igual.
use pulldown_cmark::{Event, Options, Parser, Tag};
use std::ops::Range;

/// Marca de una nota dentro del texto: `[^1]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    /// Toda la marca, corchetes incluidos.
    pub outer: Range<usize>,
    /// El nombre, sin `[^` ni `]`.
    pub label: Range<usize>,
}

/// Definición de una nota: `[^1]: texto`, con las líneas sangradas que la siguen.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// Desde el principio de la línea hasta el final del texto de la nota.
    pub range: Range<usize>,
    pub label: Range<usize>,
    /// El texto de la nota, sin la marca ni los dos puntos.
    pub body: Range<usize>,
}

/// Tramos de código, donde `[^1]` es texto y no una nota.
fn code(text: &str) -> Vec<Range<usize>> {
    Parser::new_ext(text, Options::empty())
        .into_offset_iter()
        .filter_map(|(event, span)| match event {
            Event::Code(_) | Event::Start(Tag::CodeBlock(_)) => Some(span),
            _ => None,
        })
        .collect()
}

fn in_code(code: &[Range<usize>], at: usize) -> bool {
    code.iter().any(|range| range.contains(&at))
}

/// Nombre válido: sin espacios ni corchetes, como en Pandoc.
fn label_end(text: &str, start: usize) -> Option<usize> {
    let rest = &text[start..];
    let len = rest.find(|c: char| c == ']' || c == '[' || c.is_whitespace())?;
    (len > 0 && rest[len..].starts_with(']')).then_some(start + len)
}

/// Marca que empieza en `at` (en el `[`), si la hay.
fn mark_at(text: &str, at: usize) -> Option<Mark> {
    if !text[at..].starts_with("[^") || text[..at].ends_with('\\') {
        return None;
    }
    let end = label_end(text, at + 2)?;
    Some(Mark {
        outer: at..end + 1,
        label: at + 2..end,
    })
}

/// Las marcas del texto, en orden, sin las de las definiciones ni las del código.
pub fn marks(text: &str) -> Vec<Mark> {
    if !text.contains("[^") {
        return Vec::new();
    }
    let code = code(text);
    let notes = notes(text);
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = text[from..].find("[^") {
        let at = from + i;
        from = at + 2;
        if in_code(&code, at) || notes.iter().any(|note| note.label.start == at + 2) {
            continue;
        }
        if let Some(mark) = mark_at(text, at) {
            from = mark.outer.end;
            out.push(mark);
        }
    }
    out
}

/// Las definiciones del texto, en orden.
pub fn notes(text: &str) -> Vec<Note> {
    if !text.contains("[^") {
        return Vec::new();
    }
    let code = code(text);
    let mut out: Vec<Note> = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let body = line.trim_end_matches(['\r', '\n']);
        let indent = body.len() - body.trim_start_matches(' ').len();
        // Una línea sangrada o en blanco sigue a la definición de encima.
        if let Some(last) = out.last_mut()
            && last.range.end == start.saturating_sub(eol_len(&text[..start]))
            && (body.starts_with("    ") || body.starts_with('\t'))
            && !body.trim().is_empty()
        {
            last.range.end = start + body.len();
            last.body.end = start + body.len();
            continue;
        }
        if indent > 3 || in_code(&code, start) {
            continue;
        }
        let Some(mark) = mark_at(text, start + indent) else {
            continue;
        };
        if !text[mark.outer.end..].starts_with(':') {
            continue;
        }
        let colon = mark.outer.end + 1;
        let skip = text[colon..start + body.len()].len()
            - text[colon..start + body.len()].trim_start().len();
        out.push(Note {
            range: start..start + body.len(),
            label: mark.label,
            body: colon + skip..start + body.len(),
        });
    }
    out
}

fn eol_len(before: &str) -> usize {
    if before.ends_with("\r\n") {
        2
    } else {
        usize::from(before.ends_with('\n'))
    }
}

/// Si `text` no tiene más que definiciones de notas (y líneas en blanco).
pub fn only_notes(text: &str) -> bool {
    if !text.trim_start().starts_with("[^") {
        return false;
    }
    let notes = notes(text);
    let mut at = 0;
    text.split_inclusive('\n').all(|line| {
        let start = at;
        at += line.len();
        line.trim().is_empty() || notes.iter().any(|note| note.range.contains(&start))
    }) && !notes.is_empty()
}

/// El texto de la nota `label`, con las líneas de continuación unidas.
pub fn body<'a>(text: &'a str, label: &str) -> Option<String> {
    notes(text)
        .into_iter()
        .find(|note| &text[note.label.clone()] == label)
        .map(|note| {
            text[note.body]
                .lines()
                .map(str::trim)
                .collect::<Vec<&'a str>>()
                .join(" ")
        })
}

/// Definición de la nota `label`.
pub fn note(text: &str, label: &str) -> Option<Note> {
    notes(text)
        .into_iter()
        .find(|note| &text[note.label.clone()] == label)
}

/// Primera marca de la nota `label`: adonde se vuelve desde su definición.
pub fn first_mark(text: &str, label: &str) -> Option<Mark> {
    marks(text)
        .into_iter()
        .find(|mark| &text[mark.label.clone()] == label)
}

/// El siguiente número libre: uno más que el mayor de los usados.
pub fn next_label(text: &str) -> String {
    let used = marks(text)
        .into_iter()
        .map(|mark| mark.label)
        .chain(notes(text).into_iter().map(|note| note.label))
        .filter_map(|label| text[label].parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    (used + 1).to_string()
}

fn eol(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// Añade la definición al final: tras las otras notas si ya las hay, o tras una línea en
/// blanco si es la primera.
pub fn append_note(text: &str, label: &str, body: &str) -> String {
    let eol = eol(text);
    let mut out = text.to_owned();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(eol);
    }
    let after_note = notes(&out)
        .last()
        .is_some_and(|note| out[note.range.end..].trim().is_empty());
    if !out.trim().is_empty() && !after_note {
        // Las notas van separadas del texto por una línea en blanco.
        while !out.ends_with(&format!("{eol}{eol}")) {
            out.push_str(eol);
        }
    } else {
        out.truncate(out.trim_end().len());
        if !out.is_empty() {
            out.push_str(eol);
        }
    }
    let mut lines = body.trim().lines();
    out.push_str(&format!(
        "[^{label}]: {}",
        lines.next().unwrap_or("").trim()
    ));
    for line in lines {
        out.push_str(eol);
        out.push_str("    ");
        out.push_str(line.trim());
    }
    out.push_str(eol);
    out
}

/// Pone una marca nueva en `at` y su definición vacía al final. Devuelve el texto y dónde
/// escribir la nota.
pub fn insert_at(text: &str, at: usize) -> (String, usize) {
    let label = next_label(text);
    let mut out = text.to_owned();
    out.insert_str(at, &format!("[^{label}]"));
    let mut out = append_note(&out, &label, "");
    // `append_note` deja «[^n]: » y un salto de línea: el cursor va tras el espacio.
    let eol = eol(&out).len();
    out.truncate(out.len() - eol);
    let caret = out.len();
    out.push_str(eol_str(eol));
    (out, caret)
}

fn eol_str(len: usize) -> &'static str {
    if len == 2 { "\r\n" } else { "\n" }
}

/// Pone una nota con el siguiente número libre justo detrás de `after`, que tiene que
/// aparecer una sola vez fuera del código, y escribe la definición al final.
/// Devuelve el texto nuevo y el número puesto.
pub fn add(text: &str, after: &str, body: &str) -> Result<(String, String), String> {
    if after.is_empty() {
        return Err("Falta el texto tras el que poner la nota (after).".into());
    }
    if body.trim().is_empty() {
        return Err("La nota no puede estar vacía.".into());
    }
    let code = code(text);
    let notes = notes(text);
    let found: Vec<usize> = text
        .match_indices(after)
        .map(|(i, _)| i + after.len())
        .filter(|end| {
            !in_code(&code, end.saturating_sub(1))
                && !notes.iter().any(|note| note.range.contains(&(end - 1)))
        })
        .collect();
    let at = match found.as_slice() {
        [] => return Err(format!("No encuentro «{after}» en la nota.")),
        [one] => *one,
        many => {
            return Err(format!(
                "«{after}» aparece {} veces: da un fragmento más largo para saber dónde va.",
                many.len()
            ));
        }
    };
    let label = next_label(text);
    let mut out = text.to_owned();
    out.insert_str(at, &format!("[^{label}]"));
    Ok((append_note(&out, &label, body), label))
}

/// El número como volado si todas sus cifras lo tienen (`12` → `¹²`).
pub fn superscript(label: &str) -> Option<String> {
    label
        .chars()
        .map(|c| match c {
            '0' => Some('⁰'),
            '1' => Some('¹'),
            '2' => Some('²'),
            '3' => Some('³'),
            '4' => Some('⁴'),
            '5' => Some('⁵'),
            '6' => Some('⁶'),
            '7' => Some('⁷'),
            '8' => Some('⁸'),
            '9' => Some('⁹'),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(text: &str) -> Vec<&str> {
        marks(text).into_iter().map(|m| &text[m.label]).collect()
    }

    #[test]
    fn marks_skip_code_and_definitions() {
        let text = "Uno[^1] y `[^2]` y [^nota].\n\n```\n[^3]\n```\n\n[^1]: Primera.\n";
        assert_eq!(labels(text), ["1", "nota"]);
        let notes = notes(text);
        assert_eq!(notes.len(), 1);
        assert_eq!(&text[notes[0].body.clone()], "Primera.");
        assert_eq!(
            labels("Sin [^ espacio] ni \\[^1] escapada ni [^]"),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn indented_lines_continue_a_definition() {
        let text = "a[^1]\n\n[^1]: Empieza\n    y sigue.\nOtra cosa.\n";
        assert_eq!(body(text, "1").as_deref(), Some("Empieza y sigue."));
        let crlf = "a[^1]\r\n\r\n[^1]: Uno\r\n    dos\r\n";
        assert_eq!(body(crlf, "1").as_deref(), Some("Uno dos"));
    }

    #[test]
    fn numbers_continue_after_the_highest() {
        assert_eq!(next_label("Nada"), "1");
        assert_eq!(next_label("a[^2] b[^x]\n\n[^7]: c"), "8");
    }

    #[test]
    fn adding_places_the_mark_and_the_definition() {
        let (text, label) = add("Hola mundo.\nAdiós.", "mundo", "Todo él.").unwrap();
        assert_eq!(label, "1");
        assert_eq!(text, "Hola mundo[^1].\nAdiós.\n\n[^1]: Todo él.\n");
        let (text, label) = add(&text, "Adiós", "Hasta\nluego").unwrap();
        assert_eq!(label, "2");
        assert_eq!(
            text,
            "Hola mundo[^1].\nAdiós[^2].\n\n[^1]: Todo él.\n[^2]: Hasta\n    luego\n"
        );
        assert!(add("a a", "a", "x").unwrap_err().contains("2 veces"));
        assert!(add("a", "b", "x").unwrap_err().contains("No encuentro"));
        assert!(add("a", "a", " ").is_err());
        // Lo que está en código no cuenta: solo queda una aparición.
        let (text, _) = add("`ñu` ñu", "ñu", "Bóvido.").unwrap();
        assert!(text.starts_with("`ñu` ñu[^1]"));
    }

    #[test]
    fn inserting_leaves_the_caret_in_the_definition() {
        let (text, caret) = insert_at("Texto.", 5);
        assert_eq!(text, "Texto[^1].\n\n[^1]: \n");
        assert_eq!(&text[..caret], "Texto[^1].\n\n[^1]: ");
    }

    #[test]
    fn a_block_of_definitions_is_only_notes() {
        assert!(only_notes("[^1]: Uno.\n[^2]: Dos\n    sigue.\n"));
        assert!(!only_notes("[^1]: Uno.\nTexto suelto.\n"));
        assert!(!only_notes("Texto[^1]."));
    }

    #[test]
    fn only_digits_become_superscript() {
        assert_eq!(superscript("12").as_deref(), Some("¹²"));
        assert_eq!(superscript("a"), None);
    }
}

//! Referencias de bloque: un `^id` al final de un párrafo o de una viñeta le da nombre,
//! y `[[Nota#^id]]` lleva a ese bloque o, con `!`, lo incrusta. Funciones puras, sin
//! GPUI: las comparten el editor, la vista previa de enlaces y el MCP.
use std::ops::Range;

/// Un bloque de la nota.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// Todo el bloque, con sus viñetas hijas y su `^id`, sin el salto de línea final.
    pub whole: Range<usize>,
    /// El nombre del bloque, sin el `^`, si lo tiene.
    pub id: Option<Range<usize>>,
    /// Dónde acaba el texto propio del bloque (sin hijas ni espacios finales): ahí va el
    /// `^id` que se le ponga.
    pub tail: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Line {
    Blank,
    Fence,
    /// Títulos, tablas, reglas: cortan párrafos y no llevan nombre.
    Other,
    Item(usize),
    Text,
}

/// Inicio y fin (sin `\r\n`) de cada línea.
fn lines(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    for piece in text.split_inclusive('\n') {
        let body = piece.trim_end_matches(['\n', '\r']);
        out.push((start, start + body.len()));
        start += piece.len();
    }
    out
}

fn indent(line: &str) -> usize {
    line.chars()
        .take_while(|c| matches!(c, ' ' | '\t'))
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

fn kind(line: &str) -> Line {
    let rest = line.trim_start_matches([' ', '\t']);
    if rest.trim().is_empty() {
        return Line::Blank;
    }
    if rest.starts_with("```") || rest.starts_with("~~~") {
        return Line::Fence;
    }
    let hashes = rest.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes)
        && rest[hashes..]
            .chars()
            .next()
            .is_none_or(|c| c == ' ' || c == '\t')
    {
        return Line::Other;
    }
    if rest.starts_with('|')
        || rest
            .trim_end()
            .chars()
            .all(|c| matches!(c, '-' | '*' | '_' | '=' | ' '))
            && rest.trim().len() >= 3
    {
        return Line::Other;
    }
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let marker = match rest.as_bytes().first() {
        Some(b'-' | b'*' | b'+') => 1,
        _ if (1..10).contains(&digits)
            && matches!(rest.as_bytes().get(digits), Some(b'.' | b')')) =>
        {
            digits + 1
        }
        _ => 0,
    };
    if marker > 0 && matches!(rest.as_bytes().get(marker), Some(b' ' | b'\t')) {
        return Line::Item(indent(line));
    }
    Line::Text
}

/// El `^id` al final de una línea: su rango, sin el `^`.
fn trailing(line: &str) -> Option<Range<usize>> {
    let end = line.trim_end_matches([' ', '\t']).len();
    let caret = line[..end].rfind('^')?;
    let id = caret + 1..end;
    let before = line[..caret].chars().next_back()?;
    (matches!(before, ' ' | '\t') && valid(&line[id.clone()])).then_some(id)
}

/// Dónde empieza el cuerpo, tras las propiedades.
fn body_start(text: &str, lines: &[(usize, usize)]) -> usize {
    if lines.first().is_some_and(|&(s, e)| &text[s..e] == "---")
        && let Some(n) = lines[1..].iter().position(|&(s, e)| &text[s..e] == "---")
    {
        return n + 2;
    }
    0
}

/// Todos los bloques que pueden llevar nombre: párrafos y viñetas, fuera de las
/// propiedades y del código. Los títulos y las tablas no cuentan. Una viñeta abarca sus
/// hijas, que son a su vez bloques.
pub fn blocks(text: &str) -> Vec<Found> {
    let lines = lines(text);
    let line = |n: usize| &text[lines[n].0..lines[n].1];
    let mut out = Vec::new();
    let mut i = body_start(text, &lines);
    let mut fenced = false;
    while i < lines.len() {
        let here = kind(line(i));
        if fenced || here == Line::Fence {
            if here == Line::Fence {
                fenced = !fenced;
            }
            i += 1;
            continue;
        }
        let (own, last) = match here {
            Line::Blank | Line::Fence | Line::Other => {
                i += 1;
                continue;
            }
            Line::Item(depth) => {
                // Sus líneas propias siguen hasta otra viñeta; las hijas, hasta lo que no
                // está más sangrado.
                let mut own = i + 1;
                while own < lines.len()
                    && kind(line(own)) == Line::Text
                    && indent(line(own)) > depth
                {
                    own += 1;
                }
                let mut last = own;
                while last < lines.len()
                    && kind(line(last)) != Line::Blank
                    && indent(line(last)) > depth
                {
                    last += 1;
                }
                (own, last)
            }
            Line::Text => {
                let mut own = i + 1;
                while own < lines.len() && kind(line(own)) == Line::Text {
                    own += 1;
                }
                (own, own)
            }
        };
        let (start, end) = lines[own - 1];
        let tail = start + text[start..end].trim_end_matches([' ', '\t']).len();
        out.push(Found {
            whole: lines[i].0..lines[last - 1].1,
            id: trailing(&text[start..end]).map(|r| start + r.start..start + r.end),
            tail,
        });
        i = own;
    }
    out
}

/// El bloque que se llama `id` (con o sin `^`).
pub fn find(text: &str, id: &str) -> Option<Found> {
    let id = id.trim().trim_start_matches('^');
    if !valid(id) || !text.contains(id) {
        return None;
    }
    blocks(text)
        .into_iter()
        .find(|b| b.id.as_ref().is_some_and(|r| &text[r.clone()] == id))
}

/// El bloque más interior que abarca `range`.
fn inner(all: &[Found], range: Range<usize>) -> Option<Found> {
    all.iter()
        .filter(|b| b.whole.start <= range.start && range.end <= b.whole.end.max(b.whole.start + 1))
        .max_by_key(|b| b.whole.start)
        .cloned()
}

/// El bloque que contiene `offset`.
pub fn at(text: &str, offset: usize) -> Option<Found> {
    inner(&blocks(text), offset..offset)
}

/// El primer bloque que contiene `needle`, tal cual.
pub fn containing(text: &str, needle: &str) -> Option<Found> {
    if needle.is_empty() {
        return None;
    }
    let all = blocks(text);
    text.match_indices(needle)
        .find_map(|(p, _)| inner(&all, p..p + needle.len()))
}

/// Si `id` vale como nombre de bloque: letras ASCII, cifras y guiones.
pub fn valid(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// El nombre de `block`, poniéndole uno nuevo si no lo tiene. Devuelve el texto cambiado
/// (o `None` si ya lo tenía) y el nombre. `seed` hace distinto cada nombre nuevo.
pub fn ensure(text: &str, block: &Found, seed: u64) -> (Option<String>, String) {
    if let Some(id) = &block.id {
        return (None, text[id.clone()].to_owned());
    }
    let mut state = seed;
    let id = loop {
        // splitmix64: barato y suficiente para que no se repitan.
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let id: String = (0..6)
            .map(|n| {
                let d = (z >> (n * 6)) % 36;
                char::from_digit(d as u32, 36).unwrap()
            })
            .collect();
        if !text.contains(&format!("^{id}")) {
            break id;
        }
    };
    let mut changed = String::with_capacity(text.len() + id.len() + 2);
    changed.push_str(&text[..block.tail]);
    changed.push_str(" ^");
    changed.push_str(&id);
    changed.push_str(&text[block.tail..]);
    (Some(changed), id)
}

/// El texto del bloque `id`, sin su `^id`, para incrustarlo o leerlo.
pub fn excerpt(text: &str, id: &str) -> Option<String> {
    let block = find(text, id)?;
    let name = block.id.clone()?;
    let cut = text[..name.start - 1].trim_end_matches([' ', '\t']).len();
    let mut out = String::from(&text[block.whole.start..cut]);
    out.push_str(&text[name.end..block.whole.end]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named<'a>(text: &'a str, found: &Found) -> &'a str {
        &text[found.id.clone().unwrap()]
    }

    #[test]
    fn a_paragraph_and_a_bullet_take_their_trailing_id() {
        let text =
            "# Título ^no\n\nUna idea\nen dos líneas ^idea-1\n\n- Viñeta ^v2\n  - hija\n- otra\n";
        let idea = find(text, "idea-1").unwrap();
        assert_eq!(&text[idea.whole.clone()], "Una idea\nen dos líneas ^idea-1");
        assert_eq!(named(text, &idea), "idea-1");
        let item = find(text, "^v2").unwrap();
        assert_eq!(&text[item.whole.clone()], "- Viñeta ^v2\n  - hija");
        assert!(
            find(text, "no").is_none(),
            "un título no es un bloque con nombre"
        );
        assert_eq!(
            excerpt(text, "idea-1").as_deref(),
            Some("Una idea\nen dos líneas")
        );
        assert_eq!(excerpt(text, "v2").as_deref(), Some("- Viñeta\n  - hija"));
    }

    #[test]
    fn ids_inside_code_properties_or_words_do_not_count() {
        let text = "---\nclave: x ^p\n---\n```\ncódigo ^c\n```\nprecio 3^2\n\npalabra^pegada\n";
        assert!(find(text, "p").is_none());
        assert!(find(text, "c").is_none());
        assert!(find(text, "2").is_none());
        assert!(find(text, "pegada").is_none());
        assert_eq!(blocks(text).len(), 2);
    }

    #[test]
    fn crlf_and_tabs_keep_the_same_blocks() {
        let text = "uno ^a\r\n\r\n-\tdos ^b\r\n\t- hija\r\n";
        assert_eq!(&text[find(text, "a").unwrap().whole], "uno ^a");
        assert_eq!(
            &text[find(text, "b").unwrap().whole],
            "-\tdos ^b\r\n\t- hija"
        );
    }

    #[test]
    fn the_block_at_an_offset_and_by_its_text() {
        let text = "Primero.\n\nSegundo párrafo, ñandú.\n- tarea\n";
        let second = at(text, text.find("ñandú").unwrap()).unwrap();
        assert_eq!(&text[second.whole.clone()], "Segundo párrafo, ñandú.");
        assert_eq!(containing(text, "ñandú"), Some(second));
        assert_eq!(&text[at(text, text.len() - 2).unwrap().whole], "- tarea");
        assert!(containing(text, "no está").is_none());
    }

    #[test]
    fn ensure_adds_a_fresh_id_once() {
        let text = "Una idea.\n\nOtra ^x1\n";
        let block = containing(text, "Una idea").unwrap();
        let (changed, id) = ensure(text, &block, 7);
        let changed = changed.unwrap();
        assert!(valid(&id));
        assert_eq!(changed, format!("Una idea. ^{id}\n\nOtra ^x1\n"));
        let again = find(&changed, &id).unwrap();
        assert_eq!(ensure(&changed, &again, 9), (None, id));
        let other = containing(text, "Otra").unwrap();
        assert_eq!(ensure(text, &other, 1), (None, "x1".to_owned()));
    }

    #[test]
    fn a_fresh_id_never_repeats_one_in_the_note() {
        let block = |t: &str| containing(t, "b").unwrap();
        let (_, first) = ensure("a\n\nb\n", &block("a\n\nb\n"), 3);
        let text = format!("a ^{first}\n\nb\n");
        let (_, second) = ensure(&text, &block(&text), 3);
        assert_ne!(first, second);
    }

    #[test]
    fn valid_ids() {
        assert!(valid("abc-12"));
        assert!(!valid(""));
        assert!(!valid("con espacio"));
        assert!(!valid("ñ"));
    }

    /// Todo estado intermedio de lo que se escribe es una entrada válida: ninguna
    /// combinación de marcas puede hacer fallar al analizador.
    #[test]
    fn no_combination_of_marks_panics_or_breaks_ranges() {
        const PIECES: [&str; 14] = [
            "- ", "\t", "  ", "1. ", "^ab", " ^x-1", "```", "---", "\r\n", "\n", "ñ", "# ",
            "texto", "> ",
        ];
        let mut text = String::new();
        let n = PIECES.len();
        for code in 0..n.pow(4) {
            text.clear();
            let mut c = code;
            for _ in 0..4 {
                text.push_str(PIECES[c % n]);
                c /= n;
            }
            let all = blocks(&text);
            let mut last = 0;
            for b in &all {
                assert!(
                    b.whole.start >= last && b.whole.end <= text.len(),
                    "{text:?}"
                );
                assert!(b.whole.start <= b.tail && b.tail <= b.whole.end, "{text:?}");
                assert!(text.is_char_boundary(b.whole.start) && text.is_char_boundary(b.whole.end));
                if let Some(id) = &b.id {
                    assert!(
                        b.whole.start <= id.start && id.end <= b.whole.end,
                        "{text:?}"
                    );
                    assert!(valid(&text[id.clone()]), "{text:?}");
                }
                last = b.whole.start;
            }
            for (offset, _) in text.char_indices() {
                if let Some(b) = at(&text, offset) {
                    let (changed, id) = ensure(&text, &b, code as u64);
                    let after = changed.as_deref().unwrap_or(&text);
                    assert!(find(after, &id).is_some(), "{text:?} en {offset}");
                }
            }
        }
    }
}

//! Menciones sin enlazar: dónde se escribe el nombre de una nota (o uno de sus `aliases`) sin
//! `[[ ]]`. No cuentan el principio, el código, los enlaces ni las direcciones web.
use crate::workspace::palette::fold;
use std::{ops::Range, path::Path};

/// Nombres más cortos que esto dan demasiadas coincidencias sueltas.
const MIN_CHARS: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Mention {
    /// Línea, contando desde 1.
    pub line: usize,
    /// Lo escrito, en bytes del texto.
    pub range: Range<usize>,
    pub excerpt: String,
}

/// El nombre de la nota y sus alias, sin repetir.
pub fn names(name: &str, text: &str) -> Vec<String> {
    let mut out = vec![name.to_owned()];
    for key in ["aliases", "alias"] {
        match crate::properties::get(text, key) {
            Some(crate::properties::Value::List(items)) => out.extend(items),
            Some(crate::properties::Value::Text(t)) if !t.is_empty() => out.push(t),
            _ => {}
        }
    }
    let mut seen = Vec::new();
    out.retain(|n| {
        let key: String = n.trim().chars().map(fold).collect();
        let keep = key.chars().count() >= MIN_CHARS && !seen.contains(&key);
        seen.push(key);
        keep
    });
    out
}

/// Trozos donde un nombre escrito no es una mención.
fn skipped(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let front = crate::input::visual::front(text);
    if front > 0 {
        out.push(0..front);
    }
    // Bloques de código.
    let mut at = 0;
    let mut fence: Option<(usize, &str)> = None;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let body = line.trim_start();
        match fence {
            Some((from, mark)) if body.starts_with(mark) => {
                out.push(from..at);
                fence = None;
            }
            None if body.starts_with("```") || body.starts_with("~~~") => {
                fence = Some((start, &body[..3]));
            }
            _ => {}
        }
    }
    if let Some((from, _)) = fence {
        out.push(from..text.len());
    }
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &text[i..];
        let close = |open: usize, end: &str| {
            text[i + open..]
                .find(end)
                .map(|e| i + open + e + end.len())
                .filter(|e| !text[i..*e].contains("\n\n"))
        };
        let end = if rest.starts_with("[[") {
            close(2, "]]")
        } else if rest.starts_with('`') {
            close(1, "`")
        } else if rest.starts_with("](") {
            close(2, ")")
        } else if rest.starts_with('<') {
            close(1, ">").filter(|e| !text[i..*e].contains('\n'))
        } else if rest.starts_with("http://") || rest.starts_with("https://") {
            Some(i + rest.find(char::is_whitespace).unwrap_or(rest.len()))
        } else if rest.starts_with('[') {
            // El texto de un enlace Markdown, `[esto](…)`.
            text[i..]
                .find("](")
                .map(|e| i + e)
                .filter(|e| !text[i..*e].contains('\n'))
        } else {
            None
        };
        match end {
            Some(end) => {
                out.push(i..end);
                i = end;
            }
            None => i += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    out
}

fn excerpt(text: &str, range: &Range<usize>) -> String {
    let start = text[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let end = text[range.end..]
        .find('\n')
        .map_or(text.len(), |i| range.end + i);
    let line = text[start..end].trim();
    if line.chars().count() <= 160 {
        return line.to_owned();
    }
    // Una línea larga se recorta alrededor del nombre.
    let from = text[start..range.start]
        .char_indices()
        .rev()
        .nth(60)
        .map_or(start, |(i, _)| start + i);
    let to: String = text[from..end].chars().take(160).collect();
    format!("…{}…", to.trim())
}

/// Las menciones de cualquiera de `names` en `text`, como palabras enteras.
pub fn find(text: &str, names: &[String]) -> Vec<Mention> {
    let wanted: Vec<Vec<char>> = names
        .iter()
        .map(|n| n.trim().chars().map(fold).collect())
        .filter(|n: &Vec<char>| n.len() >= MIN_CHARS)
        .collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let chars: Vec<(usize, char)> = text.char_indices().map(|(i, c)| (i, fold(c))).collect();
    let skip = skipped(text);
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out: Vec<Mention> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let before_ok = i == 0 || !word(chars[i - 1].1);
        let hit = before_ok
            .then(|| {
                // El nombre más largo gana: «Ana María» antes que «Ana».
                wanted
                    .iter()
                    .filter(|name| {
                        chars.len() - i >= name.len()
                            && chars[i..i + name.len()]
                                .iter()
                                .zip(name.iter())
                                .all(|((_, a), b)| a == b)
                            && chars.get(i + name.len()).is_none_or(|(_, c)| !word(*c))
                    })
                    .map(Vec::len)
                    .max()
            })
            .flatten();
        let Some(len) = hit else {
            i += 1;
            continue;
        };
        let start = chars[i].0;
        let end = chars.get(i + len).map_or(text.len(), |(b, _)| *b);
        if !skip.iter().any(|s| s.start < end && start < s.end) {
            let range = start..end;
            out.push(Mention {
                line: text[..start].matches('\n').count() + 1,
                excerpt: excerpt(text, &range),
                range,
            });
        }
        i += len;
    }
    out
}

/// Convierte la mención en un enlace a `target`. Si lo escrito no es el nombre tal cual,
/// se conserva como texto del enlace: `[[Ana López|ana]]`.
pub fn link(text: &str, range: Range<usize>, target: &str) -> String {
    let written = &text[range.clone()];
    let link = if written == target {
        format!("[[{target}]]")
    } else {
        format!("[[{target}|{written}]]")
    };
    format!("{}{link}{}", &text[..range.start], &text[range.end..])
}

/// Notas de la bóveda que mencionan la nota `path` sin enlazarla, con sus menciones. Como
/// mucho `limit` notas. Lee las notas de una en una y no guarda su texto.
pub fn scan(
    root: &Path,
    path: &Path,
    linked: &dyn Fn(&Path) -> bool,
    limit: usize,
) -> Vec<(std::path::PathBuf, Vec<Mention>)> {
    let own = std::fs::read_to_string(path).unwrap_or_default();
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let names = names(&name, &own);
    drop(own);
    let mut out = Vec::new();
    for other in crate::properties::notes(root) {
        if other == path || linked(&other) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&other) else {
            continue;
        };
        let found = find(&text, &names);
        if !found.is_empty() {
            out.push((other, found));
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_whole_words_outside_code_and_links() {
        let text = "---\ntitle: Ñandú\n---\nEl ñandu corre. [[Ñandú]] ya enlaza.\n\
                    `Ñandú` es código y [Ñandú](x.md) un enlace. Ñandúes no cuenta.\n\
                    ```\nÑandú\n```\nhttps://ñandú.cl y por fin ÑANDÚ.\n";
        let names = vec!["Ñandú".to_owned()];
        let found = find(text, &names);
        let written: Vec<&str> = found.iter().map(|m| &text[m.range.clone()]).collect();
        assert_eq!(written, ["ñandu", "ÑANDÚ"]);
        assert_eq!(found[0].line, 4);
        assert_eq!(found[1].excerpt, "https://ñandú.cl y por fin ÑANDÚ.");
        let linked = link(text, found[0].range.clone(), "Ñandú");
        assert!(linked.contains("El [[Ñandú|ñandu]] corre."));
        let exact = "Hola Plan B.";
        let at = find(exact, &["Plan B".to_owned()]);
        assert_eq!(
            link(exact, at[0].range.clone(), "Plan B"),
            "Hola [[Plan B]]."
        );
    }

    #[test]
    fn aliases_count_and_the_longest_name_wins() {
        let note = "---\naliases: [Ana, Ana María]\n---\n";
        let names = names("Ana María López", note);
        assert_eq!(names, ["Ana María López", "Ana", "Ana María"]);
        let found = find("Vi a Ana María ayer y a Ana hoy.", &names);
        let text = "Vi a Ana María ayer y a Ana hoy.";
        let written: Vec<&str> = found.iter().map(|m| &text[m.range.clone()]).collect();
        assert_eq!(written, ["Ana María", "Ana"]);
        // Los nombres de menos de tres letras no buscan nada.
        assert!(names_short().is_empty());
    }

    fn names_short() -> Vec<String> {
        names("Yo", "")
    }
}

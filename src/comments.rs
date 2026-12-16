//! Comentarios sobre un trozo de una nota. El trozo se marca con
//! `<mark data-comment="1">texto</mark>` y los comentarios van al final, dentro de un
//! comentario HTML que las demás apps no muestran:
//!
//! ```text
//! <!-- yggdrasil:comentarios
//! [{"id":"1","autor":"Ana","fecha":"2026-12-16","texto":"¿Seguro?","resuelto":false}]
//! -->
//! ```
use serde::{Deserialize, Serialize};
use std::ops::Range;

const OPEN: &str = "<!-- yggdrasil:comentarios";
const CLOSE: &str = "-->";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    #[serde(rename = "autor")]
    pub author: String,
    #[serde(rename = "fecha")]
    pub date: String,
    #[serde(rename = "texto")]
    pub text: String,
    #[serde(rename = "resuelto", default)]
    pub resolved: bool,
}

/// Dónde está el bloque de comentarios, si lo hay.
fn block(text: &str) -> Option<Range<usize>> {
    let start = text.rfind(OPEN)?;
    let end = text[start..].find(CLOSE)? + start + CLOSE.len();
    Some(start..end)
}

/// Los comentarios de una nota, en el orden en que se hicieron.
pub fn read(text: &str) -> Vec<Comment> {
    block(text)
        .and_then(|range| {
            let inner = &text[range.start + OPEN.len()..range.end - CLOSE.len()];
            serde_json::from_str(inner.trim()).ok()
        })
        .unwrap_or_default()
}

/// La nota con estos comentarios. Sin ninguno, el bloque desaparece.
pub fn write(text: &str, comments: &[Comment]) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let body = match block(text) {
        Some(range) => format!("{}{}", &text[..range.start], &text[range.end..]),
        None => text.to_owned(),
    };
    let body = body.trim_end();
    if comments.is_empty() {
        return format!("{body}{nl}");
    }
    // Una línea por comentario: se lee bien y un cambio toca solo su línea.
    let rows: Vec<String> = comments
        .iter()
        .filter_map(|c| serde_json::to_string(c).ok())
        .collect();
    // `--` no puede ir dentro de un comentario HTML.
    let rows = rows.join(&format!(",{nl}")).replace("--", "-\\u002d");
    format!("{body}{nl}{nl}{OPEN}{nl}[{rows}]{nl}{CLOSE}{nl}")
}

fn open_tag(id: &str) -> String {
    format!("<mark data-comment=\"{id}\">")
}

/// Id del comentario que abre esta etiqueta, si lo es.
pub fn opened_by(html: &str) -> Option<&str> {
    let rest = html.trim().strip_prefix("<mark")?.strip_suffix('>')?.trim();
    let value = rest
        .strip_prefix("data-comment")?
        .trim_start()
        .strip_prefix('=')?
        .trim();
    value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .filter(|id| !id.is_empty())
}

pub fn closes(html: &str) -> bool {
    html.trim() == "</mark>"
}

/// Texto marcado de cada comentario.
pub fn quotes(text: &str) -> Vec<(String, String)> {
    let body = block(text).map_or(text, |range| &text[..range.start]);
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(start) = body[at..].find("<mark data-comment=\"") {
        let start = at + start;
        let Some(tag_end) = body[start..].find('>').map(|i| start + i + 1) else {
            break;
        };
        let Some(id) = opened_by(&body[start..tag_end]) else {
            at = tag_end;
            continue;
        };
        let Some(close) = body[tag_end..].find("</mark>").map(|i| tag_end + i) else {
            break;
        };
        out.push((id.to_owned(), body[tag_end..close].to_owned()));
        at = close + "</mark>".len();
    }
    out
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("Ese texto no está en la nota. Vuelve a leerla.")]
    Missing,
    #[error("Ese texto aparece {0} veces: añade más contexto.")]
    Repeated(usize),
    #[error("El texto que comentas no puede tener saltos de línea ni marcas de otro comentario.")]
    Shape,
    #[error("Escribe el comentario.")]
    Empty,
    #[error("No hay un comentario con ese número.")]
    Unknown,
}

/// Marca `quote` (que debe aparecer una sola vez) y le añade un comentario. Devuelve la nota y
/// el número del comentario.
pub fn add(
    text: &str,
    quote: &str,
    comment: &str,
    author: &str,
    date: &str,
) -> Result<(String, String), Error> {
    let comment = comment.trim();
    if comment.is_empty() {
        return Err(Error::Empty);
    }
    if quote.trim().is_empty() || quote.contains('\n') || quote.contains("<mark") {
        return Err(Error::Shape);
    }
    let end = block(text).map_or(text.len(), |range| range.start);
    let body = &text[..end];
    let at = match body.matches(quote).count() {
        0 => return Err(Error::Missing),
        1 => body.find(quote).unwrap_or_default(),
        n => return Err(Error::Repeated(n)),
    };
    let mut all = read(text);
    let id = (all
        .iter()
        .filter_map(|c| c.id.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
        + 1)
    .to_string();
    let marked = format!(
        "{}{}{quote}</mark>{}",
        &text[..at],
        open_tag(&id),
        &text[at + quote.len()..]
    );
    all.push(Comment {
        id: id.clone(),
        author: author.to_owned(),
        date: date.to_owned(),
        text: comment.to_owned(),
        resolved: false,
    });
    Ok((write(&marked, &all), id))
}

/// Da por resuelto un comentario: se quita la marca del texto y queda en el bloque como
/// resuelto, para el historial.
pub fn resolve(text: &str, id: &str) -> Result<String, Error> {
    let mut all = read(text);
    let Some(comment) = all.iter_mut().find(|c| c.id == id) else {
        return Err(Error::Unknown);
    };
    comment.resolved = true;
    let unmarked = unmark(text, id);
    Ok(write(&unmarked, &all))
}

fn unmark(text: &str, id: &str) -> String {
    let tag = open_tag(id);
    let Some(start) = text.find(&tag) else {
        return text.to_owned();
    };
    let inner = start + tag.len();
    let Some(close) = text[inner..].find("</mark>").map(|i| inner + i) else {
        return text.to_owned();
    };
    format!(
        "{}{}{}",
        &text[..start],
        &text[inner..close],
        &text[close + "</mark>".len()..]
    )
}

/// El texto sin comentarios: sin el bloque del final ni las marcas, para exportar o contar.
pub fn without(text: &str) -> String {
    let body = match block(text) {
        Some(range) => format!("{}{}", &text[..range.start], &text[range.end..]),
        None => text.to_owned(),
    };
    if !body.contains("<mark") {
        return body;
    }
    let mut out = String::with_capacity(body.len());
    let mut rest = body.as_str();
    while let Some(start) = rest.find("<mark data-comment=\"") {
        out.push_str(&rest[..start]);
        let tag_end = rest[start..]
            .find('>')
            .map_or(rest.len(), |i| start + i + 1);
        rest = &rest[tag_end..];
    }
    out.push_str(rest);
    out.replace("</mark>", "")
}

/// Fecha de hoy, `AAAA-MM-DD`, sin depender de la zona horaria (UTC).
pub fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400) as i64;
    // Algoritmo de días a fecha civil de Howard Hinnant.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comment_marks_its_text_and_lives_at_the_end() {
        let note = "# Plan\n\nLanzamos en marzo.\n";
        let (text, id) = add(note, "en marzo", "¿No era abril?", "Ana", "2026-12-16").unwrap();
        assert_eq!(id, "1");
        assert!(text.starts_with(
            "# Plan\n\nLanzamos <mark data-comment=\"1\">en marzo</mark>.\n\n<!-- yggdrasil:comentarios\n"
        ));
        assert!(text.ends_with("-->\n"));
        let all = read(&text);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].text, "¿No era abril?");
        assert_eq!(quotes(&text), vec![("1".to_owned(), "en marzo".to_owned())]);
        // El segundo lleva el número siguiente y el bloque sigue siendo uno.
        let (text, id) = add(&text, "Lanzamos", "Bien", "IA", "2026-12-17").unwrap();
        assert_eq!(id, "2");
        assert_eq!(text.matches(OPEN).count(), 1);
        assert_eq!(read(&text).len(), 2);
    }

    #[test]
    fn the_quote_must_be_there_once() {
        let note = "uno y uno\n";
        assert_eq!(add(note, "dos", "x", "a", "d"), Err(Error::Missing));
        assert_eq!(add(note, "uno", "x", "a", "d"), Err(Error::Repeated(2)));
        assert_eq!(add(note, "uno y", "  ", "a", "d"), Err(Error::Empty));
        assert_eq!(add(note, "uno\ny", "x", "a", "d"), Err(Error::Shape));
    }

    #[test]
    fn resolving_unmarks_the_text_and_keeps_the_record() {
        let (text, id) = add("Hola mundo\n", "mundo", "¿Quién?", "Ana", "2026-12-16").unwrap();
        let done = resolve(&text, &id).unwrap();
        assert!(done.starts_with("Hola mundo\n"));
        assert!(read(&done)[0].resolved);
        assert!(quotes(&done).is_empty());
        assert_eq!(resolve(&done, "9"), Err(Error::Unknown));
        // Sin comentarios, el bloque desaparece.
        assert_eq!(write(&done, &[]), "Hola mundo\n");
    }

    #[test]
    fn a_comment_cannot_close_the_html_comment() {
        let (text, _) = add("Hola\n", "Hola", "a --> b -- c", "Ana", "d").unwrap();
        assert_eq!(text.matches("-->").count(), 1);
        assert_eq!(read(&text)[0].text, "a --> b -- c");
    }

    #[test]
    fn reads_its_tags() {
        assert_eq!(opened_by("<mark data-comment=\"3\">"), Some("3"));
        assert_eq!(opened_by("<mark>"), None);
        assert_eq!(opened_by("<mark data-comment=\"\">"), None);
        assert!(closes("</mark>"));
    }

    #[test]
    fn without_comments_is_the_plain_note() {
        let (text, _) = add("Hola mundo\n", "mundo", "¿Quién?", "Ana", "d").unwrap();
        assert_eq!(without(&text).trim_end(), "Hola mundo");
        assert_eq!(without("sin nada"), "sin nada");
    }

    #[test]
    fn today_is_a_date() {
        let day = today();
        assert_eq!(day.len(), 10);
        assert!(day.starts_with("20"));
    }
}

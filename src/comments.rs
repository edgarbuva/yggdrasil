//! Comentarios sobre un trozo de una nota. El trozo se marca con
//! `<mark data-comment="1">texto</mark>` y los comentarios van al final, dentro de un
//! comentario HTML que las demás apps no muestran:
//!
//! ```text
//! <!-- yggdrasil:comments
//! [{"id":"1","author":"Ana","date":"2026-12-16","text":"¿Seguro?","resolved":false}]
//! -->
//! ```
use serde::{Deserialize, Serialize};
use std::ops::Range;

const OPEN: &str = "<!-- yggdrasil:comments";
/// Como se llamaba el bloque en la 1.2.0: se sigue leyendo y al guardar pasa a `OPEN`.
const LEGACY: &str = "<!-- yggdrasil:comentarios";
const CLOSE: &str = "-->";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    #[serde(alias = "autor")]
    pub author: String,
    #[serde(alias = "fecha")]
    pub date: String,
    #[serde(alias = "texto")]
    pub text: String,
    #[serde(alias = "resuelto", default)]
    pub resolved: bool,
    /// Comentario al que responde. Las respuestas no marcan texto: van con el suyo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
}

/// Dónde está el bloque de comentarios, si lo hay.
fn block(text: &str) -> Option<Range<usize>> {
    let start = [OPEN, LEGACY]
        .into_iter()
        .filter_map(|open| text.rfind(open))
        .max()?;
    let end = text[start..].find(CLOSE)? + start + CLOSE.len();
    Some(start..end)
}

/// Los comentarios de una nota, en el orden en que se hicieron.
pub fn read(text: &str) -> Vec<Comment> {
    block(text)
        .and_then(|range| {
            let inner = &text[range.clone()];
            let open = if inner.starts_with(OPEN) {
                OPEN
            } else {
                LEGACY
            };
            let inner = &inner[open.len()..inner.len() - CLOSE.len()];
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
    if comment.trim().is_empty() {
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
    add_at(text, at..at + quote.len(), comment, author, date)
}

/// Marca el trozo `range` de la nota y le añade un comentario. Sirve aunque ese texto se
/// repita: se marca por posición. Devuelve la nota y el número del comentario.
pub fn add_at(
    text: &str,
    range: Range<usize>,
    comment: &str,
    author: &str,
    date: &str,
) -> Result<(String, String), Error> {
    let comment = comment.trim();
    if comment.is_empty() {
        return Err(Error::Empty);
    }
    let end = block(text).map_or(text.len(), |range| range.start);
    let quote = text.get(range.clone()).ok_or(Error::Missing)?;
    if range.end > end
        || quote.trim().is_empty()
        || quote.contains('\n')
        || quote.contains("<mark")
        || quote.contains("</mark>")
        || inside_mark(&text[..range.start])
    {
        return Err(Error::Shape);
    }
    let mut all = read(text);
    let id = next_id(&all);
    let marked = format!(
        "{}{}{quote}</mark>{}",
        &text[..range.start],
        open_tag(&id),
        &text[range.end..]
    );
    all.push(Comment {
        id: id.clone(),
        author: author.to_owned(),
        date: date.to_owned(),
        text: comment.to_owned(),
        resolved: false,
        reply_to: None,
    });
    Ok((write(&marked, &all), id))
}

/// Si lo que precede deja abierta la marca de otro comentario.
fn inside_mark(before: &str) -> bool {
    match before.rfind("<mark data-comment=\"") {
        Some(open) => !before[open..].contains("</mark>"),
        None => false,
    }
}

fn next_id(all: &[Comment]) -> String {
    (all.iter()
        .filter_map(|c| c.id.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
        + 1)
    .to_string()
}

/// Responde al comentario `id`. Devuelve la nota y el número de la respuesta.
pub fn reply(
    text: &str,
    id: &str,
    comment: &str,
    author: &str,
    date: &str,
) -> Result<(String, String), Error> {
    let comment = comment.trim();
    if comment.is_empty() {
        return Err(Error::Empty);
    }
    let mut all = read(text);
    // Se responde siempre al comentario que abre el hilo.
    let root = match all.iter().find(|c| c.id == id) {
        Some(c) => c.reply_to.clone().unwrap_or_else(|| c.id.clone()),
        None => return Err(Error::Unknown),
    };
    let new = next_id(&all);
    all.push(Comment {
        id: new.clone(),
        author: author.to_owned(),
        date: date.to_owned(),
        text: comment.to_owned(),
        resolved: false,
        reply_to: Some(root),
    });
    Ok((write(text, &all), new))
}

/// Comentarios abiertos con sus respuestas debajo, en el orden en que se hicieron.
pub fn threads(all: &[Comment]) -> Vec<(&Comment, Vec<&Comment>)> {
    all.iter()
        .filter(|c| c.reply_to.is_none() && !c.resolved)
        .map(|c| {
            let replies = all
                .iter()
                .filter(|r| r.reply_to.as_deref() == Some(c.id.as_str()))
                .collect();
            (c, replies)
        })
        .collect()
}

/// Nombre con el que firma quien comenta desde la app: el de Configuración o, si no hay,
/// el del usuario del sistema.
pub fn me() -> String {
    crate::storage::setting(AUTHOR)
        .and_then(|value| value.as_str().map(|s| s.trim().to_owned()))
        .filter(|name| !name.is_empty())
        .or_else(|| {
            std::env::var("USERNAME")
                .or_else(|_| std::env::var("USER"))
                .ok()
                .filter(|name| !name.trim().is_empty())
        })
        .unwrap_or_else(|| "Yo".to_owned())
}

/// Ajuste con el nombre de quien comenta desde la app.
pub const AUTHOR: &str = "comment_author";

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

/// Borra un comentario con sus respuestas y quita su marca del texto. Si es una respuesta,
/// solo se va ella.
pub fn delete(text: &str, id: &str) -> Result<String, Error> {
    let all = read(text);
    if !all.iter().any(|c| c.id == id) {
        return Err(Error::Unknown);
    }
    let kept: Vec<Comment> = all
        .into_iter()
        .filter(|c| c.id != id && c.reply_to.as_deref() != Some(id))
        .collect();
    Ok(write(&unmark(text, id), &kept))
}

/// Borra los comentarios cerrados, con sus respuestas.
pub fn purge(text: &str) -> String {
    let all = read(text);
    let closed: Vec<&str> = all
        .iter()
        .filter(|c| c.resolved && c.reply_to.is_none())
        .map(|c| c.id.as_str())
        .collect();
    let kept: Vec<Comment> = all
        .iter()
        .filter(|c| {
            let root = c.reply_to.as_deref().unwrap_or(&c.id);
            !closed.contains(&root)
        })
        .cloned()
        .collect();
    write(text, &kept)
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
    fn deleting_a_comment_takes_its_mark_and_replies() {
        let (text, _) = add("Lanzamos en marzo.\n", "en marzo", "¿Abril?", "Ana", "1").unwrap();
        let (text, _) = reply(&text, "1", "Sí", "IA", "2").unwrap();
        let (text, _) = add(&text, "Lanzamos", "Bien", "IA", "3").unwrap();
        let text = delete(&text, "1").unwrap();
        assert!(!text.contains("data-comment=\"1\""));
        let left: Vec<String> = read(&text).into_iter().map(|c| c.id).collect();
        assert_eq!(left, ["3"]);
        let text = delete(&text, "3").unwrap();
        assert_eq!(text, "Lanzamos en marzo.\n");
        assert!(delete(&text, "3").is_err());
    }

    #[test]
    fn purging_drops_only_closed_threads() {
        let (text, _) = add("Uno dos.\n", "Uno", "a", "Ana", "1").unwrap();
        let (text, _) = reply(&text, "1", "b", "IA", "2").unwrap();
        let (text, _) = add(&text, "dos", "c", "IA", "3").unwrap();
        let text = resolve(&text, "1").unwrap();
        let left: Vec<String> = read(&purge(&text)).into_iter().map(|c| c.id).collect();
        assert_eq!(left, ["3"]);
    }

    #[test]
    fn notes_from_1_2_0_are_still_read_and_move_to_the_new_names() {
        let old = "Lanzamos <mark data-comment=\"1\">en marzo</mark>.\n\n<!-- yggdrasil:comentarios\n\
                   [{\"id\":\"1\",\"autor\":\"Ana\",\"fecha\":\"2026-12-16\",\"texto\":\"¿Seguro?\",\"resuelto\":false}]\n-->\n";
        let all = read(old);
        assert_eq!(all.len(), 1);
        assert_eq!(
            (all[0].author.as_str(), all[0].text.as_str()),
            ("Ana", "¿Seguro?")
        );
        let (text, _) = add(old, "Lanzamos", "Bien", "IA", "2026-12-17").unwrap();
        assert!(!text.contains(LEGACY));
        assert!(text.contains("\"author\":\"Ana\""));
        assert_eq!(read(&text).len(), 2);
    }

    #[test]
    fn a_comment_marks_its_text_and_lives_at_the_end() {
        let note = "# Plan\n\nLanzamos en marzo.\n";
        let (text, id) = add(note, "en marzo", "¿No era abril?", "Ana", "2026-12-16").unwrap();
        assert_eq!(id, "1");
        assert!(text.starts_with(
            "# Plan\n\nLanzamos <mark data-comment=\"1\">en marzo</mark>.\n\n<!-- yggdrasil:comments\n"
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
    fn a_repeated_text_is_marked_by_position() {
        let note = "uno y uno\n";
        let (text, id) = add_at(note, 6..9, "El segundo", "Ana", "d").unwrap();
        assert_eq!(id, "1");
        assert!(text.starts_with("uno y <mark data-comment=\"1\">uno</mark>\n"));
        // Dentro de otro comentario no se abre uno nuevo.
        let start = text.find("uno</mark>").unwrap();
        assert_eq!(
            add_at(&text, start..start + 2, "x", "a", "d"),
            Err(Error::Shape)
        );
        assert_eq!(add_at(note, 0..9, "x", "a", "d").map(|_| ()), Ok(()));
    }

    #[test]
    fn replies_go_with_their_thread() {
        let (text, id) = add("Hola mundo\n", "mundo", "¿Quién?", "Ana", "d").unwrap();
        let (text, answer) = reply(&text, &id, "Todos", "Luis", "d").unwrap();
        assert_eq!(answer, "2");
        // Responder a una respuesta cuelga del mismo hilo.
        let (text, _) = reply(&text, &answer, "Vale", "Ana", "d").unwrap();
        let all = read(&text);
        let open = threads(&all);
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].1.len(), 2);
        assert!(open[0].1.iter().all(|r| r.reply_to.as_deref() == Some("1")));
        assert_eq!(quotes(&text).len(), 1);
        assert_eq!(reply(&text, "9", "x", "a", "d"), Err(Error::Unknown));
        // Resuelto el hilo, deja de listarse.
        let done = resolve(&text, &id).unwrap();
        assert!(threads(&read(&done)).is_empty());
    }

    #[test]
    fn today_is_a_date() {
        let day = today();
        assert_eq!(day.len(), 10);
        assert!(day.starts_with("20"));
    }
}

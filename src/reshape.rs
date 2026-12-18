//! Fusionar dos notas y sacar un trozo a una nota nueva: solo el texto. Los enlaces los
//! corrige `links::Relocate`; la app y el servidor MCP hacen lo mismo con esto.
use std::ops::Range;

/// El texto de una nota sin sus propiedades del principio.
pub fn body(text: &str) -> &str {
    let rest = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"));
    let Some(rest) = rest else { return text };
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return &rest[at + line.len()..];
        }
        at += line.len();
    }
    text
}

/// `into` con `gone` al final. Lo absorbido pierde sus propiedades, pero sus etiquetas pasan a
/// `into`; si no empieza por un título, se le pone uno con su nombre.
pub fn merged(into: &str, gone: &str, name: &str) -> String {
    let breaks = if into.contains("\r\n") { "\r\n" } else { "\n" };
    let absorbed = body(gone)
        .replace("\r\n", "\n")
        .trim_matches('\n')
        .replace('\n', breaks);
    let mut out = into.trim_end_matches(['\r', '\n']).to_owned();
    if !out.is_empty() {
        out.push_str(breaks);
        out.push_str(breaks);
    }
    if !absorbed.starts_with('#') {
        out.push_str(&format!("## {name}{breaks}{breaks}"));
    }
    out.push_str(&absorbed);
    out.push_str(breaks);
    let tags = crate::tags::property(gone);
    match crate::tags::change(&out, &tags, &[]) {
        Ok(Some(tagged)) if !tags.is_empty() => tagged,
        _ => out,
    }
}

/// `text` con `range` cambiado por un enlace a `target`, y el trozo que sale, sin huecos
/// alrededor.
pub fn cut(text: &str, range: Range<usize>, target: &str) -> (String, String) {
    // Los espacios de los bordes de la selección se quedan fuera del enlace.
    let raw = &text[range.clone()];
    let lead = raw.len() - raw.trim_start_matches([' ', '\t']).len();
    let trail = raw.len() - raw.trim_end_matches([' ', '\t']).len();
    let range = if lead + trail < raw.len() {
        range.start + lead..range.end - trail
    } else {
        range
    };
    let piece = text[range.clone()].trim_matches(['\r', '\n']).to_owned();
    let link = format!("[[{target}]]");
    // Un trozo de líneas enteras deja el enlace en su propia línea.
    let whole = (range.start == 0 || text[..range.start].ends_with('\n'))
        && (range.end == text.len() || text[range.end..].starts_with(['\n', '\r']))
        || text[range.clone()].ends_with('\n');
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..range.start]);
    out.push_str(&link);
    if whole && text[range.clone()].ends_with('\n') {
        out.push_str(if text.contains("\r\n") { "\r\n" } else { "\n" });
    }
    out.push_str(&text[range.end..]);
    (out, piece)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merging_appends_under_a_heading_and_keeps_the_tags() {
        let into = "---\ntags: [casa]\n---\n# Casa\nIdeas\n";
        let gone = "---\ntags: [ñu]\n---\nCompra pan\n";
        assert_eq!(
            merged(into, gone, "Ñu"),
            "---\ntags: [casa, ñu]\n---\n# Casa\nIdeas\n\n## Ñu\n\nCompra pan\n"
        );
        assert_eq!(
            merged("A\r\n", "# Título\nB\n", "X"),
            "A\r\n\r\n# Título\r\nB\r\n"
        );
    }

    #[test]
    fn cutting_leaves_a_link_in_place() {
        let text = "Antes\n## Año\nUno\n## Otro\n";
        let start = text.find("## Año").unwrap();
        let end = text.find("## Otro").unwrap();
        let (rest, piece) = cut(text, start..end, "Año");
        assert_eq!(rest, "Antes\n[[Año]]\n## Otro\n");
        assert_eq!(piece, "## Año\nUno");
        let (rest, piece) = cut("Una frase larga.", 4..10, "Frase");
        assert_eq!(
            (rest.as_str(), piece.as_str()),
            ("Una [[Frase]] larga.", "frase")
        );
    }
}

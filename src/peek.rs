//! El principio de una nota, para enseñarlo en la tarjeta que sale al pasar sobre un
//! `[[enlace]]`. Solo texto: el editor lo dibuja.
use crate::workspace::palette::fold;

/// Líneas y caracteres que caben en la tarjeta.
const LINES: usize = 14;
const CHARS: usize = 900;

fn plain(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(fold)
        .collect()
}

/// Nivel y texto de un título `# …`.
fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.bytes().take_while(|&b| b == b'#').count();
    let rest = line.get(level..)?;
    ((1..=6).contains(&level) && (rest.is_empty() || rest.starts_with(' ')))
        .then(|| (level, rest.trim().trim_end_matches('#').trim()))
}

/// El principio de `text` sin sus propiedades. Con `from`, desde ese título y hasta el
/// siguiente de su nivel; si no existe, desde el principio. Con `^id`, solo ese bloque, o
/// nada si la nota no lo tiene.
pub fn excerpt(text: &str, from: Option<&str>) -> String {
    section(text, from, LINES, CHARS)
}

/// Como `excerpt`, con otros topes: hasta `most` líneas y `chars` bytes.
pub fn section(text: &str, from: Option<&str>, most: usize, chars: usize) -> String {
    if let Some(id) = from.map(str::trim).filter(|f| f.starts_with('^')) {
        return crate::blocks::excerpt(text, id).unwrap_or_default();
    }
    let mut body = text;
    if let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
        && let Some(end) = rest.find("\n---")
    {
        let after = &rest[end + 4..];
        body = after.trim_start_matches(['\r', '\n']);
    }
    let lines: Vec<&str> = body.lines().collect();
    let mut start = 0;
    let mut level = None;
    if let Some(wanted) = from.map(|f| plain(f.trim())).filter(|f| !f.is_empty())
        && let Some((at, found)) = lines.iter().enumerate().find_map(|(n, l)| {
            heading(l)
                .filter(|(_, t)| plain(t) == wanted)
                .map(|h| (n, h.0))
        })
    {
        start = at;
        level = Some(found);
    }
    let mut out = String::new();
    let mut fenced = false;
    for (taken, (n, line)) in lines.iter().enumerate().skip(start).enumerate() {
        if n > start
            && !fenced
            && let (Some(level), Some((other, _))) = (level, heading(line))
            && other <= level
        {
            break;
        }
        if taken == most || out.len() + line.len() > chars && taken > 0 {
            // Pegado a una tabla, el corte sería otra fila.
            if out.trim_end().ends_with('|') {
                out.push('\n');
            }
            out.push('…');
            break;
        }
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        out.push_str(line);
        out.push('\n');
    }
    // Un bloque de código cortado se cierra para que no se trague lo demás.
    if fenced {
        out.push_str("```\n");
    }
    out.trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_excerpt_skips_properties_and_starts_at_the_heading() {
        let text =
            "---\ntags: [a]\n---\n# Año\nIntro\n## Ñandú\nCorre\n### Sub\nMás\n## Otro\nNo\n";
        assert_eq!(
            excerpt(text, None),
            "# Año\nIntro\n## Ñandú\nCorre\n### Sub\nMás\n## Otro\nNo"
        );
        assert_eq!(
            excerpt(text, Some("ÑANDU")),
            "## Ñandú\nCorre\n### Sub\nMás"
        );
        assert!(excerpt(text, Some("No existe")).starts_with("# Año"));
    }

    #[test]
    fn a_block_reference_shows_only_that_block() {
        let text = "# Notas\nAntes.\n\nLa idea clave ^clave\n\nDespués.\n";
        assert_eq!(excerpt(text, Some("^clave")), "La idea clave");
        assert_eq!(excerpt(text, Some("^otra")), "");
    }

    #[test]
    fn a_long_note_is_cut_and_an_open_fence_is_closed() {
        let long: String = (0..40).map(|n| format!("Línea {n}\n")).collect();
        let cut = excerpt(&long, None);
        assert_eq!(cut.lines().count(), LINES + 1);
        assert!(cut.ends_with('…'));
        let code = format!("```rust\n{long}");
        assert!(excerpt(&code, None).ends_with("```"));
    }
}

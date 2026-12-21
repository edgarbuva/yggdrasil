//! Una nota como presentación: una diapositiva por cada `---` que va solo en su línea.
use crate::reshape::body;

/// Las diapositivas de `text`, sin las propiedades del principio ni las vacías. Un `---`
/// dentro de un bloque de código no corta. Lo que no se ve al leer la hoja tampoco sale: los
/// comentarios de Drasil, con sus marcas, y los comentarios HTML.
pub fn split(text: &str) -> Vec<String> {
    let text = crate::comments::without(text);
    let mut slides = Vec::new();
    let mut current = String::new();
    let mut fenced = false;
    let mut hidden = false;
    for raw in body(&text).lines() {
        let trimmed = raw.trim();
        if !hidden && (trimmed.starts_with("```") || trimmed.starts_with("~~~")) {
            fenced = !fenced;
        }
        let shown;
        let line = if fenced {
            raw
        } else {
            shown = unseen(raw, &mut hidden);
            if shown.trim().is_empty() && !raw.trim().is_empty() {
                continue;
            }
            shown.as_str()
        };
        let trimmed = line.trim();
        if !fenced && trimmed == "---" {
            slides.push(std::mem::take(&mut current));
            continue;
        }
        current.push_str(line);
        current.push('\n');
    }
    slides.push(current);
    slides
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

/// `line` sin lo que hay entre `<!--` y `-->`. `hidden` dice si se viene de un comentario que
/// empezó en una línea anterior y sigue abierto al acabar esta.
fn unseen(line: &str, hidden: &mut bool) -> String {
    let mut out = String::new();
    let mut rest = line;
    loop {
        if *hidden {
            match rest.find("-->") {
                Some(end) => {
                    rest = &rest[end + 3..];
                    *hidden = false;
                }
                None => return out,
            }
        } else {
            match rest.find("<!--") {
                Some(start) => {
                    out.push_str(&rest[..start]);
                    rest = &rest[start + 4..];
                    *hidden = true;
                }
                None => {
                    out.push_str(rest);
                    return out;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slides_are_cut_at_lone_rules_but_not_in_code() {
        let text = "---\ntitle: Charla\n---\n# Año\nHola\n---\n\n---\n```\n---\n```\nFin\n";
        assert_eq!(split(text), ["# Año\nHola", "```\n---\n```\nFin"]);
        assert!(split("").is_empty());
    }

    #[test]
    fn comments_stay_out_of_the_slides() {
        let text = "# Plan\nLanzamos <mark data-comment=\"1\">en marzo</mark>.\n<!-- nota -->\n\
                    Uno <!-- a\nb --> dos\n\n<!-- yggdrasil:comments\n\
                    [{\"id\":\"1\",\"author\":\"A\",\"date\":\"2026-12-16\",\"text\":\"x\",\
                    \"resolved\":false}]\n-->\n";
        assert_eq!(split(text), ["# Plan\nLanzamos en marzo.\nUno \n dos"]);
    }
}

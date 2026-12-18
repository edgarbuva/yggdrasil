//! Una nota como presentación: una diapositiva por cada `---` que va solo en su línea.
use crate::reshape::body;

/// Las diapositivas de `text`, sin las propiedades del principio ni las vacías. Un `---`
/// dentro de un bloque de código no corta.
pub fn split(text: &str) -> Vec<String> {
    let mut slides = Vec::new();
    let mut current = String::new();
    let mut fenced = false;
    for line in body(text).lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slides_are_cut_at_lone_rules_but_not_in_code() {
        let text = "---\ntitle: Charla\n---\n# Año\nHola\n---\n\n---\n```\n---\n```\nFin\n";
        assert_eq!(split(text), ["# Año\nHola", "```\n---\n```\nFin"]);
        assert!(split("").is_empty());
    }
}

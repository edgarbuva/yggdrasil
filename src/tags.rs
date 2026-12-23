//! Etiquetas: `#etiqueta` y `#grupo/sub` en el texto, y la propiedad `tags` del principio,
//! como en Obsidian. Funciones puras sobre el Markdown, compartidas por el editor, el índice
//! de la bóveda y el servidor MCP. Mayúsculas y minúsculas no distinguen etiquetas.
use pulldown_cmark::{Event, Options, Parser, Tag};
use std::ops::Range;

/// Una etiqueta escrita en el texto.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Con la almohadilla.
    pub range: Range<usize>,
}

impl Found {
    /// El nombre, sin `#`.
    pub fn name<'a>(&self, text: &'a str) -> &'a str {
        &text[self.range.start + 1..self.range.end]
    }
}

fn allowed(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '/')
}

/// Tramos donde una almohadilla no es etiqueta: código, enlaces, HTML.
fn skipped(text: &str) -> Vec<Range<usize>> {
    let options = Options::ENABLE_WIKILINKS | Options::ENABLE_TABLES;
    Parser::new_ext(text, options)
        .into_offset_iter()
        .filter_map(|(event, span)| match event {
            Event::Code(_)
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::Start(Tag::CodeBlock(_) | Tag::Link { .. } | Tag::HtmlBlock) => Some(span),
            _ => None,
        })
        .collect()
}

/// Nombre válido: al menos una letra (`#1` es un número, no una etiqueta) y sin barras
/// sueltas al principio, al final o dobles.
pub fn valid(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(allowed)
        && name.chars().any(|c| !c.is_ascii_digit() && c != '/')
        && !name.starts_with('/')
        && !name.ends_with('/')
        && !name.contains("//")
}

/// Las etiquetas escritas en el texto, en orden, fuera del principio y del código.
pub fn find(text: &str) -> Vec<Found> {
    if !text.contains('#') {
        return Vec::new();
    }
    let front = crate::input::visual::front(text);
    let skipped = skipped(text);
    let mut out = Vec::new();
    let mut from = front;
    while let Some(i) = text[from..].find('#') {
        let at = from + i;
        from = at + 1;
        let before = text[..at].chars().next_back();
        // Tras una letra, un número u otra almohadilla es parte de otra cosa (`C#`, `a#b`).
        if before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '#' | '&' | '/' | '_')) {
            continue;
        }
        // `[[#Título]]` lleva a una parte de la misma hoja.
        if text[..at].ends_with("[[") {
            continue;
        }
        let len = text[at + 1..]
            .find(|c: char| !allowed(c))
            .unwrap_or(text.len() - at - 1);
        let mut end = at + 1 + len;
        // Una barra al final es puntuación, no parte del nombre.
        while end > at + 1 && text[..end].ends_with('/') {
            end -= 1;
        }
        let name = &text[at + 1..end];
        if !valid(name) || skipped.iter().any(|r| r.contains(&at)) {
            continue;
        }
        from = end;
        out.push(Found { range: at..end });
    }
    out
}

/// Líneas del principio que pertenecen a la propiedad `tags`, sin la de la clave.
fn property_lines(text: &str) -> Option<(Range<usize>, String)> {
    let end = crate::input::visual::front(text);
    if end == 0 {
        return None;
    }
    let mut at = 0;
    let mut found: Option<(Range<usize>, String)> = None;
    for line in text[..end].split_inclusive('\n') {
        let start = at;
        at += line.len();
        let body = line.trim_end_matches(['\r', '\n']);
        if let Some((range, value)) = &mut found {
            let item = body.trim_start();
            if item.starts_with("- ") || body.starts_with([' ', '\t']) && !body.trim().is_empty() {
                range.end = at;
                value.push('\n');
                value.push_str(item);
                continue;
            }
            break;
        }
        let Some(rest) = body
            .strip_prefix("tags")
            .and_then(|rest| rest.trim_start().strip_prefix(':'))
        else {
            continue;
        };
        found = Some((start..at, rest.trim().to_owned()));
    }
    found
}

/// Las etiquetas de la propiedad `tags`: `a, b`, `[a, b]` o una lista con guiones.
pub fn property(text: &str) -> Vec<String> {
    let Some((_, value)) = property_lines(text) else {
        return Vec::new();
    };
    value
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split([',', '\n'])
        .map(|item| {
            item.trim()
                .trim_start_matches("- ")
                .trim()
                .trim_matches(['"', '\''])
                .trim_start_matches('#')
                .to_owned()
        })
        .filter(|name| valid(name))
        .collect()
}

/// Todas las etiquetas de la nota, una vez cada una, con la grafía de la primera vez.
pub fn all(text: &str) -> Vec<String> {
    let mut out: Vec<String> = property(text);
    for found in find(text) {
        out.push(found.name(text).to_owned());
    }
    let mut seen = Vec::new();
    out.retain(|name| {
        let key = name.to_lowercase();
        let new = !seen.contains(&key);
        seen.push(key);
        new
    });
    out
}

/// Si `tag` es `query` o una de sus subetiquetas (`a/b` cuenta para `a`).
pub fn within(tag: &str, query: &str) -> bool {
    let (tag, query) = (
        tag.to_lowercase(),
        query.trim_start_matches('#').to_lowercase(),
    );
    tag == query || tag.starts_with(&format!("{query}/"))
}

fn eol(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// Escribe la propiedad `tags` con estas etiquetas, o la quita si no queda ninguna. El resto
/// del principio queda como estaba.
pub fn set_property(text: &str, tags: &[String]) -> String {
    let value = (!tags.is_empty()).then(|| format!("[{}]", tags.join(", ")));
    match property_lines(text) {
        Some((range, _)) => {
            let line = value
                .map(|v| format!("tags: {v}{}", eol(text)))
                .unwrap_or_default();
            let out = format!("{}{line}{}", &text[..range.start], &text[range.end..]);
            // Un principio que se queda vacío desaparece.
            let front = crate::input::visual::front(&out);
            if front > 0 && out[..front].lines().all(|l| l.trim() == "---") {
                return out[front..].to_owned();
            }
            if front == 0 && out.starts_with("---") {
                let lines: Vec<&str> = out.splitn(3, '\n').collect();
                if lines.len() >= 2 && lines[1].trim() == "---" {
                    return lines.get(2).copied().unwrap_or("").to_owned();
                }
            }
            out
        }
        None => {
            match value {
                // `set_property` pondría la lista entre comillas: se escribe un hueco y se llena.
                Some(v) => crate::input::visual::set_property(text, "tags", Some("__tags__"))
                    .replacen("tags: __tags__", &format!("tags: {v}"), 1),
                None => text.to_owned(),
            }
        }
    }
}

/// Añade y quita etiquetas de la propiedad `tags`, sin tocar el texto. Devuelve `None` si no
/// cambia nada.
pub fn change(text: &str, add: &[String], remove: &[String]) -> Result<Option<String>, String> {
    for name in add.iter().chain(remove) {
        if !valid(name.trim_start_matches('#')) {
            return Err(format!("«{name}» no es una etiqueta válida."));
        }
    }
    let mut tags = property(text);
    let before = tags.clone();
    tags.retain(|t| {
        !remove
            .iter()
            .any(|r| t.eq_ignore_ascii_case(r.trim_start_matches('#')))
    });
    for name in add {
        let name = name.trim_start_matches('#');
        if !tags.iter().any(|t| t.to_lowercase() == name.to_lowercase()) {
            tags.push(name.to_owned());
        }
    }
    Ok((tags != before).then(|| set_property(text, &tags)))
}

/// Cambia `from` por `to` en el texto y en la propiedad, subetiquetas incluidas
/// (`#a/b` pasa a `#c/b`). Devuelve `None` si la nota no la usa.
pub fn rename(text: &str, from: &str, to: &str) -> Option<String> {
    let (from, to) = (from.trim_start_matches('#'), to.trim_start_matches('#'));
    let renamed = |name: &str| -> Option<String> {
        within(name, from).then(|| format!("{to}{}", &name[from.len()..]))
    };
    let mut out = text.to_owned();
    let mut changed = false;
    for found in find(text).into_iter().rev() {
        if let Some(new) = renamed(found.name(text)) {
            out.replace_range(found.range.start + 1..found.range.end, &new);
            changed = true;
        }
    }
    let tags = property(&out);
    let new: Vec<String> = tags
        .iter()
        .map(|t| renamed(t).unwrap_or_else(|| t.clone()))
        .collect();
    if new != tags {
        let mut unique: Vec<String> = Vec::new();
        for tag in new {
            if !unique.iter().any(|u| u.eq_ignore_ascii_case(&tag)) {
                unique.push(tag);
            }
        }
        out = set_property(&out, &unique);
        changed = true;
    }
    changed.then_some(out)
}

/// Una rama del árbol de etiquetas.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// El tramo de esta rama (`sub` en `grupo/sub`).
    pub name: String,
    /// La etiqueta entera (`grupo/sub`).
    pub path: String,
    /// Notas con esta etiqueta o una de sus subetiquetas.
    pub count: usize,
    pub children: Vec<Node>,
}

/// Árbol de etiquetas a partir de las de cada nota. Una nota cuenta una vez por rama.
pub fn tree<'a>(notes: impl IntoIterator<Item = &'a [Box<str>]>) -> Vec<Node> {
    let mut roots: Vec<Node> = Vec::new();
    for tags in notes {
        // Ramas que ya contaron esta nota.
        let mut seen: Vec<String> = Vec::new();
        for tag in tags {
            let mut level = &mut roots;
            let mut path = String::new();
            for part in tag.split('/') {
                if !path.is_empty() {
                    path.push('/');
                }
                path.push_str(part);
                let key = path.to_lowercase();
                let i = match level.iter().position(|n| n.path.to_lowercase() == key) {
                    Some(i) => i,
                    None => {
                        level.push(Node {
                            name: part.to_owned(),
                            path: path.clone(),
                            count: 0,
                            children: Vec::new(),
                        });
                        level.len() - 1
                    }
                };
                if !seen.contains(&key) {
                    level[i].count += 1;
                    seen.push(key);
                }
                level = &mut level[i].children;
            }
        }
    }
    fn sort(level: &mut [Node]) {
        level.sort_by_key(|n| n.name.to_lowercase());
        for node in level {
            sort(&mut node.children);
        }
    }
    sort(&mut roots);
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<&str> {
        find(text).iter().map(|f| f.name(text)).collect()
    }

    #[test]
    fn tags_are_words_after_a_hash_outside_code_and_links() {
        assert_eq!(
            names("Hoy #idea y #proyecto/casa-nueva, pero no C# ni #1 ni `#código`."),
            ["idea", "proyecto/casa-nueva"]
        );
        assert_eq!(names("# Título\n\n## Otro"), Vec::<&str>::new());
        assert_eq!(
            names("[x](https://a.b/#ancla) y [[Nota#Sección]]"),
            Vec::<&str>::new()
        );
        assert_eq!(names("![[#Fórmulas]] y [[#Uno|dos]] [#sí]"), ["sí"]);
        assert_eq!(names("```\n#no\n```\n#sí"), ["sí"]);
        assert_eq!(names("Fin con #barra/."), ["barra"]);
        assert_eq!(names("---\ntitle: #no\n---\n#ñandú"), ["ñandú"]);
    }

    #[test]
    fn the_property_admits_every_way_of_writing_it() {
        assert_eq!(property("---\ntags: a, #b\n---\n"), ["a", "b"]);
        assert_eq!(property("---\ntags: [a, \"b/c\"]\n---\n"), ["a", "b/c"]);
        assert_eq!(
            property("---\ntags:\n  - a\n  - b\ntitle: x\n---\n"),
            ["a", "b"]
        );
        assert_eq!(
            all("---\ntags: [Idea]\n---\nTexto #idea #otra"),
            ["Idea", "otra"]
        );
    }

    #[test]
    fn changing_tags_touches_only_the_property() {
        let text = "---\ntitle: X\ntags:\n  - a\n---\nTexto #b\n";
        let new = change(text, &["c".into()], &["a".into()]).unwrap().unwrap();
        assert_eq!(new, "---\ntitle: X\ntags: [c]\n---\nTexto #b\n");
        let gone = change(&new, &[], &["c".into()]).unwrap().unwrap();
        assert_eq!(gone, "---\ntitle: X\n---\nTexto #b\n");
        let fresh = change("Texto", &["nuevo".into()], &[]).unwrap().unwrap();
        assert_eq!(property(&fresh), ["nuevo"]);
        assert_eq!(change("Texto", &[], &["x".into()]).unwrap(), None);
        assert!(change("x", &["mal tag".into()], &[]).is_err());
    }

    #[test]
    fn renaming_reaches_subtags_and_the_property() {
        let text = "---\ntags: [viaje/japón, otra]\n---\n#viaje y #viaje/tokio, no #viajero\n";
        let new = rename(text, "viaje", "viajes").unwrap();
        assert_eq!(
            new,
            "---\ntags: [viajes/japón, otra]\n---\n#viajes y #viajes/tokio, no #viajero\n"
        );
        assert_eq!(rename("nada", "a", "b"), None);
    }

    #[test]
    fn the_tree_counts_each_note_once_per_branch() {
        let a: Vec<Box<str>> = vec!["a/b".into(), "a/c".into()];
        let b: Vec<Box<str>> = vec!["a".into()];
        let tree = tree([a.as_slice(), b.as_slice()]);
        assert_eq!(tree.len(), 1);
        assert_eq!(tree[0].count, 2);
        assert_eq!(tree[0].children.len(), 2);
        assert_eq!(tree[0].children[0].path, "a/b");
        assert!(within("A/b", "a") && !within("ab", "a"));
    }
}

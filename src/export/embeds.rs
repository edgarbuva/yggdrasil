//! Las incrustaciones (`![[Nota]]`, `![[Nota#Título]]`, `![[#^id]]`) al exportar: el texto de la
//! otra hoja sale entero, como una cita, tal como estaba al exportar.
use super::{Place, read_limited};
use crate::links::{self, Names};
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};
use std::{
    ops::Range,
    path::{Path, PathBuf},
};

/// Incrustaciones dentro de incrustaciones. Más allá se deja el enlace escrito.
const DEEP: usize = 3;
/// Entre todas no pasan de esto: una hoja que incrusta cien veces otra enorme no llena la RAM.
const MOST: usize = 32 * 1024 * 1024;

struct Work<'a> {
    root: &'a Path,
    /// Carpeta de la hoja que se exporta: a ella se refieren las imágenes al final.
    base: &'a Path,
    names: Names,
    quoted: bool,
    /// Las hojas y apartados abiertos ahora mismo, para no dar vueltas.
    open: Vec<(PathBuf, String)>,
    written: usize,
    count: usize,
}

/// Cambia cada incrustación por lo que enseña. `text` es la hoja de `place`. Con `quoted` sale
/// como cita; sin él, suelto, para una diapositiva.
pub fn expand(text: &str, place: &Place, quoted: bool) -> String {
    if !text.contains("![[") {
        return text.to_owned();
    }
    let paths = crate::properties::notes(&place.root);
    let mut work = Work {
        root: &place.root,
        base: place.base(),
        names: Names::of_paths(&place.root, &paths),
        quoted,
        open: Vec::new(),
        written: 0,
        count: 0,
    };
    drop(paths);
    work.expand(text, &place.note)
}

impl Work<'_> {
    fn expand(&mut self, text: &str, note: &Path) -> String {
        let (mut out, mut last) = (String::new(), 0);
        for (range, target) in embeds(text) {
            let Some(shown) = self.shown(&target, text, note) else {
                continue;
            };
            out.push_str(&text[last..range.start]);
            let mut fenced = false;
            for line in shown.lines() {
                let start = line.trim();
                if start.starts_with("```") || start.starts_with("~~~") {
                    fenced = !fenced;
                }
                if self.quoted {
                    out.push_str(if line.is_empty() { ">" } else { "> " });
                } else if start == "---" && !fenced {
                    // Partiría la diapositiva en dos.
                    continue;
                }
                out.push_str(line);
                out.push('\n');
            }
            last = range.end;
        }
        out.push_str(&text[last..]);
        out
    }

    /// Lo que se ve de `target`, escrito en `note`. `None` deja el enlace como estaba.
    fn shown(&mut self, target: &str, text: &str, note: &Path) -> Option<String> {
        let from = links::id(self.root, note)?;
        let missing = || Some(format!("*No se encuentra la hoja «{target}».*\n"));
        let Some(id) = self.names.resolve(target, &from) else {
            return missing();
        };
        let path = links::path(self.root, &id);
        let part = self.names.split(target, &from).1.unwrap_or("").to_owned();
        let key = (path.clone(), part.to_lowercase());
        if self.open.len() >= DEEP || self.open.contains(&key) || self.written > MOST {
            return None;
        }
        let own = id == from;
        // Incrustar la hoja entera dentro de sí misma no acaba nunca.
        if own && part.is_empty() {
            return None;
        }
        let read;
        let whole = if own {
            text
        } else {
            let Some(bytes) = read_limited(&path) else {
                return missing();
            };
            read = String::from_utf8_lossy(&bytes).into_owned();
            &read
        };
        let found = Some(part.as_str()).filter(|p| !p.is_empty());
        let mut inner = crate::peek::section(whole, found, usize::MAX, usize::MAX);
        if inner.trim().is_empty() {
            return Some(format!("*«{target}» está vacío o no existe.*\n"));
        }
        self.written += inner.len();
        self.count += 1;
        if !own {
            inner = crate::bases::expand_queries(&inner, self.root, &path);
            inner = rebased(&inner, &path, self.base, self.root);
            inner = renamed_notes(&inner, self.count);
        }
        self.open.push(key);
        inner = self.expand(&inner, &path);
        self.open.pop();
        // Un apartado ya empieza por su título.
        if !own && (part.is_empty() || part.starts_with('^')) {
            inner = format!("**{}**\n\n{inner}", links::name(&id));
        }
        Some(inner)
    }
}

/// Los párrafos sueltos que son solo una incrustación, y lo que nombran.
fn embeds(text: &str) -> Vec<(Range<usize>, String)> {
    let front = crate::input::visual::front(text);
    let mut depth = 0;
    let mut out = Vec::new();
    for (event, range) in
        Parser::new_ext(&text[front..], Options::ENABLE_WIKILINKS).into_offset_iter()
    {
        match event {
            Event::Start(Tag::Paragraph) if depth == 0 => {
                let range = front + range.start..front + range.end;
                if let Some(target) = crate::input::embed(&text[range.clone()]) {
                    out.push((range, target));
                }
                depth += 1;
            }
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            _ => {}
        }
    }
    out
}

/// `path` escrito desde `base`, como destino de una imagen.
fn relative(path: &Path, base: &Path) -> String {
    let (a, b): (Vec<_>, Vec<_>) = (path.components().collect(), base.components().collect());
    let same = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let up = std::iter::repeat_n("..".to_owned(), b.len() - same);
    let down = a[same..]
        .iter()
        .map(|c| c.as_os_str().to_string_lossy().into_owned());
    let mut out = String::new();
    for c in up.chain(down).collect::<Vec<_>>().join("/").chars() {
        match c {
            '%' | ' ' | '(' | ')' | '<' | '>' | '\\' => out.push_str(&format!("%{:02X}", c as u32)),
            _ => out.push(c),
        }
    }
    out
}

/// Las imágenes de `text`, que están escritas desde la carpeta de `note`, vistas desde `base`.
fn rebased(text: &str, note: &Path, base: &Path, root: &Path) -> String {
    let own = note.parent().unwrap_or(root);
    if own == base || !text.contains("![") {
        return text.to_owned();
    }
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut open: Option<(Range<usize>, PathBuf)> = None;
    let mut alt = String::new();
    for (event, range) in Parser::new_ext(text, Options::ENABLE_WIKILINKS).into_offset_iter() {
        match event {
            Event::Start(Tag::Image {
                link_type: LinkType::Inline | LinkType::WikiLink { .. },
                dest_url,
                ..
            }) => {
                alt.clear();
                open = crate::input::local(own, &dest_url)
                    .filter(|p| p.is_file())
                    .map(|p| (range, p));
            }
            Event::Text(part) if open.is_some() => alt.push_str(&part),
            Event::End(TagEnd::Image) => {
                if let Some((range, path)) = open.take() {
                    let alt = alt.replace(['[', ']', '\n'], " ");
                    edits.push((range, format!("![{alt}]({})", relative(&path, base))));
                }
            }
            _ => {}
        }
    }
    let mut out = text.to_owned();
    for (range, new) in edits.into_iter().rev() {
        out.replace_range(range, &new);
    }
    out
}

/// Las notas al pie de una hoja incrustada llevan su número delante: `[^1]` de dos hojas no son
/// la misma.
fn renamed_notes(text: &str, count: usize) -> String {
    if !text.contains("[^") {
        return text.to_owned();
    }
    let mut at: Vec<usize> = Parser::new_ext(text, Options::ENABLE_FOOTNOTES)
        .into_offset_iter()
        .filter(|(event, _)| {
            matches!(
                event,
                Event::FootnoteReference(_) | Event::Start(Tag::FootnoteDefinition(_))
            )
        })
        .filter_map(|(_, range)| Some(range.start + text[range.clone()].find("[^")? + 2))
        .collect();
    at.sort_unstable();
    at.dedup();
    let mut out = text.to_owned();
    for at in at.into_iter().rev() {
        out.insert_str(at, &format!("inc{count}-"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn vault(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    fn run(dir: &tempfile::TempDir, note: &str) -> String {
        let place = Place {
            note: dir.path().join(note),
            root: dir.path().into(),
        };
        let text = fs::read_to_string(&place.note).unwrap();
        expand(&text, &place, true)
    }

    #[test]
    fn a_note_a_section_and_a_block_come_out_as_quotes() {
        let dir = vault(&[
            (
                "Yo.md",
                "Antes\n\n![[Otra]]\n\n![[Otra#Dos]]\n\n![[Otra#^x]]\n\n![[#^mia]]\n\nMía ^mia\n",
            ),
            (
                "Otra.md",
                "---\na: b\n---\nHola\n\n## Dos\nTexto\n\nBloque ^x\n",
            ),
        ]);
        let out = run(&dir, "Yo.md");
        assert!(out.starts_with("Antes\n\n> **Otra**\n>\n> Hola\n"), "{out}");
        assert!(out.contains("\n\n> ## Dos\n> Texto\n"), "{out}");
        assert!(out.contains("> **Otra**\n>\n> Bloque\n"), "{out}");
        assert!(out.contains("> Mía\n"), "{out}");
        assert!(!out.contains("![[") && !out.contains("a: b"), "{out}");
    }

    #[test]
    fn a_slide_shows_the_embed_without_quotes_and_stays_whole() {
        let dir = vault(&[
            ("Yo.md", "Antes\n\n![[Otra]]\n\nDespués\n"),
            ("Otra.md", "- Uno\n\n---\n\n```\n---\n```\n"),
        ]);
        let place = Place {
            note: dir.path().join("Yo.md"),
            root: dir.path().into(),
        };
        let text = fs::read_to_string(&place.note).unwrap();
        let out = expand(&text, &place, false);
        assert!(!out.contains('>') && out.contains("\n- Uno\n"), "{out}");
        assert!(out.contains("```\n---\n```"), "{out}");
        assert_eq!(crate::slides::split(&out).len(), 1, "{out}");
    }

    #[test]
    fn long_notes_are_whole_and_loops_stop() {
        let long: String = (0..200).map(|n| format!("Línea {n}\n\n")).collect();
        let dir = vault(&[
            ("A.md", "![[B]]\n\n![[Larga]]\n\n![[No está]]\n\n![[A]]\n"),
            ("B.md", "![[A#Uno]]\n\n![[B]]\n"),
            ("Larga.md", &long),
        ]);
        let out = run(&dir, "A.md");
        assert!(out.contains("Línea 199"));
        assert!(out.contains("No se encuentra la hoja «No está»"));
        assert!(out.len() < long.len() * 3 + 2000);
    }

    #[test]
    fn pictures_and_footnotes_of_the_other_note_still_work() {
        let dir = vault(&[
            ("sub/Yo.md", "Mía[^1]\n\n![[Otra]]\n\n[^1]: uno\n"),
            (
                "otra/Otra.md",
                "![foto](img/a%20b.png) y ![[c.png]] cita[^1] `[^1]`\n\n[^1]: dos\n",
            ),
            ("otra/img/a b.png", "x"),
            ("otra/c.png", "x"),
        ]);
        let out = run(&dir, "sub/Yo.md");
        assert!(out.contains("![foto](../otra/img/a%20b.png)"), "{out}");
        assert!(out.contains("](../otra/c.png)"), "{out}");
        assert!(out.contains("cita[^inc1-1] `[^1]`"), "{out}");
        assert!(out.contains("> [^inc1-1]: dos"), "{out}");
        assert!(
            out.contains("Mía[^1]") && out.contains("\n[^1]: uno"),
            "{out}"
        );
    }

    #[test]
    fn code_and_inline_mentions_are_left_alone() {
        let dir = vault(&[
            ("Yo.md", "```\n![[Otra]]\n```\n\nVer ![[Otra]] aquí\n"),
            ("Otra.md", "Hola"),
        ]);
        assert_eq!(
            run(&dir, "Yo.md"),
            "```\n![[Otra]]\n```\n\nVer ![[Otra]] aquí\n"
        );
    }
}

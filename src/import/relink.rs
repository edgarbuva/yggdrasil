//! Los enlaces de una hoja importada: a dónde llevaban en su sitio y cómo se escriben en el
//! nuevo. Los que van a una hoja quedan como `[[Hoja]]`, para que salgan en el mapa.
use super::{file_name, loosely, parent, split_ext};
use crate::{links, workspace::header};
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag};
use std::{collections::HashMap, ops::Range, path::Path};

/// Los archivos de origen, para encontrar lo que nombra un enlace.
#[derive(Default)]
pub struct Index {
    /// Por su ruta entera y por su nombre, sin mayúsculas ni acentos.
    paths: HashMap<String, usize>,
    names: HashMap<String, Vec<usize>>,
    /// Ruta de origen y ruta nueva de cada uno.
    pub items: Vec<(String, String)>,
}

impl Index {
    pub fn push(&mut self, from: String, to: String) {
        let at = self.items.len();
        self.paths.entry(from.clone()).or_insert(at);
        self.paths.entry(loosely(&from)).or_insert(at);
        self.names
            .entry(loosely(file_name(&from)))
            .or_default()
            .push(at);
        self.items.push((from, to));
    }

    /// Otro nombre con el que se puede enlazar (el identificador de una nota de Bear).
    pub fn alias(&mut self, name: &str, at: usize) {
        self.names.entry(loosely(name)).or_default().push(at);
    }

    /// Lo que nombra `target` escrito en la carpeta `dir`: su ruta desde ahí, desde la raíz
    /// o solo su nombre, con o sin «.md».
    pub fn find(&self, target: &str, dir: &str) -> Option<usize> {
        let target = target.trim().replace('\\', "/");
        let near = join(dir, &target);
        let far = join("", &target);
        for path in [near.as_deref(), far.as_deref()].into_iter().flatten() {
            for path in [path.to_owned(), format!("{path}.md")] {
                if let Some(at) = self
                    .paths
                    .get(&path)
                    .or_else(|| self.paths.get(&loosely(&path)))
                {
                    return Some(*at);
                }
            }
        }
        let wanted = loosely(target.trim_start_matches(['.', '/']));
        let name = file_name(&wanted);
        [name.to_owned(), format!("{name}.md")]
            .iter()
            .filter_map(|name| self.names.get(name))
            .flatten()
            .filter(|at| {
                let path = loosely(&self.items[**at].0);
                let path = path.strip_suffix(".md").unwrap_or(&path);
                let wanted = wanted.strip_suffix(".md").unwrap_or(&wanted);
                !wanted.contains('/')
                    || path
                        .strip_suffix(wanted)
                        .is_some_and(|rest| rest.is_empty() || rest.ends_with('/'))
            })
            .min_by_key(|at| {
                let path = &self.items[**at].0;
                (parent(path) != dir, path.matches('/').count(), **at)
            })
            .copied()
    }
}

/// `dir` más `path`, resolviendo los «..»; `None` si se sale.
fn join(dir: &str, path: &str) -> Option<String> {
    let whole = path.starts_with('/');
    let mut parts: Vec<&str> = if whole { "" } else { dir }
        .split('/')
        .filter(|p| !p.is_empty())
        .collect();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// Cómo se llega de la hoja `from` al archivo `to`, listo para ir entre paréntesis.
pub fn relative(from: &str, to: &str) -> String {
    let here: Vec<_> = parent(from).split('/').filter(|p| !p.is_empty()).collect();
    let there: Vec<_> = to.split('/').collect();
    let same = here
        .iter()
        .zip(&there[..there.len() - 1])
        .take_while(|(a, b)| a == b)
        .count();
    let path = "../".repeat(here.len() - same) + &there[same..].join("/");
    // Un «%» del nombre se leería como un código.
    let path = path.replace('%', "%25");
    if path.contains([' ', '(', ')']) {
        format!("<{path}>")
    } else {
        path
    }
}

/// Un texto que puede ir entre corchetes sin cerrarlos antes de tiempo.
pub fn label(text: &str) -> String {
    text.replace(['[', ']', '\n'], " ").trim().to_owned()
}

pub fn decode(dest: &str) -> String {
    let bytes = dest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%')
            .then(|| dest.get(i + 1..i + 3))
            .flatten()
            .filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| dest.to_owned())
}

/// Dirección de internet o de otra aplicación: `https:`, `mailto:`, `bear:`…
fn elsewhere(dest: &str) -> bool {
    dest.starts_with('#')
        || dest.starts_with("//")
        || dest.split_once(':').is_some_and(|(scheme, _)| {
            scheme.len() > 1
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        })
}

pub struct Place<'a> {
    pub index: &'a Index,
    /// Todas las hojas de la rama, con las nuevas.
    pub names: &'a links::Names,
    /// Carpeta de la importación, con la que empiezan los identificadores.
    pub folder: &'a str,
    /// La hoja, en su sitio y en el nuevo.
    pub from: &'a str,
    pub to: &'a str,
}

impl Place<'_> {
    fn id(&self, path: &str) -> String {
        format!(
            "{}/{}",
            self.folder,
            path.strip_suffix(".md").unwrap_or(path)
        )
    }

    /// El nombre más corto con el que `[[…]]` lleva a la hoja `to`.
    fn name(&self, to: &str) -> Option<String> {
        self.names.shortest(&self.id(to), &self.id(self.to))
    }

    fn wiki(&self, raw: &str, lost: &mut Vec<String>) -> Option<String> {
        let (target, shown) = links::parts(raw)?;
        let embed = raw.starts_with('!');
        let (whole, shown) = (raw[target].trim(), raw[shown].trim());
        let (name, part) = match whole.split_once('#') {
            // «C#» también es un nombre.
            Some(_) if self.index.find(whole, parent(self.from)).is_some() => (whole, ""),
            Some((name, _)) => (name, &whole[name.len()..]),
            None => (whole, ""),
        };
        if name.is_empty() {
            return None;
        }
        let dir = parent(self.from);
        let (at, part) = match self.index.find(name, dir) {
            Some(at) => (at, part.to_owned()),
            // En Bear el apartado va tras una barra: [[Nota/Apartado]].
            None => match name
                .split_once('/')
                .and_then(|(n, p)| Some((self.index.find(n, dir)?, p)))
            {
                Some((at, title)) => (at, format!("#{title}")),
                None => {
                    lost.push(name.to_owned());
                    return None;
                }
            },
        };
        let to = &self.index.items[at].1;
        let has_label = raw.contains('|');
        if to.ends_with(".md") {
            let short = self.name(to)?;
            let bar = if raw.contains("\\|") { "\\|" } else { "|" };
            let mark = if embed { "!" } else { "" };
            return Some(if has_label {
                format!("{mark}[[{short}{part}{bar}{shown}]]")
            } else if embed || short.eq_ignore_ascii_case(name) || !short.contains('/') {
                format!("{mark}[[{short}{part}]]")
            } else {
                // Se sigue leyendo como antes, no con la ruta.
                format!("{mark}[[{short}{part}{bar}{name}{part}]]")
            });
        }
        // `|300` y `|300x200` son un tamaño, no un nombre.
        let size = shown.chars().all(|c| c.is_ascii_digit() || c == 'x');
        let text = if has_label && !size {
            shown
        } else {
            file_name(name)
        };
        Some(self.file(text, to, embed))
    }

    fn file(&self, text: &str, to: &str, embed: bool) -> String {
        let image = embed && header::drawable(Path::new(to));
        let text = if image { split_ext(text).0 } else { text };
        format!(
            "{}[{}]({})",
            if image { "!" } else { "" },
            label(text),
            relative(self.to, to)
        )
    }

    fn inline(
        &self,
        raw: &str,
        dest: &str,
        title: &str,
        image: bool,
        lost: &mut Vec<String>,
    ) -> Option<String> {
        if dest.is_empty() {
            return None;
        }
        // Bear enlaza sus notas con su identificador.
        let other = dest
            .strip_prefix("bear://x-callback-url/open-note?")
            .and_then(|q| q.split('&').find_map(|p| p.strip_prefix("id=")));
        if other.is_none() && elsewhere(dest) {
            return None;
        }
        let path = decode(other.unwrap_or(dest));
        let (name, part) = match self.index.find(&path, parent(self.from)) {
            Some(_) => (path.as_str(), ""),
            None => match path.split_once('#') {
                Some((name, _)) => (name, &path[name.len()..]),
                None => (path.as_str(), ""),
            },
        };
        let Some(at) = self.index.find(name, parent(self.from)) else {
            lost.push(path.clone());
            return None;
        };
        let to = &self.index.items[at].1;
        let end = raw.rfind("](")?;
        let text = raw.get(if image { 2 } else { 1 }..end)?;
        if to.ends_with(".md") && !image && !text.contains(['[', ']', '|', '\n', '`', '*', '_']) {
            let short = self.name(to)?;
            let text = text.trim();
            return Some(if text.is_empty() || (text == short && part.is_empty()) {
                format!("[[{short}{part}]]")
            } else {
                format!("[[{short}{part}|{text}]]")
            });
        }
        let new = relative(self.to, to);
        let same = join(parent(self.to), &decode(dest)).as_deref() == Some(to.as_str());
        if same && !dest.contains(' ') {
            return None;
        }
        let new = match (part, new.strip_suffix('>')) {
            ("", _) => new,
            (part, Some(open)) => format!("{open}{part}>"),
            (part, None) => format!("{new}{}", part.replace(' ', "%20")),
        };
        let title = match title.replace(['"', '\n'], " ") {
            t if t.is_empty() => t,
            t => format!(" \"{t}\""),
        };
        Some(format!(
            "{}[{text}]({new}{title})",
            if image { "!" } else { "" }
        ))
    }

    /// El texto con sus enlaces puestos al día, y los que no llevan a nada.
    pub fn rewrite(&self, text: &str) -> (String, Vec<String>) {
        let mut lost = Vec::new();
        let options = Options::ENABLE_WIKILINKS
            | Options::ENABLE_TABLES
            | Options::ENABLE_MATH
            | Options::ENABLE_FOOTNOTES;
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        for (event, span) in Parser::new_ext(text, options).into_offset_iter() {
            let (kind, dest, title, image) = match event {
                Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    title,
                    ..
                }) => (link_type, dest_url, title, false),
                Event::Start(Tag::Image {
                    link_type,
                    dest_url,
                    title,
                    ..
                }) => (link_type, dest_url, title, true),
                _ => continue,
            };
            let raw = &text[span.clone()];
            let new = match kind {
                LinkType::WikiLink { .. } => self.wiki(raw, &mut lost),
                LinkType::Inline => self.inline(raw, &dest, &title, image, &mut lost),
                _ => None,
            };
            let Some(new) = new.filter(|new| new != raw) else {
                continue;
            };
            // Una imagen dentro de un enlace: gana la de dentro, que es la que se ve.
            while edits.last().is_some_and(|(last, _)| last.end > span.start) {
                edits.pop();
            }
            edits.push((span, new));
        }
        let mut out = String::with_capacity(text.len() + 64);
        let mut at = 0;
        for (range, new) in edits {
            out.push_str(&text[at..range.start]);
            out.push_str(&new);
            at = range.end;
        }
        out.push_str(&text[at..]);
        (out, lost)
    }
}

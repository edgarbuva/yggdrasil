//! Los subrayados de un PDF, con lo que dicen y en qué página, y la hoja que los recoge. Lee
//! resaltados, subrayados, tachados y notas adhesivas; el PDF nunca se cambia.
mod objects;
mod text;

use objects::{Dict, File, Obj};
use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use text::Letter;

/// Un PDF más grande suele ser un libro escaneado: leerlo ocuparía demasiada memoria.
const MAX_FILE: u64 = 300 * 1024 * 1024;
const MAX_PAGES: usize = 20_000;
const MAX_FOUND: usize = 5_000;
const MAX_TEXT: usize = 8_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Mark,
    Under,
    Strike,
    Note,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mark => "resaltado",
            Self::Under => "subrayado",
            Self::Strike => "tachado",
            Self::Note => "nota",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Highlight {
    /// Desde 1.
    pub page: usize,
    pub kind: Kind,
    /// Lo que dice el texto marcado. Vacío en una nota suelta o en una página escaneada.
    pub text: String,
    pub comment: String,
    /// El mismo mientras no se mueva ni cambie lo marcado.
    pub id: String,
}

pub fn read(path: &Path) -> io::Result<Vec<Highlight>> {
    let meta = fs::metadata(path)?;
    if !meta.is_file() {
        return Err(io::Error::other("Eso no es un archivo."));
    }
    if meta.len() > MAX_FILE {
        return Err(io::Error::other("El PDF pasa de 300 MB."));
    }
    parse(&fs::read(path)?)
}

fn parse(data: &[u8]) -> io::Result<Vec<Highlight>> {
    let head = &data[..data.len().min(1024)];
    if !head.windows(5).any(|w| w == b"%PDF-") {
        return Err(io::Error::other("Ese archivo no es un PDF."));
    }
    let file = File::open(data);
    if file.locked {
        return Err(io::Error::other(
            "El PDF está protegido. Guarda una copia sin protección y prueba con ella.",
        ));
    }
    let root = file.root.as_ref().map(|root| file.get(root));
    let Some(root) = root.as_ref().and_then(Obj::dict) else {
        return Err(io::Error::other("El PDF está dañado y no se pudo leer."));
    };
    let mut pages = Vec::new();
    if let Some(top) = root.get("Pages") {
        walk(&file, top, &Obj::Null, &mut HashSet::new(), &mut pages);
    }
    let mut out = Vec::new();
    let mut ids = HashSet::new();
    for (i, (page, resources)) in pages.iter().enumerate() {
        let found = page_marks(&file, page, resources, i + 1);
        for mut mark in found {
            if out.len() == MAX_FOUND {
                return Ok(out);
            }
            // Dos iguales en el mismo sitio no comparten nombre.
            let base = mark.id.clone();
            let mut n = 2;
            while !ids.insert(mark.id.clone()) {
                mark.id = format!("{base}-{n}");
                n += 1;
            }
            out.push(mark);
        }
    }
    Ok(out)
}

/// Las páginas en orden, con las fuentes que heredan.
fn walk(file: &File, node: &Obj, above: &Obj, seen: &mut HashSet<u32>, out: &mut Vec<(Dict, Obj)>) {
    // Un árbol que se muerde la cola no se recorre dos veces.
    let again = matches!(node, Obj::Ref(id) if !seen.insert(*id));
    if again || out.len() >= MAX_PAGES {
        return;
    }
    let node = file.get(node);
    let Some(dict) = node.dict() else { return };
    let own = file.at(dict, "Resources");
    let resources = if own.dict().is_some() { &own } else { above };
    match file.at(dict, "Kids") {
        Obj::Arr(kids) if seen.len() < MAX_PAGES * 4 => {
            for kid in kids.iter().filter(|kid| matches!(kid, Obj::Ref(_))) {
                walk(file, kid, resources, seen, out);
            }
        }
        _ => out.push((dict.clone(), resources.clone())),
    }
}

/// Un recuadro alineado con la página.
#[derive(Clone, Copy)]
struct Area {
    left: f64,
    right: f64,
    low: f64,
    high: f64,
}

fn page_marks(file: &File, page: &Dict, resources: &Obj, number: usize) -> Vec<Highlight> {
    // El texto de la página se saca una vez, y solo si hay algo marcado en ella.
    let mut letters: Option<Vec<Letter>> = None;
    let mut out: Vec<(f64, Highlight)> = Vec::new();
    for item in file.at(page, "Annots").list().iter().take(MAX_FOUND) {
        let item = file.get(item);
        let Some(dict) = item.dict() else { continue };
        let subtype = file.at(dict, "Subtype");
        let kind = match subtype.name() {
            Some("Highlight") => Kind::Mark,
            Some("Underline" | "Squiggly") => Kind::Under,
            Some("StrikeOut") => Kind::Strike,
            // Las respuestas y los cambios de estado cuelgan de otra anotación.
            Some("Text" | "FreeText") if !dict.contains_key("IRT") => Kind::Note,
            _ => continue,
        };
        let hidden = file.at(dict, "F").num().unwrap_or(0.) as u32 & 2 != 0;
        let comment = match file.at(dict, "Contents") {
            Obj::Str(text) => tidy(&words(&text)),
            _ => String::new(),
        };
        let areas = if kind == Kind::Note {
            Vec::new()
        } else {
            quads(file, dict)
        };
        if hidden || kind == Kind::Note && comment.is_empty() {
            continue;
        }
        let mut text = String::new();
        if !areas.is_empty() {
            let letters = letters.get_or_insert_with(|| text::letters(file, page, resources));
            text = under(letters, &areas);
        }
        let rect = numbers(file, &file.at(dict, "Rect"));
        let top = (areas.iter().map(|a| a.high))
            .chain(rect.get(3).copied())
            .fold(f64::MIN, f64::max);
        // Algunos programas repiten en el comentario lo que está marcado.
        let same = |a: &str, b: &str| a.split_whitespace().eq(b.split_whitespace());
        let comment = if same(&comment, &text) {
            String::new()
        } else {
            comment
        };
        let sides: Vec<_> = rect.iter().map(|n| n.round().to_string()).collect();
        let mark = format!("{number} {} {} {text}", kind.label(), sides.join(" "));
        out.push((
            top,
            Highlight {
                page: number,
                kind,
                text,
                comment,
                id: format!("pdf-{:08x}", digest(&mark)),
            },
        ));
    }
    // Como se lee la página, de arriba abajo.
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().map(|(_, mark)| mark).collect()
}

/// FNV-1a. Queda escrito en las hojas: no puede depender de la versión de Rust ni del sistema.
fn digest(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |hash, b| {
        (hash ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

fn numbers(file: &File, list: &Obj) -> Vec<f64> {
    let all = list.list().iter().take(8 * 2000);
    all.filter_map(|o| file.get(o).num()).collect()
}

/// Un recuadro por cada renglón marcado.
fn quads(file: &File, dict: &Dict) -> Vec<Area> {
    let points = numbers(file, &file.at(dict, "QuadPoints"));
    let area = |xs: &[f64], ys: &[f64]| Area {
        left: xs.iter().copied().fold(f64::MAX, f64::min),
        right: xs.iter().copied().fold(f64::MIN, f64::max),
        low: ys.iter().copied().fold(f64::MAX, f64::min),
        high: ys.iter().copied().fold(f64::MIN, f64::max),
    };
    let (quads, _) = points.as_chunks::<8>();
    if !quads.is_empty() {
        return quads
            .iter()
            .map(|q| area(&[q[0], q[2], q[4], q[6]], &[q[1], q[3], q[5], q[7]]))
            .collect();
    }
    match numbers(file, &file.at(dict, "Rect")).as_slice() {
        [a, b, c, d] => vec![area(&[*a, *c], &[*b, *d])],
        _ => Vec::new(),
    }
}

/// Lo que queda debajo de los recuadros, con sus espacios y sin los guiones de fin de renglón.
fn under(letters: &[Letter], areas: &[Area]) -> String {
    let mut out = String::new();
    let mut used = HashSet::new();
    for area in areas {
        let mut line: Vec<(usize, &Letter)> = letters
            .iter()
            .enumerate()
            .filter(|(i, l)| {
                let (x, y) = l.middle;
                x >= area.left
                    && x <= area.right
                    && y >= area.low
                    && y <= area.high
                    && used.insert(*i)
            })
            .collect();
        let level = |l: &Letter| (l.end.1 - l.start.1).abs() < (l.end.0 - l.start.0).abs();
        if line.iter().all(|(_, l)| level(l)) {
            line.sort_by(|a, b| a.1.start.0.total_cmp(&b.1.start.0));
        }
        let mut last: Option<&Letter> = None;
        for (_, letter) in line {
            match last {
                Some(before) => {
                    let gap = (letter.start.0 - before.end.0).hypot(letter.start.1 - before.end.1);
                    if gap > letter.size * 0.2 {
                        out.push(' ');
                    }
                }
                None if out.ends_with('-')
                    && letter.text.starts_with(char::is_lowercase)
                    && out[..out.len() - 1].ends_with(char::is_alphabetic) =>
                {
                    out.pop();
                }
                None => out.push(' '),
            }
            out += &letter.text;
            last = Some(letter);
        }
        if out.len() > MAX_TEXT {
            break;
        }
    }
    tidy(&out)
}

/// Los espacios de más y los guiones blandos sobran; las ligaduras, en sus letras.
fn tidy(text: &str) -> String {
    let text: String = text
        .chars()
        .filter(|c| *c != '\u{ad}' && (!c.is_control() || c.is_whitespace()))
        .take(MAX_TEXT)
        .collect();
    let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for (one, two) in [
        ('ﬀ', "ff"),
        ('ﬁ', "fi"),
        ('ﬂ', "fl"),
        ('ﬃ', "ffi"),
        ('ﬄ', "ffl"),
    ] {
        if text.contains(one) {
            text = text.replace(one, two);
        }
    }
    text
}

/// Un texto del documento: UTF-16 o UTF-8 con su marca, o el alfabeto propio del PDF.
fn words(bytes: &[u8]) -> String {
    let units = |swap: bool| {
        let (pairs, _) = bytes[2..].as_chunks::<2>();
        let units = pairs.iter().map(move |pair| {
            let pair = *pair;
            if swap {
                u16::from_le_bytes(pair)
            } else {
                u16::from_be_bytes(pair)
            }
        });
        String::from_utf16_lossy(&units.collect::<Vec<_>>())
    };
    match bytes {
        [0xfe, 0xff, ..] => units(false),
        [0xff, 0xfe, ..] => units(true),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => (bytes.iter())
            .map(|b| match b {
                b'\n' | b'\r' | b'\t' => ' ',
                0x80..=0x9f => {
                    const HIGH: &str = "•†‡…—–ƒ⁄‹›−‰„“”‘’‚™ﬁﬂŁŒŠŸŽıłœšž\0";
                    HIGH.chars().nth(usize::from(b - 0x80)).unwrap_or(' ')
                }
                0xa0 => '€',
                b => text::windows(*b),
            })
            .collect(),
    }
}

/// Lo que un enlace de Markdown no admite dentro de `<…>`.
fn link(path: &str) -> String {
    let path = path.replace('%', "%25");
    path.replace('<', "%3C")
        .replace('>', "%3E")
        .replace('#', "%23")
}

/// Un texto ajeno como cita: que no se lea como título, lista ni enlace.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if "\\`*_[]<>#|~$^!".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    // «1. » o «- » al empezar harían una lista.
    match out.chars().next() {
        Some('-' | '+' | '=') => format!("\\{out}"),
        Some(c) if c.is_ascii_digit() => {
            let digits = out.chars().take_while(char::is_ascii_digit).count();
            match out[digits..].chars().next() {
                Some('.' | ')') => format!("{}\\{}", &out[..digits], &out[digits..]),
                _ => out,
            }
        }
        _ => out,
    }
}

/// Los subrayados en Markdown, saltando los que ya están en `old`. `pdf` es la ruta del PDF
/// contada desde la carpeta de la hoja.
fn write(marks: &[Highlight], pdf: &str, old: &str, page: &mut usize) -> (String, usize) {
    let known: HashSet<&str> = old
        .lines()
        .filter_map(|line| line.trim_end().rsplit_once(" ^"))
        .map(|(_, id)| id)
        .collect();
    let (mut out, mut added) = (String::new(), 0);
    for mark in marks.iter().filter(|m| !known.contains(m.id.as_str())) {
        if mark.page != *page {
            *page = mark.page;
            out += &format!("## Página {}\n\n", mark.page);
        }
        let said = match (mark.kind, mark.text.is_empty()) {
            (Kind::Note, _) => plain(&mark.comment),
            (_, true) => "(sin texto: la página es una imagen)".into(),
            (Kind::Strike, _) => format!("~~{}~~", plain(&mark.text)),
            _ => plain(&mark.text),
        };
        out += &format!(
            "> {said} [p. {}](<{}#page={}>) ^{}\n\n",
            mark.page,
            link(pdf),
            mark.page,
            mark.id
        );
        if mark.kind != Kind::Note && !mark.comment.is_empty() {
            out += &format!("{}\n\n", plain(&mark.comment));
        }
        added += 1;
    }
    (out, added)
}

pub struct Noted {
    pub note: PathBuf,
    pub added: usize,
}

/// Escribe la hoja «Subrayados de …» de un PDF de la rama, al lado de él, o en la raíz si está
/// en `adjuntos`. Si ya existe, solo le añade al final los que falten.
pub fn note(root: &Path, pdf: &Path) -> io::Result<Noted> {
    let marks = read(pdf)?;
    if marks.is_empty() {
        return Err(io::Error::other("Ese PDF no tiene nada subrayado."));
    }
    let dir = pdf.parent().filter(|dir| dir.starts_with(root));
    let attached = root.join(crate::workspace::header::FOLDER);
    let dir = dir
        .filter(|dir| !dir.starts_with(&attached))
        .unwrap_or(root);
    let stem = pdf.file_stem().unwrap_or_default().to_string_lossy();
    let title = crate::import::clean(&format!("Subrayados de {stem}"));
    let note = dir.join(format!("{title}.md"));
    let target = crate::mcp::inside(dir, pdf);
    let old = match fs::read_to_string(&note) {
        Ok(old) => old,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let mut page = 0;
    let (text, added) = write(&marks, &target, &old, &mut page);
    if added > 0 {
        if old.is_empty() {
            let head = format!("Del PDF [{}](<{}>).\n\n", plain(&stem), link(&target));
            let mut file = fs::File::create_new(&note)?;
            file.write_all(format!("{head}{}\n", text.trim_end()).as_bytes())?;
        } else {
            let text = format!("{}\n\n{}\n", old.trim_end(), text.trim_end());
            let registry = yggdrasil::storage::data().ok();
            let registry = registry.map(|data| yggdrasil::storage::registry_in(&data));
            crate::workspace::outside::save(registry.as_deref(), &note, &old, &text)?;
        }
    }
    Ok(Noted { note, added })
}

#[cfg(test)]
pub(crate) mod tests;

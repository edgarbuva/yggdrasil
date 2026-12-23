//! Trae hojas de Obsidian, Notion, Bear y Evernote. Todo entra en una carpeta nueva de la
//! rama, así que no pisa nada y se puede mirar, mover o borrar de una vez; lo de origen solo
//! se lee. Va archivo a archivo: en memoria quedan los nombres y la hoja que se está pasando.
//! Al final deja una hoja con el informe. No usa GPUI: el servidor MCP importa igual.
mod archive;
mod enml;
mod evernote;
mod relink;
mod trees;

use crate::workspace::palette::fold;
use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::SystemTime,
};

/// Lo que se enseña de cada lista del informe.
const LISTED: usize = 200;
const REPORT: &str = "Informe de importación";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Obsidian,
    Notion,
    Bear,
    Evernote,
    /// Una carpeta o un ZIP con hojas Markdown de cualquier otro sitio.
    Markdown,
}

impl Origin {
    pub fn name(self) -> &'static str {
        match self {
            Self::Obsidian => "Obsidian",
            Self::Notion => "Notion",
            Self::Bear => "Bear",
            Self::Evernote => "Evernote",
            Self::Markdown => "Markdown",
        }
    }
}

/// Por dónde va, para contarlo mientras tanto, y si se ha pedido parar.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    pub stop: AtomicBool,
}

impl Progress {
    fn step(&self) {
        self.done.fetch_add(1, Ordering::Relaxed);
    }
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// Una lista que cuenta todo pero solo guarda lo que se va a enseñar.
#[derive(Default)]
struct Listed {
    count: usize,
    items: Vec<String>,
}

impl Listed {
    fn push(&mut self, item: impl FnOnce() -> String) {
        self.count += 1;
        if self.items.len() < LISTED {
            self.items.push(item());
        }
    }
}

pub struct Outcome {
    pub origin: Origin,
    /// La carpeta nueva, dentro de la rama.
    pub folder: PathBuf,
    pub report: PathBuf,
    pub notes: usize,
    pub files: usize,
    pub failed: usize,
    pub stopped: bool,
}

impl Outcome {
    pub fn summary(&self) -> String {
        let folder = self.folder.file_name().unwrap_or_default();
        format!(
            "{}{} y {} de {} en «{}».{}",
            if self.stopped {
                "Importación parada. "
            } else {
                ""
            },
            many(self.notes, "hoja", "hojas"),
            many(self.files, "archivo", "archivos"),
            self.origin.name(),
            folder.to_string_lossy(),
            match self.failed {
                0 => String::new(),
                n => format!(" Sin importar: {n}, en el informe."),
            }
        )
    }
}

fn many(n: usize, one: &str, all: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { all })
}

/// La carpeta de una ruta con «/».
fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}
fn within(dir: &str, name: &str) -> String {
    match dir {
        "" => name.to_owned(),
        dir => format!("{dir}/{name}"),
    }
}
fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
/// Nombre y extensión; sin extensión si no lo parece.
fn split_ext(name: &str) -> (&str, &str) {
    match name.rsplit_once('.') {
        Some((stem, ext))
            if !stem.is_empty()
                && (1..=10).contains(&ext.len())
                && ext.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            (stem, ext)
        }
        _ => (name, ""),
    }
}

/// Un nombre que vale en los tres sistemas y dentro de un `[[enlace]]`.
pub(crate) fn clean(name: &str) -> String {
    let spaced: String = name
        .chars()
        .map(|c| match c {
            c if c.is_control() || "<>:\"/\\|?*#^[]".contains(c) => ' ',
            c => c,
        })
        .collect();
    let mut out = String::new();
    for word in spaced.split_whitespace() {
        if out.len() + word.len() > 180 {
            // Una palabra larguísima se corta por una letra entera.
            if out.is_empty() {
                out = word.chars().take(60).collect();
            }
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    let out = out
        .trim_start_matches('.')
        .trim_end_matches(['.', ' '])
        .trim();
    let device = out.split('.').next().unwrap_or_default().to_uppercase();
    if out.is_empty() {
        "Sin título".into()
    } else if matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (device.starts_with("COM") || device.starts_with("LPT")) && device.len() == 4
    {
        format!("{out}_")
    } else {
        out.to_owned()
    }
}

fn clean_file(name: &str) -> String {
    match split_ext(name) {
        (_, "") => clean(name),
        (stem, ext) => format!("{}.{ext}", clean(stem)),
    }
}

/// Para comparar nombres escritos con acentos sueltos o compuestos, y sin mayúsculas.
fn loosely(text: &str) -> String {
    text.chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(fold)
        .collect()
}

/// Una etiqueta que la app entienda, o `None` si no queda nada que sirva.
fn tag(name: &str) -> Option<String> {
    let mut out = String::new();
    for c in name.trim().trim_start_matches('#').chars() {
        if c.is_alphanumeric() || matches!(c, '_' | '/') {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out
        .split('/')
        .map(|part| part.trim_matches('-'))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("/");
    crate::tags::valid(&out).then_some(out)
}

/// Quita el título del principio si repite el nombre de la hoja, que ya se enseña; si es
/// otro, lo guarda como título propio.
fn untitle(text: &str, stem: &str) -> String {
    let front = crate::input::visual::front(text);
    let body = text[front..].trim_start();
    let Some(line) = body.strip_prefix("# ") else {
        return text.to_owned();
    };
    let (title, rest) = line.split_once('\n').unwrap_or((line, ""));
    let title = title.trim();
    let out = format!(
        "{}{}",
        &text[..front],
        rest.trim_start_matches(['\r', '\n'])
    );
    if title.is_empty() || loosely(title) == loosely(stem) {
        return out;
    }
    let value = crate::properties::Value::Text(title.to_owned());
    crate::properties::set(&out, "title", Some(&value)).unwrap_or_else(|_| text.to_owned())
}

/// La carpeta nueva y lo que se va apuntando para el informe.
struct Output<'a> {
    root: &'a Path,
    /// Nombre de la carpeta nueva; las rutas de las hojas empiezan por él.
    folder: String,
    dir: PathBuf,
    taken: HashSet<String>,
    progress: &'a Progress,
    notes: usize,
    files: usize,
    bases: usize,
    failed: Listed,
    loose: Listed,
    details: BTreeMap<&'static str, usize>,
}

impl<'a> Output<'a> {
    fn new(root: &'a Path, origin: Origin, progress: &'a Progress) -> io::Result<Self> {
        for n in 1..1000 {
            let folder = match n {
                1 => format!("Importado de {}", origin.name()),
                n => format!("Importado de {} {n}", origin.name()),
            };
            let dir = root.join(&folder);
            match fs::create_dir(&dir) {
                Ok(()) => {
                    // Los nombres del informe y de los adjuntos no son de ninguna hoja.
                    let taken = [format!("{}.md", REPORT.to_lowercase())].into();
                    return Ok(Self {
                        root,
                        folder,
                        dir,
                        taken,
                        progress,
                        notes: 0,
                        files: 0,
                        bases: 0,
                        failed: Listed::default(),
                        loose: Listed::default(),
                        details: BTreeMap::new(),
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other(
            "Ya hay demasiadas importaciones en esta rama.",
        ))
    }

    /// Un nombre libre en `dir`: dos que solo cambian en mayúsculas o acentos chocarían en
    /// algunos discos.
    fn reserve(&mut self, dir: &str, name: &str) -> String {
        let (stem, ext) = split_ext(name);
        let dot = if ext.is_empty() { "" } else { "." };
        let gap = if dir.is_empty() { "" } else { "/" };
        (1..)
            .map(|n| match n {
                1 => format!("{dir}{gap}{stem}{dot}{ext}"),
                n => format!("{dir}{gap}{stem} {n}{dot}{ext}"),
            })
            .find(|path| self.taken.insert(loosely(path)))
            .unwrap()
    }

    /// Crea un archivo que no existía. Si `fill` falla no queda a medias.
    fn create(
        &self,
        path: &str,
        modified: Option<SystemTime>,
        fill: impl FnOnce(&mut fs::File) -> io::Result<()>,
    ) -> io::Result<()> {
        let dest = crate::mcp::join(&self.dir, &path.split('/').collect::<Vec<_>>());
        if let Some(dir) = dest.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut file = fs::File::create_new(&dest)?;
        if let Err(e) = fill(&mut file) {
            drop(file);
            fs::remove_file(&dest).ok();
            return Err(e);
        }
        // Que «lo último que toqué» siga siendo lo que era.
        if let Some(at) = modified {
            file.set_modified(at).ok();
        }
        Ok(())
    }

    fn write(&self, path: &str, text: &str, modified: Option<SystemTime>) -> io::Result<()> {
        self.create(path, modified, |file| {
            io::Write::write_all(file, text.as_bytes())
        })
    }

    /// Apunta un fallo y sigue, salvo que ya no quepa nada en el disco.
    fn settle(&mut self, what: &str, result: io::Result<()>) -> io::Result<bool> {
        match result {
            Ok(()) => Ok(true),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::StorageFull
                        | io::ErrorKind::QuotaExceeded
                        | io::ErrorKind::ReadOnlyFilesystem
                ) =>
            {
                Err(e)
            }
            Err(e) => {
                self.failed.push(|| format!("«{what}»: {e}"));
                Ok(false)
            }
        }
    }

    fn detail(&mut self, what: &'static str, count: usize) {
        if count > 0 {
            *self.details.entry(what).or_default() += count;
        }
    }

    /// Identificador de una hoja importada, como lo usan los enlaces.
    fn id(&self, path: &str) -> String {
        format!(
            "{}/{}",
            self.folder,
            path.strip_suffix(".md").unwrap_or(path)
        )
    }

    fn report(&self, origin: Origin, source: &Path, stopped: Option<&str>) -> String {
        let mut out = format!(
            "Importado de {} el {} desde «{}».\n\n",
            origin.name(),
            jiff::Zoned::now().strftime("%Y-%m-%d a las %H:%M"),
            source
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .replace(['[', ']', '`', '\n'], " "),
        );
        if let Some(why) = stopped {
            out.push_str(&format!(
                "**Se paró antes de terminar**: {why}. Lo de abajo es lo que llegó a entrar.\n\n"
            ));
        }
        out.push_str(&format!(
            "- {}\n- {}\n",
            many(self.notes, "hoja", "hojas"),
            many(self.files, "archivo adjunto", "archivos adjuntos"),
        ));
        if self.bases > 0 {
            out.push_str(&format!("- {}\n", many(self.bases, "Base", "Bases")));
        }
        out.push_str(&format!(
            "- {} sin importar\n\nLo de origen no se ha tocado. Si no te convence, borra esta \
             carpeta: no hay nada fuera de ella.\n",
            many(self.failed.count, "archivo", "archivos"),
        ));
        let list = |out: &mut String, title: &str, about: &str, list: &Listed| {
            if list.count == 0 {
                return;
            }
            out.push_str(&format!("\n## {title}\n\n{about}\n\n"));
            for item in &list.items {
                out.push_str(&format!("- {}\n", plain(item)));
            }
            if list.count > list.items.len() {
                out.push_str(&format!("- … y {} más\n", list.count - list.items.len()));
            }
        };
        list(
            &mut out,
            "Lo que no se importó",
            "Sigue en su sitio original.",
            &self.failed,
        );
        if !self.details.is_empty() {
            out.push_str("\n## Lo que cambia o se ve de otra manera\n\n");
            for (what, count) in &self.details {
                out.push_str(&format!("- {what}: {count}\n"));
            }
        }
        list(
            &mut out,
            "Enlaces que no llevan a ninguna hoja",
            "Se quedaron como estaban: lo que nombran no venía en la copia.",
            &self.loose,
        );
        out
    }
}

/// Texto de un archivo ajeno dentro del informe: sin enlaces, etiquetas ni saltos.
fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\n' | '\r' => out.push(' '),
            '[' | ']' | '*' | '_' | '`' | '#' | '<' | '\\' | '$' => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out
}

fn is_enex(path: &str) -> bool {
    path.to_lowercase().ends_with(".enex")
}

/// De qué aplicación es lo que hay en `source`.
pub fn detect(source: &Path) -> io::Result<Origin> {
    if source.is_file() && is_enex(&source.to_string_lossy()) {
        return Ok(Origin::Evernote);
    }
    if source.join(".obsidian").is_dir() {
        return Ok(Origin::Obsidian);
    }
    trees::recognise(&archive::Source::open(source)?)
}

/// Importa `source` en una carpeta nueva de `root`. Un archivo que falle va al informe y no
/// para lo demás.
pub fn run(root: &Path, source: &Path, progress: &Progress) -> io::Result<Outcome> {
    let source = source.canonicalize()?;
    let root = root.canonicalize()?;
    if root.starts_with(&source) {
        return Err(io::Error::other(
            "Esa carpeta es esta rama, o la contiene. Elige la de la otra aplicación.",
        ));
    }
    let origin = detect(&source)?;
    let mut out = Output::new(&root, origin, progress)?;
    let result = match origin {
        Origin::Evernote => evernote::run(&source, &mut out),
        _ => trees::run(&source, origin, &mut out),
    };
    let why = match &result {
        Err(e) if out.notes + out.files == 0 => {
            // No entró nada: tampoco queda la carpeta vacía.
            fs::remove_dir(&out.dir).ok();
            return Err(io::Error::new(e.kind(), e.to_string()));
        }
        Err(e) => Some(e.to_string()),
        Ok(()) if progress.stopped() => Some("lo pediste".to_owned()),
        Ok(()) => None,
    };
    let report = out.dir.join(format!("{REPORT}.md"));
    let text = out.report(origin, &source, why.as_deref());
    out.write(&format!("{REPORT}.md"), &text, None)?;
    Ok(Outcome {
        origin,
        folder: out.dir,
        report,
        notes: out.notes,
        files: out.files + out.bases,
        failed: out.failed.count,
        stopped: why.is_some(),
    })
}

#[cfg(test)]
mod tests;

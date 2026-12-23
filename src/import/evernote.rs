//! Evernote: cada `.enex` es un cuaderno, un XML con las notas y sus adjuntos en base64. Se
//! lee de corrido, así que en memoria solo está la nota que se pasa y su adjunto de turno.
use super::{
    Output, clean, clean_file, enml, is_enex,
    relink::{label, relative},
    split_ext, tag,
};
use crate::{
    links,
    properties::{self, Value},
    workspace::header,
};
use md5::{Digest, Md5};
use quick_xml::{Reader, events::Event};
use std::{
    collections::HashMap,
    fs,
    io::{self, BufReader},
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::{Duration, SystemTime},
};

fn notebooks(source: &Path) -> io::Result<Vec<PathBuf>> {
    if source.is_file() {
        return Ok(vec![source.to_owned()]);
    }
    let mut out: Vec<_> = fs::read_dir(source)?
        .flatten()
        .map(|item| item.path())
        .filter(|path| path.is_file() && is_enex(&path.to_string_lossy()))
        .collect();
    out.sort();
    Ok(out)
}

#[derive(Default)]
struct Note {
    title: String,
    content: String,
    created: String,
    updated: String,
    source: String,
    tags: Vec<String>,
    tasks: Vec<Task>,
    /// Adjuntos por su huella: ruta y nombre.
    media: HashMap<String, (String, String)>,
}

#[derive(Default)]
struct Task {
    title: String,
    group: String,
    done: bool,
}

#[derive(Default)]
struct Resource {
    data: Vec<u8>,
    name: String,
    mime: String,
}

/// Lee base64 saltándose los espacios. `None` si hay otra cosa.
pub fn unbase64(text: &[u8], out: &mut Vec<u8>) -> Option<()> {
    let (mut bits, mut count) = (0u32, 0);
    out.reserve(text.len() / 4 * 3);
    for &b in text {
        let value = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return None,
        };
        bits = bits << 6 | value as u32;
        count += 1;
        if count == 4 {
            out.extend_from_slice(&bits.to_be_bytes()[1..]);
            (bits, count) = (0, 0);
        }
    }
    match count {
        0 => {}
        2 => out.push((bits >> 4) as u8),
        3 => out.extend_from_slice(&((bits >> 2) as u16).to_be_bytes()),
        _ => return None,
    }
    Some(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn extension(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        "application/pdf" => "pdf",
        "audio/wav" | "audio/x-wav" => "wav",
        "audio/mpeg" => "mp3",
        "audio/x-m4a" | "audio/mp4" => "m4a",
        "audio/amr" => "amr",
        "video/mp4" => "mp4",
        _ => "bin",
    }
}

/// `20240131T101500Z`, en la hora de este equipo.
fn when(text: &str) -> Option<jiff::Timestamp> {
    let time = jiff::civil::DateTime::strptime("%Y%m%dT%H%M%SZ", text.trim()).ok()?;
    let zoned = time.to_zoned(jiff::tz::TimeZone::UTC).ok()?;
    Some(zoned.timestamp())
}

fn system(at: jiff::Timestamp) -> Option<SystemTime> {
    let seconds = u64::try_from(at.as_second()).ok()?;
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
}

/// Lo que se va encontrando en un cuaderno.
trait Sink {
    /// Si hace falta el contenido de las notas o solo sus títulos.
    fn whole(&self) -> bool;
    fn resource(&mut self, note: &mut Note, resource: Resource) -> io::Result<()>;
    fn note(&mut self, note: Note) -> io::Result<bool>;
}

fn read(path: &Path, sink: &mut dyn Sink) -> io::Result<()> {
    let mut reader =
        Reader::from_reader(BufReader::with_capacity(64 * 1024, fs::File::open(path)?));
    reader.config_mut().check_end_names = false;
    let mut buffer = Vec::new();
    let mut note: Option<Note> = None;
    let mut resource: Option<Resource> = None;
    let mut task: Option<Task> = None;
    let mut text = String::new();
    // Si se guarda lo escrito dentro de la etiqueta de ahora, y si es un adjunto.
    let (mut keep, mut data) = (false, false);
    loop {
        buffer.clear();
        // Tras un adjunto grande no se queda con su memoria.
        if buffer.capacity() > 1024 * 1024 {
            buffer.shrink_to(64 * 1024);
        }
        let event = reader.read_event_into(&mut buffer).map_err(|e| {
            io::Error::other(format!(
                "«{}» está dañado y no se pudo seguir: {e}",
                path.file_name().unwrap_or_default().to_string_lossy()
            ))
        })?;
        match event {
            Event::Eof => break,
            Event::Start(start) => {
                text.clear();
                let name = start.name();
                match name.as_ref() {
                    b"note" => note = Some(Note::default()),
                    b"resource" => resource = sink.whole().then(Resource::default),
                    b"task" => task = Some(Task::default()),
                    _ => {}
                }
                data = name.as_ref() == b"data" && resource.is_some();
                keep = match name.as_ref() {
                    b"title" => true,
                    b"data" | b"recognition" | b"alternate-data" => false,
                    _ => sink.whole(),
                };
            }
            Event::Text(t) => {
                if data && let Some(resource) = &mut resource {
                    if unbase64(&t, &mut resource.data).is_none() {
                        resource.data.clear();
                    }
                } else if keep {
                    text.push_str(&String::from_utf8_lossy(&t));
                }
            }
            Event::CData(t) if keep => text.push_str(&String::from_utf8_lossy(&t)),
            Event::GeneralRef(name) if keep => match name.resolve_char_ref() {
                Ok(Some(c)) => text.push(c),
                _ => text.push_str(&enml::entity(&String::from_utf8_lossy(&name))),
            },
            Event::End(end) => {
                let value = std::mem::take(&mut text);
                let name = end.name();
                (keep, data) = (false, false);
                let Some(now) = &mut note else { continue };
                match (name.as_ref(), &mut resource, &mut task) {
                    (b"resource", found, _) => {
                        if let Some(found) = found.take() {
                            sink.resource(now, found)?;
                        }
                    }
                    (b"mime", Some(r), _) => r.mime = value,
                    (b"file-name", Some(r), _) => r.name = value,
                    (_, Some(_), _) => {}
                    (b"task", _, found) => now.tasks.extend(found.take()),
                    (b"title", _, Some(t)) => t.title = value,
                    (b"taskStatus", _, Some(t)) => t.done = value.trim() == "completed",
                    (b"taskGroupNoteLevelID", _, Some(t)) => t.group = value,
                    (_, _, Some(_)) => {}
                    (b"title", ..) => now.title = value,
                    (b"content", ..) => now.content = value,
                    (b"created", ..) => now.created = value,
                    (b"updated", ..) => now.updated = value,
                    (b"source-url", ..) => now.source = value,
                    (b"tag", ..) => now.tags.push(value),
                    (b"note", ..) => {
                        if let Some(done) = note.take()
                            && !sink.note(done)?
                        {
                            return Ok(());
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Primera vuelta: los títulos, para saber a qué hoja lleva cada enlace.
struct Titles<'a, 'b> {
    out: &'a mut Output<'b>,
    dir: String,
    paths: Vec<String>,
    by_title: HashMap<String, usize>,
}

impl Sink for Titles<'_, '_> {
    fn whole(&self) -> bool {
        false
    }
    fn resource(&mut self, _: &mut Note, _: Resource) -> io::Result<()> {
        Ok(())
    }
    fn note(&mut self, note: Note) -> io::Result<bool> {
        let name = format!("{}.md", clean(&note.title));
        let path = self.out.reserve(&self.dir, &name);
        self.by_title
            .entry(super::loosely(note.title.trim()))
            .or_insert(self.paths.len());
        self.paths.push(path);
        Ok(!self.out.progress.stopped())
    }
}

struct Notes<'a, 'b> {
    out: &'a mut Output<'b>,
    names: links::Names,
    paths: Vec<String>,
    by_title: HashMap<String, usize>,
    next: usize,
    /// Adjuntos ya guardados: el mismo en dos notas ocupa una vez.
    saved: HashMap<String, String>,
}

impl Sink for Notes<'_, '_> {
    fn whole(&self) -> bool {
        true
    }

    fn resource(&mut self, note: &mut Note, resource: Resource) -> io::Result<()> {
        let title = note.title.trim();
        if resource.data.is_empty() {
            self.out
                .failed
                .push(|| format!("Un adjunto de «{title}»: está vacío o dañado"));
            return Ok(());
        }
        let hash = hex(&Md5::digest(&resource.data));
        let name = match resource.name.trim() {
            "" => format!("{}.{}", clean(title), extension(resource.mime.trim())),
            name if split_ext(name).1.is_empty() => {
                format!("{}.{}", clean(name), extension(resource.mime.trim()))
            }
            name => clean_file(name),
        };
        if let Some(path) = self.saved.get(&hash) {
            note.media.insert(hash, (path.clone(), name));
            return Ok(());
        }
        let path = self.out.reserve("adjuntos", &name);
        let done = self.out.create(&path, None, |file| {
            io::Write::write_all(file, &resource.data)
        });
        if self.out.settle(&format!("{name}, en {title}"), done)? {
            self.out.files += 1;
            self.saved.insert(hash.clone(), path.clone());
            note.media.insert(hash, (path, name));
        }
        Ok(())
    }

    fn note(&mut self, note: Note) -> io::Result<bool> {
        // El archivo cambió entre las dos vueltas: esas notas no tienen sitio.
        let Some(path) = self.paths.get(self.next).cloned() else {
            return Err(io::Error::other("El archivo cambió mientras se leía."));
        };
        self.next += 1;
        let modified = when(&note.updated).or_else(|| when(&note.created));
        let text = self.text(&note, &path);
        let done = self.out.write(&path, &text, modified.and_then(system));
        if self.out.settle(note.title.trim(), done)? {
            self.out.notes += 1;
        }
        self.out.progress.step();
        Ok(!self.out.progress.stopped())
    }
}

impl Notes<'_, '_> {
    fn text(&mut self, note: &Note, path: &str) -> String {
        let mut extras = Extras {
            note,
            path,
            notes: self,
            used: Vec::new(),
        };
        let mut text = enml::markdown(&note.content, &mut extras);
        // Las tareas de un grupo que el texto no nombra no se pierden.
        let used = extras.used;
        let rest: Vec<_> = note
            .tasks
            .iter()
            .filter(|t| !used.contains(&t.group))
            .collect();
        if !rest.is_empty() {
            text.push_str(&format!("\n{}\n", boxes(&rest)));
        }
        let mut props = Vec::new();
        let stem = split_ext(super::file_name(path)).0;
        let title = note.title.split_whitespace().collect::<Vec<_>>().join(" ");
        if !title.is_empty() && title != stem {
            props.push(("title", Value::Text(title)));
        }
        let mut tags = Vec::new();
        for name in &note.tags {
            match tag(name) {
                Some(tag) => tags.push(tag),
                None => {
                    let title = note.title.trim();
                    self.out
                        .failed
                        .push(|| format!("La etiqueta «{name}» de «{title}»: no tiene letras"));
                }
            }
        }
        if !tags.is_empty() {
            props.push(("tags", Value::List(tags)));
        }
        if let Some(at) = when(&note.created) {
            let local = at.to_zoned(jiff::tz::TimeZone::system());
            let day = local.strftime("%Y-%m-%dT%H:%M").to_string();
            props.push(("creada", Value::Date(day)));
        }
        if !note.source.trim().is_empty() {
            props.push(("origen", Value::Text(note.source.trim().to_owned())));
        }
        for (key, value) in props {
            if let Ok(new) = properties::set(&text, key, Some(&value)) {
                text = new;
            }
        }
        text
    }
}

fn boxes(tasks: &[&Task]) -> String {
    tasks
        .iter()
        .map(|t| {
            let title = t.title.split_whitespace().collect::<Vec<_>>().join(" ");
            format!("- [{}] {title}", if t.done { "x" } else { " " })
        })
        .collect::<Vec<_>>()
        .join("\n")
}

struct Extras<'a, 'b, 'c> {
    note: &'a Note,
    path: &'a str,
    notes: &'a mut Notes<'b, 'c>,
    used: Vec<String>,
}

impl enml::Extras for Extras<'_, '_, '_> {
    fn media(&mut self, hash: &str) -> String {
        let Some((to, name)) = self.note.media.get(&hash.to_lowercase()) else {
            let title = self.note.title.trim();
            self.notes
                .out
                .loose
                .push(|| format!("Un adjunto que no venía, en «{title}»"));
            return String::new();
        };
        let image = header::drawable(Path::new(to));
        let text = if image { split_ext(name).0 } else { name };
        let mark = if image { "!" } else { "" };
        format!("{mark}[{}]({})", label(text), relative(self.path, to))
    }

    fn tasks(&mut self, group: &str) -> String {
        self.used.push(group.to_owned());
        let tasks: Vec<_> = self
            .note
            .tasks
            .iter()
            .filter(|t| t.group == group)
            .collect();
        boxes(&tasks)
    }

    fn link(&mut self, href: &str, text: &str) -> Option<String> {
        let ours = href.starts_with("evernote:")
            || href.contains("evernote.com/shard/") && href.contains("/nl/");
        if !ours {
            return None;
        }
        // Dentro del `.enex` no están los identificadores: queda el texto, que Evernote pone
        // igual que el título.
        let plain = text.replace('\\', "");
        let Some(at) = self.notes.by_title.get(&super::loosely(plain.trim())) else {
            let title = self.note.title.trim();
            self.notes
                .out
                .loose
                .push(|| format!("«{plain}», en «{title}»"));
            return None;
        };
        let out = &self.notes.out;
        let to = out.id(&self.notes.paths[*at]);
        let short = self.notes.names.shortest(&to, &out.id(self.path))?;
        Some(if short == plain {
            format!("[[{short}]]")
        } else {
            format!("[[{short}|{}]]", label(&plain).replace('|', " "))
        })
    }

    fn locked(&mut self) -> String {
        let title = self.note.title.trim();
        self.notes
            .out
            .failed
            .push(|| format!("Un texto cifrado de «{title}»: solo Evernote puede abrirlo"));
        "*(Texto cifrado en Evernote, sin importar)*".into()
    }
}

pub fn run(source: &Path, out: &mut Output) -> io::Result<()> {
    let books = notebooks(source)?;
    let mut paths = Vec::new();
    let mut by_title = HashMap::new();
    let mut counts = Vec::new();
    // Los adjuntos van todos a esa carpeta: que ningún cuaderno se la quede.
    out.taken.insert("adjuntos".into());
    for book in &books {
        let dir = match books.len() {
            1 => String::new(),
            _ => {
                let stem = book.file_stem().unwrap_or_default().to_string_lossy();
                out.reserve("", &clean(&stem).replace('.', " "))
            }
        };
        let before = paths.len();
        let mut titles = Titles {
            out,
            dir,
            paths,
            by_title,
        };
        // Un cuaderno roto a la mitad da lo que se pueda leer en la segunda vuelta.
        let _ = read(book, &mut titles);
        (paths, by_title) = (titles.paths, titles.by_title);
        counts.push(paths.len() - before);
    }
    out.progress.total.store(paths.len(), Ordering::Relaxed);
    let mut all = properties::notes(out.root);
    all.extend(paths.iter().map(|path| out.dir.join(path)));
    let names = links::Names::of_paths(out.root, &all);
    drop(all);
    let mut notes = Notes {
        out,
        names,
        paths,
        by_title,
        next: 0,
        saved: HashMap::new(),
    };
    let mut at = 0;
    for (book, count) in books.iter().zip(counts) {
        notes.next = at;
        at += count;
        if notes.out.progress.stopped() {
            break;
        }
        let name = book.file_name().unwrap_or_default().to_string_lossy();
        let done = read(book, &mut notes);
        notes.out.settle(&name, done)?;
    }
    if notes.out.notes == 0 && notes.out.files == 0 && !notes.out.progress.stopped() {
        return Err(io::Error::other("Ese archivo no tiene ninguna nota."));
    }
    Ok(())
}

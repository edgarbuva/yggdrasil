//! Obsidian, Notion, Bear y las carpetas de Markdown: archivos sueltos que ya son casi hojas.
use super::{
    Origin, Output,
    archive::{Entry, Source},
    clean, clean_file, file_name, parent,
    relink::{Index, Place},
    split_ext, tag, untitle,
};
use crate::{
    links,
    properties::{self, Value},
};
use std::{
    collections::{HashMap, HashSet},
    io,
    path::Path,
};

/// Nombre sin el identificador de 32 cifras que Notion pone al final.
fn unmarked(name: &str) -> Option<&str> {
    let at = name.len().checked_sub(33)?;
    (name.is_char_boundary(at)
        && name[at..].starts_with([' ', '-'])
        && name[at + 1..].bytes().all(|b| b.is_ascii_hexdigit()))
    .then(|| &name[..at])
}

/// Si alguna parte de la ruta lleva la marca de Notion.
fn marked(path: &str) -> bool {
    path.split('/').any(|part| {
        let stem = split_ext(part).0;
        unmarked(stem.strip_suffix("_all").unwrap_or(stem)).is_some()
    })
}

/// La carpeta `.textbundle` de una ruta: ella y lo que tiene dentro.
fn bundle(path: &str) -> Option<(&str, &str)> {
    let at = path.to_lowercase().find(".textbundle/")? + ".textbundle".len();
    path.is_char_boundary(at)
        .then(|| (&path[..at], &path[at + 1..]))
}

fn is_bear_text(inside: &str) -> bool {
    matches!(
        inside.to_lowercase().as_str(),
        "text.md" | "text.markdown" | "text.txt"
    )
}

pub fn recognise(source: &Source) -> io::Result<Origin> {
    let has = |test: &dyn Fn(&str) -> bool| source.entries.iter().any(|e| test(&e.path));
    if has(&super::is_enex) {
        return Ok(Origin::Evernote);
    }
    if has(&|p| bundle(p).is_some()) || has(&|p| p == "info.json") && has(&is_bear_text) {
        return Ok(Origin::Bear);
    }
    let markdown = has(&|p| p.to_lowercase().ends_with(".md"));
    let inner = has(&|p| {
        let name = file_name(p);
        name.starts_with("Export") && name.to_lowercase().ends_with(".zip")
    });
    if inner || markdown && has(&marked) {
        return Ok(Origin::Notion);
    }
    if has(&|p| p.ends_with(".html") && marked(p)) {
        return Err(io::Error::other(
            "Esta copia de Notion es HTML. Expórtala otra vez con el formato «Markdown & CSV».",
        ));
    }
    if markdown {
        return Ok(Origin::Markdown);
    }
    Err(io::Error::other(
        "Ahí no hay nada que se sepa importar: una carpeta de Obsidian, el ZIP de Notion \
         (Markdown & CSV), una copia de Bear (.bear2bk) o un .enex de Evernote.",
    ))
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Note,
    Canvas,
    Base,
    /// Tabla de una base de datos de Notion.
    Table,
    File,
}

struct Item {
    entry: usize,
    kind: Kind,
}

/// Lo que se sabe de una nota de Bear por su `info.json`.
#[derive(Default)]
struct BearNote {
    id: Option<String>,
    trashed: bool,
}

fn bear_note(text: &str) -> BearNote {
    let info: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let own = &info["net.shinyfrog.bear"];
    let truth = |v: &serde_json::Value| v.as_bool().unwrap_or(v.as_i64() == Some(1));
    BearNote {
        id: own["uniqueIdentifier"].as_str().map(str::to_owned),
        trashed: truth(&own["trashed"]),
    }
}

/// Las carpetas de origen y sus nombres nuevos.
#[derive(Default)]
struct Folders(HashMap<String, String>);

impl Folders {
    fn get(&mut self, dir: &str, notion: bool, out: &mut Output) -> String {
        if dir.is_empty() {
            return String::new();
        }
        if let Some(known) = self.0.get(dir) {
            return known.clone();
        }
        let up = self.get(parent(dir), notion, out);
        let name = file_name(dir);
        let name = clean(if notion {
            unmarked(name).unwrap_or(name)
        } else {
            name
        });
        // Un punto al final de una carpeta no es una extensión: se reserva entera.
        let gap = if up.is_empty() { "" } else { "/" };
        let new = (1..)
            .map(|n| match n {
                1 => format!("{up}{gap}{name}"),
                n => format!("{up}{gap}{name} {n}"),
            })
            .find(|path| out.taken.insert(super::loosely(path)))
            .unwrap();
        self.0.insert(dir.to_owned(), new.clone());
        new
    }
}

pub fn run(path: &Path, origin: Origin, out: &mut Output) -> io::Result<()> {
    let mut source = Source::open(path)?;
    let notion = origin == Origin::Notion;
    if notion {
        source.open_inner_zips()?;
        source.unwrap(|dir| dir.starts_with("Export"));
    } else if path.is_file() {
        // El ZIP de una carpeta la lleva entera por fuera.
        source.unwrap(|dir| !dir.to_lowercase().ends_with(".textbundle"));
    }
    for (path, why) in std::mem::take(&mut source.skipped) {
        out.failed.push(|| format!("«{path}»: {why}"));
    }
    let single = path.file_stem().unwrap_or_default().to_string_lossy();
    let bear = bear_notes(&source, origin);

    // Primero, dónde va cada cosa: los enlaces necesitan saberlo antes de escribir nada.
    let mut folders = Folders::default();
    let mut index = Index::default();
    let mut items = Vec::new();
    let paths: HashSet<&str> = source.entries.iter().map(|e| e.path.as_str()).collect();
    for (n, entry) in source.entries.iter().enumerate() {
        let from = entry.path.as_str();
        let (stem, ext) = split_ext(file_name(from));
        let ext = ext.to_lowercase();
        let loose = origin == Origin::Bear && bundle(from).is_none() && paths.contains("info.json");
        if let Some((dir, inside)) = bundle(from).or(loose.then_some(("", from))) {
            let known = bear.get(dir);
            if known.is_some_and(|b| b.trashed) {
                if is_bear_text(inside) {
                    out.failed
                        .push(|| format!("«{dir}»: estaba en la papelera de Bear"));
                }
                continue;
            }
            if is_bear_text(inside) {
                let up = folders.get(parent(dir), false, out);
                let name = match file_name(dir) {
                    "" => &*single,
                    name => &name[..name.len() - ".textbundle".len()],
                };
                let to = out.reserve(&up, &format!("{}.md", clean(name)));
                index.push(from.to_owned(), to);
                let at = index.items.len() - 1;
                index.alias(name, at);
                if let Some(id) = known.and_then(|b| b.id.as_ref()) {
                    index.alias(id, at);
                }
                items.push(Item {
                    entry: n,
                    kind: Kind::Note,
                });
            } else if inside != "info.json" {
                let to = out.reserve("adjuntos", &clean_file(file_name(inside)));
                index.push(from.to_owned(), to);
                items.push(Item {
                    entry: n,
                    kind: Kind::File,
                });
            }
            continue;
        }
        let dir = folders.get(parent(from), notion, out);
        let kind = match ext.as_str() {
            "md" | "markdown" => Kind::Note,
            "canvas" => Kind::Canvas,
            "base" => Kind::Base,
            "csv" if notion => Kind::Table,
            _ => Kind::File,
        };
        // De una tabla Notion da la vista que se veía y, con «_all», todas las filas.
        if kind == Kind::Table
            && paths.contains(format!("{}_all.csv", &from[..from.len() - 4]).as_str())
        {
            continue;
        }
        let stem = if notion {
            let stem = stem.strip_suffix("_all").unwrap_or(stem);
            unmarked(stem).unwrap_or(stem)
        } else {
            stem
        };
        let name = match (kind, ext.is_empty()) {
            (Kind::Note, _) => format!("{}.md", clean(stem)),
            (_, true) => clean(stem),
            (_, false) => format!("{}.{ext}", clean(stem)),
        };
        let to = out.reserve(&dir, &name);
        index.push(from.to_owned(), to);
        items.push(Item { entry: n, kind });
    }
    drop(paths);
    if items.is_empty() {
        return Err(io::Error::other("Ahí no hay ninguna hoja que importar."));
    }

    let mut all = properties::notes(out.root);
    all.extend(
        index
            .items
            .iter()
            .filter(|(_, to)| to.ends_with(".md"))
            .map(|(_, to)| out.dir.join(to)),
    );
    let names = links::Names::of_paths(out.root, &all);
    drop(all);

    // Las tablas dicen qué columnas tienen las hojas de su carpeta: van antes.
    let mut columns: HashMap<String, Vec<String>> = HashMap::new();
    for item in items.iter().filter(|i| i.kind == Kind::Table) {
        let entry = &source.entries[item.entry];
        let head = source.start(entry, 64 * 1024).map(|text| header_of(&text));
        let stem = &entry.path[..entry.path.len() - 4];
        let stem = stem.strip_suffix("_all").unwrap_or(stem);
        let bare = match unmarked(file_name(stem)) {
            Some(name) => super::within(parent(stem), name),
            None => stem.to_owned(),
        };
        if let Ok(head) = head {
            columns.insert(bare, head.clone());
            columns.insert(stem.to_owned(), head);
        }
    }

    out.progress
        .total
        .store(items.len(), std::sync::atomic::Ordering::Relaxed);
    let folder = out.folder.clone();
    for (n, item) in items.iter().enumerate() {
        if out.progress.stopped() {
            break;
        }
        let entry = &source.entries[item.entry];
        let (from, to) = &index.items[n];
        let place = Place {
            index: &index,
            names: &names,
            folder: &folder,
            from,
            to,
        };
        let done = match item.kind {
            Kind::File => copy(&source, entry, to, out),
            Kind::Note => note(&source, entry, &place, origin, &columns, out),
            Kind::Canvas => reshape(&source, entry, to, out, |text| canvas(text, &place)),
            Kind::Base => reshape(&source, entry, to, out, |text| {
                Some(text.replace("inFolder(\"", &format!("inFolder(\"{folder}/")))
            }),
            Kind::Table => copy(&source, entry, to, out)
                .and_then(|()| base_of(entry, to, &folders, &columns, out)),
        };
        if out.settle(from, done)? {
            match item.kind {
                Kind::Note => out.notes += 1,
                Kind::Base => out.bases += 1,
                _ => out.files += 1,
            }
        }
        out.progress.step();
    }
    Ok(())
}

fn bear_notes(source: &Source, origin: Origin) -> HashMap<String, BearNote> {
    if origin != Origin::Bear {
        return HashMap::new();
    }
    source
        .entries
        .iter()
        .filter_map(|entry| {
            let (dir, inside) = bundle(&entry.path).unwrap_or(("", &entry.path));
            let text = (inside == "info.json").then(|| source.start(entry, 64 * 1024).ok())??;
            Some((dir.to_owned(), bear_note(&text)))
        })
        .collect()
}

fn copy(source: &Source, entry: &Entry, to: &str, out: &Output) -> io::Result<()> {
    out.create(to, entry.modified, |file| {
        source.copy(entry, file).map(|_| ())
    })
}

/// Copia un archivo de texto cambiado; si no se entiende, tal cual.
fn reshape(
    source: &Source,
    entry: &Entry,
    to: &str,
    out: &Output,
    change: impl FnOnce(&str) -> Option<String>,
) -> io::Result<()> {
    match source.text(entry)?.as_deref().and_then(change) {
        Some(text) => out.write(to, &text, entry.modified),
        None => copy(source, entry, to, out),
    }
}

/// Las tarjetas de un tablero nombran sus archivos desde la raíz, que ahora es otra.
fn canvas(text: &str, place: &Place) -> Option<String> {
    let mut doc: serde_json::Value = serde_json::from_str(text).ok()?;
    for node in doc["nodes"].as_array_mut()? {
        if let Some(at) = node["file"].as_str().and_then(|f| place.index.find(f, "")) {
            node["file"] = format!("{}/{}", place.folder, place.index.items[at].1).into();
        }
    }
    serde_json::to_string_pretty(&doc).ok()
}

fn note(
    source: &Source,
    entry: &Entry,
    place: &Place,
    origin: Origin,
    columns: &HashMap<String, Vec<String>>,
    out: &mut Output,
) -> io::Result<()> {
    let Some(mut text) = source.text(entry)? else {
        out.detail(
            "Hojas que se copiaron sin revisar, por su tamaño o porque no son UTF-8",
            1,
        );
        return copy(source, entry, place.to, out);
    };
    let stem = split_ext(file_name(place.to)).0;
    if matches!(origin, Origin::Notion | Origin::Bear) {
        text = untitle(&text, stem);
    }
    match origin {
        Origin::Notion => {
            if let Some(columns) = columns.get(parent(&entry.path)) {
                text = with_properties(&text, columns);
            }
            let (new, asides) = without_asides(&text);
            text = new;
            out.detail("Avisos de Notion pasados a cita", asides);
        }
        Origin::Bear => {
            let (new, tags) = bear_tags(&text);
            text = new;
            out.detail("Etiquetas de Bear con espacios, ahora con guiones", tags);
        }
        _ => {}
    }
    let (text, lost) = place.rewrite(&text);
    for name in lost {
        out.loose.push(|| format!("«{name}», en «{stem}»"));
    }
    out.detail(
        "Consultas de Dataview, que se ven como código: una Base hace lo mismo",
        text.matches("```dataview").count(),
    );
    out.detail(
        "Órdenes de Templater, que se ven como texto",
        text.matches("<%").count(),
    );
    out.detail(
        "Avisos `> [!tipo]`, que se ven como citas",
        text.matches("> [!").count(),
    );
    out.write(place.to, &text, entry.modified)
}

/// Un aviso de Notion es HTML: `<aside>`, el texto y `</aside>`. Como cita se lee y se edita.
fn without_asides(text: &str) -> (String, usize) {
    if !text.contains("<aside>") {
        return (text.to_owned(), 0);
    }
    let (mut out, mut inside, mut count) = (String::new(), false, 0);
    for line in text.split_inclusive('\n') {
        match line.trim() {
            "<aside>" if !inside => {
                (inside, count) = (true, count + 1);
            }
            "</aside>" if inside => inside = false,
            body if inside => {
                out.push_str(if body.is_empty() { ">" } else { "> " });
                out.push_str(line);
            }
            _ => out.push_str(line),
        }
    }
    (out, count)
}

/// Las etiquetas de Bear pueden llevar espacios si acaban en almohadilla: `#dos palabras#`.
fn bear_tags(text: &str) -> (String, usize) {
    let (mut out, mut count, mut code) = (String::new(), 0, false);
    for line in text.split_inclusive('\n') {
        if line.trim_start().starts_with("```") {
            code = !code;
        }
        if code || !line.contains('#') {
            out.push_str(line);
            continue;
        }
        let mut rest = line;
        while let Some(at) = rest.find('#') {
            let starts = rest[..at]
                .chars()
                .next_back()
                .is_none_or(char::is_whitespace);
            let body = &rest[at + 1..];
            let end = body.find(['#', '\n', '`', '[', '(']);
            let name = end
                .filter(|e| starts && body[*e..].starts_with('#'))
                .map(|e| &body[..e])
                .filter(|n| !n.is_empty() && !n.starts_with(' ') && !n.ends_with(' '))
                // Entre dos etiquetas seguidas (`#una #otra`) no hay ninguna con espacios.
                .and_then(|n| Some((n, tag(n)?)));
            match name {
                Some((name, tag)) => {
                    out.push_str(&rest[..at]);
                    out.push('#');
                    out.push_str(&tag);
                    count += usize::from(name.contains(' '));
                    rest = &body[name.len() + 1..];
                }
                None => {
                    out.push_str(&rest[..at + 1]);
                    rest = body;
                }
            }
        }
        out.push_str(rest);
    }
    (out, count)
}

/// La primera fila de un CSV, con sus comillas.
fn header_of(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                out.last_mut().unwrap().push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(String::new()),
            '\n' if !quoted => break,
            '\r' if !quoted => {}
            c => out.last_mut().unwrap().push(c),
        }
    }
    out
}

/// Un nombre de columna que valga como clave de propiedad.
fn key_of(column: &str) -> Option<String> {
    let key: String = column
        .chars()
        .map(|c| if "[]{}:#\"'\n".contains(c) { ' ' } else { c })
        .collect();
    let key = key.split_whitespace().collect::<Vec<_>>().join(" ");
    let key = key.trim_start_matches('-').trim();
    (!key.is_empty()).then(|| key.to_owned())
}

/// Las hojas de una base de datos de Notion empiezan con sus campos, uno por línea
/// (`Estado: Hecho`). Pasan a ser propiedades si son columnas de su tabla.
fn with_properties(text: &str, columns: &[String]) -> String {
    let front = crate::input::visual::front(text);
    let mut at = front;
    let mut found: Vec<(String, Value)> = Vec::new();
    for line in text[front..].split_inclusive('\n') {
        if line.trim().is_empty() && found.is_empty() {
            at += line.len();
            continue;
        }
        let Some((column, value)) = columns.iter().find_map(|c| {
            let value = line.strip_prefix(c.as_str())?.strip_prefix(':')?;
            (!c.is_empty()).then_some((c, value.trim()))
        }) else {
            break;
        };
        at += line.len();
        if let Some(key) = key_of(column).filter(|_| !value.is_empty()) {
            found.push((key, value_of(column, value)));
        }
    }
    if found.is_empty() {
        return text.to_owned();
    }
    let mut out = format!(
        "{}{}",
        &text[..front],
        text[at..].trim_start_matches(['\r', '\n'])
    );
    for (key, value) in found {
        if let Ok(new) = properties::set(&out, &key, Some(&value)) {
            out = new;
        }
    }
    out
}

fn value_of(column: &str, value: &str) -> Value {
    let name = super::loosely(column);
    if matches!(name.as_str(), "tags" | "tag" | "etiquetas" | "etiqueta") {
        return Value::List(value.split(',').filter_map(tag).collect());
    }
    // Una relación: `Nombre (ruta.md)`, una o varias separadas por comas.
    if let Some((title, path)) = value.split_once(" (")
        && path.ends_with(".md)")
        && !path.contains(", ")
    {
        return Value::Link(clean(title));
    }
    if value.ends_with(".md)") && value.contains(".md), ") {
        let names = value.split(".md)").filter_map(|one| one.rsplit_once(" ("));
        return Value::List(
            names
                .map(|(name, _)| clean(name.trim_start_matches([',', ' '])))
                .collect(),
        );
    }
    match value {
        "Yes" => return Value::Check(true),
        "No" => return Value::Check(false),
        _ => {}
    }
    if let Some(day) = date(value) {
        return Value::Date(day);
    }
    match properties::infer(value) {
        Value::Number(n) => Value::Number(n),
        _ => Value::Text(value.to_owned()),
    }
}

/// Las fechas de Notion: `March 3, 2026`, con hora (`3:30 PM`) o sin ella, o ya en números.
fn date(text: &str) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    if let Ok(value @ Value::Date(_)) = properties::read(properties::Kind::Date, text) {
        return Some(value.plain());
    }
    let mut words = text.split_whitespace();
    let month = words.next()?.to_lowercase();
    let month = 1 + MONTHS.iter().position(|m| *m == month)?;
    let day: u8 = words.next()?.strip_suffix(',')?.parse().ok()?;
    let year: u16 = words.next()?.parse().ok()?;
    let mut out = format!("{year:04}-{month:02}-{day:02}");
    if let Some(time) = words.next() {
        let (hour, minute) = time.split_once(':')?;
        let (mut hour, minute): (u8, u8) = (hour.parse().ok()?, minute.parse().ok()?);
        match words.next() {
            Some("PM") if hour < 12 => hour += 12,
            Some("AM") if hour == 12 => hour = 0,
            Some("AM" | "PM") | None => {}
            Some(_) => return None,
        }
        out.push_str(&format!("T{hour:02}:{minute:02}"));
    }
    // Un rango (`→`) u otra cosa detrás se queda como texto.
    if words.next().is_some() {
        return None;
    }
    properties::read(properties::Kind::Date, &out)
        .ok()
        .map(|v| v.plain())
}

/// La tabla de Notion como Base: las hojas de su carpeta con las mismas columnas.
fn base_of(
    entry: &Entry,
    to: &str,
    folders: &Folders,
    columns: &HashMap<String, Vec<String>>,
    out: &mut Output,
) -> io::Result<()> {
    let stem = &entry.path[..entry.path.len() - 4];
    let stem = stem.strip_suffix("_all").unwrap_or(stem);
    let bare = unmarked(file_name(stem))
        .map(|name| super::within(parent(stem), name))
        .unwrap_or_default();
    let (Some(folder), Some(columns)) = (
        folders.0.get(stem).or_else(|| folders.0.get(&bare)),
        columns.get(stem),
    ) else {
        // Sin hojas propias, el CSV es todo lo que hay.
        return Ok(());
    };
    let mut order = vec!["file.name".to_owned()];
    order.extend(columns.iter().skip(1).filter_map(|c| key_of(c)));
    let name = split_ext(file_name(to)).0.to_owned();
    let folder = format!("{}/{folder}", out.folder)
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let definition = serde_json::json!({
        "filters": format!("file.inFolder(\"{folder}\")"),
        "views": [{ "type": "table", "name": name, "order": order }],
    });
    let yaml = crate::bases::query::to_yaml(&definition).map_err(io::Error::other)?;
    let path = out.reserve(parent(to), &format!("{name}.base"));
    out.write(&path, &yaml, None)?;
    out.bases += 1;
    Ok(())
}

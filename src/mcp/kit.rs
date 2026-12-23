//! Herramientas de escritura diaria: la nota de hoy, las plantillas, una nota al azar, el
//! esquema de una nota, los marcadores y las notas al pie. Usan los mismos ajustes que la app, así que la
//! nota de hoy que crea la IA es la que abre la persona con su atajo.
use super::{
    MAX_NOTE, Session, Vault, arg, check_directory, directory, ensure, fail, inside, read_note,
    same_breaks, split,
};
use crate::{
    blocks, bookmarks, footnotes,
    history::Action,
    journal::{self, Kit},
    workspace::{children, kit::headings, outside, palette::fold},
};
use serde_json::{Value, json};
use std::{
    io,
    path::{Path, PathBuf},
};

/// Notas de más que esto no se cuentan para elegir una al azar.
const MAX_RANDOM: usize = 50_000;

/// Partes de `path` desde la raíz, para crear sus carpetas comprobando cada tramo.
fn parts(root: &Path, path: &Path) -> io::Result<Vec<String>> {
    let inner = path
        .strip_prefix(root)
        .map_err(|_| io::Error::other("La hoja quedaría fuera de la rama."))?;
    Ok(inner
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect())
}

/// El bloque `^id` de `text`, sin su nombre.
pub(super) fn block(text: &str, id: &str) -> io::Result<String> {
    match blocks::excerpt(text, id) {
        Some(found) => Ok(found),
        None => fail(format!(
            "La hoja no tiene ningún bloque «^{}». block_ref le pone nombre a uno.",
            id.trim().trim_start_matches('^')
        )),
    }
}

/// El trozo de `text` que va desde el título `name` hasta el siguiente de su nivel o mayor.
pub(super) fn section(text: &str, name: &str) -> io::Result<String> {
    let wanted: String = name
        .trim()
        .trim_start_matches('#')
        .trim()
        .chars()
        .map(fold)
        .collect();
    let found = headings(text);
    let Some(at) = found
        .iter()
        .position(|h| h.text.chars().map(fold).collect::<String>() == wanted)
    else {
        let names: Vec<_> = found.iter().map(|h| h.text.as_str()).collect();
        return fail(format!(
            "No hay un título «{name}». Títulos de la hoja: {}.",
            if names.is_empty() {
                "ninguno".into()
            } else {
                names.join(", ")
            }
        ));
    };
    let start = found[at].range.start;
    let end = found[at + 1..]
        .iter()
        .find(|h| h.level <= found[at].level)
        .map_or(text.len(), |h| h.range.start);
    Ok(text[start..end].trim_end().to_owned())
}

/// Sangría de una línea, con el tabulador como cuatro espacios.
fn indent(line: &str) -> usize {
    line.chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

/// El texto de una viñeta, sin la sangría, la marca ni la casilla. `None` si no lo es.
fn bullet(line: &str) -> Option<&str> {
    let rest = line.trim_start();
    let rest = if let Some(rest) = rest.strip_prefix(['-', '*', '+']) {
        rest
    } else {
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits == 0 {
            return None;
        }
        rest[digits..].strip_prefix(['.', ')'])?
    };
    let rest = rest.strip_prefix([' ', '\t'])?.trim_start();
    let rest = ["[ ] ", "[x] ", "[X] "]
        .iter()
        .find_map(|b| rest.strip_prefix(b))
        .unwrap_or(rest);
    Some(rest.trim_end())
}

/// La viñeta cuyo texto es `name` (o el único que lo contiene), con todas sus hijas.
pub(super) fn item(text: &str, name: &str) -> io::Result<String> {
    let plain = |s: &str| {
        s.chars()
            .flat_map(char::to_lowercase)
            .map(fold)
            .collect::<String>()
    };
    let wanted = plain(bullet(name).unwrap_or(name).trim());
    if wanted.is_empty() {
        return fail("Escribe el texto de la viñeta.");
    }
    let lines: Vec<&str> = text.lines().collect();
    let items: Vec<(usize, &str)> = lines
        .iter()
        .enumerate()
        .filter_map(|(n, line)| Some((n, bullet(line)?)))
        .collect();
    let exact: Vec<_> = items.iter().filter(|(_, t)| plain(t) == wanted).collect();
    let near: Vec<_> = items
        .iter()
        .filter(|(_, t)| plain(t).contains(&wanted))
        .collect();
    let found = match (exact.as_slice(), near.as_slice()) {
        ([one, ..], _) | ([], [one]) => one.0,
        ([], []) => return fail(format!("No hay una viñeta «{name}».")),
        ([], many) => {
            let names: Vec<_> = many.iter().take(5).map(|(_, t)| format!("«{t}»")).collect();
            return fail(format!(
                "«{name}» está en varias viñetas: {}. Escribe su texto entero.",
                names.join(", ")
            ));
        }
    };
    let depth = indent(lines[found]);
    let mut end = found + 1;
    for (n, line) in lines.iter().enumerate().skip(found + 1) {
        if line.trim().is_empty() {
            continue;
        }
        if indent(line) <= depth {
            break;
        }
        end = n + 1;
    }
    Ok(lines[found..end].join("\n"))
}

/// `text` con `add` al final de la sección `under`, o al final de la nota. Si la sección no
/// existe, se crea al final como título de nivel 2.
fn append(text: &str, add: &str, under: Option<&str>) -> String {
    let add = add.trim_end_matches(['\n', '\r']);
    let breaks = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let add = add.replace("\r\n", "\n").replace('\n', breaks);
    let at_end = |text: &str, block: &str| {
        let trimmed = text.trim_end_matches(['\n', '\r']);
        if trimmed.is_empty() {
            format!("{block}{breaks}")
        } else {
            format!("{trimmed}{breaks}{breaks}{block}{breaks}")
        }
    };
    let Some(under) = under.map(str::trim).filter(|u| !u.is_empty()) else {
        return at_end(text, &add);
    };
    let wanted: String = under
        .trim_start_matches('#')
        .trim()
        .chars()
        .map(fold)
        .collect();
    let found = headings(text);
    let Some(at) = found
        .iter()
        .position(|h| h.text.chars().map(fold).collect::<String>() == wanted)
    else {
        return at_end(text, &format!("## {under}{breaks}{breaks}{add}"));
    };
    let end = found[at + 1..]
        .iter()
        .find(|h| h.level <= found[at].level)
        .map_or(text.len(), |h| h.range.start);
    let (before, after) = text.split_at(end);
    let before = before.trim_end_matches(['\n', '\r']);
    if after.is_empty() {
        format!("{before}{breaks}{breaks}{add}{breaks}")
    } else {
        format!("{before}{breaks}{breaks}{add}{breaks}{breaks}{after}")
    }
}

fn mark_json(mark: &bookmarks::Mark) -> Value {
    json!({
        "label": mark.label(),
        "path": (!mark.path.is_empty()).then_some(&mark.path),
        "heading": mark.heading,
        "query": mark.query,
    })
}

impl Session {
    /// Crea una nota nueva en `path` (que no debe existir) con `text`, y apunta el cambio.
    pub(super) fn create_at(
        &mut self,
        vault: &Vault,
        path: &Path,
        text: String,
    ) -> io::Result<String> {
        if text.len() > MAX_NOTE {
            return fail("El texto es demasiado grande para una hoja.");
        }
        let dirs = parts(&vault.root, path)?;
        let dirs: Vec<&str> = dirs.iter().map(String::as_str).collect();
        ensure(&vault.root, &dirs)?;
        let mut change = self.change(vault, path, Action::Create);
        change.after = Some(text.clone());
        let (id, _) = change
            .run(&self.data, |_| outside::restore(&vault.root, path, &text))
            .map_err(|e| match e.kind() {
                io::ErrorKind::AlreadyExists => {
                    io::Error::other("Ya existe una hoja ahí. Léela y edítala.")
                }
                _ => e,
            })?;
        self.known.insert(path.to_owned(), text);
        Ok(id.to_string())
    }

    /// La nota de un día: la lee, la crea con su plantilla si falta, o le añade texto.
    /// Los días del diario entre `from` y `to`, del más reciente al más antiguo, por páginas.
    pub(super) fn read_journal(&mut self, args: &Value) -> io::Result<String> {
        const PAGE: usize = 7;
        const MAX_CHARS: usize = 60_000;
        let vault = self.vault(args, false)?;
        let kit = Kit::load(&self.data);
        let day = |key: &str| -> io::Result<Option<jiff::civil::Date>> {
            match args[key].as_str().filter(|d| !d.trim().is_empty()) {
                Some(written) => journal::date(written).map(Some),
                None => Ok(None),
            }
        };
        let (from, mut to) = (day("from")?, day("to")?);
        // La página siguiente empieza el día antes del último devuelto.
        if let Some(cursor) = day("cursor")? {
            to = Some(cursor);
        }
        if let (Some(from), Some(to)) = (from, to)
            && from > to
        {
            return fail("from tiene que ser anterior a to.");
        }
        let limit = args["limit"]
            .as_u64()
            .map_or(PAGE, |n| (n as usize).clamp(1, 31));
        let all: Vec<_> = journal::days(&vault.root, &kit)
            .into_iter()
            .filter(|(d, _)| from.is_none_or(|f| *d >= f) && to.is_none_or(|t| *d <= t))
            .collect();
        let mut days = Vec::new();
        let mut used = 0;
        let mut next = None;
        for (day, path) in &all {
            if days.len() == limit || used > MAX_CHARS {
                next = Some(day.to_string());
                break;
            }
            let text = read_note(path).unwrap_or_default();
            used += text.len();
            days.push(json!({
                "date": day.to_string(),
                "path": inside(&vault.root, path),
                "text": text,
            }));
        }
        let mut out = json!({ "days": days });
        if let Some(next) = next {
            out["cursor"] = json!(next);
        }
        if all.is_empty() {
            out["note"] = json!(format!(
                "No hay hojas diarias en «{}» con el formato «{}».",
                kit.daily_folder, kit.daily_format
            ));
        }
        Ok(out.to_string())
    }

    pub(super) fn daily_note(&mut self, args: &Value) -> io::Result<String> {
        let adding = args["append"].as_str().filter(|a| !a.trim().is_empty());
        let vault = self.vault(args, adding.is_some())?;
        let kit = Kit::load(&self.data);
        let now = jiff::Zoned::now();
        let day = match args["date"].as_str().filter(|d| !d.trim().is_empty()) {
            Some(written) => journal::date(written)?,
            None => now.date(),
        };
        let path = journal::daily_path(&vault.root, &kit, day)?;
        // Una carpeta del diario que sea un enlace podría llevar fuera de la bóveda.
        if let Some(parent) = path.parent().filter(|p| p.exists()) {
            check_directory(&vault.root, parent)?;
        }
        let name = inside(&vault.root, &path);
        let mut created = None;
        if !path.exists() {
            if adding.is_none() && args["create"].as_bool() == Some(false) {
                return Ok(json!({ "path": name, "exists": false }).to_string());
            }
            // Leer sin permiso de escritura no crea nada.
            let vault = self.vault(args, true)?;
            let title = path.file_stem().unwrap_or_default().to_string_lossy();
            let text = journal::daily_text(&vault.root, &kit, &title, &now)?;
            created = Some(self.create_at(&vault, &path, text)?);
        }
        let text = read_note(&path)?;
        self.known.insert(path.clone(), text.clone());
        let Some(add) = adding else {
            return Ok(json!({
                "path": name,
                "created": created.is_some(),
                "change": created,
                "content": text,
            })
            .to_string());
        };
        let new = append(&text, add, args["under"].as_str());
        let saved = self.save(&vault, &path, &text, new)?;
        Ok(match created {
            Some(id) => format!("Creada la hoja del día (cambio {id}). {saved}"),
            None => saved,
        })
    }

    /// Le pone nombre (`^id`) al bloque que contiene `text`, si no lo tiene, y devuelve la
    /// referencia lista para pegar.
    pub(super) fn block_ref(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, true)?;
        let path = self.note(&vault, args, "path")?;
        let disk = read_note(&path)?;
        let text = same_breaks(arg(args, "text")?, &disk);
        let times = disk.matches(text.as_str()).count();
        if times > 1 {
            return fail(format!(
                "«{text}» aparece {times} veces: da un trozo que salga una sola vez."
            ));
        }
        let Some(block) = blocks::containing(&disk, &text) else {
            return fail(format!(
                "«{text}» no está en ningún párrafo ni viñeta de la hoja (los títulos, el \
                 código y las propiedades no tienen referencia de bloque)."
            ));
        };
        let note = crate::links::id(&vault.root, &path)
            .map(|id| id.to_string())
            .unwrap_or_default();
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        let (changed, name) = blocks::ensure(&disk, &block, seed);
        let reference = format!("[[{note}#^{name}]]");
        match changed {
            Some(new) => {
                let saved = self.save(&vault, &path, &disk, new)?;
                Ok(format!("Referencia: {reference}. {saved}"))
            }
            None => Ok(format!(
                "Referencia: {reference}. El bloque ya tenía nombre: la hoja no cambia."
            )),
        }
    }

    /// Pone una nota al pie tras un texto con el siguiente número libre, para que la IA no
    /// numere mal ni repita marcas.
    pub(super) fn add_footnote(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, true)?;
        let path = self.note(&vault, args, "path")?;
        let disk = read_note(&path)?;
        let after = same_breaks(arg(args, "after")?, &disk);
        let body = same_breaks(arg(args, "text")?, &disk);
        let (new, label) = match footnotes::add(&disk, &after, &body) {
            Ok(done) => done,
            Err(why) => return fail(why),
        };
        let saved = self.save(&vault, &path, &disk, new)?;
        Ok(format!("Puesta la hoja [^{label}]. {saved}"))
    }

    pub(super) fn list_templates(&self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let kit = Kit::load(&self.data);
        let found: Vec<_> = journal::templates(&vault.root, &kit)
            .into_iter()
            .map(|t| json!({ "name": t.name, "path": inside(&vault.root, &t.path) }))
            .collect();
        Ok(json!({
            "folder": journal::TEMPLATES_DIR.join("/"),
            "templates": found,
            "variables": ["{{titulo}}", "{{fecha}}", "{{hora}}", "{{fecha:%d/%m/%Y}}"],
        })
        .to_string())
    }

    /// Guarda una plantilla en la carpeta de sistema: con el texto dado o como copia de una
    /// nota, que se queda donde estaba. No pisa ninguna y se puede deshacer.
    pub(super) fn save_template(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, true)?;
        let (name, text) = match args["from"].as_str() {
            Some(_) => {
                let path = self.note(&vault, args, "from")?;
                let name = args["name"]
                    .as_str()
                    .filter(|n| !n.trim().is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                        journal::free_template_name(&vault.root, &stem)
                    });
                (name, read_note(&path)?)
            }
            None => (
                arg(args, "name")?.to_owned(),
                args["content"].as_str().unwrap_or_default().to_owned(),
            ),
        };
        if text.len() > MAX_NOTE {
            return fail("El texto es demasiado grande para una plantilla.");
        }
        let target = journal::template_dir(&vault.root)
            .join(format!("{}.md", name.trim().trim_end_matches(".md").trim()));
        let mut change = self.change(&vault, &target, Action::Create);
        change.after = Some(text.clone());
        let (id, path) = change.run(&self.data, |_| {
            journal::save_template(&vault.root, &name, &text)
        })?;
        Ok(format!(
            "Guardada la plantilla «{}» en {}. Cambio {id}.",
            path.file_stem().unwrap_or_default().to_string_lossy(),
            inside(&vault.root, &path)
        ))
    }

    /// Ruta y texto de inicio de una nota nueva, según `unique` y `template`.
    pub(super) fn new_note(
        &self,
        vault: &Vault,
        args: &Value,
        content: String,
    ) -> io::Result<(PathBuf, String)> {
        let kit = Kit::load(&self.data);
        let now = jiff::Zoned::now();
        let unique = args["unique"].as_bool() == Some(true) || args["unique"] == "true";
        let path = match (unique, args["path"].as_str()) {
            (true, Some(_)) => {
                return fail("Con unique la app elige el nombre: no des path.");
            }
            (true, None) => journal::unique_path(&vault.root, &kit, &now)?,
            (false, Some(path)) => {
                let (dirs, name) = super::place(path)?;
                super::join(&vault.root, &dirs).join(name)
            }
            (false, None) => return fail("Falta la ruta de la hoja, o pide unique."),
        };
        let kind = args["type"].as_str().filter(|t| !t.trim().is_empty());
        let given = given_properties(&args["properties"], kind.map(|k| (vault.root.as_path(), k)))?;
        if let Some(kind) = kind {
            if args["template"]
                .as_str()
                .is_some_and(|t| !t.trim().is_empty())
            {
                return fail("Da type o template, no los dos: el tipo ya trae su plantilla.");
            }
            let ty = crate::types::get(&vault.root, kind)?;
            let missing = crate::types::unfilled(&ty, &given);
            if !missing.is_empty() {
                return fail(format!(
                    "Faltan campos obligatorios de #{}: {}. Dalos en properties.",
                    ty.name,
                    missing.join(", ")
                ));
            }
            let title = path.file_stem().unwrap_or_default().to_string_lossy();
            let start =
                crate::types::note_text(&ty, &title, &now, given).map_err(io::Error::other)?;
            let text = if content.is_empty() {
                start
            } else {
                format!("{}\n\n{content}", start.trim_end())
            };
            return Ok((path, text));
        }
        let Some(name) = args["template"].as_str().filter(|t| !t.trim().is_empty()) else {
            let mut text = content;
            for (key, value) in &given {
                text = crate::properties::set(&text, key, Some(value)).map_err(io::Error::other)?;
            }
            return Ok((path, text));
        };
        let template = journal::template(&vault.root, &kit, name)?;
        let title = path.file_stem().unwrap_or_default().to_string_lossy();
        let start = journal::starting_text(Some(&template.path), &title, &now)?;
        let mut text = match (start.is_empty(), content.is_empty()) {
            (_, true) => start,
            (true, false) => content,
            (false, false) => format!("{}\n\n{content}", start.trim_end()),
        };
        for (key, value) in &given {
            text = crate::properties::set(&text, key, Some(value)).map_err(io::Error::other)?;
        }
        Ok((path, text))
    }

    /// Los tipos de la bóveda con sus campos, para crear notas con create_note y type.
    pub(super) fn list_types(&self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let found: Vec<_> = crate::types::list(&vault.root)
            .into_iter()
            .map(|t| {
                let fields: Vec<_> = t
                    .fields
                    .iter()
                    .map(|f| {
                        let mut out = json!({ "key": f.key, "type": f.kind.name() });
                        if let Some(default) = &f.default {
                            out["default"] = default.json();
                        }
                        if f.required {
                            out["required"] = json!(true);
                        }
                        out
                    })
                    .collect();
                json!({
                    "name": t.name,
                    "tag": format!("#{}", t.name.to_lowercase()),
                    "path": inside(&vault.root, &t.path),
                    "fields": fields,
                })
            })
            .collect();
        Ok(json!({
            "folder": crate::types::TYPES_DIR.join("/"),
            "types": found,
        })
        .to_string())
    }

    pub(super) fn random_note(&self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let folder = args["folder"].as_str().unwrap_or_default();
        let mut pending = vec![directory(&vault.root, &split(folder)?)?];
        let mut notes = Vec::new();
        while let Some(dir) = pending.pop() {
            for (path, is_folder) in children(&dir)? {
                if is_folder {
                    pending.push(path);
                } else if path.extension().is_some_and(|x| x == "md") {
                    notes.push(path);
                }
                if notes.len() == MAX_RANDOM {
                    pending.clear();
                    break;
                }
            }
        }
        if notes.is_empty() {
            return fail("No hay hojas ahí.");
        }
        let at = (uuid::Uuid::new_v4().as_u128() % notes.len() as u128) as usize;
        let path = &notes[at];
        Ok(json!({
            "path": inside(&vault.root, path),
            "title": path.file_stem().unwrap_or_default().to_string_lossy(),
        })
        .to_string())
    }

    pub(super) fn read_outline(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let path = self.note(&vault, args, "path")?;
        let text = read_note(&path)?;
        let rows: Vec<_> = headings(&text)
            .into_iter()
            .map(|h| {
                let line = text[..h.range.start].matches('\n').count() + 1;
                json!({ "level": h.level, "line": line, "title": h.text })
            })
            .collect();
        self.known.insert(path, text);
        Ok(json!({ "headings": rows }).to_string())
    }

    pub(super) fn list_bookmarks(&self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let marks: Vec<_> = bookmarks::load(&self.data, &vault.root)
            .iter()
            .map(mark_json)
            .collect();
        Ok(json!({ "bookmarks": marks }).to_string())
    }

    pub(super) fn add_bookmark(&self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, true)?;
        let text = |key: &str| {
            args[key]
                .as_str()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };
        let mut mark = bookmarks::Mark {
            heading: text("heading"),
            query: text("query"),
            ..bookmarks::Mark::default()
        };
        if args["path"].as_str().is_some_and(|p| !p.trim().is_empty()) {
            let path = self.note(&vault, args, "path")?;
            let body = read_note(&path)?;
            if let Some(heading) = &mark.heading {
                section(&body, heading)?;
            }
            mark.path = inside(&vault.root, &path);
        } else if mark.heading.is_some() {
            return fail("Un título necesita la hoja en la que está.");
        }
        let marks = bookmarks::add(&self.data, &vault.root, mark.clone())?;
        Ok(format!(
            "Marcador «{}» guardado. Hay {} en «{}».",
            mark.label(),
            marks.len(),
            vault.name
        ))
    }
}

/// Las propiedades que se dan al crear una nota (un objeto JSON). Con un tipo, cada valor
/// de uno de sus campos se lee con el tipo de ese campo.
fn given_properties(
    value: &Value,
    kind: Option<(&std::path::Path, &str)>,
) -> io::Result<Vec<(String, crate::properties::Value)>> {
    let map = match value {
        Value::Null => return Ok(Vec::new()),
        Value::Object(map) => map,
        _ => return fail("properties es un objeto: { \"clave\": valor }."),
    };
    let ty = match kind {
        Some((root, name)) => Some(crate::types::get(root, name)?),
        None => None,
    };
    let mut out = Vec::new();
    for (key, value) in map {
        let field = ty.as_ref().and_then(|t| t.field(key));
        let parsed = super::props::value_of(value, field.map(|f| f.kind))
            .map_err(|e| io::Error::other(format!("{key}: {e}")))?;
        out.push((field.map_or_else(|| key.clone(), |f| f.key.clone()), parsed));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{append, section};

    #[test]
    fn appending_finds_the_section_or_makes_one() {
        let text = "# Lunes\n\n## Tareas\n\n- uno\n\n## Notas\n\nalgo\n";
        assert_eq!(
            append(text, "- dos", Some("tareas")),
            "# Lunes\n\n## Tareas\n\n- uno\n\n- dos\n\n## Notas\n\nalgo\n"
        );
        assert_eq!(
            append(text, "otra", Some("Ideas")),
            "# Lunes\n\n## Tareas\n\n- uno\n\n## Notas\n\nalgo\n\n## Ideas\n\notra\n"
        );
        assert_eq!(append("", "hola", None), "hola\n");
        assert_eq!(append("a\r\n", "b\nc", None), "a\r\n\r\nb\r\nc\r\n");
    }

    #[test]
    fn a_section_runs_until_the_next_heading_of_its_level() {
        let text = "# A\n\nuno\n\n## B\n\ndos\n\n### C\n\ntres\n\n## D\n\ncuatro\n";
        assert_eq!(section(text, "b").unwrap(), "## B\n\ndos\n\n### C\n\ntres");
        assert!(
            section(text, "Z")
                .unwrap_err()
                .to_string()
                .contains("A, B, C, D")
        );
    }
}

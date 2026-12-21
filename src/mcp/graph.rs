//! Herramientas que usan los enlaces `[[…]]`: con ellas la IA sigue el hilo de su memoria sin
//! leer notas enteras.
use super::{MAX_NOTE, Session, Vault, fail, inside, read_note};
use crate::{
    input::visual::property,
    links::{self, Graph, Id},
};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    io,
    path::Path,
};

/// Cuántas filas devuelve como mucho cada lista.
const MAX_LINKS: usize = 50;
const MAX_RELATED: usize = 40;
const MAX_BATCH: usize = 10;
/// Largo de la línea que resume cada nota.
const SUMMARY: usize = 140;
/// Apartado donde `link_notes` deja los enlaces.
const RELATED: &str = "## Relacionado";

/// Una línea que dice de qué va una nota: su propiedad `resumen` o el primer párrafo.
pub(super) fn summary(text: &str) -> String {
    if let Some(about) = property(text, "resumen").filter(|s| !s.trim().is_empty()) {
        return cut(about.trim());
    }
    let body = match text.strip_prefix("---") {
        Some(rest) => rest.split_once("\n---").map_or(text, |(_, body)| body),
        None => text,
    };
    let line = body
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with("---"))
        .unwrap_or_default();
    cut(&plain(line.trim_start_matches(['-', '*', '>', ' '])))
}

/// La línea con cada `[[enlace]]` cambiado por lo que se lee de él.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for found in links::find(line) {
        out.push_str(&line[at..found.outer.start]);
        out.push_str(&line[found.label]);
        at = found.outer.end;
    }
    out.push_str(&line[at..]);
    out
}

fn cut(text: &str) -> String {
    let mut out: String = text.chars().take(SUMMARY).collect();
    if text.chars().count() > SUMMARY {
        out.push('…');
    }
    out
}

impl Session {
    /// El grafo de una bóveda. Se guarda entre llamadas y solo se releen las notas que cambiaron.
    pub(super) fn graph(&mut self, vault: &Vault) -> &Graph {
        let old = self.graphs.remove(&vault.root);
        let graph = Graph::scan(&vault.root, old.as_ref());
        self.graphs.entry(vault.root.clone()).or_insert(graph)
    }

    fn id_of(&self, vault: &Vault, path: &Path) -> io::Result<Id> {
        if !path.is_file() {
            return fail("No existe esa hoja.");
        }
        match links::id(&vault.root, path) {
            Some(id) => Ok(id),
            None => fail("Esa ruta no es una hoja."),
        }
    }

    pub(super) fn note_links(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let path = self.note(&vault, args, "path")?;
        let id = self.id_of(&vault, &path)?;
        let text = read_note(&path)?;
        let graph = self.graph(&vault).clone();
        let mut out = vec![format!("De «{id}» salen:")];
        let mut seen = HashSet::new();
        for found in links::find(&text) {
            let target = &text[found.target.clone()];
            if !seen.insert(target.to_owned()) {
                continue;
            }
            let row = match graph.names.resolve(target, &id) {
                Some(to) if to == id => continue,
                Some(to) => format!("- {to}"),
                None => format!("- {target} (no existe: puedes crearla)"),
            };
            out.push(row);
            if seen.len() == MAX_LINKS {
                out.push("- … hay más".into());
                break;
            }
        }
        if seen.is_empty() {
            out.push("- (ninguno)".into());
        }
        out.push(format!("Enlazan con «{id}»:"));
        let sources = graph.sources(&id);
        for from in sources.iter().take(MAX_LINKS) {
            let other = read_note(&links::path(&vault.root, from)).unwrap_or_default();
            let line = links::find(&other)
                .into_iter()
                .find(|found| {
                    graph
                        .names
                        .resolve(&other[found.target.clone()], from)
                        .as_ref()
                        == Some(&id)
                })
                .map(|found| links::excerpt(&other, &found))
                .unwrap_or_default();
            out.push(format!("- {from}: {line}"));
        }
        if sources.len() > MAX_LINKS {
            out.push(format!("- … y {} más", sources.len() - MAX_LINKS));
        }
        if sources.is_empty() {
            out.push("- (ninguna: es una hoja huérfana; enlázala desde donde encaje)".into());
        }
        Ok(out.join("\n"))
    }

    pub(super) fn related_notes(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let path = self.note(&vault, args, "path")?;
        let id = self.id_of(&vault, &path)?;
        let far = args["depth"].as_str() != Some("1");
        let graph = self.graph(&vault).clone();
        let mut near: HashMap<Id, Vec<Id>> = HashMap::new();
        for (a, b) in graph.edges() {
            near.entry(a.clone()).or_default().push(b.clone());
            near.entry(b).or_default().push(a);
        }
        for list in near.values_mut() {
            list.sort_unstable();
            list.dedup();
        }
        let first: Vec<Id> = near.get(&id).cloned().unwrap_or_default();
        // Solo las parecidas por su contenido que aún no están enlazadas, con el motivo.
        if args["unlinked_only"].as_bool() == Some(true) {
            let linked: std::collections::HashSet<_> = first
                .iter()
                .map(|other| links::path(&vault.root, other))
                .collect();
            let found =
                crate::similar::find(&vault.root, &path, &|p| linked.contains(p), MAX_RELATED);
            if found.is_empty() {
                return Ok(format!(
                    "No hay hojas sin enlazar que se parezcan a «{id}»."
                ));
            }
            let mut out = vec![format!("Parecidas a «{id}» y sin enlazar:")];
            for similar in found {
                out.push(format!(
                    "- {} (por {})",
                    inside(&vault.root, &similar.path),
                    crate::similar::reason(&similar)
                ));
            }
            return Ok(out.join("\n"));
        }
        // A dos pasos, cuantas más notas en común, más relacionada.
        let mut second: HashMap<Id, Vec<Id>> = HashMap::new();
        if far {
            for via in &first {
                for other in near.get(via).into_iter().flatten() {
                    if *other != id && !first.contains(other) {
                        second.entry(other.clone()).or_default().push(via.clone());
                    }
                }
            }
        }
        let mut second: Vec<_> = second.into_iter().collect();
        second.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));
        if first.is_empty() && second.is_empty() {
            return Ok(format!(
                "«{id}» no tiene enlaces. Enlázala con link_notes desde las hojas que traten lo mismo."
            ));
        }
        let line = |note: &Id| {
            let text = read_note(&links::path(&vault.root, note)).unwrap_or_default();
            let about = summary(&text);
            if about.is_empty() {
                String::new()
            } else {
                format!(" — {about}")
            }
        };
        let mut out = vec![format!("Enlazadas con «{id}»:")];
        for note in first.iter().take(MAX_RELATED) {
            out.push(format!("- {note}{}", line(note)));
        }
        if first.is_empty() {
            out.push("- (ninguna)".into());
        }
        if far && !second.is_empty() {
            out.push("A dos pasos, las de más hojas en común primero:".into());
            let room = MAX_RELATED.saturating_sub(first.len()).max(10);
            for (note, via) in second.iter().take(room) {
                let via: Vec<&str> = via.iter().take(3).map(|v| links::name(v)).collect();
                out.push(format!("- {note} (por {}){}", via.join(", "), line(note)));
            }
            if second.len() > room {
                out.push(format!("- … y {} más", second.len() - room));
            }
        }
        Ok(out.join("\n"))
    }

    pub(super) fn read_notes(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let Some(paths) = args["paths"].as_array() else {
            return fail("Falta «paths»: una lista de rutas.");
        };
        if paths.is_empty() {
            return fail("La lista de rutas está vacía.");
        }
        if paths.len() > MAX_BATCH {
            return fail(format!("Como mucho {MAX_BATCH} hojas por llamada."));
        }
        let mut out = Vec::new();
        let mut total = 0;
        for path in paths {
            let Some(path) = path.as_str() else {
                return fail("Cada ruta va entre comillas.");
            };
            let args = serde_json::json!({ "path": path });
            let file = self.note(&vault, &args, "path")?;
            let piece = match read_note(&file) {
                Ok(text) => {
                    total += text.len();
                    if total > MAX_NOTE {
                        out.push(format!("===== {path}\n(no cabe: pídela aparte)"));
                        continue;
                    }
                    self.known.insert(file, text.clone());
                    text
                }
                Err(e) => format!("({e})"),
            };
            out.push(format!("===== {path}\n{piece}"));
        }
        Ok(out.join("\n\n"))
    }

    pub(super) fn link_notes(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, true)?;
        let from_path = self.note(&vault, args, "from")?;
        let to_path = self.note(&vault, args, "to")?;
        let from = self.id_of(&vault, &from_path)?;
        let to = self.id_of(&vault, &to_path)?;
        if from == to {
            return fail("Una hoja no se enlaza consigo misma.");
        }
        let graph = self.graph(&vault).clone();
        let disk = read_note(&from_path)?;
        let already = links::find(&disk)
            .into_iter()
            .any(|found| graph.names.resolve(&disk[found.target], &from).as_ref() == Some(&to));
        if already {
            return Ok(format!("«{from}» ya enlaza con «{to}»."));
        }
        let Some(target) = graph.names.shortest(&to, &from) else {
            return fail("Esa hoja tiene un nombre que no se puede enlazar.");
        };
        let why = args["why"].as_str().map(str::trim).unwrap_or_default();
        let item = if why.is_empty() {
            format!("- [[{target}]]")
        } else {
            format!("- [[{target}]]: {why}")
        };
        let text = add_related(&disk, &item);
        let saved = self.save(&vault, &from_path, &disk, text)?;
        Ok(format!(
            "{saved} Enlace a «{}» en el apartado «Relacionado».",
            inside(&vault.root, &to_path)
        ))
    }
}

/// Añade `item` al final del apartado «Relacionado», creándolo si no existe.
pub(crate) fn add_related(text: &str, item: &str) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = text.lines().collect();
    if let Some(start) = lines.iter().position(|l| l.trim() == RELATED) {
        // El apartado acaba en el siguiente título del mismo nivel o más alto.
        let end = lines[start + 1..]
            .iter()
            .position(|l| {
                let level = l.chars().take_while(|c| *c == '#').count();
                (1..=2).contains(&level) && l[level..].starts_with(' ')
            })
            .map_or(lines.len(), |i| start + 1 + i);
        let mut at = end;
        while at > start + 1 && lines[at - 1].trim().is_empty() {
            at -= 1;
        }
        let mut out: Vec<&str> = lines[..at].to_vec();
        out.push(item);
        let rest = &lines[at..];
        out.extend(rest);
        let mut joined = out.join(nl);
        if text.ends_with('\n') {
            joined.push_str(nl);
        }
        return joined;
    }
    let body = text.trim_end();
    if body.is_empty() {
        return format!("{RELATED}{nl}{nl}{item}{nl}");
    }
    format!("{body}{nl}{nl}{RELATED}{nl}{nl}{item}{nl}")
}

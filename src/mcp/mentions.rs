//! Menciones sin enlazar desde la IA: dónde se nombra una nota sin `[[ ]]`, y convertir una de
//! esas menciones en enlace en su sitio. Usan las mismas reglas que la app (`crate::mentions`).
use super::{Session, fail, inside, read_note};
use crate::{links, mentions};
use serde_json::{Value, json};
use std::{collections::HashSet, io};

const LIMIT: usize = 20;
const MAX_LIMIT: usize = 100;

impl Session {
    pub(super) fn unlinked_mentions(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let path = self.note(&vault, args, "path")?;
        let Some(id) = links::id(&vault.root, &path) else {
            return fail("Esa ruta no es una hoja.");
        };
        let limit = args["limit"]
            .as_u64()
            .map_or(LIMIT, |n| (n as usize).clamp(1, MAX_LIMIT));
        let linked: HashSet<_> = self
            .graph(&vault)
            .sources(&id)
            .into_iter()
            .map(|id| links::path(&vault.root, &id))
            .collect();
        let found = mentions::scan(&vault.root, &path, &|p| linked.contains(p), limit);
        let list: Vec<Value> = found
            .into_iter()
            .flat_map(|(note, all)| {
                let note = inside(&vault.root, &note);
                all.into_iter()
                    .take(3)
                    .map(move |m| json!({ "note": note, "line": m.line, "excerpt": m.excerpt }))
            })
            .collect();
        Ok(json!({ "mentions": list }).to_string())
    }

    pub(super) fn link_mention(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, true)?;
        let path = self.note(&vault, args, "path")?;
        let to_path = self.note(&vault, args, "to")?;
        if path == to_path {
            return fail("Una hoja no se enlaza consigo misma.");
        }
        let (Some(from), Some(to)) = (
            links::id(&vault.root, &path),
            links::id(&vault.root, &to_path),
        ) else {
            return fail("Esa ruta no es una hoja.");
        };
        let line = args["line"].as_u64().map(|n| n as usize);
        let Some(target) = self.graph(&vault).names.shortest(&to, &from) else {
            return fail("Esa hoja tiene un nombre que no se puede enlazar.");
        };
        let disk = read_note(&path)?;
        let own = read_note(&to_path).unwrap_or_default();
        let names = mentions::names(links::name(&to), &own);
        let found = mentions::find(&disk, &names);
        let Some(mention) = found
            .into_iter()
            .find(|m| line.is_none_or(|line| m.line == line))
        else {
            return fail(match line {
                Some(line) => format!("En la línea {line} no hay una mención sin enlazar."),
                None => "No hay ninguna mención sin enlazar de esa hoja.".into(),
            });
        };
        let new = mentions::link(&disk, mention.range.clone(), &target);
        let saved = self.save(&vault, &path, &disk, new)?;
        Ok(format!(
            "Línea {}: «{}» enlaza ahora con «{}». {saved}",
            mention.line,
            &disk[mention.range],
            inside(&vault.root, &to_path)
        ))
    }
}

//! Fusionar notas y sacar un trozo a una nota nueva, con los enlaces corregidos igual que en
//! la app. Cada operación es un grupo del historial: `undo_change` la deshace entera.
use super::{Session, arg, fail, inside, kit, place, read_note};
use crate::{
    history::{self, Action},
    links::{self, Relocate},
    reshape,
};
use serde_json::Value;
use std::io;

impl Session {
    /// Ejecuta `run` con todos sus cambios en un mismo grupo.
    fn grouped<T>(&mut self, run: impl FnOnce(&mut Self) -> io::Result<T>) -> io::Result<T> {
        self.group = Some(history::new_group());
        let result = run(self);
        self.group = None;
        result
    }

    pub(super) fn merge_notes(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, true)?;
        let gone = self.note(&vault, args, "from")?;
        let into = self.note(&vault, args, "into")?;
        if gone == into {
            return fail("No se puede fusionar una nota consigo misma.");
        }
        let (Some(gone_id), Some(into_id)) =
            (links::id(&vault.root, &gone), links::id(&vault.root, &into))
        else {
            return fail("Las dos tienen que ser notas .md de la bóveda.");
        };
        let (gone_text, into_text) = (read_note(&gone)?, read_note(&into)?);
        let graph = self.graph(&vault);
        let change = Relocate::merge(gone_id.clone(), into_id.clone(), graph.names.clone());
        let affected = change.affected(graph);
        // Primero se calcula todo: si algo no se puede leer, no se toca nada.
        let moved = change
            .rewrite(&gone_text, &gone_id, &into_id)
            .map_or(gone_text.clone(), |(t, _)| t);
        let kept = change
            .rewrite(&into_text, &into_id, &into_id)
            .map_or(into_text.clone(), |(t, _)| t);
        let merged = reshape::merged(&kept, &moved, links::name(&gone_id));
        let mut others = Vec::new();
        for id in &affected {
            let path = links::path(&vault.root, id);
            let text = read_note(&path)?;
            if let Some((next, _)) = change.rewrite(&text, id, id) {
                others.push((path, text, next));
            }
        }
        self.grouped(|me| {
            let first = me.save(&vault, &into, &into_text, merged)?;
            for (path, text, next) in others.iter().cloned() {
                me.save(&vault, &path, &text, next)?;
            }
            let mut delete = me.change(&vault, &gone, Action::Delete);
            delete.before = Some(gone_text.clone());
            let recycle = me.recycle;
            delete.run(&me.data, |_| recycle(&gone))?;
            me.known.remove(&gone);
            let id = first
                .split_once("Cambio ")
                .and_then(|(_, rest)| rest.split('.').next())
                .unwrap_or_default()
                .to_owned();
            Ok(format!(
                "«{}» está ahora al final de «{}» y fue a la papelera. Enlaces corregidos en {} \
                 notas más. Cambio {id}.",
                inside(&vault.root, &gone),
                inside(&vault.root, &into),
                others.len()
            ))
        })
    }

    pub(super) fn extract_note(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, true)?;
        let source = self.note(&vault, args, "path")?;
        let text = read_note(&source)?;
        let wanted = args["text"].as_str().filter(|t| !t.trim().is_empty());
        let section = args["section"].as_str().filter(|t| !t.trim().is_empty());
        let range = match (wanted, section) {
            (Some(wanted), None) => match text.match_indices(wanted).count() {
                0 => return fail("Ese texto no está en la nota."),
                1 => {
                    let start = text.find(wanted).unwrap();
                    start..start + wanted.len()
                }
                n => return fail(format!("Ese texto sale {n} veces: da más contexto.")),
            },
            (None, Some(name)) => {
                let found = kit::section(&text, name)?;
                let start = text.find(&found).unwrap_or_default();
                // La sección llega hasta el siguiente título: se lleva también su salto.
                let end = text[start + found.len()..]
                    .find(|c: char| !c.is_whitespace())
                    .map_or(text.len(), |n| start + found.len() + n);
                start..end
            }
            _ => return fail("Di qué sacar: text (un trozo exacto) o section (un título)."),
        };
        let (dirs, name) = place(arg(args, "to")?)?;
        let to = super::join(&vault.root, &dirs).join(name);
        if to.exists() {
            return fail("Ya existe una nota en el destino.");
        }
        let (Some(source_id), Some(new_id)) =
            (links::id(&vault.root, &source), links::id(&vault.root, &to))
        else {
            return fail("El destino tiene que ser una nota .md de la bóveda.");
        };
        let graph = self.graph(&vault);
        let change = Relocate::extract(new_id.clone(), graph.names.clone());
        let (rest, piece) = reshape::cut(&text, range, &change.link_to(&source_id));
        let piece = change
            .rewrite(&piece, &source_id, &new_id)
            .map_or(piece, |(t, _)| t);
        self.grouped(|me| {
            let id = me.create_at(&vault, &to, format!("{piece}\n"))?;
            me.save(&vault, &source, &text, rest)?;
            Ok(format!(
                "Nueva nota «{}»; en «{}» queda un enlace en su lugar. Cambio {id}.",
                inside(&vault.root, &to),
                inside(&vault.root, &source)
            ))
        })
    }
}

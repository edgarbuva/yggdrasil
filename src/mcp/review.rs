//! Comentarios: la IA puede revisar una nota dejando comentarios sobre trozos de texto, sin
//! tocar lo que escribió la persona.
use super::{Session, arg, fail, read_note};
use crate::comments;
use serde_json::Value;
use std::io;

impl Session {
    pub(super) fn add_comment(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, true)?;
        let path = self.note(&vault, args, "path")?;
        let disk = read_note(&path)?;
        let quote = arg(args, "quote")?;
        let text = arg(args, "text")?;
        let (next, id) = comments::add(&disk, quote, text, &self.who, &comments::today())
            .map_err(io::Error::other)?;
        let saved = self.save(&vault, &path, &disk, next)?;
        Ok(format!("{saved} Comentario {id}."))
    }

    pub(super) fn list_comments(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let path = self.note(&vault, args, "path")?;
        let text = read_note(&path)?;
        let all = comments::read(&text);
        if all.is_empty() {
            return Ok("La nota no tiene comentarios.".into());
        }
        let quotes = comments::quotes(&text);
        let rows: Vec<String> = all
            .iter()
            .filter(|c| !c.resolved || args["all"].as_str() == Some("sí"))
            .map(|c| {
                let quote = quotes
                    .iter()
                    .find(|(id, _)| *id == c.id)
                    .map(|(_, q)| format!(" sobre «{q}»"))
                    .unwrap_or_default();
                let done = if c.resolved { " (resuelto)" } else { "" };
                format!(
                    "{}. {} · {}{quote}{done}: {}",
                    c.id, c.author, c.date, c.text
                )
            })
            .collect();
        if rows.is_empty() {
            return Ok("Todos los comentarios están resueltos.".into());
        }
        Ok(rows.join("\n"))
    }

    pub(super) fn resolve_comment(&mut self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, true)?;
        let path = self.note(&vault, args, "path")?;
        let disk = read_note(&path)?;
        let id = arg(args, "id")?;
        if comments::read(&disk)
            .iter()
            .any(|c| c.id == id && c.resolved)
        {
            return fail("Ese comentario ya estaba resuelto.");
        }
        let next = comments::resolve(&disk, id).map_err(io::Error::other)?;
        self.save(&vault, &path, &disk, next)
    }
}

//! Las copias de una nota, solo para leerlas: volver a una es cosa de la persona, en la app.
use super::{Session, arg, fail, read_note};
use crate::{
    merge::{Line, diff},
    snapshots,
};
use serde_json::{Value, json};
use std::io;

const PAGE: usize = 20;
/// Líneas iguales alrededor de cada cambio.
const AROUND: usize = 2;

impl Session {
    pub(super) fn list_snapshots(&self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let path = self.note(&vault, args, "path")?;
        let all = snapshots::list(&self.data, &path);
        let number = |key: &str| {
            let value = &args[key];
            value
                .as_u64()
                .or_else(|| value.as_str()?.trim().parse().ok())
        };
        let limit = number("limit").unwrap_or(PAGE as u64).clamp(1, 100) as usize;
        // Las copias van de la más nueva a la más vieja: el cursor es la última ya vista.
        let rest: Vec<_> = all
            .iter()
            .filter(|copy| number("cursor").is_none_or(|last| copy.at < last))
            .collect();
        let rows: Vec<_> = rest
            .iter()
            .take(limit)
            .map(|copy| {
                json!({
                    "at": copy.at.to_string(),
                    "date": copy.when("%Y-%m-%d %H:%M"),
                    "bytes": copy.size,
                })
            })
            .collect();
        let mut reply = json!({ "total": all.len(), "snapshots": rows });
        if rest.len() > limit {
            reply["cursor"] = rest[limit - 1].at.to_string().into();
        }
        Ok(reply.to_string())
    }

    pub(super) fn read_snapshot(&self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let path = self.note(&vault, args, "path")?;
        let Ok(at) = arg(args, "at")?.trim().parse() else {
            return fail("«at» es el identificador que da list_snapshots.");
        };
        let then = snapshots::read(&self.data, &path, at)?;
        if args["diff"].as_bool() != Some(true) && args["diff"] != "true" {
            return Ok(then);
        }
        let lines = diff(&then, &read_note(&path)?, AROUND);
        if lines.is_empty() {
            return Ok("La hoja está igual que en esa copia.".into());
        }
        let lines: Vec<String> = lines
            .into_iter()
            .map(|line| match line {
                Line::Same(text) => format!("  {text}"),
                Line::Gone(text) => format!("- {text}"),
                Line::New(text) => format!("+ {text}"),
                Line::Skip(n) => format!("@@ {n} líneas iguales @@"),
            })
            .collect();
        Ok(lines.join("\n"))
    }
}

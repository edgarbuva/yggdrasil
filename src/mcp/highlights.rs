//! Los subrayados de un PDF de la rama, por páginas.
use super::{Session, arg, directory, fail, inside, split};
use crate::highlights;
use serde_json::{Value, json};
use std::io;

const PAGE: usize = 50;
const MAX_PAGE: u64 = 200;
/// Lo que ocupa una respuesta como mucho; un solo subrayado cabe siempre.
const MAX_BYTES: usize = 40_000;

impl Session {
    pub(super) fn read_highlights(&self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let mut dirs = split(arg(args, "path")?)?;
        let Some(name) = dirs.pop() else {
            return fail("Falta la ruta del PDF.");
        };
        let path = directory(&vault.root, &dirs)?.join(name);
        let pdf = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
        if !pdf || !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return fail("Ahí no hay un PDF. Búscalo con list_attachments.");
        }
        let marks = highlights::read(&path)?;
        let number = |key: &str| {
            let value = &args[key];
            value
                .as_u64()
                .or_else(|| value.as_str()?.trim().parse().ok())
        };
        let from = number("cursor").unwrap_or(0) as usize;
        let limit = number("limit").map_or(PAGE, |n| n.clamp(1, MAX_PAGE) as usize);
        let (mut shown, mut bytes) = (Vec::new(), 0);
        for mark in marks.iter().skip(from).take(limit) {
            bytes += mark.text.len() + mark.comment.len() + 80;
            if bytes > MAX_BYTES && !shown.is_empty() {
                break;
            }
            let mut row = json!({
                "id": mark.id,
                "page": mark.page,
                "kind": mark.kind.label(),
            });
            for (key, text) in [("text", &mark.text), ("comment", &mark.comment)] {
                if !text.is_empty() {
                    row[key] = text.as_str().into();
                }
            }
            shown.push(row);
        }
        let next = from.saturating_add(shown.len());
        let mut reply = json!({
            "pdf": inside(&vault.root, &path),
            "total": marks.len(),
            "highlights": shown,
        });
        if next < marks.len() {
            reply["cursor"] = next.into();
        }
        Ok(reply.to_string())
    }
}

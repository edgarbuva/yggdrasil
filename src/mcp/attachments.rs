//! Los adjuntos de una rama: imágenes, audio, PDF… Solo sus nombres y tamaños; el contenido no
//! se lee.
use super::{Session, fail, inside, read_note};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use yggdrasil::storage;

const PAGE: usize = 50;
const MAX_PAGE: u64 = 200;
const MAX_FILES: usize = 100_000;
/// Lo que no es adjunto porque ya tiene su herramienta.
const OWN: &[&str] = &["md", "ycanvas", "canvas", "base", "sql", "ddl"];

const KINDS: [(&str, &[&str]); 4] = [
    (
        "imagen",
        &[
            "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "tif", "tiff", "heic",
        ],
    ),
    (
        "audio",
        &[
            "m4a", "mp3", "wav", "aac", "ogg", "opus", "flac", "aiff", "caf", "amr",
        ],
    ),
    ("video", &["mp4", "m4v", "mov", "mkv", "webm", "avi"]),
    ("pdf", &["pdf"]),
];

fn kind(path: &Path) -> &'static str {
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    let ext = ext.to_lowercase();
    KINDS
        .iter()
        .find(|(_, all)| all.contains(&ext.as_str()))
        .map_or("otro", |(kind, _)| kind)
}

/// Los archivos de la rama que no son hojas, sin seguir enlaces ni mirar lo oculto.
fn files(root: &Path) -> Vec<(u64, PathBuf, u64)> {
    let (mut out, mut pending) = (Vec::new(), vec![root.to_owned()]);
    while let Some(dir) = pending.pop() {
        for item in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = item.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(meta) = item.path().symlink_metadata() else {
                continue;
            };
            let path = item.path();
            let ext = path.extension().unwrap_or_default().to_string_lossy();
            if meta.is_dir() {
                pending.push(path);
            } else if meta.is_file() && !OWN.contains(&ext.to_lowercase().as_str()) {
                if out.len() == MAX_FILES {
                    return out;
                }
                out.push((millis(&meta), path, meta.len()));
            }
        }
    }
    out
}

fn millis(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|at: SystemTime| at.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

/// Los archivos que enlaza o enseña una hoja.
fn linked(note: &Path, text: &str) -> HashSet<PathBuf> {
    use pulldown_cmark::{Event, Parser, Tag};
    let dir = note.parent().unwrap_or(note);
    Parser::new(text)
        .filter_map(|event| match event {
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                let dest = dest_url.split('#').next()?;
                (!dest.is_empty())
                    .then(|| crate::input::local(dir, dest))??
                    .canonicalize()
                    .ok()
            }
            _ => None,
        })
        .collect()
}

impl Session {
    pub(super) fn list_attachments(&self, args: &Value) -> io::Result<String> {
        let vault = self.vault(args, false)?;
        let wanted = args["kind"]
            .as_str()
            .map(str::trim)
            .filter(|k| !k.is_empty());
        if let Some(wanted) = wanted
            && wanted != "otro"
            && !KINDS.iter().any(|(kind, _)| *kind == wanted)
        {
            return fail("kind es imagen, audio, video, pdf u otro.");
        }
        let root = vault.root.canonicalize()?;
        let used = match args["note"].as_str().filter(|n| !n.trim().is_empty()) {
            Some(_) => {
                let note = self.note(&vault, args, "note")?;
                Some(linked(&note, &read_note(&note)?))
            }
            None => None,
        };
        let mut all = files(&root);
        all.retain(|(_, path, _)| {
            wanted.is_none_or(|k| kind(path) == k)
                && used.as_ref().is_none_or(|used| used.contains(path))
        });
        // Los más nuevos primero; el cursor es el último que se vio.
        all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let total = all.len();
        let bytes: u64 = all.iter().map(|f| f.2).sum();
        let after = args["cursor"]
            .as_str()
            .and_then(|c| c.split_once('|'))
            .and_then(|(at, path)| Some((at.parse::<u64>().ok()?, path)));
        let rest = all.iter().filter(|(at, path, _)| {
            after.is_none_or(|(last, seen)| {
                *at < last || *at == last && inside(&root, path).as_str() > seen
            })
        });
        let number = &args["limit"];
        let limit = number
            .as_u64()
            .or_else(|| number.as_str()?.trim().parse().ok())
            .map_or(PAGE, |n| n.clamp(1, MAX_PAGE) as usize);
        let rows: Vec<_> = rest.take(limit + 1).collect();
        let page = &rows[..rows.len().min(limit)];
        let shown: Vec<_> = page
            .iter()
            .map(|(at, path, size)| {
                let day = jiff::Timestamp::from_millisecond(*at as i64)
                    .map(|at| at.to_zoned(jiff::tz::TimeZone::system()))
                    .map(|at| at.strftime("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_default();
                let meta = fs::symlink_metadata(path);
                let mut row = json!({
                    "path": inside(&root, path),
                    "kind": kind(path),
                    "bytes": size,
                    "modified": day,
                });
                if meta.is_ok_and(|m| storage::remote(&m)) {
                    row["only_in_cloud"] = true.into();
                }
                row
            })
            .collect();
        let mut reply = json!({ "total": total, "total_bytes": bytes, "attachments": shown });
        if rows.len() > limit
            && let Some((at, path, _)) = page.last()
        {
            reply["cursor"] = format!("{at}|{}", inside(&root, path)).into();
        }
        Ok(reply.to_string())
    }
}

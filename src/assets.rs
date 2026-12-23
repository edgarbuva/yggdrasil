//! Iconos propios incrustados en el ejecutable. Todos comparten una rejilla de 24 px.
//! El logo es la excepción: una imagen en color.
use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub struct Assets;

const ICONS: &[(&str, &[u8])] = &[
    ("alert", include_bytes!("../assets/icons/alert.svg")),
    ("back", include_bytes!("../assets/icons/back.svg")),
    ("chart", include_bytes!("../assets/icons/chart.svg")),
    ("check", include_bytes!("../assets/icons/check.svg")),
    ("mic", include_bytes!("../assets/icons/mic.svg")),
    ("ring", include_bytes!("../assets/icons/ring.svg")),
    ("ring-1", include_bytes!("../assets/icons/ring-1.svg")),
    ("ring-2", include_bytes!("../assets/icons/ring-2.svg")),
    ("ring-3", include_bytes!("../assets/icons/ring-3.svg")),
    ("ring-4", include_bytes!("../assets/icons/ring-4.svg")),
    ("ring-5", include_bytes!("../assets/icons/ring-5.svg")),
    ("ring-6", include_bytes!("../assets/icons/ring-6.svg")),
    ("ring-7", include_bytes!("../assets/icons/ring-7.svg")),
    (
        "status-active",
        include_bytes!("../assets/icons/status-active.svg"),
    ),
    (
        "status-waiting",
        include_bytes!("../assets/icons/status-waiting.svg"),
    ),
    (
        "status-done",
        include_bytes!("../assets/icons/status-done.svg"),
    ),
    (
        "status-dropped",
        include_bytes!("../assets/icons/status-dropped.svg"),
    ),
    (
        "chevron-down",
        include_bytes!("../assets/icons/chevron-down.svg"),
    ),
    (
        "chevron-right",
        include_bytes!("../assets/icons/chevron-right.svg"),
    ),
    ("chevrons", include_bytes!("../assets/icons/chevrons.svg")),
    ("close", include_bytes!("../assets/icons/close.svg")),
    ("collapse", include_bytes!("../assets/icons/collapse.svg")),
    ("copy", include_bytes!("../assets/icons/copy.svg")),
    ("enter", include_bytes!("../assets/icons/enter.svg")),
    ("export", include_bytes!("../assets/icons/export.svg")),
    ("folder", include_bytes!("../assets/icons/folder.svg")),
    (
        "folder-open",
        include_bytes!("../assets/icons/folder-open.svg"),
    ),
    (
        "folder-plus",
        include_bytes!("../assets/icons/folder-plus.svg"),
    ),
    ("graph", include_bytes!("../assets/icons/graph.svg")),
    ("shake", include_bytes!("../assets/icons/shake.svg")),
    ("nod", include_bytes!("../assets/icons/nod.svg")),
    ("jitter", include_bytes!("../assets/icons/jitter.svg")),
    ("key", include_bytes!("../assets/icons/key.svg")),
    ("ripple", include_bytes!("../assets/icons/ripple.svg")),
    ("bloom", include_bytes!("../assets/icons/bloom.svg")),
    ("maximize", include_bytes!("../assets/icons/maximize.svg")),
    ("minimize", include_bytes!("../assets/icons/minimize.svg")),
    ("minus", include_bytes!("../assets/icons/minus.svg")),
    ("monitor", include_bytes!("../assets/icons/monitor.svg")),
    ("moon", include_bytes!("../assets/icons/moon.svg")),
    ("more", include_bytes!("../assets/icons/more.svg")),
    ("note", include_bytes!("../assets/icons/note.svg")),
    ("note-plus", include_bytes!("../assets/icons/note-plus.svg")),
    ("pencil", include_bytes!("../assets/icons/pencil.svg")),
    ("plus", include_bytes!("../assets/icons/plus.svg")),
    ("restore", include_bytes!("../assets/icons/restore.svg")),
    ("restart", include_bytes!("../assets/icons/restart.svg")),
    ("reveal", include_bytes!("../assets/icons/reveal.svg")),
    ("search", include_bytes!("../assets/icons/search.svg")),
    ("sidebar", include_bytes!("../assets/icons/sidebar.svg")),
    (
        "split-down",
        include_bytes!("../assets/icons/split-down.svg"),
    ),
    (
        "split-right",
        include_bytes!("../assets/icons/split-right.svg"),
    ),
    ("settings", include_bytes!("../assets/icons/settings.svg")),
    ("spark", include_bytes!("../assets/icons/spark.svg")),
    ("clock", include_bytes!("../assets/icons/clock.svg")),
    ("sun", include_bytes!("../assets/icons/sun.svg")),
    ("trash", include_bytes!("../assets/icons/trash.svg")),
    ("canvas", include_bytes!("../assets/icons/canvas.svg")),
    ("book", include_bytes!("../assets/icons/book.svg")),
    ("undo-time", include_bytes!("../assets/icons/undo-time.svg")),
    ("leaf", include_bytes!("../assets/icons/leaf.svg")),
    ("tree", include_bytes!("../assets/icons/tree.svg")),
    ("vault", include_bytes!("../assets/icons/vault.svg")),
    ("calendar", include_bytes!("../assets/icons/calendar.svg")),
    ("shuffle", include_bytes!("../assets/icons/shuffle.svg")),
    ("bookmark", include_bytes!("../assets/icons/bookmark.svg")),
    ("focus", include_bytes!("../assets/icons/focus.svg")),
    ("outline", include_bytes!("../assets/icons/outline.svg")),
    ("footnote", include_bytes!("../assets/icons/footnote.svg")),
    ("sigma", include_bytes!("../assets/icons/sigma.svg")),
    ("hash", include_bytes!("../assets/icons/hash.svg")),
    ("eye", include_bytes!("../assets/icons/eye.svg")),
    ("stamp", include_bytes!("../assets/icons/stamp.svg")),
    ("grip", include_bytes!("../assets/icons/grip.svg")),
    ("text", include_bytes!("../assets/icons/text.svg")),
    ("heading", include_bytes!("../assets/icons/heading.svg")),
    ("list", include_bytes!("../assets/icons/list.svg")),
    (
        "list-number",
        include_bytes!("../assets/icons/list-number.svg"),
    ),
    ("task", include_bytes!("../assets/icons/task.svg")),
    ("quote", include_bytes!("../assets/icons/quote.svg")),
    ("code", include_bytes!("../assets/icons/code.svg")),
    ("lang-sql", include_bytes!("../assets/icons/lang-sql.svg")),
    (
        "lang-postgres",
        include_bytes!("../assets/icons/lang-postgres.svg"),
    ),
    (
        "lang-mysql",
        include_bytes!("../assets/icons/lang-mysql.svg"),
    ),
    ("comment", include_bytes!("../assets/icons/comment.svg")),
    ("eraser", include_bytes!("../assets/icons/eraser.svg")),
    ("divider", include_bytes!("../assets/icons/divider.svg")),
    ("image", include_bytes!("../assets/icons/image.svg")),
    ("bold", include_bytes!("../assets/icons/bold.svg")),
    ("italic", include_bytes!("../assets/icons/italic.svg")),
    ("strike", include_bytes!("../assets/icons/strike.svg")),
    ("link", include_bytes!("../assets/icons/link.svg")),
    ("smile", include_bytes!("../assets/icons/smile.svg")),
    ("cover", include_bytes!("../assets/icons/cover.svg")),
    ("up", include_bytes!("../assets/icons/up.svg")),
    ("down", include_bytes!("../assets/icons/down.svg")),
    ("left", include_bytes!("../assets/icons/left.svg")),
    ("right", include_bytes!("../assets/icons/right.svg")),
    ("kanban", include_bytes!("../assets/icons/kanban.svg")),
    ("play", include_bytes!("../assets/icons/play.svg")),
    ("pause", include_bytes!("../assets/icons/pause.svg")),
    ("table", include_bytes!("../assets/icons/table.svg")),
    (
        "align-left",
        include_bytes!("../assets/icons/align-left.svg"),
    ),
    (
        "align-center",
        include_bytes!("../assets/icons/align-center.svg"),
    ),
    (
        "align-right",
        include_bytes!("../assets/icons/align-right.svg"),
    ),
    ("logo", include_bytes!("../assets/brand/logo-home.png")),
];

/// La app tiene un icono con ese nombre.
pub fn exists(name: &str) -> bool {
    ICONS.iter().any(|(icon, _)| *icon == name)
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS.iter().map(|(name, _)| (*name).into()).collect())
    }
}

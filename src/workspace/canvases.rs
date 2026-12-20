//! La última pestaña de un canvas es dueña de la sesión local.
use super::*;
use crate::json_canvas;
use std::rc::Rc;
use yggdrasil::canvas_server::{CanvasServer, qr};

pub(super) struct Board {
    pub path: PathBuf,
    pub server: Rc<CanvasServer>,
}

/// Un tablero: `.ycanvas`, o `.canvas` de Obsidian, que al abrirlo se importa a uno.
/// Ninguno es una nota ni se lee como texto.
pub(super) fn is_canvas(path: &Path) -> bool {
    path.extension()
        .is_some_and(|x| x == "ycanvas" || x == "canvas")
}

/// El nombre de un tablero con su extensión (`ycanvas` o `canvas`), que se añade si falta.
pub(super) fn filename(name: &str, ext: &str) -> io::Result<String> {
    let stem = name.trim().trim_end_matches(&format!(".{ext}"));
    let file = format!("{stem}.{ext}");
    if stem.starts_with('.') || !storage::valid(stem) || !storage::valid(&file) {
        return Err(io::Error::other(
            "Escribe un nombre válido sin incluir una ruta.",
        ));
    }
    Ok(file)
}

pub(super) fn change(
    root: &Path,
    path: &Path,
    new: Option<&Path>,
) -> io::Result<Option<Vec<Entry>>> {
    explorer::check_directory(root, path.parent().unwrap_or(Path::new("")))?;
    explorer::regular(path)?;
    if let Some(dest) = new {
        let dir = dest
            .parent()
            .ok_or_else(|| io::Error::other("Destino inválido"))?;
        explorer::check_directory(root, dir)?;
        let listing = if path.parent() != Some(dir) {
            Some(browse(dir)?)
        } else {
            None
        };
        storage::move_exclusive(path, dest)?;
        Ok(listing)
    } else {
        storage::recycle(path)?;
        Ok(None)
    }
}

fn qr_image(url: &str) -> impl IntoElement + use<> {
    let rows = qr(url);
    let side = rows.len().max(1);
    let unit = px((212. / side as f32).floor().max(1.));
    canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            w.paint_quad(fill(bounds, rgb(0xffffff)));
            for (y, row) in rows.iter().enumerate() {
                for (x, black) in row.iter().enumerate() {
                    if *black {
                        let origin = bounds.origin + point(unit * x as f32, unit * y as f32);
                        w.paint_quad(fill(Bounds::new(origin, size(unit, unit)), rgb(0)));
                    }
                }
            }
        },
    )
    .size(unit * side as f32)
    .flex_none()
}

// Lo de la nota resumen lo pide el tablero web, que solo existe en Windows y macOS.

/// Tarjetas que entran como mucho en una nota resumen, y letras de cada texto.
#[cfg(any(windows, target_os = "macos", test))]
const MAX_PICKED: usize = 200;
#[cfg(any(windows, target_os = "macos", test))]
const MAX_PICKED_TEXT: usize = 2000;

/// Una tarjeta elegida en el tablero para la nota resumen.
#[cfg(any(windows, target_os = "macos", test))]
#[derive(Debug, Default, PartialEq)]
pub(super) struct Picked {
    pub file: Option<String>,
    pub url: Option<String>,
    pub text: String,
}

/// Las tarjetas que manda el tablero web (`{file, url, text}`), sin las vacías.
#[cfg(any(windows, target_os = "macos", test))]
pub(super) fn picked(items: &[serde_json::Value]) -> Vec<Picked> {
    items
        .iter()
        .take(MAX_PICKED)
        .map(|item| {
            let text: String = item["text"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .chars()
                .take(MAX_PICKED_TEXT)
                .collect();
            Picked {
                file: item["file"].as_str().map(str::to_owned),
                url: item["url"]
                    .as_str()
                    .filter(|u| json_canvas::is_web(u))
                    .map(str::to_owned),
                text,
            }
        })
        .filter(|p| p.file.is_some() || p.url.is_some() || !p.text.is_empty())
        .collect()
}

/// La ruta de `file` (desde la raíz) vista desde la carpeta `dir` (también desde la raíz).
#[cfg(any(windows, target_os = "macos", test))]
fn relative(dir: &str, file: &str) -> String {
    let from: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    let to: Vec<&str> = file.split('/').filter(|p| !p.is_empty()).collect();
    let same = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut parts = vec![".."; from.len() - same];
    parts.extend(&to[same..]);
    parts.join("/")
}

/// Una ruta en un enlace Markdown: entre `<>` si tiene espacios o paréntesis.
#[cfg(any(windows, target_os = "macos", test))]
fn target(path: &str) -> String {
    if path.contains([' ', '(', ')']) {
        format!("<{path}>")
    } else {
        path.to_owned()
    }
}

/// El texto de la nota resumen: un título y una viñeta por tarjeta, enlazada a lo que
/// lleva. `dir` es la carpeta de la nota desde la raíz y `link` da el texto de
/// `[[enlace]]` a una nota (su id, sin `.md`).
#[cfg(any(windows, target_os = "macos", test))]
pub(super) fn summary_text(
    title: &str,
    dir: &str,
    items: &[Picked],
    link: impl Fn(&str) -> String,
) -> String {
    let mut out = format!("# {title}\n\n");
    for item in items {
        let text = item.text.replace(['[', ']'], "");
        let first = text.lines().next().unwrap_or_default().trim();
        let line = match (&item.file, &item.url) {
            (Some(file), _) if file.ends_with(".md") => {
                let id = file.trim_end_matches(".md");
                let to = link(id);
                // Un texto que solo repite el nombre o la ruta no hace falta como alias.
                if first.is_empty() || [links::name(id), id, file.as_str()].contains(&first) {
                    format!("[[{to}]]")
                } else {
                    format!("[[{to}|{first}]]")
                }
            }
            (Some(file), _) => {
                let name = file.rsplit('/').next().unwrap_or(file);
                let shown = if first.is_empty() { name } else { first };
                let path = target(&relative(dir, file));
                if header::drawable(Path::new(file)) {
                    format!("![{shown}]({path})")
                } else {
                    format!("[{shown}]({path})")
                }
            }
            (None, Some(url)) => {
                let shown = if first.is_empty() {
                    url.as_str()
                } else {
                    first
                };
                format!("[{shown}]({})", target(url))
            }
            (None, None) => first.to_owned(),
        };
        out.push_str("- ");
        out.push_str(&line);
        out.push('\n');
        // El resto de un texto de varias líneas va dentro de su viñeta.
        for more in text
            .lines()
            .skip(1)
            .map(str::trim)
            .filter(|l| !l.is_empty())
        {
            out.push_str("  ");
            out.push_str(more);
            out.push('\n');
        }
    }
    out
}

/// El nombre de archivo de una ruta, para los avisos.
fn shown(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Lee un tablero sin pasar del tope ni seguir enlaces.
fn read_board(path: &Path) -> io::Result<String> {
    explorer::regular(path)?;
    if fs::metadata(path)?.len() > json_canvas::MAX_BYTES as u64 {
        return Err(io::Error::other("El tablero es demasiado grande."));
    }
    fs::read_to_string(path)
}

/// Lo que se avisa tras convertir: qué se escribió y qué no tenía equivalente.
fn converted(mut text: String, dropped: usize) -> String {
    if let Some(note) = json_canvas::dropped_note(dropped) {
        text.push(' ');
        text.push_str(&note);
    }
    text
}

impl Workspace {
    /// Abre un `.canvas` de Obsidian: lo importa a un `.ycanvas` al lado y abre ese. Si ya
    /// hay uno con su nombre, abre el que hay: nunca lo pisa ni hace copias.
    pub(super) fn import_canvas(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        let target = path.with_extension("ycanvas");
        let root = self.vault.path.clone();
        let dest = target.clone();
        let task = cx.background_executor().spawn(async move {
            explorer::check_directory(&root, path.parent().unwrap_or(Path::new("")))?;
            if fs::symlink_metadata(&dest).is_ok() {
                return Ok(None);
            }
            let board = json_canvas::to_ycanvas(&read_board(&path)?).map_err(io::Error::other)?;
            controls::write_new(&dest, &board.text)?;
            Ok::<_, io::Error>(Some(board.dropped))
        });
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |v, w, cx| match result {
                Ok(done) => {
                    let name = shown(&target);
                    let text = match done {
                        None => format!(
                            "Se abre «{name}», importado antes. Para importar de nuevo, bórralo o cámbiale el nombre."
                        ),
                        Some(dropped) => {
                            if let Some(entries) = v.visible_entries(target.parent()) {
                                explorer::insert_entry(entries, &target, false);
                            }
                            converted(format!("Importado a «{name}»."), dropped)
                        }
                    };
                    v.open_canvas(target, w, cx);
                    v.announce(text, cx);
                }
                Err(e) => {
                    v.explorer.error = Some(format!("No se pudo importar el tablero: {e}"));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Escribe el tablero abierto como JSON Canvas (`.canvas`) a su lado, para Obsidian.
    /// Si ya había uno, el anterior va a la papelera.
    pub(super) fn export_canvas(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.panes.current().board.as_ref().map(|b| b.path.clone()) else {
            return self.announce("Abre el tablero que quieras exportar.", cx);
        };
        let target = path.with_extension("canvas");
        let dest = target.clone();
        let task = cx.background_executor().spawn(async move {
            let out = json_canvas::from_ycanvas(&read_board(&path)?).map_err(io::Error::other)?;
            let replaced = fs::symlink_metadata(&dest).is_ok();
            if replaced {
                explorer::regular(&dest)?;
                storage::recycle(&dest)?;
            }
            controls::write_new(&dest, &out.text)?;
            Ok::<_, io::Error>((out.dropped, replaced))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |v, cx| match result {
                Ok((dropped, replaced)) => {
                    let mut text = format!("Exportado a «{}».", shown(&target));
                    if replaced {
                        text.push_str(" El anterior está en la papelera.");
                    } else if let Some(entries) = v.visible_entries(target.parent()) {
                        explorer::insert_entry(entries, &target, false);
                    }
                    v.announce(converted(text, dropped), cx);
                }
                Err(e) => {
                    v.explorer.error = Some(format!("No se pudo exportar el tablero: {e}"));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Abre la nota o el archivo de una tarjeta del tablero: lo que Yggdrasil sabe abrir, en
    /// una pestaña nueva junto al tablero; lo demás (un PDF), con la app del sistema.
    #[cfg(any(windows, target_os = "macos"))]
    pub(super) fn open_card(&mut self, file: &str, w: &mut Window, cx: &mut Context<Self>) {
        let path = match json_canvas::vault_file(&self.vault.path, file) {
            Ok(path) => path,
            Err(why) => return self.announce(why, cx),
        };
        let in_app = path.extension().is_some_and(|x| x == "md")
            || is_canvas(&path)
            || crate::bases::is_base(&path)
            || crate::sql::is_sql(&path)
            || crate::plugins::registry::claimed(&path);
        if !in_app {
            return cx.open_with_system(&path);
        }
        let pane = self.panes.active;
        if !self.panes.current().blank() {
            self.panes.add(pane);
        }
        self.navigate(Navigation::Open(path), w, cx);
    }

    /// El tablero de la pestaña de ahora, o un aviso si no hay ninguno.
    fn current_board(&mut self, cx: &mut Context<Self>) -> Option<Rc<CanvasServer>> {
        let server = self
            .panes
            .current()
            .board
            .as_ref()
            .map(|b| b.server.clone());
        if server.is_none() {
            self.announce("Abre antes el tablero al que quieras añadirla.", cx);
        }
        server
    }

    /// Pone una tarjeta en el tablero abierto, a la derecha de lo que ya tiene.
    pub(super) fn add_card(&mut self, card: serde_json::Value, cx: &mut Context<Self>) {
        let Some(server) = self.current_board(cx) else {
            return;
        };
        match server.add(card) {
            Ok(_) => self.announce("Tarjeta añadida a la derecha del tablero.", cx),
            Err(why) => {
                self.explorer.error = Some(why);
                cx.notify();
            }
        }
    }

    /// «Añadir nota al tablero»: elegirla en la paleta.
    pub(super) fn start_note_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(board) = self.panes.current().board.as_ref().map(|b| b.path.clone()) {
            self.open_pick(super::reshaping::Pick::Card(board), window, cx);
        } else {
            self.current_board(cx);
        }
    }

    /// La nota elegida en la paleta, como tarjeta.
    pub(super) fn add_note_card(&mut self, note: &Path, cx: &mut Context<Self>) {
        let file = crate::mcp::inside(&self.vault.path, note);
        self.add_card(json_canvas::file_card(&file), cx);
    }

    /// «Añadir PDF o imagen al tablero»: se elige en el sistema; si está fuera de la bóveda,
    /// se copia a «adjuntos».
    pub(super) fn start_file_card(&mut self, cx: &mut Context<Self>) {
        if self.current_board(cx).is_none() {
            return;
        }
        let root = self.vault.path.clone();
        let chosen = crate::picker::file(cx, "Añadir al tablero");
        cx.spawn(async move |this, cx| {
            let Ok(Some(source)) = chosen.await else {
                return;
            };
            let copied = cx
                .background_executor()
                .spawn(async move { header::copy_in(&root, &source) })
                .await;
            this.update(cx, |v, cx| match copied {
                Ok(file) => v.add_card(json_canvas::file_card(&file), cx),
                Err(e) => {
                    v.explorer.error = Some(format!("No se pudo añadir el archivo: {e}"));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// De tablero a nota: escribe «Resumen de <tablero>.md» junto al tablero con las
    /// tarjetas elegidas, la pone como tarjeta al lado de ellas y la abre. Nunca pisa una
    /// nota: si el nombre está cogido, prueba con «2», «3»…
    #[cfg(any(windows, target_os = "macos"))]
    pub(super) fn board_note(
        &mut self,
        request: &serde_json::Value,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(board) = self.panes.current().board.as_ref() else {
            return;
        };
        let (board_path, server) = (board.path.clone(), board.server.clone());
        let items = picked(
            request["summary"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default(),
        );
        if items.is_empty() {
            return self.announce("La selección no tiene tarjetas ni textos.", cx);
        }
        let root = self.vault.path.clone();
        let Some(dir) = board_path.parent().map(Path::to_owned) else {
            return;
        };
        let stem = board_path.file_stem().unwrap_or_default().to_string_lossy();
        let folder = crate::mcp::inside(&root, &dir);
        let names = self.links.graph().map(|g| g.names.clone());
        let mut created = None;
        for n in 1..100 {
            let title = match n {
                1 => format!("Resumen de {stem}"),
                n => format!("Resumen de {stem} {n}"),
            };
            let path = dir.join(format!("{title}.md"));
            let from = links::id(&root, &path).unwrap_or_default();
            let text = summary_text(&title, &folder, &items, |id| {
                names
                    .as_ref()
                    .and_then(|names| names.shortest(id, &from))
                    .unwrap_or_else(|| format!("/{id}"))
            });
            match controls::write_new(&path, &text) {
                Ok(()) => {
                    created = Some((path, text));
                    break;
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    self.explorer.error = Some(format!("No se pudo crear la nota: {e}"));
                    return cx.notify();
                }
            }
        }
        let Some((path, text)) = created else {
            return self.announce("Ya hay demasiados resúmenes de este tablero.", cx);
        };
        if let Some(entries) = self.visible_entries(Some(&dir)) {
            explorer::insert_entry(entries, &path, false);
        }
        self.learn(&path, &text, cx);
        // La nota, como tarjeta junto a lo elegido, para ver de dónde salió.
        let mut card = json_canvas::file_card(&crate::mcp::inside(&root, &path));
        for key in ["x", "y"] {
            if let Some(at) = request["at"][key].as_f64().filter(|v| v.is_finite()) {
                card[key] = at.into();
            }
        }
        if let Err(why) = server.add(card) {
            self.explorer.error = Some(why);
        }
        let pane = self.panes.active;
        self.panes.add(pane);
        self.announce(format!("Creada «{}».", shown(&path)), cx);
        self.navigate(Navigation::Open(path), w, cx);
    }

    pub(super) fn pending_canvases(&self, action: &Navigation) -> Option<String> {
        let mut names = std::collections::BTreeSet::new();
        for tab in self.panes.tabs() {
            let Some(board) = &tab.board else { continue };
            let closing = match action {
                Navigation::Exit | Navigation::Switch(..) | Navigation::Space(_) => true,
                Navigation::Fragment(reference) => reference.vault != self.vault.id,
                Navigation::Change(path, ..) => path == &board.path,
                Navigation::Close(id, index) => {
                    self.panes.items[id].tabs[*index].id == tab.id
                        && Rc::strong_count(&board.server) == 1
                }
                Navigation::CloseMany(id, keep) => {
                    *keep != Some(tab.id)
                        && self.panes.items[id].tabs.iter().any(|t| t.id == tab.id)
                        && Rc::strong_count(&board.server) == 1
                }
                Navigation::Open(path) => {
                    self.panes.items[&self.panes.active].tab().id == tab.id
                        && path != &board.path
                        && Rc::strong_count(&board.server) == 1
                }
                _ => false,
            };
            if closing && board.server.has_pending() {
                names.insert(
                    board
                        .path
                        .strip_prefix(&self.vault.path)
                        .unwrap_or(&board.path)
                        .display()
                        .to_string(),
                );
            }
        }
        (!names.is_empty()).then(|| names.into_iter().collect::<Vec<_>>().join(", "))
    }

    pub(super) fn canvas_warning(&self, names: &str, cx: &Context<Self>) -> Div {
        let t = theme::of(cx);
        let title = "Hay cambios de canvas sin guardar";
        let message = concat!(
            "Si continúas, la sesión terminará. Antes de cerrar, guarda una copia ",
            "en cada navegador con cambios pendientes desde Menú → Archivo editable."
        );
        let card = div()
            .child(ui::heading(title))
            .child(div().text_color(t.muted).child(names.to_owned()))
            .child(message)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        ui::button(
                            "discard-canvas",
                            "Continuar y cerrar",
                            ui::Kind::Danger,
                            true,
                            t,
                        )
                        .on_click(cx.listener(|v, _, w, cx| {
                            if let Some((_, action)) = v.editing.canvas_warning.take() {
                                v.finish_navigation(action, w, cx);
                            }
                        })),
                    )
                    .child(div().flex_1())
                    .child(
                        ui::button("cancel-canvas", "Cancelar", ui::Kind::Primary, true, t)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.editing.canvas_warning = None;
                                cx.notify();
                            })),
                    ),
            );
        ui::modal("pending-canvas", title, card, t)
    }

    pub(super) fn open_canvas(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        let opened = self
            .panes
            .tabs()
            .filter_map(|t| t.board.as_ref())
            .find(|b| b.path == path)
            .map(|b| b.server.clone());
        let server = opened.map(Ok).unwrap_or_else(|| {
            explorer::check_directory(&self.vault.path, path.parent().unwrap_or(Path::new("")))
                .and_then(|_| explorer::regular(&path))
                .map_err(|e| e.to_string())?;
            CanvasServer::open(&path).map(Rc::new)
        });
        let tab = self.panes.current();
        match server {
            Ok(server) => {
                *tab = panes::Tab {
                    id: tab.id,
                    read_id: tab.read_id + 1,
                    board: Some(Board { path, server }),
                    ..Default::default()
                };
                w.focus(&self.focus, cx);
            }
            Err(e) => tab.error = Some(e),
        }
        cx.notify();
    }

    pub(super) fn canvas_panel(
        &self,
        board: &Board,
        external: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = theme::of(cx);
        let server = Rc::downgrade(&board.server);
        let local = board.server.local_url();
        let mut body =
            div()
                .id("canvas-panel")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .p_6()
                .text_color(t.text)
                .child(div().text_xl().child(note_drag::name(&board.path)))
                .when(external, |d| {
                    d.child(
                        ui::button(
                            "edit-canvas",
                            "Abrir editor en el navegador",
                            ui::Kind::Primary,
                            true,
                            t,
                        )
                        .on_click(move |_, _, cx| cx.open_url(&local)),
                    )
                })
                .child(div().text_sm().text_color(t.muted).child(
                    "Cerrar la última pestaña de este canvas termina la sesión compartida.",
                ));
        if let Some(url) = board.server.shared_url() {
            body =
                body.child(qr_image(&url))
                    .child(div().text_sm().child(url.clone()))
                    .child(
                        ui::button("copy-canvas", "Copiar enlace", ui::Kind::Plain, true, t)
                            .on_click(cx.listener(move |v, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
                                v.announce("Enlace copiado", cx);
                            })),
                    )
                    .child(
                        ui::button(
                            "stop-canvas",
                            "Dejar de compartir",
                            ui::Kind::Danger,
                            true,
                            t,
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            if let Some(s) = server.upgrade() {
                                s.revoke();
                            }
                            cx.notify();
                        })),
                    );
        } else {
            let warning = "Comparte solo en redes de confianza. La conexión no está cifrada y cualquiera con el enlace puede editar.";
            body = body
                .child(div().text_sm().text_color(t.muted).child(warning))
                .child(
                    ui::button(
                        "share-canvas",
                        "Compartir en la red local",
                        ui::Kind::Plain,
                        true,
                        t,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(s) = server.upgrade()
                            && let Err(e) = s.share()
                        {
                            v.explorer.error = Some(e);
                        }
                        cx.notify();
                    })),
                );
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::{picked, relative, summary_text};
    use serde_json::json;

    #[test]
    fn a_summary_links_each_card_in_reading_order() {
        let items = picked(&[
            json!({ "file": "Ñu/Año.md", "text": "Año" }),
            json!({ "file": "Ñu/Año.md", "text": "Ñu/Año.md" }),
            json!({ "file": "Ñu/Plan.md", "text": "El plan\nde todo" }),
            json!({ "file": "adjuntos/foto 1.png", "text": "foto 1.png" }),
            json!({ "file": "Ñu/guía.pdf", "text": "" }),
            json!({ "url": "https://jsoncanvas.org", "text": "jsoncanvas.org" }),
            json!({ "url": "javascript:alert(1)", "text": "" }),
            json!({ "text": "Idea [suelta]\n  y otra línea  \n" }),
            json!({ "text": "   " }),
        ]);
        // La web que no es http(s) y el texto en blanco no entran.
        assert_eq!(items.len(), 7);
        assert_eq!(items[5].url.as_deref(), Some("https://jsoncanvas.org"));
        let text = summary_text("Resumen de Mapa", "Ñu", &items, |id| {
            id.rsplit('/').next().unwrap().to_owned()
        });
        assert_eq!(
            text,
            "# Resumen de Mapa\n\n\
             - [[Año]]\n\
             - [[Año]]\n\
             - [[Plan|El plan]]\n  de todo\n\
             - ![foto 1.png](<../adjuntos/foto 1.png>)\n\
             - [guía.pdf](guía.pdf)\n\
             - [jsoncanvas.org](https://jsoncanvas.org)\n\
             - Idea suelta\n  y otra línea\n"
        );
        assert_eq!(relative("", "a/b.pdf"), "a/b.pdf");
        assert_eq!(relative("a/b", "a/c/d.pdf"), "../c/d.pdf");
    }

    use super::{Board, CanvasServer, Rc, browse, change, children, filename, fs, io, panes};

    #[test]
    fn canvas_name_stays_in_folder() {
        for name in [
            "", " ", ".ycanvas", ".oculto", "../otro", "/ruta", "a/b", "a\\b",
        ] {
            assert!(filename(name, "ycanvas").is_err(), "{name}");
        }
        assert_eq!(
            filename(" Mapa.ycanvas ", "ycanvas").unwrap(),
            "Mapa.ycanvas"
        );
        assert_eq!(filename("Mapa", "canvas").unwrap(), "Mapa.canvas");
        assert!(super::is_canvas(std::path::Path::new("a.canvas")));
        assert!(!super::is_canvas(std::path::Path::new("a.canvas.md")));
        assert_eq!(filename("Mapa.v2", "ycanvas").unwrap(), "Mapa.v2.ycanvas");
    }

    #[test]
    fn canvas_is_visible_but_excluded_from_note_traversal() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path();
        let path = dir.join("Mapa.ycanvas");
        let folder = dir.join("Carpeta.ycanvas");
        let note = dir.join("Nota.md");
        fs::create_dir(&folder)?;
        fs::write(&path, b"{}")?;
        fs::write(&note, b"texto")?;
        let files = browse(dir)?;
        assert!(
            files
                .iter()
                .any(|e| !e.folder && e.path == path && e.icon.is_none())
        );
        assert_eq!(children(dir)?, vec![(folder, true), (note, false)]);
        Ok(())
    }

    #[test]
    fn canvas_creation_move_and_read_transition() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path();
        let path = dir.join(filename("Mapa", "ycanvas")?);
        yggdrasil::canvas_server::create(&path).map_err(io::Error::other)?;
        let bytes = fs::read(&path)?;
        assert!(yggdrasil::canvas_server::create(&path).is_err());
        let folder = dir.join("Diagramas");
        fs::create_dir(&folder)?;
        let dest = folder.join("Mapa.ycanvas");
        fs::write(&dest, "otro")?;
        assert!(change(dir, &path, Some(&dest)).is_err());
        assert_eq!(fs::read(&path)?, bytes);
        assert_eq!(fs::read(&dest)?, b"otro");
        fs::remove_file(&dest)?;
        assert!(change(dir, &path, Some(&dest))?.is_some());
        assert!(!path.exists());
        assert_eq!(fs::read(&dest)?, bytes);
        let server = Rc::new(CanvasServer::open(&dest).map_err(io::Error::other)?);
        let weak = Rc::downgrade(&server);
        let mut tab = panes::Tab {
            board: Some(Board {
                path: dest.clone(),
                server,
            }),
            read_id: 2,
            ..Default::default()
        };
        let note = dir.join("Otra.md");
        tab.finish_read(1, note.clone(), Ok("antigua".into()));
        assert_eq!(tab.shown(), Some(dest.as_path()));
        tab.finish_read(2, note.clone(), Ok("nueva".into()));
        assert_eq!(tab.shown(), Some(note.as_path()));
        assert!(weak.upgrade().is_none());
        Ok(())
    }

    #[test]
    fn changing_a_canvas_closes_only_its_own_tabs() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("Trabajo.ycanvas");
        yggdrasil::canvas_server::create(&file).map_err(io::Error::other)?;
        let server = Rc::new(CanvasServer::open(&file).map_err(io::Error::other)?);
        let mut views = panes::Panes::default();
        let note = dir.path().join("Trabajo.md");
        views
            .current()
            .finish_read(0, note.clone(), Ok("Nota".to_string()));
        for _ in 0..2 {
            views.add(views.active);
            views.current().board = Some(Board {
                path: file.clone(),
                server: server.clone(),
            });
        }
        assert_eq!(Rc::strong_count(&server), 3);
        views.close_path(&file);
        assert_eq!(Rc::strong_count(&server), 1);
        assert_eq!(views.current().path(), Some(note.as_path()));
        Ok(())
    }
}

//! Exportar una nota: se elige dónde guardarla y se escribe en segundo plano.
use super::*;
use crate::export::{self, Format, Place};

/// Una nota más grande no es una nota: no se exporta.
const MAX_NOTE: u64 = 64 * 1024 * 1024;

impl Workspace {
    /// La nota de la pestaña activa.
    pub(super) fn export_current(&mut self, format: Format, cx: &mut Context<Self>) {
        let pane = &self.panes.items[&self.panes.active];
        match pane.tab().path() {
            Some(path) => self.export(path.to_owned(), format, cx),
            None => {
                self.explorer.error = Some("Abre una nota para exportarla.".into());
                cx.notify();
            }
        }
    }

    pub(super) fn export(&mut self, path: PathBuf, format: Format, cx: &mut Context<Self>) {
        // Lo que se ve, aunque aún no se haya guardado.
        let open = self
            .panes
            .items
            .values()
            .flat_map(|pane| &pane.tabs)
            .find_map(|tab| {
                let editor = tab.editor.as_ref().filter(|_| tab.path() == Some(&path))?;
                Some(editor.read(cx).content.to_string())
            });
        let title = note_drag::name(&path);
        let place = Place {
            base: path.parent().map(Path::to_path_buf).unwrap_or_default(),
            root: self.vault.path.clone(),
        };
        let folder = dirs::document_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| place.base.clone());
        let name = format!("{title}.{}", format.extension());
        let dialog = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn(async move |this, cx| {
            let dest = match dialog.await {
                Ok(Ok(Some(dest))) => export::with_extension(dest, format),
                Ok(Ok(None)) => return,
                Ok(Err(e)) => {
                    let error = format!("No se pudo abrir el diálogo para guardar. {e}");
                    this.update(cx, |v, cx| v.export_failed(error, cx)).ok();
                    return;
                }
                Err(_) => return,
            };
            let job = cx.background_executor().spawn(async move {
                let text = match open {
                    Some(text) => text,
                    None => read(&path)?,
                };
                export::write(format, &title, &text, &place, &dest)?;
                Ok::<_, String>(dest)
            });
            let result = job.await;
            this.update(cx, |v, cx| match result {
                Ok(dest) => {
                    let name = dest.file_name().unwrap_or_default().to_string_lossy();
                    v.announce(format!("Exportada a {}: {name}", format.name()), cx);
                    cx.notify();
                }
                Err(e) => {
                    v.export_failed(format!("No se pudo exportar a {}. {e}", format.name()), cx)
                }
            })
            .ok();
        })
        .detach();
    }

    /// Varias notas, cada una en su archivo, en una carpeta que se elige.
    pub(super) fn export_many(
        &mut self,
        paths: Vec<PathBuf>,
        format: Format,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let jobs: Vec<_> = paths
            .into_iter()
            .map(|path| {
                let open = self.shown_text(&path, cx);
                let place = Place {
                    base: path.parent().map(Path::to_path_buf).unwrap_or_default(),
                    root: self.vault.path.clone(),
                };
                (note_drag::name(&path), path, open, place)
            })
            .collect();
        let dialog = crate::picker::choose(cx);
        cx.spawn_in(w, async move |this, cx| {
            let folder = match dialog.await {
                Ok(Some(folder)) => folder,
                Ok(None) => return,
                Err(e) => {
                    let error = format!("No se pudo abrir el selector de carpetas. {e}");
                    this.update(cx, |v, cx| v.export_failed(error, cx)).ok();
                    return;
                }
            };
            let job = cx.background_executor().spawn(async move {
                let (mut done, mut failed) = (0, Vec::new());
                for (title, path, open, place) in jobs {
                    let dest = selection::free_name(&folder, &title, format.extension());
                    let text = match open {
                        Some(text) => Ok(text),
                        None => read(&path),
                    };
                    match text.and_then(|text| export::write(format, &title, &text, &place, &dest))
                    {
                        Ok(()) => done += 1,
                        Err(e) => failed.push(format!("«{title}»: {e}")),
                    }
                }
                (folder, done, failed)
            });
            let (folder, done, failed) = job.await;
            this.update(cx, |v, cx| {
                if !failed.is_empty() {
                    let error = format!(
                        "No se pudo exportar a {} {}. {}",
                        format.name(),
                        selection::count(failed.len()),
                        failed.join(" · ")
                    );
                    v.export_failed(error, cx);
                } else if done > 0 {
                    v.announce(
                        format!(
                            "{} exportadas a {} en «{}»",
                            selection::count(done),
                            format.name(),
                            label(&folder)
                        ),
                        cx,
                    );
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Lo que se ve de una nota abierta, aunque aún no se haya guardado.
    fn shown_text(&self, path: &Path, cx: &App) -> Option<String> {
        self.panes
            .items
            .values()
            .flat_map(|pane| &pane.tabs)
            .find_map(|tab| {
                let editor = tab.editor.as_ref().filter(|_| tab.path() == Some(path))?;
                Some(editor.read(cx).content.to_string())
            })
    }

    fn export_failed(&mut self, error: String, cx: &mut Context<Self>) {
        self.explorer.error = Some(error);
        cx.notify();
    }
}

fn read(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_NOTE + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_NOTE {
        return Err("La nota es demasiado grande.".into());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

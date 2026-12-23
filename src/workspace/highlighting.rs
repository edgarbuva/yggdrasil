//! Pasar los subrayados de un PDF a una hoja: elegirlo, traerlo a la rama y abrir la hoja.
use super::*;
use crate::highlights;

impl Workspace {
    pub(super) fn gather_highlights(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.vault.path.clone();
        let chosen = crate::picker::file(cx, "Leer subrayados");
        cx.spawn_in(window, async move |this, cx| {
            let source = match chosen.await {
                Ok(Some(source)) => source,
                Ok(None) => return,
                Err(e) => {
                    this.update(cx, |v, cx| {
                        v.explorer.error = Some(format!("No se pudo abrir el selector. {e}"));
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };
            let job = cx.background_executor().spawn({
                let root = root.clone();
                async move {
                    // Antes de copiarlo a la rama se mira que tenga algo que contar.
                    if highlights::read(&source)?.is_empty() {
                        return Err(io::Error::other("Ese PDF no tiene nada subrayado."));
                    }
                    let inner = header::copy_in(&root, &source)?;
                    let root = root.canonicalize()?;
                    highlights::note(&root, &root.join(inner))
                }
            });
            let done = job.await;
            this.update_in(cx, |v, window, cx| match done {
                Ok(done) => {
                    let text = match done.added {
                        0 => "La hoja ya tenía todos los subrayados.".to_owned(),
                        1 => "1 subrayado nuevo en la hoja.".to_owned(),
                        n => format!("{n} subrayados nuevos en la hoja."),
                    };
                    if v.vault.path == root {
                        let inner = done
                            .note
                            .strip_prefix(root.canonicalize().unwrap_or_default());
                        let note = inner.map_or(done.note.clone(), |inner| root.join(inner));
                        v.survey_links(cx);
                        v.navigate(Navigation::Open(note), window, cx);
                    }
                    v.announce(text, cx);
                }
                Err(e) => {
                    v.explorer.error = Some(format!("No se pudo leer el PDF. {e}"));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}

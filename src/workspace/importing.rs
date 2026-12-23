//! Importar de otra aplicación: elegir qué, contar por dónde va y abrir el informe.
use super::*;
use crate::import::{self, Progress};
use std::sync::{Arc, atomic::Ordering};

impl Workspace {
    /// Pide la carpeta o el archivo y lo trae a una carpeta nueva de la rama. Si ya hay una
    /// importación en marcha, la para: lo que entró se queda, con su informe.
    pub(super) fn import(&mut self, folder: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(progress) = &self.explorer.importing {
            progress.stop.store(true, Ordering::Relaxed);
            return self.announce("Parando la importación…", cx);
        }
        let root = self.vault.path.clone();
        let chosen = if folder {
            crate::picker::choose(cx)
        } else {
            crate::picker::file(cx, "Importar")
        };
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
            let progress = Arc::new(Progress::default());
            let started = this.update(cx, |v, cx| {
                // Otra pudo empezar con el selector abierto.
                if v.explorer.importing.is_some() {
                    return false;
                }
                v.explorer.importing = Some(progress.clone());
                v.announce("Importando…", cx);
                true
            });
            if !started.unwrap_or(false) {
                return;
            }
            let job = cx.background_executor().spawn({
                let (progress, root) = (progress.clone(), root.clone());
                async move { import::run(&root, &source, &progress) }
            });
            let ticks = this.update(cx, |_, cx| Self::follow_import(progress.clone(), cx));
            let done = job.await;
            drop(ticks);
            this.update_in(cx, |v, window, cx| {
                // Al cambiar de rama se olvida: la de ahora puede ser otra.
                if (v.explorer.importing.as_ref()).is_some_and(|p| Arc::ptr_eq(p, &progress)) {
                    v.explorer.importing = None;
                }
                match done {
                    Ok(out) => {
                        // Si entre tanto se cambió de rama, solo se avisa.
                        if v.vault.path == root {
                            if let Some(entries) = v.visible_entries(Some(&root)) {
                                explorer::insert_entry(entries, &out.folder, true);
                            }
                            v.survey_links(cx);
                            v.navigate(Navigation::Open(out.report.clone()), window, cx);
                        }
                        v.announce(out.summary(), cx);
                    }
                    Err(e) => {
                        v.explorer.error = Some(format!("No se pudo importar. {e}"));
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// Cuenta por dónde va hasta que se suelta la tarea.
    fn follow_import(progress: Arc<Progress>, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let (done, total) = (
                    progress.done.load(Ordering::Relaxed),
                    progress.total.load(Ordering::Relaxed),
                );
                let text = match total {
                    0 => "Importando: mirando qué hay…".to_owned(),
                    _ => format!("Importando: {done} de {total}"),
                };
                if this.update(cx, |v, cx| v.announce(text, cx)).is_err() {
                    return;
                }
            }
        })
    }
}

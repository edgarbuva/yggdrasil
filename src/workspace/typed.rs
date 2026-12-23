//! Tipos («supertags») en la app: se leen de `.yggdrasil/types` al abrir la bóveda y al
//! guardar uno, y sus campos se ven bajo el título de las notas que llevan su etiqueta.
//! *Memoria:* solo los campos y la plantilla de cada tipo, que son pocos y pequeños.
use super::*;
use crate::types::{self, Field};

impl Workspace {
    /// Vuelve a leer los tipos de la bóveda, en segundo plano.
    pub(super) fn survey_types(&mut self, cx: &mut Context<Self>) {
        let root = self.vault.path.clone();
        let job = cx.background_executor().spawn({
            let root = root.clone();
            async move { types::list(&root) }
        });
        cx.spawn(async move |this, cx| {
            let found = job.await;
            this.update(cx, |view, cx| {
                if view.vault.path == root && *view.types != found {
                    view.types = found.into();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// «Nuevo tipo»: lo crea con unos campos de ejemplo y lo abre para cambiarlos.
    pub(super) fn new_type(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.vault.path.clone();
        let job = cx
            .background_executor()
            .spawn(async move { types::create(&root, &name) });
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            this.update_in(cx, |view, window, cx| match result {
                Ok(path) => {
                    view.survey_types(cx);
                    view.open_in_tab(path, window, cx);
                }
                Err(error) => view.announce(error.to_string(), cx),
            })
            .ok();
        })
        .detach();
    }

    /// Cambia el nombre de un tipo y su etiqueta en todas las hojas que la llevan.
    pub(super) fn rename_type(
        &mut self,
        from: String,
        to: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ty) = self.types.iter().find(|t| t.name == from).cloned() else {
            return;
        };
        let base = types::base_path(&ty);
        let open = self
            .panes
            .tabs()
            .any(|t| t.path().is_some_and(|p| p == ty.path || p == base));
        if open {
            return self.announce(
                format!("Cierra antes la pestaña del tipo «{from}» y la de su Base."),
                cx,
            );
        }
        let Some(graph) = self.links.graph().cloned() else {
            return self.announce("Aún se está leyendo la rama: prueba en un momento.", cx);
        };
        let root = self.vault.path.clone();
        let to = match types::rename(&root, &ty, &to) {
            Ok(to) => to,
            Err(e) => return self.announce(format!("No se pudo renombrar «{from}». {e}"), cx),
        };
        self.survey_types(cx);
        let (mut done, mut failed) = (0, 0);
        for id in graph.tagged(&from) {
            let path = crate::links::path(&root, &id);
            let Ok(text) = self.note_text(&path, cx) else {
                failed += 1;
                continue;
            };
            let Some(new) = crate::tags::rename(&text, &from, &to) else {
                continue;
            };
            match self.put_text(&path, &text, new, window, cx) {
                Ok(()) => done += 1,
                Err(_) => failed += 1,
            }
        }
        let mut message = format!(
            "El tipo «{from}» se llama ahora «{to}», y su etiqueta, en {}.",
            super::selection::count(done)
        );
        if failed > 0 {
            message.push_str(&format!(" {failed} no se pudieron cambiar."));
        }
        self.announce(message, cx);
    }

    /// La Base de un tipo: se crea junto a él la primera vez y se abre.
    pub(super) fn open_type_base(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ty) = self.types.iter().find(|t| t.path == path).cloned() else {
            return;
        };
        let job = cx
            .background_executor()
            .spawn(async move { types::ensure_base(&ty) });
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            this.update_in(cx, |view, window, cx| match result {
                Ok(path) => view.open_in_tab(path, window, cx),
                Err(error) => {
                    view.announce(format!("No se pudo crear la Base del tipo. {error}"), cx)
                }
            })
            .ok();
        })
        .detach();
    }

    /// Los campos de los tipos de una nota que aún no tiene.
    pub(super) fn missing_fields(&self, text: &str) -> Vec<Field> {
        if self.types.is_empty() {
            return Vec::new();
        }
        let have = crate::properties::parse(text);
        types::fields_for(&self.types, &crate::tags::all(text))
            .into_iter()
            .filter(|f| !have.iter().any(|p| p.key.eq_ignore_ascii_case(&f.key)))
            .cloned()
            .collect()
    }
}

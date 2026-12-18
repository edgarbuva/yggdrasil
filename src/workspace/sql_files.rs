//! Archivos SQL de la bóveda: saber si hay alguno sin leer su contenido.

use super::*;

/// Si hay algún archivo SQL bajo `dir`. Se detiene en el primero que encuentra.
pub(crate) fn any_sql(dir: &Path) -> bool {
    let mut pending = vec![dir.to_owned()];
    while let Some(dir) = pending.pop() {
        // Una carpeta ilegible no impide mirar las demás.
        for item in fs::read_dir(&dir).into_iter().flatten().flatten() {
            if item.file_name().as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let Ok(kind) = item.file_type() else { continue };
            let path = item.path();
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() && crate::sql::is_sql(&path) {
                return true;
            }
        }
    }
    false
}

/// Lo que se sabe de si la bóveda tiene SQL. Una búsqueda de una generación
/// anterior (antes de un cambio hecho por fuera) se descarta.
#[derive(Default)]
pub(super) struct SqlScan {
    known: Option<bool>,
    looking: bool,
    generation: u64,
}

impl Workspace {
    /// Si la bóveda tiene algún SQL. La primera vez lo busca en segundo plano y
    /// responde `false` hasta saberlo; después responde lo guardado.
    pub(super) fn vault_has_sql(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(known) = self.sql.known {
            return known;
        }
        if !self.sql.looking {
            self.sql.looking = true;
            let generation = self.sql.generation;
            let root = self.vault.path.clone();
            let job = cx
                .background_executor()
                .spawn(async move { any_sql(&root) });
            cx.spawn(async move |this, cx| {
                let found = job.await;
                this.update(cx, |view, cx| {
                    if view.sql.generation == generation {
                        view.sql.known = Some(found);
                        view.sql.looking = false;
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        false
    }

    /// Algo cambió por fuera: se volverá a buscar cuando haga falta.
    pub(super) fn forget_sql(&mut self) {
        self.sql = SqlScan {
            generation: self.sql.generation + 1,
            ..Default::default()
        };
    }
}

/// Un cambio hecho desde el diagrama de la bóveda: archivo, antes y después.
struct FileChange {
    path: PathBuf,
    before: String,
    after: String,
}

/// El diagrama de la bóveda de una pestaña, con su propio deshacer.
pub(super) struct VaultTables {
    pub map: Entity<schema_map::SchemaMap>,
    _events: Subscription,
    undo: Vec<Vec<FileChange>>,
    redo: Vec<Vec<FileChange>>,
}

impl Workspace {
    /// Abre el diagrama de todas las tablas de la bóveda en el panel `pane`, filtrado
    /// de entrada a `folder`: en la pestaña actual si está vacía, si no en una nueva.
    pub(super) fn open_tables(
        &mut self,
        pane: usize,
        folder: crate::sql::vault::Folder,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.panes.items[&pane].tab();
        if current.shown().is_some()
            || current.map.is_some()
            || current.journal.is_some()
            || current.tables.is_some()
            || current.plugin.is_some()
        {
            self.panes.add(pane);
        }
        let root = self.vault.path.clone();
        let map = cx.new(|cx| schema_map::SchemaMap::vault(root, folder, cx));
        let pane = self.panes.items.get_mut(&pane).unwrap();
        let index = pane.current;
        let id = pane.tabs[index].id;
        let events = cx.subscribe_in(
            &map,
            window,
            move |view, map, event, window, cx| match event {
                schema_map::SchemaEvent::FileEdit(edit) => {
                    view.edit_sql_file(id, map, edit, window, cx)
                }
                schema_map::SchemaEvent::Step(forward) => {
                    view.step_tables(id, *forward, window, cx)
                }
                schema_map::SchemaEvent::Plugin { plugin, id, value } => {
                    view.run_plugin_command(plugin.clone(), id.clone(), value.clone(), window, cx)
                }
                schema_map::SchemaEvent::Edit(_) => {}
            },
        );
        pane.tabs[index].tables = Some(VaultTables {
            map: map.clone(),
            _events: events,
            undo: Vec::new(),
            redo: Vec::new(),
        });
        let overrides = self.open_sql_texts(cx);
        map.update(cx, |map, cx| map.reload(overrides, cx));
        let focus = map.read(cx).focus_handle().clone();
        window.focus(&focus, cx);
        cx.notify();
    }

    /// El texto de los SQL abiertos en pestañas, por ruta relativa a la bóveda: puede ir
    /// por delante del disco.
    fn open_sql_texts(&self, cx: &App) -> std::collections::BTreeMap<PathBuf, String> {
        self.panes
            .tabs()
            .filter(|tab| tab.is_sql())
            .filter_map(|tab| {
                let relative = tab.path()?.strip_prefix(&self.vault.path).ok()?;
                let text = tab.editor.as_ref()?.read(cx).content.to_string();
                Some((relative.to_owned(), text))
            })
            .collect()
    }

    /// Los diagramas de la bóveda abiertos vuelven a leerla.
    pub(super) fn reload_tables(&mut self, cx: &mut Context<Self>) {
        let maps: Vec<_> = self
            .panes
            .tabs()
            .filter_map(|tab| Some(tab.tables.as_ref()?.map.clone()))
            .collect();
        if maps.is_empty() {
            return;
        }
        let overrides = self.open_sql_texts(cx);
        for map in maps {
            let overrides = overrides.clone();
            map.update(cx, |map, cx| map.reload(overrides, cx));
        }
    }

    /// Aplica un cambio del diagrama de la bóveda al archivo que define la tabla (y,
    /// al renombrar, a los que la nombran). Todo entra en un solo paso de deshacer.
    fn edit_sql_file(
        &mut self,
        tab: usize,
        map: &Entity<schema_map::SchemaMap>,
        edit: &crate::sql::edit::SchemaEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (merged, read) = {
            let map = map.read(cx);
            (map.merged(), map.texts())
        };
        let (Some(merged), Some(read)) = (merged, read) else {
            return;
        };
        let mut texts = (*read).clone();
        for (relative, text) in texts.iter_mut() {
            if let Some(open) = self.open_text(&self.vault.path.join(relative), cx) {
                *text = open;
            }
        }
        match crate::sql::vault::changes(&merged, &texts, edit) {
            Ok(new) => {
                let mut group = Vec::new();
                for (relative, after) in new {
                    let before = texts[&relative].clone();
                    let path = self.vault.path.join(relative);
                    self.write_sql(path.clone(), &before, &after, window, cx);
                    group.push(FileChange {
                        path,
                        before,
                        after,
                    });
                }
                if let Some(tables) = self.tables_of(tab) {
                    tables.undo.push(group);
                    tables.redo.clear();
                }
            }
            Err(e) => self.announce(e.to_string(), cx),
        }
    }

    /// Ctrl+Z / Ctrl+Y en el diagrama de la bóveda: su propia pila de cambios.
    fn step_tables(
        &mut self,
        tab: usize,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tables) = self.tables_of(tab) else {
            return;
        };
        let (from, to) = if forward {
            (&mut tables.redo, &mut tables.undo)
        } else {
            (&mut tables.undo, &mut tables.redo)
        };
        let Some(group) = from.pop() else { return };
        let writes: Vec<_> = group
            .iter()
            .map(|c| {
                let (base, text) = if forward {
                    (&c.before, &c.after)
                } else {
                    (&c.after, &c.before)
                };
                (c.path.clone(), base.clone(), text.clone())
            })
            .collect();
        to.push(group);
        for (path, base, text) in writes {
            self.write_sql(path, &base, &text, window, cx);
        }
    }

    fn tables_of(&mut self, tab: usize) -> Option<&mut VaultTables> {
        self.panes
            .tabs_mut()
            .find(|t| t.id == tab)
            .and_then(|t| t.tables.as_mut())
    }

    fn open_text(&self, path: &Path, cx: &App) -> Option<String> {
        self.panes
            .tabs()
            .find(|tab| tab.path() == Some(path))
            .and_then(|tab| Some(tab.editor.as_ref()?.read(cx).content.to_string()))
    }

    /// Escribe un SQL: por su editor si está abierto (entra en su deshacer y se guarda
    /// como una nota), o en disco con la misma comprobación de conflicto que una nota.
    fn write_sql(
        &mut self,
        path: PathBuf,
        base: &str,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = self
            .panes
            .tabs()
            .find(|tab| tab.path() == Some(&path))
            .and_then(|tab| tab.editor.clone());
        if let Some(editor) = editor {
            editor.update(cx, |field, cx| {
                field.replace_all(text.to_owned(), window, cx)
            });
            self.reload_tables(cx);
            return;
        }
        let (base, text) = (base.to_owned(), text.to_owned());
        let job = cx
            .background_executor()
            .spawn(async move { editing::persist(&path, &base, &text) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |view, cx| {
                if let Err(e) = result {
                    view.announce(e.to_string(), cx);
                }
                view.reload_tables(cx);
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::any_sql;
    use std::{fs, io};

    #[test]
    fn finds_sql_only_when_there_is_some() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        fs::write(dir.path().join("nota.md"), "# Hola")?;
        fs::create_dir(dir.path().join("sub"))?;
        fs::write(dir.path().join("sub").join("datos.sqlite"), "")?;
        fs::create_dir(dir.path().join(".oculta"))?;
        fs::write(dir.path().join(".oculta").join("x.sql"), "")?;
        assert!(!any_sql(dir.path()));
        fs::write(dir.path().join("sub").join("esquema.PgSQL"), "")?;
        assert!(any_sql(dir.path()));
        Ok(())
    }
}

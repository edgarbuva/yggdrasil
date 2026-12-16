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
    // La usa la vista de diagrama (tarea 5).
    #[allow(dead_code)]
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

use super::*;
use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard},
};

// Only hold this guard across the actual file mutation or final registry
// commit. Parsing and SQLite work must never block the editor.
static CHANGES: Mutex<u64> = Mutex::new(0);
pub(super) fn changes() -> MutexGuard<'static, u64> {
    CHANGES.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn note_mutation() -> impl Drop {
    let mut guard = changes();
    *guard = guard.wrapping_add(1);
    guard
}

type Sources = BTreeMap<PathBuf, String>;
pub(super) fn sources(v: &Vault, all: &[Vault]) -> Result<Sources> {
    let mut files = Sources::new();
    let mut dirs = vec![v.path.clone()];
    while let Some(dir) = dirs.pop() {
        if !dir.symlink_metadata()?.is_dir() {
            return Err(Error::Denied);
        }
        for item in fs::read_dir(dir)? {
            let item = item?;
            let path = item.path();
            let kind = item.file_type()?;
            if kind.is_symlink() || index::blocked(v, &path, all) {
                continue;
            }
            if kind.is_dir() {
                dirs.push(path)
            } else if kind.is_file()
                && path
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("md"))
            {
                let rel = path.strip_prefix(&v.path).unwrap();
                if !relative(rel) {
                    return Err(Error::Denied);
                }
                files.insert(
                    rel.to_owned(),
                    fs::read_to_string(&path)
                        .map_err(|e| io::Error::other(format!("{}: {e}", path.display())))?,
                );
            }
        }
    }
    Ok(files)
}

/// Run on a background executor, independently of the query queue. The
/// persisted destination survives application exit. A retry must present
/// that same pending record, never a fresh confirmation from a stale UI.
pub fn change_scope(file: &Path, expected: &Vault, destination: Scope) -> Result<()> {
    let pending = storage::begin_change(file, expected, destination)
        .map_err(|e| io::Error::other(format!("No se aplicó el cambio. {e}")))?;
    if pending.destination.is_none() {
        return Ok(());
    }
    let dir = file.parent().ok_or(Error::Denied)?.join("memory");
    fs::create_dir_all(&dir)?;
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(format!("{}.transition", pending.id)))?;
    lock.try_lock()
        .map_err(|_| io::Error::other("Ya hay un cambio en curso"))?;
    let store = Store {
        file: file.into(),
        dir,
        events: Events::default(),
    };
    store.transfer(&pending, || Ok(()))
}

impl Store {
    fn transfer(&self, v: &Vault, mut before_activation: impl FnMut() -> Result<()>) -> Result<()> {
        let all = storage::load(&self.file)?;
        if !all.contains(v) || v.blocked() {
            return Err(Error::Stale);
        }
        let index = |scope| match scope {
            Scope::Global => Target::Global,
            Scope::Isolated => Target::Isolated(v.id),
        };
        let from = index(v.scope().ok_or(Error::Denied)?);
        let to = index(v.destination.ok_or(Error::Denied)?);
        if from == to {
            return Err(Error::Denied);
        }
        let id = v.id.to_string();
        loop {
            let files = sources(v, &all)?;
            self.execute(to, Operation::Transition, || {
                if !storage::load(&self.file)?.contains(v) {
                    return Err(Error::Stale);
                }
                let mut db = Self::init(&self.path(to))?;
                let tx = db.transaction()?;
                tx.execute("DELETE FROM notas WHERE vault=?", [&id])?;
                for (path, text) in &files {
                    Self::write_note(&tx, v.id, path, &digest(text), &markdown::fragments(text))?;
                }
                tx.commit()?;
                Ok(())
            })?;
            let version = *changes();
            if files != sources(v, &all)? {
                continue;
            }
            self.execute(from, Operation::Transition, || {
                if !storage::load(&self.file)?.contains(v) {
                    return Err(Error::Stale);
                }
                let path = self.path(from);
                if path.try_exists()? {
                    Self::init(&path)?.execute("DELETE FROM notas WHERE vault=?", [&id])?;
                }
                Ok(())
            })?;
            before_activation()?;
            // An unrelated full rebuild may have replaced the destination.
            // Verify the committed revisions under its normal writer lock.
            let mut done = false;
            self.execute(to, Operation::Transition, || {
                let db = self.read_db(to)?;
                let mut stmt = db.prepare("SELECT path,revision FROM notas WHERE vault=?")?;
                let revisions = stmt
                    .query_map([&id], |row| {
                        Ok((
                            PathBuf::from(row.get::<_, String>(0)?),
                            row.get::<_, [u8; 32]>(1)?,
                        ))
                    })?
                    .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
                if revisions.len() != files.len()
                    || files
                        .iter()
                        .any(|(p, s)| revisions.get(p) != Some(&digest(s)))
                {
                    return Ok(());
                }
                let guard = changes();
                if *guard == version {
                    storage::finish_change(&self.file, v, &all)?;
                    done = true;
                }
                Ok(())
            })?;
            if done {
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reconcile_edits_before_publishing_shared_destination() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("vaults.json");
        let a = Vault::new(dir.path().join("A"), Scope::Isolated);
        let b = Vault::new(dir.path().join("B"), Scope::Global);
        for v in [&a, &b] {
            fs::create_dir(&v.path)?;
            storage::register(&file, v)?;
        }
        fs::create_dir(a.path.join("excluded"))?;
        for path in ["Plan.md", "gone.md", "private.md", "excluded/inner.md"] {
            fs::write(a.path.join(path), "old")?;
        }
        fs::write(b.path.join("Plan.md"), "other")?;
        for path in ["private.md", "excluded"] {
            storage::set_excluded(&file, a.id, Path::new(path), true)?;
        }
        let (engine, _) = Engine::start(file.clone())?;
        let s = engine.activate(b.id);
        engine.refresh(a.id).wait()?;
        let v = storage::begin_change(&file, &storage::load(&file)?[0], Scope::Global)?;
        let store = Store {
            dir: dir.path().join("memory"),
            file: file.clone(),
            events: Events::default(),
        };
        let mut first = true;
        store.transfer(&v, || {
            assert!(s.search("old".into(), 10).wait().unwrap().hits.is_empty());
            assert_eq!(s.search("other".into(), 10).wait().unwrap().hits.len(), 1);
            if first {
                let _guard = note_mutation();
                fs::write(a.path.join("Plan.md"), "new").unwrap();
                fs::remove_file(a.path.join("gone.md")).unwrap();
                first = false;
            }
            Ok(())
        })?;
        assert_eq!(s.search("new".into(), 10).wait()?.hits.len(), 1);
        assert!(s.search("old".into(), 10).wait()?.hits.is_empty());
        assert_eq!(storage::load(&file)?[0].excluded, v.excluded);
        Ok(())
    }

    #[test]
    fn interruption_after_retirement_never_publishes_partial_results() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("vaults.json");
        let work = Vault::new(dir.path().join("Trabajo"), Scope::Global);
        let study = Vault::new(dir.path().join("Estudios"), Scope::Global);
        let client = Vault::new(dir.path().join("Cliente A"), Scope::Isolated);
        let notes = [
            (&work, "laboral"),
            (&study, "academico"),
            (&client, "contrato"),
        ];
        for (v, text) in notes {
            fs::create_dir(&v.path)?;
            fs::write(v.path.join("Plan.md"), text)?;
            storage::register(&file, v)?;
        }
        let store = Store {
            file: file.clone(),
            dir: dir.path().join("memory"),
            events: Events::default(),
        };
        let verify = |engine: &Engine, expected: [&str; 3]| -> Result<()> {
            for ((v, _), visible) in notes.into_iter().zip(expected) {
                let s = engine.activate(v.id);
                if visible.is_empty() {
                    assert!(matches!(
                        s.search("Plan".into(), 10).wait(),
                        Err(Error::Denied)
                    ));
                    continue;
                }
                for (_, word) in notes {
                    let hits = s.search(word.into(), 10).wait()?.hits;
                    assert_eq!(
                        hits.len(),
                        usize::from(visible.contains(word)),
                        "{} {word}",
                        v.path.display()
                    );
                }
            }
            Ok(())
        };
        let (engine, _) = Engine::start(file.clone())?;
        verify(
            &engine,
            ["laboral academico", "laboral academico", "contrato"],
        )?;
        for (vault, dest, during, after) in [
            (
                &work,
                Scope::Isolated,
                ["", "academico", "contrato"],
                ["laboral", "academico", "contrato"],
            ),
            (
                &client,
                Scope::Global,
                ["laboral", "academico", ""],
                ["laboral", "academico contrato", "academico contrato"],
            ),
        ] {
            let pending = storage::begin_change(&file, vault, dest)?;
            let interrupted = store.transfer(&pending, || Err(Error::Stopped));
            assert!(matches!(interrupted, Err(Error::Stopped)));
            let (restart, _) = Engine::start(file.clone())?;
            verify(&restart, during)?;
            let saved = storage::load(&file)?
                .into_iter()
                .find(|v| v.id == vault.id)
                .unwrap();
            assert_eq!(saved, pending);
            change_scope(&file, &saved, dest)?;
            verify(&restart, after)?;
            for (v, text) in notes {
                assert_eq!(fs::read_dir(&v.path)?.count(), 1);
                assert_eq!(fs::read_to_string(v.path.join("Plan.md"))?, text);
            }
        }
        Ok(())
    }
}

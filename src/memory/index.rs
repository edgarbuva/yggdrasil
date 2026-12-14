use super::*;
use rusqlite::OptionalExtension;
use std::collections::HashSet;

pub(super) fn blocked(v: &Vault, path: &Path, all: &[Vault]) -> bool {
    let Ok(rel) = path.strip_prefix(&v.path) else {
        return true;
    };
    privacy::rule(v, rel, all) != Participation::Enabled
}

pub(super) fn allowed(all: &[Vault], id: Uuid, rel: &Path) -> bool {
    participation(all, id, rel) == Participation::Enabled
}

pub(super) fn source(all: &[Vault], v: &Vault, rel: &Path) -> Option<String> {
    if privacy::rule(v, rel, all) != Participation::Enabled
        || !rel.extension()?.eq_ignore_ascii_case("md")
    {
        return None;
    }
    let path = v.path.join(rel);
    if !path.is_file() {
        return None;
    }
    fs::read_to_string(path).ok()
}

// Version-one databases created before maintenance have no token.
pub(super) fn identity(db: &Connection) -> Result<[u8; 16]> {
    if !db.table_exists(None, "index_identity")? {
        return Ok([0; 16]);
    }
    Ok(db.query_row("SELECT token FROM index_identity", [], |row| row.get(0))?)
}

impl Engine {
    pub(super) fn identity(&self, t: Target) -> Result<[u8; 16]> {
        let path = database_path(&self.file.parent().unwrap().join("memory"), t);
        scoped(
            t,
            (|| {
                identity(&Connection::open_with_flags(
                    path,
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                )?)
            })(),
        )
    }
}

fn verify(db: &Connection, t: Target, all: &[Vault]) -> Result<()> {
    if db.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))? != "ok"
        || db.prepare("PRAGMA foreign_key_check")?.exists([])?
    {
        return Err(io::Error::other("Índice inconsistente").into());
    }
    db.execute_batch(
        "INSERT INTO fragmentos_fts(fragmentos_fts,rank) VALUES('integrity-check',1)",
    )?;
    let mut indexed = db
        .prepare("SELECT vault,path,revision FROM notas")?
        .query_map([], |r| {
            Ok((
                (
                    r.get::<_, String>(0)?,
                    PathBuf::from(r.get::<_, String>(1)?),
                ),
                r.get::<_, [u8; 32]>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<std::collections::HashMap<_, _>>>()?;
    for v in all.iter().filter(|v| target(all, v.id).ok() == Some(t)) {
        for (path, text) in transition::sources(v, all)? {
            if indexed.remove(&(v.id.to_string(), path)) != Some(digest(&text)) {
                return Err(Error::Stale);
            }
        }
    }
    if !indexed.is_empty() {
        return Err(Error::Stale);
    }
    Ok(())
}

pub(super) fn database_path(dir: &Path, t: Target) -> PathBuf {
    match t {
        Target::Global => dir.join("global.db"),
        Target::Isolated(id) => dir.join("isolated").join(format!("{id}.db")),
    }
}
impl Store {
    pub(super) fn path(&self, t: Target) -> PathBuf {
        database_path(&self.dir, t)
    }
    pub(super) fn init(path: &Path) -> Result<Connection> {
        fs::create_dir_all(path.parent().unwrap())?;
        let db = Connection::open(path)?;
        db.execute_batch("PRAGMA foreign_keys=ON;")?;
        match db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? {
            0 => db.execute_batch(include_str!("schema.sql"))?,
            1 => {}
            _ => return Err(io::Error::other("Versión de índice desconocida").into()),
        }
        Ok(db)
    }
    pub(super) fn read_db(&self, t: Target) -> Result<Connection> {
        scoped(
            t,
            Connection::open_with_flags(self.path(t), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(Error::from),
        )
    }
    pub(super) fn write_note(
        tx: &Connection,
        vault: Uuid,
        rel: &Path,
        hash: &[u8; 32],
        blocks: &[markdown::Fragment<'_>],
    ) -> Result<()> {
        let id = vault.to_string();
        let path = rel.to_str().ok_or(Error::Denied)?;
        let note: i64 = tx.query_row(
            "INSERT INTO notas(vault,path,revision) VALUES(?,?,?)
                 ON CONFLICT(vault,path) DO UPDATE SET revision=excluded.revision RETURNING id",
            params![id, path, hash],
            |r| r.get(0),
        )?;
        tx.execute("DELETE FROM fragmentos WHERE note=?", [note])?;
        let title = rel.file_stem().unwrap_or_default().to_string_lossy();
        let mut stmt = tx.prepare(
            "INSERT INTO fragmentos(note,position,title,section,start,body) VALUES(?,?,?,?,?,?)",
        )?;
        for (i, b) in blocks.iter().enumerate() {
            stmt.execute(params![note, i, title, b.section, b.start, b.text])?;
        }
        Ok(())
    }
    // False means that this snapshot is incomplete and cannot replace an index.
    fn publish(
        &self,
        db: &mut Connection,
        t: Target,
        v: &Vault,
        rel: &Path,
        old: Option<&Path>,
        all: &[Vault],
    ) -> Result<bool> {
        let Some(path) = rel.to_str() else {
            return Ok(false);
        };
        let id = v.id.to_string();
        let text = source(all, v, rel);
        // Unreadable files or offline roots are not deletions. Queries will
        // independently reject their old revisions until the source is back.
        if text.is_none()
            && allowed(all, v.id, rel)
            && (!v.path.is_dir() || !matches!(v.path.join(rel).try_exists(), Ok(false)))
        {
            return Ok(false);
        }
        let hash = text.as_deref().map(digest);
        let previous = db
            .query_row(
                "SELECT revision FROM notas WHERE vault=? AND path=?",
                params![id, path],
                |r| r.get::<_, [u8; 32]>(0),
            )
            .optional()?;
        // A replayed move has no source row left. Preserve the destination ID.
        let from = old.and_then(Path::to_str).filter(|p| *p != path);
        let moving = match from {
            Some(p) => db.query_row(
                "SELECT EXISTS(SELECT 1 FROM notas WHERE vault=? AND path=?)",
                params![id, p],
                |r| r.get::<_, bool>(0),
            )?,
            None => false,
        };
        if !moving && hash == previous {
            return Ok(true);
        }
        let blocks = markdown::fragments(text.as_deref().unwrap_or_default());
        #[cfg(test)]
        BEFORE_PUBLISH.with(|hook| {
            if let Some(save) = hook.take() {
                save();
            }
        });
        let tx = db.transaction()?;
        if let Some(from) = from.filter(|_| moving) {
            tx.execute(
                "DELETE FROM notas WHERE vault=? AND path=?",
                params![id, path],
            )?;
            tx.execute(
                "UPDATE notas SET path=? WHERE vault=? AND path=?",
                params![path, id, from],
            )?;
        }
        if let Some(hash) = &hash {
            Self::write_note(&tx, v.id, rel, hash, &blocks)?;
        } else {
            tx.execute(
                "DELETE FROM notas WHERE vault=? AND path=?",
                params![id, path],
            )?;
        }
        // A queued event carries a path, never a draft. Discard stale work after parsing.
        let _mutation = loop {
            let version = *transition::changes();
            if source(all, v, rel) != text {
                return Ok(false);
            }
            let guard = transition::changes();
            if *guard == version {
                break guard;
            }
        };
        let (_guard, current) = storage::locked_vaults(&self.file)?;
        if target(&current, v.id).ok() != Some(t)
            || !current.iter().any(|x| x == v)
            || current != all
        {
            return Ok(false);
        }
        tx.commit()?;
        Ok(true)
    }
    fn scan(&self, db: &mut Connection, t: Target, all: &[Vault]) -> Result<()> {
        let mut failure = None;
        for v in all.iter().filter(|v| target(all, v.id).ok() == Some(t)) {
            let id = v.id.to_string();

            let mut dirs = vec![v.path.clone()];
            let mut count = 0;
            let mut seen = HashSet::new();
            let mut complete = true;
            while let Some(dir) = dirs.pop() {
                if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                    complete = false;
                    continue;
                }
                let Ok(entries) = fs::read_dir(dir) else {
                    complete = false;
                    continue;
                };
                for item in entries {
                    let Ok(item) = item else {
                        complete = false;
                        continue;
                    };
                    let path = item.path();
                    let Ok(kind) = item.file_type() else {
                        complete = false;
                        continue;
                    };
                    if kind.is_dir() && !blocked(v, &path, all) {
                        dirs.push(path);
                        continue;
                    }
                    if !kind.is_file()
                        || !path
                            .extension()
                            .is_some_and(|x| x.eq_ignore_ascii_case("md"))
                    {
                        continue;
                    }
                    let rel = path.strip_prefix(&v.path).unwrap();
                    if self.publish(db, t, v, rel, None, all)? {
                        if allowed(all, v.id, rel) {
                            count += 1
                        }
                    } else {
                        complete = false;
                    }
                    seen.insert(rel.to_owned());
                }
            }
            if complete {
                let mut stmt = db.prepare("SELECT path FROM notas WHERE vault=?")?;
                let paths = stmt
                    .query_map([&id], |r| r.get::<_, String>(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                drop(stmt);
                for path in paths {
                    if !seen.contains(Path::new(&path)) {
                        complete &= self.publish(db, t, v, Path::new(&path), None, all)?;
                    }
                }
            }
            if !complete {
                failure = Some(io::Error::other(format!(
                    "Recorrido incompleto de {}",
                    v.id
                )));
            }
            self.events
                .send(Progress::Indexed(t, v.id, count, complete));
        }
        if let Some(e) = failure {
            return Err(e.into());
        }
        Ok(())
    }
    pub(super) fn execute(
        &self,
        t: Target,
        op: Operation,
        action: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        self.events.send(Progress::Started(t, op));
        let result = self.locked(t, action);
        self.events.send(match &result {
            Ok(()) => Progress::Finished(t, op),
            Err(e) => Progress::Failed(t, op, e.to_string()),
        });
        result
    }
    fn locked(&self, t: Target, action: impl FnOnce() -> Result<()>) -> Result<()> {
        // Serialize rebuild/replacement with other instances using the same data directory.
        scoped(
            t,
            (|| {
                let path = self.path(t).with_extension("lock");
                fs::create_dir_all(path.parent().unwrap())?;
                let lock = fs::OpenOptions::new()
                    .create(true)
                    .truncate(false)
                    .write(true)
                    .open(path)?;
                lock.lock()?;
                action()
            })(),
        )
    }
    pub(super) fn sync(
        &self,
        t: Target,
        all: &[Vault],
        rebuild: bool,
        requested: bool,
    ) -> Result<()> {
        let op = if rebuild {
            Operation::Rebuild
        } else {
            Operation::Refresh
        };
        let since = (!requested).then(std::time::Instant::now);
        self.events.send(Progress::Started(t, op));
        let result = self.locked(t, || {
            // A transition may have begun while waiting for the writer lock.
            if storage::load(&self.file)? != all {
                return Err(Error::Stale);
            }
            let path = self.path(t);
            if rebuild
                && all.iter().any(|v| {
                    v.destination.is_some() && (t == Target::Isolated(v.id) || t == Target::Global)
                })
            {
                return Err(Error::Suspended);
            }
            if !rebuild {
                let scan = self.scan(&mut Self::init(&path)?, t, all);
                if storage::load(&self.file)? != all {
                    return Err(Error::Stale);
                }
                return scan;
            }
            fs::create_dir_all(path.parent().unwrap())?;
            let tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
            let mut db = Self::init(tmp.path())?;
            self.scan(&mut db, t, all)?;
            let token = identity(&db)?;
            let _guard = loop {
                let version = *transition::changes();
                verify(&db, t, all)?;
                let guard = transition::changes();
                if *guard == version {
                    break guard;
                }
            };
            drop(db);
            let (_lock, current) = storage::locked_vaults(&self.file)?;
            if all != current {
                return Err(Error::Stale);
            }
            // A hot journal from a crashed writer belongs to the old database.
            for suffix in ["db-journal", "db-wal", "db-shm"] {
                if path.with_extension(suffix).try_exists()? {
                    return Err(io::Error::other("Recuperación SQLite pendiente").into());
                }
            }
            tmp.persist(path).map_err(|e| e.error)?;
            self.events.replaced(t, all, token);
            Ok(())
        });
        self.events
            .requests
            .finish(&self.events, t, op, all, since, &result);
        result
    }
    pub(super) fn refresh(&self, id: Uuid, rebuild: bool) -> Result<()> {
        let op = if rebuild {
            Operation::Rebuild
        } else {
            Operation::Refresh
        };
        let (all, t) = self.prepare(id, op)?;
        self.sync(t, &all, rebuild, false)
    }
    fn prepare(&self, id: Uuid, op: Operation) -> Result<(Vec<Vault>, Target)> {
        let result = storage::load(&self.file)
            .map_err(Error::Io)
            .and_then(|all| Ok((target(&all, id)?, all)));
        match result {
            Ok((t, all)) => {
                self.events.clear_error(Some(id));
                Ok((all, t))
            }
            Err(e) => {
                self.events
                    .send(Progress::Rejected(Some(id), op, e.to_string()));
                Err(e)
            }
        }
    }

    pub(super) fn change(&self, event: Change) -> Result<()> {
        if let Change::Opened(id) = event {
            return self.refresh(id, false);
        }
        let all = storage::load(&self.file).inspect_err(|e| {
            self.events.send(Progress::Rejected(
                None,
                if matches!(event, Change::Registry) {
                    Operation::Refresh
                } else {
                    Operation::Write(Uuid::nil())
                },
                e.to_string(),
            ));
        })?;
        self.events.clear_error(None);
        let (path, old) = match event {
            Change::Registry => {
                let mut targets: HashSet<_> =
                    all.iter().filter_map(|v| target(&all, v.id).ok()).collect();
                if self.path(Target::Global).exists() {
                    targets.insert(Target::Global);
                }
                let mut result = self.purge(None);
                for t in targets {
                    if let Err(e) = self.sync(t, &all, false, false) {
                        result = Err(e)
                    }
                }
                return result;
            }
            Change::Opened(_) => unreachable!(),
            Change::Moved(a, b) => (b, Some(a)),
            Change::Saved(p) | Change::Removed(p) => (p, None),
        };
        let Some(v) = privacy::owner(&all, &path) else {
            self.events.send(Progress::Rejected(
                None,
                Operation::Write(Uuid::nil()),
                Error::Denied.to_string(),
            ));
            return Err(Error::Denied);
        };
        if let Some(from) = &old
            && privacy::owner(&all, from).is_some_and(|origin| origin.id != v.id)
        {
            // A nested root has its own UUID and may live in another database.
            let removed = self.change(Change::Removed(from.clone()));
            let saved = self.change(Change::Saved(path));
            return removed.and(saved);
        }
        let t = target(&all, v.id).inspect_err(|e| {
            self.events.send(Progress::Rejected(
                Some(v.id),
                Operation::Write(v.id),
                e.to_string(),
            ))
        })?;
        let rel = path.strip_prefix(&v.path).unwrap();
        let previous = old.as_ref().and_then(|p| p.strip_prefix(&v.path).ok());
        self.execute(t, Operation::Write(v.id), || {
            if self.publish(&mut Self::init(&self.path(t))?, t, v, rel, previous, &all)? {
                Ok(())
            } else {
                Err(Error::Stale)
            }
        })
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static BEFORE_PUBLISH: std::cell::Cell<Option<Box<dyn FnOnce()>>> = const {std::cell::Cell::new(None)};
}

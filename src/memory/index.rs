use super::*;
use rusqlite::OptionalExtension;
use std::collections::HashSet;

pub(super) fn blocked(v: &Vault, path: &Path, all: &[Vault]) -> bool {
    let Ok(rel) = path.strip_prefix(&v.path) else {
        return true;
    };
    if v.excluded.iter().any(|x| {
        rel.starts_with(x) || same_file::is_same_file(v.path.join(x), path).unwrap_or(false)
    }) {
        return true;
    }
    all.iter().any(|other| {
        other.id != v.id
            && (other.path == path || same_file::is_same_file(&other.path, path).unwrap_or(false))
    })
}

// Check every ancestor, including nested roots and aliases of exclusions.
// This is also needed for results queued before a registry update.
pub(super) fn allowed(all: &[Vault], id: Uuid, rel: &Path) -> bool {
    let Some(v) = all.iter().find(|v| v.id == id) else {
        return false;
    };
    relative(rel)
        && rel
            .ancestors()
            .take_while(|p| !p.as_os_str().is_empty())
            .all(|p| !blocked(v, &v.path.join(p), all))
}

pub(super) fn source(all: &[Vault], v: &Vault, rel: &Path) -> Option<String> {
    if !relative(rel) || !rel.extension()?.eq_ignore_ascii_case("md") {
        return None;
    }
    let mut path = v.path.clone();
    if !path.symlink_metadata().ok()?.is_dir() {
        return None;
    }
    for part in rel.components() {
        path.push(part);
        let meta = path.symlink_metadata().ok()?;
        if meta.is_symlink() || blocked(v, &path, all) {
            return None;
        }
    }
    if !path.is_file() {
        return None;
    }
    fs::read_to_string(path).ok()
}

impl Store {
    pub(super) fn path(&self, t: Target) -> PathBuf {
        match t {
            Target::Global => self.dir.join("global.db"),
            Target::Isolated(id) => self.dir.join("isolated").join(format!("{id}.db")),
        }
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
    fn publish(
        &self,
        db: &mut Connection,
        t: Target,
        v: &Vault,
        rel: &Path,
        old: Option<&Path>,
        all: &[Vault],
    ) -> Result<()> {
        let Some(path) = rel.to_str() else {
            return Ok(());
        };
        let id = v.id.to_string();
        let text = source(all, v, rel);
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
            return Ok(());
        }
        let blocks = markdown::fragments(text.as_deref().unwrap_or_default());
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
        let (_guard, current) = storage::locked_vaults(&self.file)?;
        if target(&current, v.id).ok() != Some(t)
            || !current.iter().any(|x| x == v)
            || source(&current, v, rel) != text
        {
            return Ok(());
        }
        tx.commit()?;
        Ok(())
    }
    fn scan(&self, db: &mut Connection, t: Target, all: &[Vault]) -> Result<()> {
        let mut allowed = HashSet::new();
        let mut failure = None;
        for v in all.iter().filter(|v| target(all, v.id).ok() == Some(t)) {
            let id = v.id.to_string();
            allowed.insert(id.clone());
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
                    self.publish(db, t, v, rel, None, all)?;
                    seen.insert(rel.to_owned());
                    count += 1;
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
                        self.publish(db, t, v, Path::new(&path), None, all)?;
                    }
                }
            } else {
                failure = Some(io::Error::other(format!(
                    "Recorrido incompleto de {}",
                    v.id
                )));
            }
            let _ = self.events.send(Progress::Indexed(t, v.id, count));
        }
        let mut stmt = db.prepare("SELECT DISTINCT vault FROM notas")?;
        let ids = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(stmt);
        let (_lock, current) = storage::locked_vaults(&self.file)?;
        if all != current {
            return Err(Error::Stale);
        }
        for id in ids {
            if !allowed.contains(&id)
                && !all
                    .iter()
                    .any(|v| v.destination.is_some() && v.id.to_string() == id)
            {
                db.execute("DELETE FROM notas WHERE vault=?", [id])?;
            }
        }
        if let Some(e) = failure {
            return Err(e.into());
        }
        Ok(())
    }
    pub(super) fn execute(&self, t: Target, action: impl FnOnce() -> Result<()>) -> Result<()> {
        let _ = self.events.send(Progress::Started(t));
        // Serialize rebuild/replacement with other instances using the same data directory.
        let result = scoped(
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
        );
        let _ = self.events.send(match &result {
            Ok(()) => Progress::Finished(t),
            Err(e) => Progress::Failed(t, e.to_string()),
        });
        result
    }
    fn sync(&self, t: Target, all: &[Vault], rebuild: bool) -> Result<()> {
        self.execute(t, || {
            let path = self.path(t);
            if !rebuild {
                return self.scan(&mut Self::init(&path)?, t, all);
            }
            fs::create_dir_all(path.parent().unwrap())?;
            let tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
            let mut db = Self::init(tmp.path())?;
            self.scan(&mut db, t, all)?;
            drop(db);
            let (_lock, current) = storage::locked_vaults(&self.file)?;
            if all != current {
                return Err(Error::Stale);
            }
            tmp.persist(path).map_err(|e| e.error)?;
            Ok(())
        })
    }
    pub(super) fn refresh(&self, id: Uuid, rebuild: bool) -> Result<()> {
        let all = storage::load(&self.file)?;
        self.sync(target(&all, id)?, &all, rebuild)
    }
    pub(super) fn change(&self, event: Change) -> Result<()> {
        let all = storage::load(&self.file)?;
        let (path, old) = match event {
            Change::Registry => {
                let mut targets: HashSet<_> =
                    all.iter().filter_map(|v| target(&all, v.id).ok()).collect();
                if self.path(Target::Global).exists() {
                    targets.insert(Target::Global);
                }
                let mut result = Ok(());
                for t in targets {
                    if let Err(e) = self.sync(t, &all, false) {
                        result = Err(e)
                    }
                }
                return result;
            }
            Change::Opened(id) => return self.sync(target(&all, id)?, &all, false),
            Change::Moved(a, b) => (b, Some(a)),
            Change::Saved(p) | Change::Removed(p) => (p, None),
        };
        let Some(v) = all
            .iter()
            .filter(|v| path.starts_with(&v.path))
            .max_by_key(|v| v.path.components().count())
        else {
            return Err(Error::Denied);
        };
        let t = target(&all, v.id)?;
        let rel = path.strip_prefix(&v.path).unwrap();
        let previous = old.as_ref().and_then(|p| p.strip_prefix(&v.path).ok());
        self.execute(t, || {
            self.publish(&mut Self::init(&self.path(t))?, t, v, rel, previous, &all)
        })
    }
}

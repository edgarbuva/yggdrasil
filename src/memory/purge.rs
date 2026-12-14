//! Reconcile derived rows against the current registry, independently of a
//! Markdown scan. Existing databases are the retry inventory, even after forget.
use super::*;

impl Engine {
    pub fn cleanup(&self) -> Job<()> {
        self.run(|s| s.purge(None))
    }
}

impl Store {
    pub(super) fn purge(&self, only: Option<Uuid>) -> Result<()> {
        let all = storage::load(&self.file)?;
        let mut targets = vec![Target::Global];
        if let Some(id) = only {
            targets.push(Target::Isolated(id));
        } else {
            let dir = self.dir.join("isolated");
            if dir.try_exists()? {
                for entry in fs::read_dir(dir)? {
                    let entry = entry?;
                    let path = entry.path();
                    if path.extension().is_some_and(|x| x == "db")
                        && let Some(id) = path
                            .file_stem()
                            .and_then(|x| x.to_str())
                            .and_then(|x| Uuid::parse_str(x).ok())
                    {
                        targets.push(Target::Isolated(id));
                    }
                }
            }
        }
        let mut result = Ok(());
        for t in targets {
            let path = self.path(t);
            if let Err(e) = self.execute(t, Operation::Cleanup, || {
                if !path.try_exists()? {
                    return Ok(());
                }
                // A missing or truncated registry is not an explicit "forget all".
                if all.is_empty() && self.file.metadata()?.len() == 0 {
                    return Err(Error::Denied);
                }
                if !path.symlink_metadata()?.is_file() {
                    return Err(Error::Denied);
                }
                let mut db = Self::init(&path)?;
                let tx = db.transaction()?;
                let mut remove = vec![];
                {
                    let mut stmt = tx.prepare("SELECT id,vault,path FROM notas")?;
                    let mut rows = stmt.query([])?;
                    while let Some(row) = rows.next()? {
                        let id = Uuid::parse_str(&row.get::<_, String>(1)?)
                            .map_err(|_| Error::Denied)?;
                        if only.is_some_and(|v| v != id) {
                            continue;
                        }
                        let rel = PathBuf::from(row.get::<_, String>(2)?);
                        if revoked(&all, t, id, &rel) {
                            remove.push(row.get::<_, i64>(0)?);
                        }
                    }
                }
                for key in remove {
                    tx.execute("DELETE FROM notas WHERE id=?", [key])?;
                }
                let (_lock, current) = storage::locked_vaults(&self.file)?;
                if current != all {
                    return Err(Error::Stale);
                }
                tx.commit()?;
                Ok(())
            }) {
                result = Err(e);
            }
        }
        result
    }
}

fn revoked(all: &[Vault], t: Target, id: Uuid, rel: &Path) -> bool {
    if !all.iter().any(|v| v.id == id) {
        return true;
    }
    // Suspension alone never revokes a source. A previously committed rule
    // still applies to both indexes while a transition is pending.
    let Some(v) = all.iter().find(|v| v.id == id && !v.blocked()) else {
        return false;
    };
    if v.exclusions().iter().any(|p| rel.starts_with(p))
        || matches!(
            privacy::rule(v, rel, all),
            Participation::Explicit | Participation::Inherited(_)
        )
    {
        return true;
    }
    target(all, id)
        .is_ok_and(|active| active != t || privacy::rule(v, rel, all) == Participation::Nested)
}

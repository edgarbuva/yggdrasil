//! A view of the registered names for a single session. Never use a cached
//! name as permission to retrieve a fragment.
use super::*;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Access {
    pub owner: Uuid,
    pub scope: Scope,
    version: u64,
    names: HashMap<Uuid, String>,
    exclusions: HashMap<Uuid, Vec<PathBuf>>,
}

impl Access {
    pub fn name(&self, id: Uuid) -> Option<&str> {
        self.names.get(&id).map(String::as_str)
    }

    /// Fast removal of displayed paths on registry publication. Disk identity and
    /// alias checks still run in review/resolve, never on the window thread.
    pub fn includes(&self, r: &Reference) -> bool {
        self.names.contains_key(&r.vault)
            && !self
                .exclusions
                .get(&r.vault)
                .is_some_and(|rules| rules.iter().any(|p| r.path.starts_with(p)))
    }

    pub fn same_context(&self, other: &Self) -> bool {
        (self.owner, self.scope, self.version) == (other.owner, other.scope, other.version)
    }
}

impl Session {
    /// Recheck only displayed references, reading each distinct source once.
    /// No content is returned, even for removed or newly private sources.
    pub fn review(&self, refs: &[Reference]) -> Result<(Access, Vec<bool>)> {
        let all = storage::load(&self.engine.file)?;
        let access = self.registered_access(&all)?;
        let identity = if refs.is_empty() {
            None
        } else {
            Some(self.engine.identity(target(&all, self.vault)?)?)
        };
        let mut revisions = HashMap::new();
        let mut valid = Vec::with_capacity(refs.len());
        for r in refs {
            let ok = Some(r.identity) == identity
                && r.engine == self.engine.id
                && r.session == (self.generation, self.vault)
                && r.owner_version == access.version
                && access.name(r.vault).is_some()
                && all
                    .iter()
                    .find(|v| v.id == r.vault && v.scope_version == r.scope_version)
                    .is_some_and(|v| {
                        let hash = revisions
                            .entry((r.vault, &r.path))
                            .or_insert_with(|| index::source(&all, v, &r.path).map(|s| digest(&s)));
                        *hash == Some(r.revision)
                    });
            valid.push(ok);
        }
        self.check()?;
        if !refs.is_empty() && storage::load(&self.engine.file)? != all {
            return Err(Error::Stale);
        }
        Ok((access, valid))
    }

    /// Reads the registry synchronously. Call from a background executor.
    pub fn access(&self) -> Result<Access> {
        self.check()?;
        self.registered_access(&storage::load(&self.engine.file)?)
    }
    pub fn registered_access(&self, all: &[Vault]) -> Result<Access> {
        let owner = all
            .iter()
            .find(|v| v.id == self.vault)
            .ok_or(Error::Denied)?;
        if owner.destination.is_some() && !owner.blocked() {
            return Err(Error::Suspended);
        }
        let selected = target(all, self.vault)?;
        let scope = storage::authorized_scope(all, self.vault).ok_or(Error::Denied)?;
        let mut names = HashMap::new();
        let mut counts = HashMap::new();
        for v in all {
            if target(all, v.id).ok() != Some(selected) {
                continue;
            }
            let name = v
                .path
                .file_name()
                .ok_or(Error::Denied)?
                .to_string_lossy()
                .into_owned();
            *counts.entry(name.clone()).or_insert(0usize) += 1;
            names.insert(v.id, name);
        }
        for (id, name) in &mut names {
            if counts[name] > 1 {
                *name = format!("{name} · {id}");
            }
        }
        self.check()?;
        Ok(Access {
            owner: self.vault,
            scope,
            version: owner.scope_version,
            exclusions: all
                .iter()
                .filter(|v| names.contains_key(&v.id) && !v.excluded.is_empty())
                .map(|v| (v.id, v.excluded.clone()))
                .collect(),
            names,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn access_tracks_scope_and_session_without_leaking_other_names() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("vaults.json");
        let a = Vault::new(dir.path().join("A/Plan"), Scope::Global);
        let b = Vault::new(dir.path().join("B/Plan"), Scope::Global);
        let c = Vault::new(dir.path().join("Privado"), Scope::Isolated);
        for v in [&a, &b, &c] {
            fs::create_dir_all(&v.path)?;
            storage::register(&file, v)?;
        }
        let (engine, _) = Engine::start(file.clone())?;
        let s = engine.activate(a.id);
        let access = s.access()?;
        assert_ne!(access.name(a.id), access.name(b.id));
        assert_eq!(access.name(c.id), None);
        let isolated = engine.activate(c.id);
        assert!(matches!(s.access(), Err(Error::Stale)));
        assert_eq!(isolated.access()?.name(a.id), None);
        storage::begin_change(&file, &c, Scope::Global)?;
        assert!(matches!(isolated.access(), Err(Error::Suspended)));
        assert!(matches!(
            engine.activate(Uuid::new_v4()).access(),
            Err(Error::Denied)
        ));
        engine.run(|_| Ok(())).wait()?;
        Ok(())
    }
}

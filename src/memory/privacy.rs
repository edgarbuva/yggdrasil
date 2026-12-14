//! Path rules are scoped to one registered root. Evaluation may inspect filesystem
//! identities (including hard links), so callers use a background executor.
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Participation {
    Enabled,
    Explicit,
    Inherited(PathBuf),
    Nested,
    Suspended,
    Unavailable,
}

fn same(a: &Path, b: &Path) -> bool {
    a == b || same_file::is_same_file(a, b).unwrap_or(false)
}

pub(super) fn rule(v: &Vault, rel: &Path, all: &[Vault]) -> Participation {
    use Participation::*;
    if !relative(rel) {
        return Unavailable;
    }
    if v.path.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
        return Unavailable;
    }
    let mut state = if v.excluded.iter().any(|r| r == rel) {
        Explicit
    } else {
        Enabled
    };
    for part in rel.ancestors().take_while(|p| !p.as_os_str().is_empty()) {
        let path = v.path.join(part);
        if path.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
            return Unavailable;
        }
        if all
            .iter()
            .any(|other| other.id != v.id && same(&other.path, &path))
        {
            return Nested;
        }
        if state == Enabled
            && let Some(r) = v.excluded.iter().find(|r| same(&v.path.join(r), &path))
        {
            state = Inherited(r.clone());
        }
    }
    state
}

pub fn participation(all: &[Vault], id: Uuid, rel: &Path) -> Participation {
    let Some(v) = all.iter().find(|v| v.id == id) else {
        return Participation::Unavailable;
    };
    if v.destination.is_some() {
        return Participation::Suspended;
    }
    if storage::authorized_scope(all, id).is_none() {
        return Participation::Unavailable;
    }
    rule(v, rel, all)
}

pub(super) fn owner<'a>(all: &'a [Vault], path: &Path) -> Option<&'a Vault> {
    all.iter()
        .filter(|v| path.starts_with(&v.path))
        .max_by_key(|v| v.path.components().count())
}

fn restricted(all: &[Vault], path: &Path) -> bool {
    let Some(v) = owner(all, path) else {
        return false;
    };
    let Ok(rel) = path.strip_prefix(&v.path) else {
        return false;
    };
    // Even a suspended root will eventually consult the new path.
    matches!(
        rule(v, rel, all),
        Participation::Explicit | Participation::Inherited(_)
    )
}

/// A conflict copy gets a new filename, so an explicit exclusion on the
/// original would no longer protect it. Keep the registry stable until publish.
pub fn conflict_copy<T>(
    file: &Path,
    path: &Path,
    publish: impl FnOnce(bool) -> io::Result<T>,
) -> io::Result<T> {
    let _mutation = note_mutation();
    let Ok((_lock, all)) = storage::locked_vaults(file) else {
        return publish(false);
    };
    let enabled = owner(&all, path).is_some_and(|v| {
        path.strip_prefix(&v.path)
            .is_ok_and(|rel| participation(&all, v.id, rel) == Participation::Enabled)
    });
    publish(enabled)
}

/// Keep registry and note mutations ordered like scope activation. None means
/// the caller must ask for consent, without moving anything. Recheck on retry.
pub fn guarded_move<T>(
    file: &Path,
    from: &Path,
    to: &Path,
    consent: bool,
    apply: impl FnOnce() -> io::Result<T>,
) -> io::Result<Option<T>> {
    let _mutation = note_mutation();
    let (_lock, all) = storage::locked_vaults(file)?;
    if [from, to]
        .iter()
        .any(|p| owner(&all, p).is_none_or(Vault::blocked))
    {
        return Err(io::Error::other(
            "No se pudo verificar la privacidad del traslado. Revisa el registro de bóvedas.",
        ));
    }
    if !consent && restricted(&all, from) && !restricted(&all, to) {
        return Ok(None);
    }
    apply().map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_respect_components_ancestors_and_nested_roots() -> Result<()> {
        use Participation::*;
        let dir = tempfile::tempdir()?;
        let mut a = Vault::new(dir.path().join("A"), Scope::Global);
        let b = Vault::new(a.path.join("privada/cliente"), Scope::Isolated);
        a.excluded = vec![
            "privada".into(),
            "privada/sub".into(),
            "privada/sub/a.md".into(),
        ];
        let state = |v: &Vault, p: &str| participation(&[v.clone(), b.clone()], v.id, Path::new(p));
        assert_eq!(state(&a, "privadas/a.md"), Enabled);
        assert_eq!(state(&a, "privada/sub/a.md"), Explicit);
        a.excluded.pop();
        assert_eq!(
            state(&a, "privada/sub/a.md"),
            Inherited("privada/sub".into())
        );
        assert_eq!(state(&a, "privada/futura.md"), Inherited("privada".into()));
        assert_eq!(state(&a, "privada/cliente/a.md"), Nested);
        assert_eq!(
            participation(&[a, b.clone()], b.id, Path::new("a.md")),
            Enabled
        );
        Ok(())
    }
}

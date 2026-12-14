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

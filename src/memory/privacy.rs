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
            "No se pudo verificar la privacidad del traslado. Revisa el registro de ramas.",
        ));
    }
    if !consent && restricted(&all, from) && !restricted(&all, to) {
        return Ok(None);
    }
    apply().map(Some)
}

/// Lo que queda de `path` por debajo de la carpeta `dir`, si está dentro o es ella. Compara
/// carpetas del disco y no nombres, como `rule`: en Windows «privado» y «Privado» son la misma.
fn below<'a>(root: &Path, path: &'a Path, dir: &Path) -> Option<&'a Path> {
    path.ancestors()
        .take_while(|up| !up.as_os_str().is_empty())
        .find(|up| same(&root.join(up), dir))
        .and_then(|up| path.strip_prefix(up).ok())
}

/// Borra (sin `to`) o mueve una carpeta entera dentro de su rama. Las exclusiones propias de la
/// carpeta y de lo que lleva dentro viajan con ella. `None` si hace falta permiso: dependía de
/// la exclusión de una carpeta superior que ya no la cubriría.
pub fn guarded_folder<T>(
    file: &Path,
    from: &Path,
    to: Option<&Path>,
    consent: bool,
    apply: impl FnOnce() -> io::Result<T>,
) -> io::Result<Option<T>> {
    let _mutation = note_mutation();
    let (_lock, all) = storage::locked_vaults(file)?;
    if (all.iter()).any(|v| below(Path::new(""), &v.path, from).is_some()) {
        return Err(io::Error::other(
            "Dentro hay otra rama registrada. Quítala antes en «Administrar ramas».",
        ));
    }
    let lost = || {
        io::Error::other(
            "No se pudo verificar la privacidad de la carpeta. Revisa el registro de ramas.",
        )
    };
    let home = owner(&all, from)
        .filter(|v| !v.blocked())
        .ok_or_else(lost)?;
    let Some(to) = to else {
        return apply().map(Some);
    };
    if owner(&all, to).is_none_or(|v| v.id != home.id) {
        return Err(lost());
    }
    let local = |path: &Path| path.strip_prefix(&home.path).map(Path::to_owned);
    let (old, new) = (
        local(from).map_err(io::Error::other)?,
        local(to).map_err(io::Error::other)?,
    );
    if !consent
        && matches!(rule(home, &old, &all), Participation::Inherited(_))
        && !restricted(&all, to)
    {
        return Ok(None);
    }
    let carried: Vec<PathBuf> = home
        .excluded
        .iter()
        .map(|r| match below(&home.path, r, from) {
            Some(rest) if rest.as_os_str().is_empty() => new.clone(),
            Some(rest) => new.join(rest),
            None => r.clone(),
        })
        .collect();
    if carried == home.excluded {
        return apply().map(Some);
    }
    // Las dos rutas a la vez mientras se mueve: en ningún momento queda algo sin proteger.
    let mut both = home.excluded.clone();
    both.extend(
        carried
            .iter()
            .filter(|r| !home.excluded.contains(r))
            .cloned(),
    );
    storage::write_rules(file, home.id, both)?;
    let done = apply();
    let rules = if done.is_ok() {
        carried
    } else {
        home.excluded.clone()
    };
    // Si no se pudieran limpiar, las de sobra no apuntan a nada.
    storage::write_rules(file, home.id, rules).ok();
    done.map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_folder_keeps_its_exclusions() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("vaults.json");
        let root = dir.path().join("Rama");
        std::fs::create_dir_all(root.join("a/b"))?;
        std::fs::create_dir_all(root.join("c"))?;
        let vault = Vault::new(root.clone(), Scope::Global);
        storage::register(&file, &vault)?;
        storage::set_excluded(&file, vault.id, Path::new("a/b/x.md"), true)?;
        let (from, to) = (root.join("a/b"), root.join("c/b"));
        let rename = || std::fs::rename(&from, &to);
        assert!(guarded_folder(&file, &from, Some(&to), false, rename)?.is_some());
        let rules = |all: Vec<Vault>| all[0].excluded.clone();
        assert_eq!(rules(storage::load(&file)?), [PathBuf::from("c/b/x.md")]);
        // Un fallo deja las reglas como estaban.
        let failed = || Err::<(), _>(io::Error::other("en uso"));
        assert!(guarded_folder(&file, &to, Some(&from), false, failed).is_err());
        assert_eq!(rules(storage::load(&file)?), [PathBuf::from("c/b/x.md")]);
        // Lo que protegía la carpeta de arriba pide permiso para salir de ella.
        storage::set_excluded(&file, vault.id, Path::new("c"), true)?;
        assert!(guarded_folder(&file, &to, Some(&from), false, || Ok(()))?.is_none());
        // Una rama dentro de la carpeta no se toca.
        storage::register(&file, &Vault::new(to.clone(), Scope::Global))?;
        assert!(guarded_folder(&file, &to, None, false, || Ok(())).is_err());
        Ok(())
    }
    #[test]
    #[cfg(windows)]
    fn a_moved_folder_keeps_exclusions_written_with_other_case() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("vaults.json");
        let root = dir.path().join("Rama");
        std::fs::create_dir_all(root.join("Privado/Diario"))?;
        std::fs::create_dir_all(root.join("Otra"))?;
        let vault = Vault::new(root.clone(), Scope::Global);
        storage::register(&file, &vault)?;
        for rule in ["otra", "privado/diario"] {
            storage::set_excluded(&file, vault.id, Path::new(rule), true)?;
        }
        let (from, to) = (root.join("Privado"), root.join("Nueva"));
        let rename = || std::fs::rename(&from, &to);
        assert!(guarded_folder(&file, &from, Some(&to), false, rename)?.is_some());
        let mut rules = storage::load(&file)?[0].excluded.clone();
        rules.sort();
        assert_eq!(rules, [Path::new("Nueva/diario"), Path::new("otra")]);
        // Tampoco se mueve una rama registrada con otras mayúsculas.
        storage::register(&file, &Vault::new(root.join("NUEVA"), Scope::Global))?;
        assert!(guarded_folder(&file, &to, None, false, || Ok(())).is_err());
        Ok(())
    }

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

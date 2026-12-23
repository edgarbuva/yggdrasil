use super::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    #[default]
    Global,
    Isolated,
}

impl Scope {
    pub fn label(self) -> &'static str {
        match self {
            Self::Global => "Global",
            Self::Isolated => "Aislado",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vault {
    pub id: Uuid,
    pub path: PathBuf,
    // Preserve unknown values when updating unrelated records.
    #[serde(default)]
    memory_scope: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<Scope>,
    #[serde(default, skip_serializing_if = "is_initial")]
    pub(crate) scope_version: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) excluded: Vec<PathBuf>,
    /// Nombre que se enseña en la barra lateral. Sin él, el de la carpeta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Un emoji propio de la bóveda.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(flatten)]
    extra: serde_json::Map<String, Value>,
    #[serde(skip)]
    problem: Option<&'static str>,
}

fn is_initial(version: &u64) -> bool {
    *version == 0
}

impl Vault {
    pub fn exclusions(&self) -> &[PathBuf] {
        &self.excluded
    }
    pub fn revoke(&mut self) {
        self.problem = Some("Fuera del registro");
    }
    pub fn new(path: PathBuf, scope: Scope) -> Self {
        Self {
            path,
            id: Uuid::new_v4(),
            memory_scope: serde_json::json!(scope),
            destination: None,
            scope_version: 0,
            excluded: vec![],
            title: None,
            icon: None,
            extra: Default::default(),
            problem: None,
        }
    }
    /// El nombre que se enseña: el propio o el de la carpeta.
    pub fn name(&self) -> String {
        self.title.clone().unwrap_or_else(|| {
            self.path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
    }
    pub fn pending_at(path: PathBuf) -> Self {
        Self {
            memory_scope: Value::Null,
            ..Self::new(path, Scope::Global)
        }
    }
    pub fn pending(&self) -> bool {
        self.problem.is_none() && self.memory_scope.is_null()
    }
    pub fn label(&self) -> &'static str {
        if let Some(issue) = self.problem {
            return issue;
        }
        if self.pending() {
            return "Contexto pendiente";
        }
        if self.destination.is_some() {
            return "Cambio pendiente · memoria suspendida";
        }
        self.scope().map_or("Contexto inválido", Scope::label)
    }
    pub fn blocked(&self) -> bool {
        self.problem.is_some()
    }
    pub fn scope(&self) -> Option<Scope> {
        if self.problem.is_some() {
            return None;
        }
        match self.memory_scope.as_str()? {
            "global" => Some(Scope::Global),
            "isolated" => Some(Scope::Isolated),
            _ => None,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Registry {
    version: u32,
    vaults: Vec<Vault>,
    #[serde(flatten)]
    extra: serde_json::Map<String, Value>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            version: 1,
            vaults: vec![],
            extra: Default::default(),
        }
    }
}

// A successful canonical lookup also folds aliases across parent components.
// Unreachable paths retain their original spelling and identity.
fn path_key(path: &Path) -> PathBuf {
    let resolved = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    #[cfg(windows)]
    let resolved = PathBuf::from(resolved.to_string_lossy().to_lowercase());
    resolved
}

impl Registry {
    fn validate(&mut self) -> io::Result<()> {
        if self.version != 1 {
            return Err(io::Error::other("Versión de registro incompatible."));
        }
        let mut ids = HashMap::new();
        let mut keys = HashMap::new();
        let mut paths = Vec::new();
        for v in &self.vaults {
            if !v.path.is_absolute() || v.path.file_name().is_none() {
                return Err(io::Error::other("Ruta inválida en el registro."));
            }
            *ids.entry(v.id).or_insert(0) += 1;
            let key = path_key(&v.path);
            *keys.entry(key.clone()).or_insert(0) += 1;
            paths.push(key);
        }
        for (v, key) in self.vaults.iter_mut().zip(paths) {
            v.problem = None;
            v.problem = if v.id.is_nil() {
                Some("UUID inválido")
            } else if ids[&v.id] > 1 {
                Some("UUID duplicado")
            } else if keys[&key] > 1 {
                Some("Ruta duplicada")
            } else if !v.pending() && v.scope().is_none() {
                Some("Contexto inválido")
            } else {
                None
            };
        }
        Ok(())
    }
    // Caller holds the registry lock across detection, migration and replacement.
    fn read(file: &Path) -> io::Result<Self> {
        let bytes = match fs::read(file) {
            Ok(bytes) if !bytes.is_empty() => bytes,
            Ok(_) => return Ok(Self::default()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let value: Value = serde_json::from_slice(&bytes)?;
        if !value.is_array() {
            let mut registry: Self = serde_json::from_value(value)?;
            registry.validate()?;
            return Ok(registry);
        }
        let mut registry = Self::default();
        let mut seen = HashSet::new();
        for path in serde_json::from_value::<Vec<PathBuf>>(value)? {
            if seen.insert(path_key(&path)) {
                registry.vaults.push(Vault::pending_at(path));
            }
        }
        registry.save(file)?;
        Ok(registry)
    }
    fn save(&mut self, file: &Path) -> io::Result<()> {
        self.validate()?;
        prepare(file, self)?.persist(file)?;
        crate::memory::confirmed(crate::memory::Change::Registry);
        Ok(())
    }
}

pub(crate) fn locked_vaults(file: &Path) -> io::Result<(fs::File, Vec<Vault>)> {
    let lock = lock_registry(file)?;
    Ok((lock, Registry::read(file)?.vaults))
}

/// Cambia las exclusiones de una rama. Quien llama tiene ya el candado de `locked_vaults`.
pub(crate) fn write_rules(file: &Path, id: Uuid, rules: Vec<PathBuf>) -> io::Result<()> {
    let mut data = Registry::read(file)?;
    let entry = data
        .vaults
        .iter_mut()
        .find(|v| v.id == id)
        .ok_or_else(|| io::Error::other("Rama no disponible"))?;
    entry.excluded = rules;
    data.validate()?;
    prepare(file, &data)?.persist(file)?;
    Ok(())
}

pub(crate) fn set_excluded(
    file: &Path,
    id: Uuid,
    path: &Path,
    exclude: bool,
) -> io::Result<Vec<Vault>> {
    let _lock = lock_registry(file)?;
    let mut data = Registry::read(file)?;
    use crate::memory::{Participation, participation};
    if exclude
        && !matches!(
            participation(&data.vaults, id, path),
            Participation::Enabled | Participation::Explicit | Participation::Inherited(_)
        )
    {
        return Err(io::Error::other(
            "La fuente no pertenece a una rama activa.",
        ));
    }
    let entry = data
        .vaults
        .iter_mut()
        .find(|v| v.id == id && v.destination.is_none() && v.scope().is_some())
        .ok_or_else(|| io::Error::other("Rama no autorizada"))?;
    entry.excluded.retain(|p| p != path);
    if exclude {
        entry.excluded.push(path.to_owned());
    }
    // The exclusion job schedules its own targeted refresh after publication.
    data.validate()?;
    prepare(file, &data)?.persist(file)?;
    Ok(data.vaults)
}

pub fn load(file: &Path) -> io::Result<Vec<Vault>> {
    let _lock = lock_registry(file)?;
    Ok(Registry::read(file)?.vaults)
}

// Memory consumers must resolve against the current registry, never a cached session.
pub fn authorized_scope(vaults: &[Vault], id: Uuid) -> Option<Scope> {
    let mut matches = vaults.iter().filter(|v| v.id == id);
    let first = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    if first.destination.is_some() {
        return None;
    }
    first.scope()
}

// Changes of scope manage their own indexes. A full registry scan would
// unnecessarily rebuild other vaults and could remove the suspended source.
pub(crate) fn begin_change(file: &Path, expected: &Vault, destination: Scope) -> io::Result<Vault> {
    let _lock = lock_registry(file)?;
    let mut data = Registry::read(file)?;
    let entry = data
        .vaults
        .iter_mut()
        .find(|v| v.id == expected.id && v.path == expected.path && v.scope().is_some())
        .ok_or_else(|| io::Error::other("Rama no disponible"))?;
    if entry.destination.is_some() {
        if entry != expected || entry.destination != Some(destination) {
            return Err(io::Error::other(
                "Ya existe un cambio pendiente para esta rama.",
            ));
        }
        return Ok(entry.clone());
    }
    if entry != expected {
        return Err(io::Error::other(
            "El registro cambió. Abre de nuevo el administrador.",
        ));
    }
    if entry.scope() == Some(destination) {
        return Ok(entry.clone());
    }
    entry.destination = Some(destination);
    entry.scope_version = entry
        .scope_version
        .checked_add(1)
        .ok_or_else(|| io::Error::other("Versión agotada"))?;
    let updated = entry.clone();
    prepare(file, &data)?.persist(file)?;
    Ok(updated)
}

pub(crate) fn finish_change(file: &Path, expected: &Vault, snapshot: &[Vault]) -> io::Result<()> {
    let _lock = lock_registry(file)?;
    let mut data = Registry::read(file)?;
    // Nested roots also determine which notes belong to this vault.
    let nested = |v: &&Vault| v.path.starts_with(&expected.path);
    if !data
        .vaults
        .iter()
        .filter(nested)
        .map(|v| (&v.path, v.id))
        .eq(snapshot.iter().filter(nested).map(|v| (&v.path, v.id)))
    {
        return Err(io::Error::other(
            "El registro cambió durante la reconstrucción",
        ));
    }
    let v = data
        .vaults
        .iter_mut()
        .find(|v| *v == expected && v.destination.is_some())
        .ok_or_else(|| io::Error::other("Cambio obsoleto"))?;
    v.memory_scope = serde_json::json!(v.destination.take());
    prepare(file, &data)?.persist(file)?;
    Ok(())
}

pub fn register(file: &Path, vault: &Vault) -> io::Result<Vec<Vault>> {
    let _lock = lock_registry(file)?;
    let mut data = Registry::read(file)?;
    let key = path_key(&vault.path);
    if data.vaults.iter().any(|v| {
        path_key(&v.path) == key || same_file::is_same_file(&vault.path, &v.path).unwrap_or(false)
    }) {
        return Ok(data.vaults);
    }
    if vault.id.is_nil() || data.vaults.iter().any(|v| v.id == vault.id) {
        return Err(io::Error::other("UUID de rama inválido o duplicado."));
    }
    data.vaults.push(vault.clone());
    data.save(file)?;
    Ok(data.vaults)
}

pub fn confirm_scope(file: &Path, vault: &Vault, scope: Scope) -> io::Result<Vault> {
    let _lock = lock_registry(file)?;
    let mut data = Registry::read(file)?;
    let current = authorized_scope(&data.vaults, vault.id);
    let entry = data
        .vaults
        .iter_mut()
        .find(|v| v.id == vault.id && v.path == vault.path)
        .ok_or_else(|| io::Error::other("La rama ya no está registrada."))?;
    if !entry.pending() {
        if current == Some(scope) {
            return Ok(entry.clone());
        }
        return Err(io::Error::other(
            "El registro cambió. Vuelve a abrir la rama.",
        ));
    }
    entry.memory_scope = serde_json::json!(scope);
    let updated = entry.clone();
    data.save(file)?;
    Ok(updated)
}

/// Nombre e icono propios de una bóveda. Vacío o `None` vuelve al de la carpeta o lo quita.
pub fn set_look(
    file: &Path,
    path: &Path,
    title: Option<&str>,
    icon: Option<&str>,
) -> io::Result<Vec<Vault>> {
    let title = title.map(str::trim).filter(|t| !t.is_empty());
    let icon = icon.map(str::trim).filter(|i| !i.is_empty());
    if title.is_some_and(|t| t.chars().count() > 60) {
        return Err(io::Error::other("El nombre no puede pasar de 60 letras."));
    }
    // Quien llama comprueba que sea un emoji; aquí solo se descarta lo que no puede serlo.
    if icon.is_some_and(|i| i.chars().count() > 10 || i.chars().any(|c| c.is_ascii_alphanumeric()))
    {
        return Err(io::Error::other("El icono tiene que ser un solo emoji."));
    }
    let _lock = lock_registry(file)?;
    let mut data = Registry::read(file)?;
    let key = path_key(path);
    let entry = data
        .vaults
        .iter_mut()
        .find(|v| v.path == path || path_key(&v.path) == key)
        .ok_or_else(|| io::Error::other("La rama ya no está registrada."))?;
    let folder = entry
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    entry.title = title
        .filter(|t| folder.as_deref() != Some(*t))
        .map(str::to_owned);
    entry.icon = icon.map(str::to_owned);
    // Solo cambia cómo se ve: no hace falta avisar a la memoria.
    data.validate()?;
    prepare(file, &data)?.persist(file)?;
    Ok(data.vaults)
}

pub fn forget(file: &Path, path: &Path) -> io::Result<Vec<Vault>> {
    let _lock = lock_registry(file)?;
    let mut data = Registry::read(file)?;
    data.vaults.retain(|v| v.path != path);
    data.save(file)?;
    Ok(data.vaults)
}
pub enum RegistryUpdate {
    Saved(Vec<Vault>),
    Pending(PathBuf, io::Error),
}

pub fn rename(file: &Path, old: &Path, name: &str, retry: bool) -> io::Result<RegistryUpdate> {
    if !valid(name) {
        return Err(io::Error::other("Escribe un nombre de carpeta válido."));
    }
    let new = old.with_file_name(name);
    let _lock = lock_registry(file)?;
    let mut data = Registry::read(file)?;
    let paths = &mut data.vaults;
    if !paths.iter().any(|p| p.path == old) {
        return Err(io::Error::other("La rama ya no está registrada."));
    }
    if old == new {
        return Ok(RegistryUpdate::Saved(data.vaults));
    }
    if paths.iter().any(|p| p.path.starts_with(&new)) || (!retry && new.try_exists()?) {
        return Err(io::Error::other(
            "El destino ya está ocupado. Elige otro nombre.",
        ));
    }
    let source = if retry { &new } else { old };
    if !fs::symlink_metadata(source)?.is_dir() || file.starts_with(source) {
        return Err(io::Error::other("La carpeta no se puede renombrar."));
    }
    for vault in paths {
        let path = &mut vault.path;
        if let Ok(rest) = path.strip_prefix(old) {
            *path = if rest.as_os_str().is_empty() {
                new.clone()
            } else {
                new.join(rest)
            };
        }
    }
    // Stage the registry before moving anything on disk.
    let temp = prepare(file, &data)?;
    if !retry {
        move_exclusive(old, &new)?;
    }
    match temp.persist(file) {
        Ok(_) => {
            crate::memory::confirmed(crate::memory::Change::Registry);
            Ok(RegistryUpdate::Saved(data.vaults))
        }
        Err(e) => Ok(RegistryUpdate::Pending(new, e.error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vault_keeps_its_own_name_and_icon() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("vaults.json");
        let folder = dir.path().join("Notas");
        fs::create_dir(&folder)?;
        register(&file, &Vault::new(folder.clone(), Scope::Global))?;
        let vaults = set_look(&file, &folder, Some(" Bitácora "), Some("🌋"))?;
        assert_eq!(vaults[0].name(), "Bitácora");
        assert_eq!(vaults[0].icon.as_deref(), Some("🌋"));
        assert_eq!(load(&file)?[0].name(), "Bitácora");
        assert!(set_look(&file, &folder, None, Some("no")).is_err());
        assert!(set_look(&file, &folder, Some(&"x".repeat(61)), None).is_err());
        // El nombre de la carpeta, o vacío, vuelve al de la carpeta.
        let vaults = set_look(&file, &folder, Some("Notas"), None)?;
        assert_eq!(
            (vaults[0].title.as_ref(), vaults[0].icon.as_ref()),
            (None, None)
        );
        assert_eq!(vaults[0].name(), "Notas");
        assert!(set_look(&file, &dir.path().join("otra"), None, None).is_err());
        Ok(())
    }

    #[test]
    fn legacy_migration_is_atomic_and_defers_publication() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("vaults.json");
        let folder = dir.path().join("Notas");
        let missing = dir.path().join("Otra/Notas");
        fs::create_dir(&folder)?;
        let previous = serde_json::to_vec(&[&folder, &missing])?;
        fs::write(&file, &previous)?;
        // Interrupt before the atomic replacement. The old file remains readable.
        let staged = prepare(&file, &Registry::default())?;
        drop(staged);
        assert_eq!(fs::read(&file)?, previous);
        let records = load(&file)?;
        assert_eq!(records.len(), 2);
        assert_eq!(records[1].path, missing);
        assert_ne!(records[0].id, records[1].id);
        for v in &records {
            assert!(v.pending());
            assert_eq!(v.id.get_version_num(), 4);
            assert_eq!(authorized_scope(&records, v.id), None);
        }
        let original = fs::read(&file)?;
        assert_eq!(load(&file)?[0].id, records[0].id);
        assert_eq!(fs::read(&file)?, original);
        let updated = confirm_scope(&file, &records[0], Scope::Isolated)?;
        assert_eq!(updated.id, records[0].id);
        assert!(!updated.pending());
        assert_eq!(
            authorized_scope(&load(&file)?, updated.id),
            Some(Scope::Isolated)
        );
        assert!(confirm_scope(&file, &records[0], Scope::Global).is_err());
        assert_eq!(load(&file)?[1].id, records[1].id);
        Ok(())
    }

    #[test]
    fn failed_registration_retries_once_and_preserves_identity() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("vaults.json");
        let folder = super::super::create(dir.path(), "Trabajo")?;
        let v = Vault::new(folder.clone(), Scope::Isolated);
        fs::write(&file, "invalid")?;
        assert!(register(&file, &v).is_err());
        assert_eq!(fs::read_to_string(&file)?, "invalid");
        fs::write(&file, "[]")?;
        register(&file, &v)?;
        register(&file, &v)?;
        let repeated = register(&file, &Vault::new(folder.clone(), Scope::Global))?;
        assert_eq!(repeated.len(), 1);
        assert_eq!(authorized_scope(&repeated, v.id), Some(Scope::Isolated));
        #[cfg(unix)]
        {
            let alias = dir.path().join("alias");
            std::os::unix::fs::symlink(&folder, &alias)?;
            assert_eq!(register(&file, &Vault::new(alias, Scope::Global))?.len(), 1);
        }
        rename(&file, &folder, "Nuevo", false)?;
        let moved = load(&file)?;
        assert_eq!(moved[0].id, v.id);
        assert_eq!(moved[0].scope(), Some(Scope::Isolated));
        let removed = forget(&file, &moved[0].path)?;
        assert_eq!(authorized_scope(&removed, v.id), None);
        assert!(moved[0].path.is_dir());
        let fresh = Vault::new(moved[0].path.clone(), Scope::Global);
        let registered = register(&file, &fresh)?;
        assert_ne!(v.id, registered[0].id);
        assert_eq!(authorized_scope(&registered, v.id), None);
        Ok(())
    }

    #[test]
    fn duplicate_ids_and_unknown_scopes_are_isolated() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("vaults.json");
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let c = Uuid::new_v4();
        let doc = serde_json::json!({"version":1,"other":42,"vaults":[
            {"id":a,"path":dir.path().join("A"),"memory_scope":"global"},
            {"id":a,"path":dir.path().join("B"),"memory_scope":"isolated"},
            {"id":b,"path":dir.path().join("C"),"memory_scope":"unknown","keep":1},
            {"id":c,"path":dir.path().join("D"),"memory_scope":"global"}
        ]});
        fs::write(&file, serde_json::to_vec(&doc)?)?;
        let data = load(&file)?;
        assert!(data[..3].iter().all(Vault::blocked));
        assert_eq!(authorized_scope(&data, a), None);
        assert_eq!(authorized_scope(&data, b), None);
        assert_eq!(authorized_scope(&data, c), Some(Scope::Global));
        forget(&file, &data[3].path)?;
        let saved: Value = serde_json::from_slice(&fs::read(&file)?)?;
        assert_eq!(saved["other"], 42);
        assert_eq!(saved["vaults"][2], doc["vaults"][2]);
        Ok(())
    }
}

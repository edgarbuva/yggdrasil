//! Qué puede hacer una IA conectada. De fábrica, nada.
use crate::storage;
use serde_json::{Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const KEY: &str = "ai";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    None,
    Read,
    Write,
}

impl Level {
    fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Read => "read",
            Self::Write => "write",
        }
    }
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Access {
    pub enabled: bool,
    /// Permite enviar notas a la papelera.
    pub delete: bool,
    /// Carpeta donde puede crear bóvedas. Sin ella, no puede.
    pub home: Option<PathBuf>,
    pub memory: Option<PathBuf>,
    /// Claude Code guarda un resumen de cada sesión en la rama de memoria y lo lee al empezar.
    pub sessions: bool,
    vaults: Vec<(PathBuf, Level)>,
}

impl Access {
    pub fn load(data: &Path) -> Self {
        Self::parse(&storage::setting_in(data, KEY).unwrap_or_default())
    }

    /// Lo que no se entienda cuenta como no concedido.
    fn parse(value: &Value) -> Self {
        let flag = |key: &str| value[key].as_bool().unwrap_or_default();
        let path = |key: &str| value[key].as_str().map(PathBuf::from);
        let vaults = value["vaults"].as_object().into_iter().flatten();
        Self {
            enabled: flag("enabled"),
            delete: flag("delete"),
            home: path("home"),
            memory: path("memory"),
            sessions: flag("sessions"),
            vaults: vaults
                .filter_map(|(path, level)| {
                    let level = [Level::Read, Level::Write]
                        .into_iter()
                        .find(|l| level.as_str() == Some(l.key()))?;
                    Some((path.into(), level))
                })
                .collect(),
        }
    }

    fn json(&self) -> Value {
        let vaults: serde_json::Map<_, _> = self
            .vaults
            .iter()
            .filter_map(|(path, level)| Some((path.to_str()?.to_owned(), level.key().into())))
            .collect();
        json!({
            "enabled": self.enabled,
            "delete": self.delete,
            "home": self.home,
            "memory": self.memory,
            "sessions": self.sessions,
            "vaults": vaults,
        })
    }

    /// Cambia los permisos partiendo de los que haya ahora en el disco.
    pub fn change(data: &Path, edit: impl FnOnce(&mut Self)) -> io::Result<Self> {
        let mut now = Self::default();
        storage::revise(data, KEY, |value| {
            now = Self::parse(&value);
            edit(&mut now);
            now.json()
        })?;
        Ok(now)
    }

    pub fn level(&self, vault: &Path) -> Level {
        self.vaults
            .iter()
            .find(|(path, _)| path == vault)
            .map_or(Level::None, |(_, level)| *level)
    }

    pub fn set(&mut self, vault: &Path, level: Level) {
        self.vaults.retain(|(path, _)| path != vault);
        if level != Level::None {
            self.vaults.push((vault.to_owned(), level));
        }
    }
}

const INDEX: &str = "---\nicon: 🧠\ncover: degradado-aurora\n---\nPunto de partida de la memoria. Cada línea enlaza una hoja y resume lo que hay en ella.\n\n## Preferencias\n\n## Proyectos\n\n## Personas\n\n## Referencias\n";
pub const INDEX_NAME: &str = "Índice.md";

/// Crea una bóveda en la carpeta permitida, la registra y da acceso a ella.
pub fn create_vault(data: &Path, name: &str, memory: bool) -> io::Result<PathBuf> {
    let access = Access::load(data);
    let home = access.home.ok_or_else(|| {
        io::Error::other("Falta elegir en Configuración la carpeta donde se pueden crear ramas.")
    })?;
    if memory && access.memory.is_some_and(|path| path.is_dir()) {
        return Err(io::Error::other("Ya hay una rama de memoria."));
    }
    let root = storage::create(&home, name.trim()).map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            io::Error::new(e.kind(), "Ya existe una carpeta con ese nombre.")
        } else {
            e
        }
    })?;
    // La carpeta de sistema de las plantillas nace con la bóveda.
    crate::journal::ensure_template_dir(&root)?;
    if memory {
        for folder in ["Preferencias", "Proyectos", "Personas", "Referencias"] {
            fs::create_dir(root.join(folder))?;
        }
        fs::write(root.join(INDEX_NAME), INDEX)?;
    }
    let vault = storage::Vault::new(root.clone(), storage::Scope::Global);
    let root = storage::register(&storage::registry_in(data), &vault)?
        .into_iter()
        .find(|v| v.id == vault.id || same_file::is_same_file(&v.path, &root).unwrap_or(false))
        .ok_or_else(|| io::Error::other("No se pudo verificar la rama registrada."))?
        .path;
    Access::change(data, |access| {
        access.set(&root, Level::Write);
        if memory {
            access.memory = Some(root.clone());
        }
    })?;
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_granted_by_default() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        assert_eq!(Access::load(dir.path()), Access::default());
        let odd = json!({ "enabled": "sí", "delete": 1, "vaults": { "a": "todo", "b": "read" } });
        let access = Access::parse(&odd);
        assert!(!access.enabled && !access.delete);
        assert_eq!(access.level(Path::new("a")), Level::None);
        assert_eq!(access.level(Path::new("b")), Level::Read);
        Ok(())
    }

    #[test]
    fn changes_survive_and_keep_other_settings() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        storage::revise(dir.path(), "theme", |_| "dark".into())?;
        let saved = Access::change(dir.path(), |access| {
            access.enabled = true;
            access.home = Some(dir.path().to_owned());
            access.set(Path::new("x"), Level::Read);
            access.set(Path::new("x"), Level::Write);
        })?;
        assert_eq!(Access::load(dir.path()), saved);
        assert_eq!(saved.level(Path::new("x")), Level::Write);
        assert_eq!(
            storage::setting_in(dir.path(), "theme"),
            Some("dark".into())
        );
        Ok(())
    }

    #[test]
    fn memory_vault_is_ready_to_use_and_unique() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        assert!(create_vault(dir.path(), "Memoria", true).is_err());
        Access::change(dir.path(), |a| a.home = Some(dir.path().to_owned()))?;
        let root = create_vault(dir.path(), "Memoria", true)?;
        assert!(root.join(INDEX_NAME).is_file());
        assert!(crate::journal::template_dir(&root).is_dir());
        let access = Access::load(dir.path());
        assert_eq!(access.level(&root), Level::Write);
        assert_eq!(access.memory.as_ref(), Some(&root));
        assert_eq!(
            storage::registered_paths(&storage::registry_in(dir.path()))?,
            std::slice::from_ref(&root)
        );
        assert!(create_vault(dir.path(), "Otra", true).is_err());
        assert!(create_vault(dir.path(), "../fuera", false).is_err());
        assert!(create_vault(dir.path(), "Memoria", false).is_err());
        Ok(())
    }
}

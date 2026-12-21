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
/// Las carpetas de la memoria, con su apartado del mismo nombre en el índice.
const SECTIONS: [&str; 4] = ["Preferencias", "Proyectos", "Personas", "Referencias"];
/// Versión de la estructura de la rama de memoria. Cuando cambie, sube el número y añade su
/// paso en `upgrade_memory`: así una memoria de cualquier versión anterior se pone al día
/// sin perder nada.
pub const MEMORY_LAYOUT: u64 = 1;
/// Dónde guarda la rama la versión de su estructura, junto a la otra configuración de la rama.
const LAYOUT_FILE: &str = "memory.json";

/// Crea una bóveda en la carpeta permitida, la registra y da acceso a ella. Es lo que puede
/// pedir la IA: nunca adopta una carpeta que ya exista, porque así se daría acceso a sí misma.
pub fn create_vault(data: &Path, name: &str, memory: bool) -> io::Result<PathBuf> {
    create(data, name, memory, false).map(|made| made.root)
}

/// Lo que pasó al crear una rama: si ya existía y se adoptó, y lo que se cambió en ella.
#[derive(Debug)]
pub struct Made {
    pub root: PathBuf,
    pub adopted: bool,
    pub changes: Vec<String>,
}

impl Made {
    /// El aviso para la persona.
    pub fn message(&self) -> String {
        let name = self
            .root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        match (self.adopted, self.changes.is_empty()) {
            (false, _) => format!("Rama «{name}» creada, con permiso para la IA."),
            (true, true) => format!("Se adoptó la rama «{name}» que ya tenías, tal como estaba."),
            (true, false) => format!(
                "Se adoptó la rama «{name}» que ya tenías y se puso al día: {}.",
                self.changes.join(", ")
            ),
        }
    }
}

/// Como `create_vault`, pero con `adopt` una memoria que ya existe en esa carpeta (de otra
/// versión, o de una instalación anterior) se adopta y se pone al día en lugar de rechazarse.
/// `adopt` solo lo pone la persona desde Configuración, nunca la IA.
pub fn create(data: &Path, name: &str, memory: bool, adopt: bool) -> io::Result<Made> {
    let access = Access::load(data);
    let home = access.home.ok_or_else(|| {
        io::Error::other("Falta elegir en Configuración la carpeta donde se pueden crear ramas.")
    })?;
    if memory && access.memory.is_some_and(|path| path.is_dir()) {
        return Err(io::Error::other("Ya hay una rama de memoria."));
    }
    let name = name.trim();
    let existing = home.join(name);
    let adopted = adopt && memory && storage::valid(name) && existing.is_dir();
    let root = if adopted {
        if !looks_like_memory(&existing)? {
            return Err(io::Error::other(format!(
                "Ya existe una carpeta «{name}» que no parece una memoria. Renómbrala o \
                 muévela, y vuelve a intentarlo."
            )));
        }
        existing.canonicalize()?
    } else {
        storage::create(&home, name).map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                io::Error::new(e.kind(), "Ya existe una carpeta con ese nombre.")
            } else {
                e
            }
        })?
    };
    // La carpeta de sistema de las plantillas nace con la bóveda.
    crate::journal::ensure_template_dir(&root)?;
    let changes = if memory {
        let changes = upgrade_memory(&root)?;
        // Una memoria nueva no tiene nada que contar: todo es de estreno.
        if adopted { changes } else { Vec::new() }
    } else {
        Vec::new()
    };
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
    Ok(Made {
        root,
        adopted,
        changes,
    })
}

/// Si en la carpeta de ramas hay una memoria de antes, sin registrar, que se puede adoptar.
pub fn found_memory(data: &Path, name: &str) -> bool {
    let access = Access::load(data);
    if access.memory.is_some_and(|path| path.is_dir()) {
        return false;
    }
    access
        .home
        .map(|home| home.join(name))
        .filter(|dir| dir.is_dir())
        .is_some_and(|dir| looks_like_memory(&dir).unwrap_or(false))
}

/// Si una carpeta que ya existe puede adoptarse como memoria: vacía, con la marca de
/// estructura, con el índice o con al menos dos de sus carpetas. Lo demás es de otra cosa
/// y no se toca.
fn looks_like_memory(root: &Path) -> io::Result<bool> {
    let mut entries = fs::read_dir(root)?
        .flatten()
        .filter(|e| e.file_name() != crate::journal::TEMPLATES_DIR[0]);
    if entries.next().is_none() {
        return Ok(true);
    }
    let folders = SECTIONS.iter().filter(|f| root.join(f).is_dir()).count();
    Ok(layout_file(root).is_file() || root.join(INDEX_NAME).is_file() || folders >= 2)
}

fn layout_file(root: &Path) -> PathBuf {
    root.join(crate::journal::TEMPLATES_DIR[0])
        .join(LAYOUT_FILE)
}

/// La versión de estructura de una memoria; 0 si es de antes de que se apuntara.
pub fn memory_layout(root: &Path) -> u64 {
    fs::read_to_string(layout_file(root))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value["layout"].as_u64())
        .unwrap_or(0)
}

/// Pone al día la estructura de una memoria, paso a paso desde su versión, sin borrar ni
/// sobrescribir nada de lo que haya escrito. Devuelve lo que cambió, para contarlo.
///
/// Cada paso solo corre una vez: si después se borra a propósito una carpeta, no vuelve.
/// Una memoria de una versión más nueva que esta app se deja como está.
pub fn upgrade_memory(root: &Path) -> io::Result<Vec<String>> {
    let from = memory_layout(root);
    if from >= MEMORY_LAYOUT {
        return Ok(Vec::new());
    }
    let mut changes = Vec::new();
    // Paso 1: la estructura de partida. Las carpetas y el índice que falten; al índice que ya
    // existe solo se le añaden, al final, los apartados que no tenga.
    if from < 1 {
        for folder in SECTIONS {
            let dir = root.join(folder);
            if !dir.exists() {
                fs::create_dir(&dir)?;
                changes.push(format!("carpeta «{folder}»"));
            }
        }
        let index = root.join(INDEX_NAME);
        match fs::read_to_string(&index) {
            Ok(text) => {
                let missing: Vec<&str> = SECTIONS
                    .into_iter()
                    .filter(|s| !text.lines().any(|l| l.trim() == format!("## {s}")))
                    .collect();
                if !missing.is_empty() {
                    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
                    let mut text = text.trim_end().to_owned();
                    for section in &missing {
                        text += &format!("{nl}{nl}## {section}");
                    }
                    text += nl;
                    fs::write(&index, text)?;
                    changes.push(format!("apartados del índice ({})", missing.join(", ")));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::write(&index, INDEX)?;
                changes.push(format!("«{INDEX_NAME}»"));
            }
            Err(e) => return Err(e),
        }
    }
    // Los pasos de versiones futuras van aquí: `if from < 2 { … }`.
    let file = layout_file(root);
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(&file, json!({ "layout": MEMORY_LAYOUT }).to_string())?;
    Ok(changes)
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
        assert_eq!(memory_layout(&root), MEMORY_LAYOUT);
        Ok(())
    }

    /// Una memoria de otra instalación, a medias y con hojas propias.
    #[test]
    fn an_existing_memory_is_adopted_and_brought_up_to_date() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        Access::change(&home, |a| a.home = Some(home.clone()))?;
        let old = home.join("Memoria");
        fs::create_dir_all(old.join("Proyectos"))?;
        fs::create_dir_all(old.join("Pruebas"))?;
        fs::write(old.join("Pruebas").join("Nota.md"), "mía")?;
        fs::write(
            old.join(INDEX_NAME),
            "Lo mío.\r\n\r\n## Proyectos\r\n- [[Drasil]]\r\n",
        )?;
        let made = create(&home, "Memoria", true, true)?;
        assert!(made.adopted);
        assert_eq!(made.root, old.canonicalize()?);
        assert!(
            made.message().contains("se puso al día"),
            "{}",
            made.message()
        );
        for folder in SECTIONS {
            assert!(old.join(folder).is_dir(), "falta {folder}");
        }
        assert_eq!(
            fs::read_to_string(old.join("Pruebas").join("Nota.md"))?,
            "mía"
        );
        let index = fs::read_to_string(old.join(INDEX_NAME))?;
        assert!(
            index.starts_with("Lo mío.\r\n\r\n## Proyectos\r\n- [[Drasil]]"),
            "{index}"
        );
        assert!(index.ends_with("## Referencias\r\n"), "{index:?}");
        assert_eq!(index.matches("## Proyectos").count(), 1);
        assert_eq!(Access::load(&home).memory.as_ref(), Some(&made.root));
        // Ya al día: otra pasada no cambia nada, aunque falte una carpeta borrada a propósito.
        fs::remove_dir(old.join("Personas"))?;
        assert!(upgrade_memory(&old)?.is_empty());
        assert!(!old.join("Personas").exists());
        Ok(())
    }

    #[test]
    fn a_folder_that_is_not_a_memory_is_left_alone() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        Access::change(&home, |a| a.home = Some(home.clone()))?;
        fs::create_dir_all(home.join("Memoria"))?;
        fs::write(home.join("Memoria").join("tesis.md"), "otra cosa")?;
        assert!(create(&home, "Memoria", true, true).is_err());
        assert!(!home.join("Memoria").join(INDEX_NAME).exists());
        assert_eq!(Access::load(&home).memory, None);
        Ok(())
    }

    /// La IA no puede darse acceso a una carpeta que ya existe haciéndola pasar por memoria.
    #[test]
    fn the_ai_never_adopts_an_existing_folder() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        Access::change(&home, |a| a.home = Some(home.clone()))?;
        let private = home.join("Privada");
        fs::create_dir_all(private.join("Proyectos"))?;
        fs::create_dir_all(private.join("Personas"))?;
        assert!(create_vault(&home, "Privada", true).is_err());
        assert_eq!(Access::load(&home).level(&private), Level::None);
        assert_eq!(Access::load(&home).memory, None);
        Ok(())
    }
}

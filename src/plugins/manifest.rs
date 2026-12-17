//! `plugin.json`: quién es el plugin, cómo se lanza, qué pide y dónde aparece.
//! Las claves van en inglés. Los campos desconocidos se ignoran, así un manifiesto
//! más nuevo, con huecos que esta versión no conoce, sigue cargando.

use super::{API_VERSION, version::Requirement};
use serde::Deserialize;
use serde_json::Value;
use std::path::{Component, Path};

/// Lo más que se lee de un `plugin.json`.
const MAX_MANIFEST: u64 = 1024 * 1024;

// Nombre, versión, autor y descripción se enseñan en Configuración › Plugins (tarea 13).
#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    pub yggdrasil: String,
    pub api: String,
    pub run: Run,
    #[serde(default)]
    pub permissions: Vec<Permission>,
    #[serde(default)]
    pub contributes: Contributes,
}

/// Programa y argumentos de cada sistema, relativos a la carpeta del plugin.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Run {
    pub windows: Option<Vec<String>>,
    pub macos: Option<Vec<String>>,
    pub linux: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
pub enum Permission {
    #[serde(rename = "vault:read")]
    VaultRead,
    #[serde(rename = "vault:write")]
    VaultWrite,
    #[serde(rename = "network")]
    Network,
    #[serde(rename = "process")]
    Process,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Contributes {
    pub sidebar: Vec<Section>,
    pub views: Vec<View>,
    pub files: Vec<FileView>,
    pub toolbar: Vec<ToolButton>,
    pub commands: Vec<CommandSpec>,
    pub context: Vec<ContextItem>,
    pub settings: Vec<SettingSpec>,
    /// Archivos de los que el plugin saca tablas para el diagrama (p. ej. migraciones).
    pub schema: Vec<SchemaSource>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SchemaSource {
    pub extensions: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Section {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub actions: Vec<Action>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Action {
    pub id: String,
    #[serde(default)]
    pub icon: String,
    pub label: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct View {
    pub id: String,
    pub title: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct FileView {
    pub extensions: Vec<String>,
    pub view: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    Note,
    Sql,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ToolButton {
    pub r#where: Place,
    pub id: String,
    #[serde(default)]
    pub icon: String,
    pub label: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CommandSpec {
    pub id: String,
    pub label: String,
    pub keys: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Note,
    Table,
    Column,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ContextItem {
    pub r#where: Target,
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingKind {
    Text,
    Secret,
    Check,
    Choice(Vec<String>),
}

#[allow(dead_code)]
#[derive(Clone, Debug, Deserialize)]
pub struct SettingSpec {
    pub id: String,
    pub label: String,
    pub kind: SettingKind,
    #[serde(default)]
    pub default: Value,
}

#[derive(Debug, thiserror::Error)]
pub enum Incompatible {
    #[error("No se pudo leer plugin.json: {0}")]
    Unreadable(String),
    #[error("plugin.json no es válido: {0}")]
    Invalid(String),
    #[error("El id «{0}» debe ir en minúsculas con guiones (kebab-case), de 3 a 40 caracteres.")]
    Id(String),
    #[error(
        "El plugin usa la API {wanted} de plugins y esta versión de Yggdrasil ofrece la API {API_VERSION}."
    )]
    Api { wanted: String },
    #[error("El plugin necesita Yggdrasil {wanted} y esta es la {app}.")]
    App { wanted: String, app: String },
    #[error("El plugin no trae un programa para este sistema.")]
    NoRun,
    #[error("El programa «{0}» debe estar dentro de la carpeta del plugin.")]
    Escapes(String),
    #[error("El id «{0}» se repite en el mismo hueco.")]
    Duplicate(String),
}

/// Lo que pide un requisito, sin los signos: `^2` → `2`, `>=9.0.0` → `9.0.0`.
fn bare(requirement: &str) -> String {
    requirement
        .trim()
        .trim_start_matches(|c| "^>=<~ ".contains(c))
        .to_owned()
}

fn kebab(id: &str) -> bool {
    (3..=40).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !id.starts_with('-')
        && !id.ends_with('-')
        && !id.contains("--")
}

impl Run {
    /// Programa y argumentos para el sistema en el que corre la app.
    pub fn current(&self) -> Option<&[String]> {
        let run = if cfg!(target_os = "windows") {
            &self.windows
        } else if cfg!(target_os = "macos") {
            &self.macos
        } else {
            &self.linux
        };
        run.as_deref().filter(|run| !run.is_empty())
    }
}

/// Una ruta relativa que no sube de carpeta, con «/» o con «\\».
fn stays_inside(program: &str) -> bool {
    let path = Path::new(program);
    !program.is_empty()
        && !program.contains(':')
        && !program.starts_with(['/', '\\'])
        && !program.split(['/', '\\']).any(|part| part == "..")
        && path
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

fn unique<'a>(ids: impl Iterator<Item = &'a str>) -> Result<(), Incompatible> {
    let mut seen = std::collections::HashSet::new();
    for id in ids {
        if !seen.insert(id) {
            return Err(Incompatible::Duplicate(id.to_owned()));
        }
    }
    Ok(())
}

/// Un icono que la app no tiene se dibuja como `spark`.
fn known_icon(icon: &mut String) {
    if !crate::assets::exists(icon) {
        *icon = "spark".into();
    }
}

/// Lee `plugin.json` de la carpeta, cambia los iconos desconocidos por `spark` y lo valida.
pub fn load(dir: &Path) -> Result<Manifest, Incompatible> {
    use std::io::Read;
    let unreadable = |e: std::io::Error| Incompatible::Unreadable(e.to_string());
    let mut text = String::new();
    std::fs::File::open(dir.join("plugin.json"))
        .map_err(unreadable)?
        .take(MAX_MANIFEST)
        .read_to_string(&mut text)
        .map_err(unreadable)?;
    let mut m: Manifest =
        serde_json::from_str(&text).map_err(|e| Incompatible::Invalid(e.to_string()))?;
    let c = &mut m.contributes;
    for section in &mut c.sidebar {
        known_icon(&mut section.icon);
        section
            .actions
            .iter_mut()
            .for_each(|a| known_icon(&mut a.icon));
    }
    c.toolbar.iter_mut().for_each(|b| known_icon(&mut b.icon));
    check(&m, env!("CARGO_PKG_VERSION"))?;
    Ok(m)
}

/// Comprueba que el plugin sirve para esta versión de la app y de la API.
pub fn check(m: &Manifest, app_version: &str) -> Result<(), Incompatible> {
    if !kebab(&m.id) {
        return Err(Incompatible::Id(m.id.clone()));
    }
    let api = Requirement::parse(&m.api).map_err(Incompatible::Invalid)?;
    if !api.matches(&format!("{API_VERSION}.0.0")) {
        return Err(Incompatible::Api {
            wanted: bare(&m.api),
        });
    }
    let app = Requirement::parse(&m.yggdrasil).map_err(Incompatible::Invalid)?;
    if !app.matches(app_version) {
        return Err(Incompatible::App {
            wanted: bare(&m.yggdrasil),
            app: app_version.to_owned(),
        });
    }
    let Some(run) = m.run.current() else {
        return Err(Incompatible::NoRun);
    };
    if !stays_inside(&run[0]) {
        return Err(Incompatible::Escapes(run[0].clone()));
    }
    let c = &m.contributes;
    unique(c.sidebar.iter().map(|s| s.id.as_str()))?;
    for section in &c.sidebar {
        unique(section.actions.iter().map(|a| a.id.as_str()))?;
    }
    unique(c.views.iter().map(|v| v.id.as_str()))?;
    unique(c.toolbar.iter().map(|b| b.id.as_str()))?;
    unique(c.commands.iter().map(|x| x.id.as_str()))?;
    unique(c.context.iter().map(|x| x.id.as_str()))?;
    unique(c.settings.iter().map(|x| x.id.as_str()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn base() -> Value {
        json!({
            "id": "tablas-laravel",
            "name": "Tablas de Laravel",
            "version": "0.1.0",
            "yggdrasil": ">=1.4.0",
            "api": "^1",
            "run": {
                "windows": ["plugin.exe"],
                "macos": ["bin/plugin", "--stdio"],
                "linux": ["bin/plugin"]
            },
            "permissions": ["vault:read"],
            "contributes": {
                "sidebar": [{ "id": "tablas", "title": "Tablas", "icon": "table",
                    "actions": [{ "id": "recargar", "icon": "no-existe", "label": "Recargar" }] }],
                "settings": [{ "id": "modo", "label": "Modo", "kind": { "choice": ["a", "b"] } }]
            }
        })
    }

    fn write(value: &Value) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("plugin.json"), value.to_string()).unwrap();
        dir
    }

    fn error(value: Value) -> String {
        load(write(&value).path()).unwrap_err().to_string()
    }

    #[test]
    fn loads_a_manifest_and_replaces_unknown_icons() {
        let dir = write(&base());
        let m = load(dir.path()).unwrap();
        assert_eq!(m.permissions, vec![Permission::VaultRead]);
        let section = &m.contributes.sidebar[0];
        assert_eq!(section.icon, "table");
        assert_eq!(section.actions[0].icon, "spark");
        let kind = &m.contributes.settings[0].kind;
        assert_eq!(*kind, SettingKind::Choice(vec!["a".into(), "b".into()]));
    }

    #[test]
    fn rejects_a_plugin_for_another_api() {
        let mut m = base();
        m["api"] = "^2".into();
        assert!(error(m).contains("API 2"));
    }

    #[test]
    fn rejects_a_plugin_for_a_newer_app() {
        let mut m = base();
        m["yggdrasil"] = ">=9.0.0".into();
        assert!(error(m).contains("necesita Yggdrasil 9.0.0"));
    }

    #[test]
    fn unknown_contribution_points_are_ignored() {
        let mut m = base();
        m["contributes"]["globos"] = json!([{ "id": "x" }]);
        m["futuro"] = json!(true);
        assert!(load(write(&m).path()).is_ok());
    }

    #[test]
    fn a_run_path_cannot_escape_the_plugin_folder() {
        let mut m = base();
        for os in ["windows", "macos", "linux"] {
            m["run"][os] = json!(["../x.exe"]);
        }
        assert!(error(m.clone()).contains("carpeta del plugin"));
        for os in ["windows", "macos", "linux"] {
            m["run"][os] = json!(["/usr/bin/python3"]);
        }
        assert!(error(m).contains("carpeta del plugin"));
    }

    #[test]
    fn ids_and_slots_are_checked() {
        let mut m = base();
        m["id"] = "Mi Plugin".into();
        assert!(error(m).contains("id"));
        let mut m = base();
        m["contributes"]["views"] =
            json!([{ "id": "v", "title": "A" }, { "id": "v", "title": "B" }]);
        assert!(error(m).contains("«v»"));
        let mut m = base();
        m["run"] = json!({});
        assert!(error(m).contains("este sistema"));
    }
}

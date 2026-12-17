//! Los plugins instalados, cuáles están activos y qué aportan a cada hueco de la app.
//! Cargar el registro solo lee manifiestos: ningún proceso arranca hasta que hace falta.

use super::{
    host::{Host, HostError},
    manifest::{self, CommandSpec, ContextItem, Manifest, Place, Section, Target, ToolButton},
    protocol::{FromPlugin, ToPlugin},
};
use serde_json::Value;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock},
};

/// Extensiones que algún plugin activo abre (`files`) o lee para el diagrama (`schema`).
/// La lista de la barra lateral las consulta sin pasar por la app.
static EXTENSIONS: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// Un plugin instalado. `manifest` es `Err` con el motivo si no sirve para esta versión.
pub struct Plugin {
    pub id: String,
    pub dir: PathBuf,
    pub manifest: Result<Manifest, String>,
    pub enabled: bool,
}

/// Un proceso por plugin y bóveda, que se crea al primer uso.
type Slot = Arc<Mutex<Option<(PathBuf, Host)>>>;

#[derive(Default)]
pub struct Registry {
    pub plugins: Vec<Plugin>,
    hosts: Mutex<HashMap<String, Slot>>,
}

impl gpui::Global for Registry {}

/// Ajustes de un plugin: los valores por defecto de su manifiesto y, encima, lo que
/// guardó el usuario en `settings.json` de su carpeta.
pub fn settings(dir: &Path, manifest: &Manifest) -> Value {
    let mut out = serde_json::Map::new();
    for spec in &manifest.contributes.settings {
        out.insert(spec.id.clone(), spec.default.clone());
    }
    let saved = std::fs::read_to_string(dir.join("settings.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    if let Some(Value::Object(saved)) = saved {
        out.extend(saved);
    }
    Value::Object(out)
}

/// Si la ruta tiene alguna de estas extensiones, sin distinguir mayúsculas.
fn claims(extensions: &[String], path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Si algún plugin activo abre o lee archivos con la extensión de esta ruta.
pub fn claimed(path: &Path) -> bool {
    EXTENSIONS
        .read()
        .is_ok_and(|extensions| claims(&extensions, path))
}

/// Carpeta donde viven los plugins instalados.
pub fn folder() -> std::io::Result<PathBuf> {
    Ok(crate::storage::data()?.join("plugins"))
}

impl Registry {
    /// Lee los manifiestos de cada carpeta de `folder`.
    pub fn scan(folder: &Path, enabled: &[String]) -> Self {
        let mut plugins = Vec::new();
        let dirs = std::fs::read_dir(folder).into_iter().flatten().flatten();
        for entry in dirs {
            let dir = entry.path();
            if !dir.is_dir() || entry.file_name().as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let manifest = manifest::load(&dir).map_err(|e| e.to_string());
            let id = match &manifest {
                Ok(m) => m.id.clone(),
                Err(_) => entry.file_name().to_string_lossy().into_owned(),
            };
            let enabled = enabled.contains(&id);
            plugins.push(Plugin {
                id,
                dir,
                manifest,
                enabled,
            });
        }
        plugins.sort_by(|a, b| a.id.cmp(&b.id));
        Self {
            plugins,
            hosts: Mutex::default(),
        }
    }

    /// Lee los plugins al abrir la app, o tras instalar o quitar uno. No lanza nada.
    pub fn load(cx: &mut gpui::App) {
        let enabled: Vec<String> = crate::storage::setting("plugins_enabled")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default();
        Self::reload(enabled, cx);
    }

    /// Vuelve a leer los plugins con esta lista de activos. Los procesos del registro
    /// anterior se cierran al soltarlo.
    pub fn reload(enabled: Vec<String>, cx: &mut gpui::App) {
        let registry = match folder() {
            Ok(folder) => Self::scan(&folder, &enabled),
            Err(_) => Self::default(),
        };
        if let Ok(mut extensions) = EXTENSIONS.write() {
            *extensions = registry.extensions();
        }
        cx.set_global(registry);
        cx.refresh_windows();
    }

    /// Los plugins que están activos y sirven para esta versión.
    fn active(&self) -> impl Iterator<Item = (&Plugin, &Manifest)> {
        self.plugins
            .iter()
            .filter(|p| p.enabled)
            .filter_map(|p| Some((p, p.manifest.as_ref().ok()?)))
    }

    pub fn plugin(&self, id: &str) -> Option<&Plugin> {
        self.plugins.iter().find(|p| p.id == id)
    }

    /// Procesos de plugins vivos.
    #[cfg(test)]
    pub fn running(&self) -> usize {
        let hosts = self.hosts.lock().unwrap_or_else(|e| e.into_inner());
        hosts
            .values()
            .filter(|slot| slot.try_lock().map_or(true, |host| host.is_some()))
            .count()
    }

    fn each<T: Clone>(&self, pick: impl Fn(&Manifest) -> &[T]) -> Vec<(String, T)> {
        self.active()
            .flat_map(|(p, m)| pick(m).iter().map(|item| (p.id.clone(), item.clone())))
            .collect()
    }

    pub fn sections(&self) -> Vec<(String, Section)> {
        self.each(|m| &m.contributes.sidebar)
    }

    pub fn commands(&self) -> Vec<(String, CommandSpec)> {
        self.each(|m| &m.contributes.commands)
    }

    pub fn toolbar(&self, place: Place) -> Vec<(String, ToolButton)> {
        let mut all = self.each(|m| &m.contributes.toolbar);
        all.retain(|(_, button)| button.r#where == place);
        all
    }

    pub fn context(&self, target: Target) -> Vec<(String, ContextItem)> {
        let mut all = self.each(|m| &m.contributes.context);
        all.retain(|(_, item)| item.r#where == target);
        all
    }

    /// El plugin y la vista que abren este archivo, si alguno lo reclama.
    pub fn view_for(&self, path: &Path) -> Option<(String, String)> {
        self.active().find_map(|(p, m)| {
            let file = m
                .contributes
                .files
                .iter()
                .find(|f| claims(&f.extensions, path))?;
            Some((p.id.clone(), file.view.clone()))
        })
    }

    /// Los plugins que leen tablas de archivos con estas extensiones.
    pub fn schema_sources(&self) -> Vec<(String, Vec<String>)> {
        self.active()
            .map(|(p, m)| {
                let extensions = m.contributes.schema.iter();
                (
                    p.id.clone(),
                    extensions.flat_map(|s| s.extensions.clone()).collect(),
                )
            })
            .filter(|(_, extensions): &(String, Vec<String>)| !extensions.is_empty())
            .collect()
    }

    pub fn extensions(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .active()
            .flat_map(|(_, m)| {
                let files = m.contributes.files.iter().map(|f| &f.extensions);
                let schema = m.contributes.schema.iter().map(|s| &s.extensions);
                files.chain(schema).flatten().map(|e| e.to_lowercase())
            })
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Envía un mensaje al plugin en segundo plano. Si su proceso aún no existe para
    /// esta bóveda, lo lanza y lo inicia antes. Devuelve la respuesta y los avisos que
    /// el plugin mandó por el camino.
    pub fn send(
        &self,
        plugin: &str,
        msg: ToPlugin,
        vault: PathBuf,
        cx: &gpui::App,
    ) -> gpui::Task<Result<(Value, Vec<FromPlugin>), HostError>> {
        let Some((p, m)) = self.active().find(|(p, _)| p.id == plugin) else {
            return gpui::Task::ready(Err(HostError::Plugin("El plugin no está activo.".into())));
        };
        let (manifest, dir) = (m.clone(), p.dir.clone());
        let slot = {
            let mut hosts = self.hosts.lock().unwrap_or_else(|e| e.into_inner());
            hosts.entry(plugin.to_owned()).or_default().clone()
        };
        cx.background_executor().spawn(async move {
            let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            // Otra bóveda: el proceso anterior se cierra y se lanza uno nuevo.
            if guard.as_ref().is_some_and(|(root, _)| *root != vault) {
                *guard = None;
            }
            if guard.is_none() {
                let mut host = Host::spawn(&manifest, &dir)
                    .map_err(|e| HostError::Plugin(format!("No se pudo lanzar el plugin: {e}")))?;
                let name = vault.file_name().unwrap_or_default();
                host.request(
                    ToPlugin::Initialize {
                        api: super::API_VERSION,
                        app: env!("CARGO_PKG_VERSION").into(),
                        vault: name.to_string_lossy().into_owned(),
                        permissions: manifest.permissions.clone(),
                        settings: settings(&dir, &manifest),
                    },
                    &vault,
                )?;
                *guard = Some((vault.clone(), host));
            }
            let Some((_, host)) = guard.as_mut() else {
                return Err(HostError::Crashed);
            };
            let result = host.request(msg, &vault);
            let notices = std::mem::take(&mut host.notices);
            result.map(|value| (value, notices))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn install(folder: &Path, id: &str, extra: Value) {
        let dir = folder.join(id);
        fs::create_dir_all(&dir).unwrap();
        let mut m = json!({
            "id": id, "name": id, "version": "1.0.0",
            "yggdrasil": ">=1.4.0", "api": "^1",
            "run": { "windows": ["no-existe.exe"], "macos": ["no-existe"], "linux": ["no-existe"] },
            "contributes": {
                "sidebar": [{ "id": "tablas", "title": "Tablas" }],
                "commands": [{ "id": "run", "label": "Ejecutar" }]
            }
        });
        for (key, value) in extra.as_object().unwrap() {
            m[key] = value.clone();
        }
        fs::write(dir.join("plugin.json"), m.to_string()).unwrap();
    }

    #[test]
    fn loading_starts_no_process() {
        let dir = tempfile::tempdir().unwrap();
        install(dir.path(), "uno", json!({}));
        let registry = Registry::scan(dir.path(), &["uno".into()]);
        assert_eq!(registry.sections().len(), 1);
        assert_eq!(registry.running(), 0);
    }

    #[test]
    fn disabled_and_incompatible_plugins_contribute_nothing() {
        let dir = tempfile::tempdir().unwrap();
        install(dir.path(), "apagado", json!({}));
        install(dir.path(), "futuro", json!({ "api": "^2" }));
        let registry = Registry::scan(dir.path(), &["futuro".into()]);
        assert!(registry.sections().is_empty());
        assert!(registry.commands().is_empty());
        let futuro = registry.plugins.iter().find(|p| p.id == "futuro").unwrap();
        assert!(futuro.manifest.as_ref().unwrap_err().contains("API 2"));
        assert_eq!(registry.plugins.len(), 2);
    }

    #[test]
    fn file_views_claim_their_extensions() {
        let dir = tempfile::tempdir().unwrap();
        install(
            dir.path(),
            "laravel",
            json!({ "contributes": {
                "views": [{ "id": "migracion", "title": "Migración" }],
                "files": [{ "extensions": ["php"], "view": "migracion" }],
                "schema": [{ "extensions": ["php"] }]
            } }),
        );
        let registry = Registry::scan(dir.path(), &["laravel".into()]);
        assert_eq!(
            registry.view_for(Path::new("database/x.PHP")),
            Some(("laravel".into(), "migracion".into()))
        );
        assert_eq!(registry.view_for(Path::new("nota.md")), None);
        assert_eq!(registry.extensions(), vec!["php".to_owned()]);
    }

    #[test]
    fn commands_are_namespaced_by_plugin() {
        let dir = tempfile::tempdir().unwrap();
        install(dir.path(), "uno", json!({}));
        install(dir.path(), "dos", json!({}));
        let registry = Registry::scan(dir.path(), &["uno".into(), "dos".into()]);
        let commands = registry.commands();
        assert_eq!(commands.len(), 2);
        let owners: Vec<_> = commands
            .iter()
            .map(|(p, c)| (p.as_str(), c.id.as_str()))
            .collect();
        assert!(owners.contains(&("uno", "run")));
        assert!(owners.contains(&("dos", "run")));
    }
}

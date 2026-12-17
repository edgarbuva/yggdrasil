//! Instalar, actualizar y quitar plugins: desde una carpeta, desde un `.tar.gz` o desde
//! el catálogo de la comunidad. Los paquetes se bajan con `curl` y se abren con `tar`.

use super::manifest::{self, Incompatible, Manifest};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

/// Catálogo comunitario: un JSON con los plugins y un paquete por sistema.
pub const CATALOG: &str =
    "https://raw.githubusercontent.com/edgarbuva/yggdrasil-plugins/main/catalog.json";

/// Lo que se conserva de una versión anterior al actualizar.
const KEEP: [&str; 2] = ["settings.json", "log.txt"];

#[derive(Clone, Debug, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    pub yggdrasil: String,
    pub api: String,
    /// Sistema (`windows`, `macos`, `linux`) → (url, sha256).
    pub packages: BTreeMap<String, (String, String)>,
}

/// Un plugin ya leído y comprobado, listo para copiarse. `temp` mantiene viva la
/// carpeta temporal donde se abrió un paquete.
pub struct Staged {
    pub dir: PathBuf,
    pub manifest: Manifest,
    _temp: Option<tempfile::TempDir>,
}

fn invalid(text: impl Into<String>) -> Incompatible {
    Incompatible::Invalid(text.into())
}

fn io_error(e: io::Error) -> Incompatible {
    Incompatible::Unreadable(e.to_string())
}

pub fn folder() -> io::Result<PathBuf> {
    super::registry::folder()
}

/// Copia `src` en `dest`, sin seguir enlaces.
fn copy_tree(src: &Path, dest: &Path) -> io::Result<()> {
    fs::create_dir_all(dest)?;
    for item in fs::read_dir(src)? {
        let item = item?;
        let kind = fs::symlink_metadata(item.path())?.file_type();
        let to = dest.join(item.file_name());
        if kind.is_dir() {
            copy_tree(&item.path(), &to)?;
        } else if kind.is_file() {
            fs::copy(item.path(), &to)?;
        }
    }
    Ok(())
}

/// Instala la carpeta en `plugins/<id>`, sustituyendo una versión anterior. Se copia
/// primero aparte y solo al final ocupa su sitio, así un fallo no deja medio plugin.
pub(crate) fn from_folder_in(src: &Path, plugins: &Path) -> Result<Manifest, Incompatible> {
    let m = manifest::load(src)?;
    fs::create_dir_all(plugins).map_err(io_error)?;
    let dest = plugins.join(&m.id);
    let same = |a: &Path, b: &Path| a.canonicalize().ok() == b.canonicalize().ok();
    if dest.exists() && same(src, &dest) {
        return Ok(m);
    }
    let fresh = plugins.join(format!(".{}-nuevo", m.id));
    if fresh.exists() {
        fs::remove_dir_all(&fresh).map_err(io_error)?;
    }
    copy_tree(src, &fresh).map_err(io_error)?;
    if dest.exists() {
        for name in KEEP {
            if dest.join(name).is_file() && !fresh.join(name).exists() {
                fs::rename(dest.join(name), fresh.join(name)).map_err(io_error)?;
            }
        }
        fs::remove_dir_all(&dest).map_err(io_error)?;
    }
    fs::rename(&fresh, &dest).map_err(io_error)?;
    Ok(m)
}

pub fn from_folder(src: &Path) -> Result<Manifest, Incompatible> {
    from_folder_in(src, &folder().map_err(io_error)?)
}

/// Abre un `.tar.gz` en una carpeta temporal y lee su manifiesto, sin instalar nada.
/// Antes de abrirlo rechaza rutas absolutas o que suban de carpeta.
pub fn stage_archive(file: &Path) -> Result<Staged, Incompatible> {
    let listing = Command::new("tar")
        .arg("-tzf")
        .arg(file)
        .output()
        .map_err(|e| invalid(format!("No se pudo usar tar. {e}")))?;
    if !listing.status.success() {
        return Err(invalid("El archivo no es un paquete .tar.gz válido."));
    }
    for line in String::from_utf8_lossy(&listing.stdout).lines() {
        let escapes = line.starts_with(['/', '\\'])
            || line.contains(':')
            || line.split(['/', '\\']).any(|part| part == "..");
        if escapes {
            return Err(invalid(format!(
                "El paquete tiene una ruta que sale de su carpeta: «{line}»."
            )));
        }
    }
    // Un enlace dentro del paquete haría que lo que viene detrás se escribiera fuera de
    // la carpeta temporal, aunque ninguna ruta tenga «..».
    let detail = Command::new("tar")
        .arg("-tvzf")
        .arg(file)
        .output()
        .map_err(|e| invalid(format!("No se pudo usar tar. {e}")))?;
    let text = String::from_utf8_lossy(&detail.stdout);
    if !detail.status.success() || text.lines().any(|line| line.starts_with(['l', 'h'])) {
        return Err(invalid(
            "El paquete trae un enlace a otro archivo: no se instala.",
        ));
    }
    let temp = tempfile::tempdir().map_err(io_error)?;
    let opened = Command::new("tar")
        .arg("-xzf")
        .arg(file)
        .arg("-C")
        .arg(temp.path())
        .status()
        .map_err(|e| invalid(format!("No se pudo usar tar. {e}")))?;
    if !opened.success() {
        return Err(invalid("No se pudo abrir el paquete."));
    }
    // El manifiesto va en la raíz del paquete o en su única carpeta.
    let root = if temp.path().join("plugin.json").is_file() {
        temp.path().to_owned()
    } else {
        let dirs: Vec<_> = fs::read_dir(temp.path())
            .map_err(io_error)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join("plugin.json").is_file())
            .collect();
        match dirs.as_slice() {
            [only] => only.clone(),
            _ => return Err(invalid("El paquete no trae plugin.json.")),
        }
    };
    Ok(Staged {
        manifest: manifest::load(&root)?,
        dir: root,
        _temp: Some(temp),
    })
}

pub fn stage_folder(dir: &Path) -> Result<Staged, Incompatible> {
    Ok(Staged {
        dir: dir.to_owned(),
        manifest: manifest::load(dir)?,
        _temp: None,
    })
}

#[cfg(test)]
pub(crate) fn from_archive_in(file: &Path, plugins: &Path) -> Result<Manifest, Incompatible> {
    let staged = stage_archive(file)?;
    from_folder_in(&staged.dir, plugins)
}

impl Entry {
    /// Por qué no sirve para esta versión, si no sirve.
    pub fn incompatible(&self) -> Option<String> {
        use super::version::Requirement;
        let api = Requirement::parse(&self.api).ok()?;
        if !api.matches(&format!("{}.0.0", super::API_VERSION)) {
            return Some(format!(
                "Usa la API {} de plugins.",
                self.api.trim_start_matches('^')
            ));
        }
        let app = Requirement::parse(&self.yggdrasil).ok()?;
        (!app.matches(env!("CARGO_PKG_VERSION")))
            .then(|| format!("Necesita Yggdrasil {}.", self.yggdrasil))
    }
}

/// La suma SHA-256 del archivo coincide con la del catálogo.
pub fn verify(file: &Path, sha256: &str) -> Result<(), Incompatible> {
    let sum = crate::update::sum_of(file).map_err(io_error)?;
    if sum.eq_ignore_ascii_case(sha256.trim()) {
        Ok(())
    } else {
        Err(invalid(
            "La suma del paquete no coincide con la del catálogo: no se instala.",
        ))
    }
}

/// El nombre del sistema en el catálogo.
fn system() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

/// Lee el catálogo de la comunidad. Solo se pide al abrir la página de plugins.
pub fn catalog() -> io::Result<Vec<Entry>> {
    let out = crate::update::curl()
        .args(["--write-out", "\n%{http_code}", CATALOG])
        .output()
        .map_err(|e| io::Error::other(format!("No se pudo usar curl. {e}")))?;
    read_catalog(&String::from_utf8_lossy(&out.stdout))
}

/// La salida de curl: el cuerpo y, en la última línea, el código HTTP. Un catálogo que
/// aún no existe (404) es un catálogo vacío, no un fallo de la conexión.
fn read_catalog(out: &str) -> io::Result<Vec<Entry>> {
    #[derive(Deserialize)]
    struct Catalog {
        plugins: Vec<Entry>,
    }
    let (body, code) = out.rsplit_once('\n').unwrap_or(("", out));
    match code.trim() {
        "404" => Ok(Vec::new()),
        "200" => serde_json::from_str::<Catalog>(body)
            .map(|c| c.plugins)
            .map_err(|e| io::Error::other(format!("El catálogo no es válido. {e}"))),
        "000" => Err(io::Error::other("No hay conexión. Revisa la red.")),
        code => Err(io::Error::other(format!("GitHub respondió {code}."))),
    }
}

/// Baja el paquete del catálogo para este sistema, comprueba su suma y lo abre.
pub fn stage_catalog(entry: &Entry) -> Result<Staged, Incompatible> {
    let Some((url, sha256)) = entry.packages.get(system()) else {
        return Err(invalid("Este plugin no tiene paquete para este sistema."));
    };
    let temp = tempfile::tempdir().map_err(io_error)?;
    let file = temp.path().join("plugin.tar.gz");
    let got = crate::update::curl()
        .arg("--output")
        .arg(&file)
        .arg(url)
        .output()
        .map_err(|e| invalid(format!("No se pudo usar curl. {e}")))?;
    if !got.status.success() {
        return Err(invalid("No se pudo bajar el paquete."));
    }
    verify(&file, sha256)?;
    stage_archive(&file)
}

/// Borra la carpeta del plugin, con sus ajustes.
pub fn uninstall(id: &str) -> io::Result<()> {
    let safe = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !safe {
        return Err(io::Error::other("Ese no es el id de un plugin."));
    }
    let dir = folder()?.join(id);
    if dir.exists() {
        fs::remove_dir_all(dir)?;
    }
    Ok(())
}

/// Activa o desactiva un plugin y vuelve a leer el registro.
pub fn set_enabled(id: &str, on: bool, cx: &mut gpui::App) {
    let mut enabled: Vec<String> = crate::storage::setting("plugins_enabled")
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default();
    enabled.retain(|x| x != id);
    if on {
        enabled.push(id.to_owned());
    }
    enabled.sort();
    crate::storage::remember(cx, "plugins_enabled", serde_json::json!(enabled));
    super::registry::Registry::reload(enabled, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_catalog_is_an_empty_catalog() {
        // curl escribe el cuerpo y, en la última línea, el código HTTP.
        assert!(read_catalog("404: Not Found\n404").unwrap().is_empty());
        let one = r#"{"plugins":[{"id":"x","name":"X","version":"1.0.0","yggdrasil":">=1.4.0","api":"^1","packages":{}}]}"#;
        assert_eq!(read_catalog(&format!("{one}\n200")).unwrap()[0].id, "x");
        assert!(read_catalog("\n000").is_err());
        assert!(read_catalog("<html>\n500").is_err());
    }
    use serde_json::json;

    fn plugin(dir: &Path, id: &str, version: &str, api: &str) {
        fs::create_dir_all(dir.join("bin")).unwrap();
        let m = json!({
            "id": id, "name": "Prueba", "version": version,
            "yggdrasil": ">=1.4.0", "api": api,
            "run": { "windows": ["bin/p.exe"], "macos": ["bin/p"], "linux": ["bin/p"] }
        });
        fs::write(dir.join("plugin.json"), m.to_string()).unwrap();
        fs::write(dir.join("bin/p"), version).unwrap();
    }

    #[test]
    fn installs_a_valid_folder() {
        let (src, plugins) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        plugin(src.path(), "tablas", "1.0.0", "^1");
        let m = from_folder_in(src.path(), plugins.path()).unwrap();
        assert_eq!(m.id, "tablas");
        let installed = plugins.path().join("tablas");
        assert!(installed.join("plugin.json").is_file());
        assert_eq!(
            fs::read_to_string(installed.join("bin/p")).unwrap(),
            "1.0.0"
        );
    }

    #[test]
    fn rejects_an_incompatible_folder_without_copying() {
        let (src, plugins) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        plugin(src.path(), "tablas", "1.0.0", "^2");
        let error = from_folder_in(src.path(), plugins.path()).unwrap_err();
        assert!(error.to_string().contains("API 2"));
        assert_eq!(fs::read_dir(plugins.path()).unwrap().count(), 0);
    }

    #[test]
    fn archives_with_escaping_paths_are_rejected() {
        let work = tempfile::tempdir().unwrap();
        let inner = work.path().join("dentro");
        fs::create_dir(&inner).unwrap();
        fs::write(work.path().join("x"), "fuera").unwrap();
        let archive = work.path().join("malo.tar.gz");
        let made = Command::new("tar")
            .current_dir(&inner)
            .args(["-czPf"])
            .arg(&archive)
            .arg("../x")
            .status()
            .unwrap();
        assert!(made.success());
        let plugins = tempfile::tempdir().unwrap();
        let error = from_archive_in(&archive, plugins.path()).unwrap_err();
        assert!(error.to_string().contains(".."), "{error}");
        assert_eq!(fs::read_dir(plugins.path()).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn archives_with_links_are_rejected_before_opening() {
        let work = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let pack = work.path().join("paquete");
        plugin(&pack, "enlace", "1.0.0", "^1");
        std::os::unix::fs::symlink(outside.path(), pack.join("a")).unwrap();
        let archive = work.path().join("enlace.tar.gz");
        let made = Command::new("tar")
            .current_dir(&pack)
            .args(["-czf"])
            .arg(&archive)
            .args(["plugin.json", "bin", "a"])
            .status()
            .unwrap();
        assert!(made.success());
        let error = stage_archive(&archive).err().expect("debe rechazarse");
        assert!(error.to_string().contains("enlace"), "{error}");
    }

    #[test]
    fn installs_a_good_archive() {
        let work = tempfile::tempdir().unwrap();
        plugin(&work.path().join("tablas"), "tablas", "1.0.0", "^1");
        let archive = work.path().join("bueno.tar.gz");
        let made = Command::new("tar")
            .current_dir(work.path())
            .args(["-czf"])
            .arg(&archive)
            .arg("tablas")
            .status()
            .unwrap();
        assert!(made.success());
        let plugins = tempfile::tempdir().unwrap();
        assert_eq!(
            from_archive_in(&archive, plugins.path()).unwrap().id,
            "tablas"
        );
        assert!(plugins.path().join("tablas/bin/p").is_file());
    }

    #[test]
    fn a_bad_checksum_stops_the_install() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("p.tar.gz");
        fs::write(&file, "hola").unwrap();
        let good = "b221d9dbb083a7f33428d7c2a3c3198ae925614d70210e28716ccaa7cd4ddb79";
        assert!(verify(&file, good).is_ok());
        assert!(verify(&file, &good.to_uppercase()).is_ok());
        let error = verify(&file, &"0".repeat(64)).unwrap_err();
        assert!(error.to_string().contains("no coincide"), "{error}");
    }

    #[test]
    fn upgrading_replaces_the_old_version() {
        let plugins = tempfile::tempdir().unwrap();
        let old = tempfile::tempdir().unwrap();
        plugin(old.path(), "tablas", "1.0.0", "^1");
        fs::write(old.path().join("viejo.txt"), "x").unwrap();
        from_folder_in(old.path(), plugins.path()).unwrap();
        let installed = plugins.path().join("tablas");
        fs::write(installed.join("settings.json"), r#"{"modo":"a"}"#).unwrap();
        let new = tempfile::tempdir().unwrap();
        plugin(new.path(), "tablas", "2.0.0", "^1");
        let m = from_folder_in(new.path(), plugins.path()).unwrap();
        assert_eq!(m.version, "2.0.0");
        assert!(!installed.join("viejo.txt").exists());
        assert_eq!(
            fs::read_to_string(installed.join("bin/p")).unwrap(),
            "2.0.0"
        );
        assert_eq!(
            fs::read_to_string(installed.join("settings.json")).unwrap(),
            r#"{"modo":"a"}"#
        );
    }
}

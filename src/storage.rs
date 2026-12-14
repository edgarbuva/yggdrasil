use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

/// Una ruta que Windows puede buscar en otro equipo (`\\equipo\…`). Solo mirarla ya le envía
/// credenciales, así que se admiten únicamente las que empiezan por una letra de disco: hay
/// demasiadas formas de escribir las demás.
pub fn networked(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    match path.components().next() {
        Some(Component::Prefix(prefix)) => {
            !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        }
        _ => false,
    }
}

/// Si algún enlace del camino lleva a otro equipo. Lee a dónde apunta cada uno antes de
/// pasar por él, porque seguirlo ya sería contactar. Ante la duda, dice que sí.
pub fn strays(path: &Path) -> bool {
    cfg!(windows)
        && leaves(path, |at| {
            let data = fs::symlink_metadata(at)?;
            data.is_symlink().then(|| fs::read_link(at)).transpose()
        })
}

/// `link` dice a dónde apunta una ruta, si es un enlace.
fn leaves(path: &Path, link: impl Fn(&Path) -> io::Result<Option<PathBuf>>) -> bool {
    use std::path::{Component, Prefix};
    let mut pending = path.to_owned();
    // Windows tampoco sigue cadenas más largas.
    'link: for _ in 0..64 {
        let mut at = PathBuf::new();
        let mut parts = pending.components();
        while let Some(part) = parts.next() {
            match part {
                Component::ParentDir => {
                    at.pop();
                    continue;
                }
                Component::Normal(name) => at.push(name),
                other => {
                    at.push(other);
                    continue;
                }
            }
            let target = match link(&at) {
                Ok(Some(target)) => target,
                Ok(None) => continue,
                Err(_) => return true,
            };
            // Un disco montado en una carpeta sigue siendo de este equipo.
            if let Some(Component::Prefix(prefix)) = target.components().next()
                && let Prefix::Verbatim(name) = prefix.kind()
                && name.to_string_lossy().starts_with("Volume{")
            {
                continue;
            }
            if networked(&target) {
                return true;
            }
            at.pop();
            pending = at.join(target).join(parts.as_path());
            continue 'link;
        }
        return false;
    }
    true
}

/// Carpeta de datos de la aplicación. `YGGDRASIL_DATA` la cambia, para probar sin tocar lo real.
pub fn data() -> io::Result<PathBuf> {
    std::env::var_os("YGGDRASIL_DATA")
        .map(PathBuf::from)
        .or_else(|| dirs::data_local_dir().map(|p| p.join("yggdrasil")))
        .ok_or_else(|| io::Error::other("Directorio de datos no disponible"))
}

pub fn registry_in(data: &Path) -> PathBuf {
    data.join("vaults.json")
}

pub fn registry() -> io::Result<PathBuf> {
    Ok(registry_in(&data()?))
}

fn settings() -> io::Result<PathBuf> {
    Ok(data()?.join("settings.json"))
}

pub fn setting_in(data: &Path, key: &str) -> Option<serde_json::Value> {
    read_settings(&data.join("settings.json")).remove(key)
}

/// Cambia una preferencia a partir de su valor actual, sin que otro proceso se cruce.
pub fn revise(
    data: &Path,
    key: &str,
    edit: impl FnOnce(serde_json::Value) -> serde_json::Value,
) -> io::Result<()> {
    let file = data.join("settings.json");
    let _lock = lock_registry(&file)?;
    let mut all = read_settings(&file);
    let value = edit(all.remove(key).unwrap_or_default());
    all.insert(key.to_owned(), value);
    prepare(&file, &all)?.persist(file)?;
    Ok(())
}

fn read_settings(file: &Path) -> serde_json::Map<String, serde_json::Value> {
    fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn setting(key: &str) -> Option<serde_json::Value> {
    read_settings(&settings().ok()?).remove(key)
}

fn write_setting(file: &Path, key: &str, value: serde_json::Value) -> io::Result<()> {
    let _lock = lock_registry(file)?;
    let mut all = read_settings(file);
    all.insert(key.to_owned(), value);
    prepare(file, &all)?.persist(file)?;
    Ok(())
}

/// Guarda una preferencia sin bloquear la interfaz. Perderla nunca afecta a las notas.
pub fn remember(cx: &gpui::App, key: &'static str, value: serde_json::Value) {
    cx.background_executor()
        .spawn(async move {
            if let Err(error) = settings().and_then(|file| write_setting(&file, key, value)) {
                eprintln!("No se pudo guardar la preferencia {key}. {error}");
            }
        })
        .detach();
}

#[derive(serde::Deserialize, serde::Serialize)]
struct VaultEntry {
    path: PathBuf,
    #[serde(flatten)]
    metadata: serde_json::Map<String, serde_json::Value>,
}

#[derive(serde::Deserialize, serde::Serialize)]
struct Registry {
    version: u32,
    vaults: Vec<VaultEntry>,
    #[serde(flatten)]
    metadata: serde_json::Map<String, serde_json::Value>,
}

impl Registry {
    fn read(file: &Path) -> io::Result<Self> {
        let bytes = match fs::read(file) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        let value = if bytes.is_empty() {
            serde_json::Value::Array(vec![])
        } else {
            serde_json::from_slice(&bytes)?
        };
        let registry = if value.is_array() {
            let paths: Vec<PathBuf> = serde_json::from_value(value)?;
            Self {
                version: 0,
                vaults: paths
                    .into_iter()
                    .map(|path| VaultEntry {
                        path,
                        metadata: Default::default(),
                    })
                    .collect(),
                metadata: Default::default(),
            }
        } else {
            let data: Self = serde_json::from_value(value)?;
            if data.version != 1 {
                return Err(io::Error::other("Versión de registro incompatible"));
            }
            data
        };
        if registry
            .vaults
            .iter()
            .any(|v| !v.path.is_absolute() || v.path.file_name().is_none())
        {
            return Err(io::Error::other("Ruta inválida en el registro"));
        }
        Ok(registry)
    }

    fn paths(self) -> Vec<PathBuf> {
        self.vaults.into_iter().map(|v| v.path).collect()
    }

    fn stage(&self, file: &Path) -> io::Result<NamedTempFile> {
        // Preserve the original format, including fields owned by the memory engine.
        if self.version == 0 {
            let paths = self.vaults.iter().map(|v| &v.path).collect::<Vec<_>>();
            prepare(file, &paths)
        } else {
            prepare(file, self)
        }
    }
}

pub fn load(file: &Path) -> io::Result<Vec<PathBuf>> {
    Ok(Registry::read(file)?.paths())
}

/// La nota solo está en la nube: leerla obliga al sistema a descargarla.
#[cfg(target_os = "macos")]
pub fn remote(meta: &fs::Metadata) -> bool {
    const SF_DATALESS: u32 = 0x4000_0000;
    std::os::macos::fs::MetadataExt::st_flags(meta) & SF_DATALESS != 0
}

#[cfg(not(target_os = "macos"))]
pub fn remote(_: &fs::Metadata) -> bool {
    false
}

/// Pide al sistema las notas que faltan por descargar, varias a la vez. Usa hilos propios
/// porque cada lectura espera a la red y agotaría los de la interfaz.
pub fn download(paths: Vec<PathBuf>) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..paths.len().min(8) {
            scope.spawn(|| {
                while let Some(path) =
                    paths.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    // Sin conexión falla aquí; al abrir la nota se verá el error.
                    fs::read(path).ok();
                }
            });
        }
    });
}

fn lock_registry(file: &Path) -> io::Result<fs::File> {
    let dir = file
        .parent()
        .ok_or_else(|| io::Error::other("Registro sin directorio"))?;
    fs::create_dir_all(dir)?;
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("vaults.lock"))?;
    lock.lock()?;
    Ok(lock)
}

pub fn prepare<T: serde::Serialize + ?Sized>(file: &Path, data: &T) -> io::Result<NamedTempFile> {
    let mut temp = NamedTempFile::new_in(file.parent().unwrap())?;
    serde_json::to_writer(&mut temp, data)?;
    temp.flush()?;
    temp.as_file().sync_all()?;
    Ok(temp)
}

pub fn register(file: &Path, path: &Path) -> io::Result<Vec<PathBuf>> {
    let _lock = lock_registry(file)?;
    let mut data = Registry::read(file)?;
    if !data
        .vaults
        .iter()
        .any(|v| v.path == path || same_file::is_same_file(&v.path, path).unwrap_or(false))
    {
        let mut metadata = serde_json::Map::new();
        if data.version == 1 {
            metadata.insert("id".into(), serde_json::json!(uuid::Uuid::new_v4()));
            metadata.insert("memory_scope".into(), serde_json::json!("global"));
        }
        data.vaults.push(VaultEntry {
            path: path.to_owned(),
            metadata,
        });
        data.stage(file)?.persist(file)?;
    }
    Ok(data.paths())
}

pub fn forget(file: &Path, path: &Path) -> io::Result<Vec<PathBuf>> {
    let _lock = lock_registry(file)?;
    let mut data = Registry::read(file)?;
    data.vaults.retain(|v| v.path != path);
    data.stage(file)?.persist(file)?;
    Ok(data.paths())
}

#[cfg(unix)]
pub fn move_exclusive(old: &Path, new: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    Ok(renameat_with(CWD, old, CWD, new, RenameFlags::NOREPLACE)?)
}

#[cfg(windows)]
pub fn move_exclusive(old: &Path, new: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let old = wide(old);
    let new = wide(new);
    // Both buffers are NUL-terminated and live through the call. MoveFileW refuses replacement.
    if unsafe { windows_sys::Win32::Storage::FileSystem::MoveFileW(old.as_ptr(), new.as_ptr()) }
        == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub enum RegistryUpdate {
    Saved(Vec<PathBuf>),
    Pending(PathBuf, io::Error),
}

pub fn rename(file: &Path, old: &Path, name: &str, retry: bool) -> io::Result<RegistryUpdate> {
    if !valid(name) {
        return Err(io::Error::other("Escribe un nombre de carpeta válido."));
    }
    let new = old.with_file_name(name);
    let _lock = lock_registry(file)?;
    let mut data = Registry::read(file)?;
    if !data.vaults.iter().any(|v| v.path == old) {
        return Err(io::Error::other("La bóveda ya no está registrada."));
    }
    if old == new {
        return Ok(RegistryUpdate::Saved(data.paths()));
    }
    if data.vaults.iter().any(|v| v.path.starts_with(&new)) || (!retry && new.try_exists()?) {
        return Err(io::Error::other(
            "El destino ya está ocupado. Elige otro nombre.",
        ));
    }
    let source = if retry { &new } else { old };
    if !fs::symlink_metadata(source)?.is_dir() || file.starts_with(source) {
        return Err(io::Error::other("La carpeta no se puede renombrar."));
    }
    for entry in &mut data.vaults {
        let path = &mut entry.path;
        if let Ok(rest) = path.strip_prefix(old) {
            *path = if rest.as_os_str().is_empty() {
                new.clone()
            } else {
                new.join(rest)
            };
        }
    }
    // Stage the registry before moving anything on disk.
    let temp = data.stage(file)?;
    if !retry {
        move_exclusive(old, &new)?;
    }
    match temp.persist(file) {
        Ok(_) => Ok(RegistryUpdate::Saved(data.paths())),
        Err(e) => Ok(RegistryUpdate::Pending(new, e.error)),
    }
}

pub fn explore(path: &Path) -> io::Result<()> {
    use std::process::Command;
    fs::read_dir(path)?;
    #[cfg(target_os = "linux")]
    let status = if std::env::var_os("WSL_DISTRO_NAME").is_some() {
        let output = Command::new("wslpath").arg("-w").arg(path).output()?;
        if !output.status.success() {
            return Err(io::Error::other(
                "No se pudo convertir la ruta para Windows.",
            ));
        }
        let folder = String::from_utf8(output.stdout).map_err(io::Error::other)?;
        let mut child = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-Command",
                concat!(
                    "$ErrorActionPreference='Stop'; ",
                    "[Console]::InputEncoding=[Text.UTF8Encoding]::new($false); ",
                    "Invoke-Item -LiteralPath ([Console]::In.ReadToEnd())"
                ),
            ])
            .stdin(std::process::Stdio::piped())
            .spawn()?;
        let written = child
            .stdin
            .take()
            .unwrap()
            .write_all(folder.trim_end_matches('\n').as_bytes());
        let status = child.wait()?;
        written?;
        status
    } else {
        Command::new("xdg-open").arg(path).status()?
    };
    #[cfg(target_os = "macos")]
    let status = Command::new("open").arg(path).status()?;
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    #[cfg(windows)]
    let status = Command::new("powershell.exe")
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .env("YGGDRASIL_FOLDER", path)
        .args([
            "-NoProfile",
            "-Command",
            "$ErrorActionPreference='Stop'; Invoke-Item -LiteralPath $env:YGGDRASIL_FOLDER",
        ])
        .status()?;
    if !status.success() {
        return Err(io::Error::other(
            "No se pudo abrir el explorador de archivos.",
        ));
    }
    Ok(())
}

pub fn valid(name: &str) -> bool {
    if name.trim().is_empty() || name.contains(['\0', '/', '\\']) || matches!(name, "." | "..") {
        return false;
    }
    if cfg!(windows) {
        let stem = name
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        if name.ends_with(['.', ' '])
            || name.contains(['<', '>', ':', '"', '|', '?', '*'])
            || name.chars().any(|c| c < ' ')
            || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (stem.starts_with("COM") || stem.starts_with("LPT"))
                && matches!(
                    stem.get(3..),
                    Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
                )
        {
            return false;
        }
        return name.encode_utf16().count() <= 255;
    }
    name.len() <= 255
}

pub fn create(parent: &Path, name: &str) -> io::Result<PathBuf> {
    if !valid(name) {
        return Err(io::Error::other("Nombre inválido"));
    }
    let path = parent.canonicalize()?.join(name);
    fs::create_dir(&path)?;
    Ok(path)
}

pub fn reveal_note(path: &Path) -> io::Result<()> {
    use std::process::Command;
    #[cfg(windows)]
    {
        Command::new("explorer.exe")
            .arg("/select,")
            .arg(path)
            .spawn()?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        let uri = path.as_os_str().as_encoded_bytes().iter().fold(
            String::from("file://"),
            |mut s, &c| {
                use std::fmt::Write;
                if c.is_ascii_alphanumeric() || b"/-._~".contains(&c) {
                    s.push(c as char)
                } else {
                    write!(s, "%{c:02X}").unwrap();
                }
                s
            },
        );
        if Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.freedesktop.FileManager1",
                "--object-path",
                "/org/freedesktop/FileManager1",
                "--method",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("['{uri}']"),
                "",
            ])
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return Ok(());
        }
        explore(path.parent().unwrap())
    }
    #[cfg(target_os = "macos")]
    if Command::new("open").arg("-R").arg(path).status()?.success() {
        Ok(())
    } else {
        Err(io::Error::other("No se pudo mostrar la nota."))
    }
}

#[cfg(unix)]
pub fn recycle(path: &Path) -> io::Result<()> {
    use std::process::Command;
    #[cfg(target_os = "linux")]
    let result = Command::new("gio")
        .args(["trash", "--"])
        .arg(path)
        .output()?;
    #[cfg(target_os = "macos")]
    let result = Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "tell application \"Finder\" to delete POSIX file (item 1 of argv)",
            "-e",
            "end run",
        ])
        .arg(path)
        .output()?;
    if result.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(
            String::from_utf8_lossy(&result.stderr).into_owned(),
        ))
    }
}

#[cfg(windows)]
mod recycle_bin;
#[cfg(windows)]
pub use recycle_bin::recycle;

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    fn links_to_other_computers_are_never_crossed() {
        let links = [
            (r"C:\v\red", r"\\equipo\c"),
            (r"C:\v\raro", r"\\?\GLOBALROOT\Device\Mup\equipo\c"),
            (r"C:\v\paso", r"red"),
            (r"C:\v\vuelta", r"vuelta"),
            (r"C:\v\cerca", r"C:\otra"),
            (r"C:\v\sube", r"..\otra"),
            (r"C:\v\disco", r"\\?\Volume{1234}\"),
        ];
        let leaves = |path: &str| {
            super::leaves(Path::new(path), |at| {
                // Con solo preguntar por algo de otro equipo ya se habría contactado.
                assert!(at.starts_with(r"C:\"), "{at:?}");
                assert!(!at.starts_with(r"C:\v\red\a.png"), "{at:?}");
                let found = links.iter().find(|(from, _)| at == Path::new(from));
                Ok(found.map(|(_, to)| to.into()))
            })
        };
        for path in ["red", "raro", "paso", "vuelta"] {
            assert!(leaves(&format!(r"C:\v\{path}\a.png")), "{path}");
        }
        for path in ["cerca", "sube", "disco", "normal", r"red\..\normal"] {
            let crossed = leaves(&format!(r"C:\v\{path}\a.png"));
            assert_eq!(crossed, path.starts_with("red"), "{path}");
        }
        assert!(super::leaves(Path::new(r"C:\a"), |_| Err(
            std::io::ErrorKind::PermissionDenied.into()
        )));
    }

    #[test]
    fn settings_survive_damage_and_keep_other_keys() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let file = root.path().join("settings.json");
        fs::write(&file, "{roto")?;
        write_setting(&file, "theme", "dark".into())?;
        write_setting(&file, "sidebar", 300.into())?;
        let all = read_settings(&file);
        assert_eq!(all["theme"], "dark");
        assert_eq!(all["sidebar"], 300);
        Ok(())
    }

    #[test]
    fn versioned_registry_keeps_identity_and_scope() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let file = root.path().join("vaults.json");
        let old = create(root.path(), "Notas")?;
        let child = create(&old, "Hija")?;
        let extra = create(root.path(), "Otra")?;
        let mut expected = serde_json::json!({
            "version": 1, "future": true, "vaults": [
                {"id": uuid::Uuid::new_v4(), "path": old, "memory_scope": "isolated", "excluded": ["privado"]},
                {"id": uuid::Uuid::new_v4(), "path": child, "memory_scope": null}
            ]
        });
        let bytes = serde_json::to_vec(&expected)?;
        fs::write(&file, &bytes)?;
        assert_eq!(load(&file)?, [old.clone(), child]);
        register(&file, &old)?;
        assert_eq!(fs::read(&file)?, bytes);
        register(&file, &extra)?;
        let added: serde_json::Value = serde_json::from_slice(&fs::read(&file)?)?;
        let new_entry = &added["vaults"][2];
        assert!(serde_json::from_value::<uuid::Uuid>(new_entry["id"].clone()).is_ok());
        assert_eq!(new_entry["memory_scope"], "global");
        rename(&file, &old, "Proyecto", false)?;
        forget(&file, &extra)?;
        let new = old.with_file_name("Proyecto");
        expected["vaults"][0]["path"] = serde_json::json!(new);
        expected["vaults"][1]["path"] = serde_json::json!(new.join("Hija"));
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&fs::read(&file)?)?,
            expected
        );
        Ok(())
    }

    #[test]
    fn legacy_and_unsupported_registries_are_not_migrated() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let file = root.path().join("vaults.json");
        let path = create(root.path(), "Notas")?;
        fs::write(&file, "[]")?;
        register(&file, &path)?;
        assert_eq!(
            serde_json::from_slice::<Vec<PathBuf>>(&fs::read(&file)?)?,
            [path.clone()]
        );
        let unknown = br#"{"version":2,"vaults":[]}"#;
        fs::write(&file, unknown)?;
        assert!(forget(&file, &path).is_err());
        assert_eq!(fs::read(&file)?, unknown);
        Ok(())
    }

    #[test]
    fn rename_and_forget_preserve_files_and_other_vaults() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let file = root.path().join("vaults.json");
        let old = create(root.path(), "Notas")?;
        let child = create(&old, "Hija")?;
        let other = create(&create(root.path(), "Otro")?, "Notas")?;
        fs::write(child.join("nota.md"), "contenido")?;
        for path in [&old, &child, &other] {
            register(&file, path)?;
        }
        for name in ["", "../Fuera", "Otro"] {
            assert!(rename(&file, &old, name, false).is_err());
        }
        assert_eq!(load(&file)?, [old.clone(), child, other.clone()]);
        assert!(matches!(
            rename(&file, &old, "Árbol", false)?,
            RegistryUpdate::Saved(_)
        ));
        let new = old.with_file_name("Árbol");
        let nested = new.join("Hija");
        assert_eq!(load(&file)?, [new.clone(), nested.clone(), other.clone()]);
        forget(&file, &new)?;
        assert_eq!(load(&file)?, [nested.clone(), other.clone()]);
        forget(&file, &nested)?;
        assert!(forget(&file, &other)?.is_empty());
        assert_eq!(fs::read_to_string(nested.join("nota.md"))?, "contenido");
        assert!(other.is_dir());
        Ok(())
    }

    #[test]
    fn retry_after_disk_move_only_updates_registry() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let file = root.path().join("vaults.json");
        let old = create(root.path(), "Antes")?;
        register(&file, &old)?;
        let new = old.with_file_name("Ahora");
        move_exclusive(&old, &new)?;
        assert!(explore(&old).is_err());
        rename(&file, &old, "Ahora", true)?;
        assert_eq!(load(&file)?, [new]);
        Ok(())
    }

    #[test]
    fn exclusive_creation_and_retry() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let file = root.path().join("vaults.json");
        assert!(load(&file)?.is_empty());
        for name in ["", " ", "..", ".", "../test", "/test", "a/b", "a\0b"] {
            assert!(!valid(name))
        }
        let path = create(root.path(), "Árbol")?;
        assert_eq!(fs::read_dir(&path)?.count(), 0);
        fs::write(path.join("nota.md"), "texto")?;
        assert_eq!(
            create(root.path(), "Árbol").unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read_to_string(path.join("nota.md"))?, "texto");
        fs::write(&file, "[")?;
        assert!(register(&file, &path).is_err());
        assert_eq!(fs::read_to_string(&file)?, "[");
        fs::write(&file, "[]")?;
        register(&file, &path)?;
        register(&file, &path)?;
        let other = create(&path, "Árbol")?;
        register(&file, &other)?;
        assert_eq!(load(&file)?, vec![path, other]);
        Ok(())
    }
}

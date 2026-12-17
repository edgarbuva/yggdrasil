//! Actualizaciones: mira en GitHub si hay una versión nueva, baja su paquete, comprueba que
//! no llegó dañado y la instala. Usa `curl`, que traen macOS, Linux y Windows 10 o posterior.
use crate::{features, storage};
use gpui::{App, Global};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const LATEST: &str = "https://api.github.com/repos/edgarbuva/yggdrasil/releases/latest";
pub const PAGE: &str = "https://github.com/edgarbuva/yggdrasil/releases/latest";
/// Preferencia: buscar al abrir la app y cada tanto mientras sigue abierta.
pub const AUTO: &str = "check_updates";
/// Cuándo se buscó por última vez, en segundos.
const CHECKED: &str = "update_checked";
/// Con la app abierta se vuelve a buscar cada tres horas.
pub const EVERY: Duration = Duration::from_secs(3 * 60 * 60);

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    assets: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Installing(String),
    Failed(String),
}

struct Current(State);
impl Global for Current {}

/// Lo que pasó con el aviso: qué versión se descartó y si falló la instalación.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notice {
    dismissed: Option<String>,
    error: Option<String>,
}
impl Global for Notice {}

/// Lo que dice el aviso flotante de actualización.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    Available(String),
    Installing(String),
    Failed(String),
}

/// El aviso que toca: una versión nueva que nadie descartó, la que se está bajando o el
/// error de instalarla. Los fallos de una búsqueda en segundo plano no molestan.
pub fn shown(state: &State, notice: &Notice) -> Option<Shown> {
    if let Some(error) = &notice.error {
        return Some(Shown::Failed(error.clone()));
    }
    match state {
        State::Available(release) if notice.dismissed.as_deref() != Some(&release.version) => {
            Some(Shown::Available(release.version.clone()))
        }
        State::Installing(version) => Some(Shown::Installing(version.clone())),
        _ => None,
    }
}

pub fn notice(cx: &App) -> Option<Shown> {
    let notice = cx.try_global::<Notice>().cloned().unwrap_or_default();
    shown(&state(cx), &notice)
}

/// Cierra el aviso: la versión ofrecida no vuelve a avisarse hasta que salga otra.
pub fn dismiss(cx: &mut App) {
    let dismissed = match state(cx) {
        State::Available(release) => Some(release.version),
        _ => cx.try_global::<Notice>().and_then(|n| n.dismissed.clone()),
    };
    cx.set_global(Notice {
        dismissed,
        error: None,
    });
    cx.refresh_windows();
}

fn install_failed(error: String, cx: &mut App) {
    let dismissed = cx.try_global::<Notice>().and_then(|n| n.dismissed.clone());
    cx.set_global(Notice {
        dismissed,
        error: Some(error.clone()),
    });
    set(State::Failed(error), cx);
}

pub fn state(cx: &App) -> State {
    cx.try_global::<Current>()
        .map_or(State::Idle, |c| c.0.clone())
}

fn set(state: State, cx: &mut App) {
    cx.set_global(Current(state));
    cx.refresh_windows();
}

pub fn auto(cx: &App) -> bool {
    let _ = cx;
    storage::setting(AUTO)
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

pub fn set_auto(on: bool, cx: &mut App) {
    storage::remember(cx, AUTO, on.into());
    cx.refresh_windows();
}

/// Al abrir busca, si está activado, y luego vuelve a buscar cada tres horas.
pub fn startup(cx: &mut App) {
    if auto(cx) {
        check(cx);
    }
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(EVERY).await;
            cx.update(|cx| {
                // Con una ya ofrecida o bajándose no hace falta preguntar otra vez.
                let busy = matches!(state(cx), State::Available(_) | State::Installing(_));
                if auto(cx) && !busy {
                    check(cx);
                }
            });
        }
    })
    .detach();
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn check(cx: &mut App) {
    if matches!(state(cx), State::Checking | State::Installing(_)) {
        return;
    }
    set(State::Checking, cx);
    storage::remember(cx, CHECKED, now().into());
    let task = cx.background_executor().spawn(async move { latest() });
    cx.spawn(async move |cx| {
        let result = task.await;
        cx.update(|cx| {
            let state = match result {
                Ok(release) if features::newer(&release.version, features::VERSION) => {
                    State::Available(release)
                }
                Ok(_) => State::UpToDate,
                Err(error) => State::Failed(error.to_string()),
            };
            set(state, cx);
        });
    })
    .detach();
}

/// Baja, comprueba e instala la versión disponible. Si todo va bien, la app se cierra para que
/// el instalador la reemplace.
pub fn install(cx: &mut App) {
    let State::Available(release) = state(cx) else {
        return;
    };
    cx.set_global(Notice::default());
    set(State::Installing(release.version.clone()), cx);
    let task = cx.background_executor().spawn(async move {
        let package = download(&release)?;
        launch(&package)
    });
    cx.spawn(async move |cx| {
        let result = task.await;
        cx.update(|cx| match result {
            Ok(()) => cx.quit(),
            Err(error) => install_failed(error.to_string(), cx),
        });
    })
    .detach();
}

/// Abre la página de la última versión en el navegador.
pub fn open_page(cx: &mut App) {
    cx.open_url(PAGE);
}

// ------------------------------------------------------------------ GitHub

pub(crate) fn curl() -> Command {
    let mut command = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    command.args(["--fail", "--silent", "--show-error", "--location"]);
    command.args(["--max-time", "600", "--user-agent", "Yggdrasil"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Sin ventana de consola.
        command.creation_flags(0x0800_0000);
    }
    command
}

pub(crate) fn fetch(url: &str) -> io::Result<String> {
    let out = curl()
        .args(["--header", "Accept: application/vnd.github+json", url])
        .output()
        .map_err(|e| io::Error::other(format!("No se pudo usar curl. {e}")))?;
    if !out.status.success() {
        return Err(io::Error::other(
            "No se pudo consultar GitHub. Revisa la conexión.",
        ));
    }
    String::from_utf8(out.stdout).map_err(io::Error::other)
}

pub fn latest() -> io::Result<Release> {
    parse(&fetch(LATEST)?)
}

pub fn parse(json: &str) -> io::Result<Release> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(io::Error::other)?;
    let tag = value["tag_name"].as_str().unwrap_or_default();
    let version = tag.strip_prefix('v').unwrap_or(tag).to_owned();
    if version.is_empty() {
        return Err(io::Error::other("GitHub no dijo qué versión es la última."));
    }
    let assets = value["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let name = a["name"].as_str()?.to_owned();
            let url = a["browser_download_url"].as_str()?.to_owned();
            Some((name, url))
        })
        .collect();
    Ok(Release {
        version,
        notes: value["body"].as_str().unwrap_or_default().to_owned(),
        assets,
    })
}

/// El paquete que sirve para este sistema.
pub fn package(version: &str, os: &str) -> Option<String> {
    Some(match os {
        "windows" => format!("yggdrasil-{version}-windows-x64-setup.exe"),
        "macos" => format!("yggdrasil-{version}-macos-universal.dmg"),
        "linux" => format!("yggdrasil-{version}-linux-x64.tar.gz"),
        _ => return None,
    })
}

/// La suma que `SHA256SUMS.txt` da para un archivo.
pub fn expected_sum(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (sum, file) = line.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| sum.to_lowercase())
    })
}

pub fn sum_of(path: &Path) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut file = fs::File::open(path)?;
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let read = io::Read::read(&mut file, &mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

fn download(release: &Release) -> io::Result<PathBuf> {
    let name = package(&release.version, std::env::consts::OS)
        .ok_or_else(|| io::Error::other("No hay paquete para este sistema."))?;
    let url = |file: &str| {
        release
            .assets
            .iter()
            .find(|(n, _)| n == file)
            .map(|(_, url)| url.clone())
            .ok_or_else(|| io::Error::other(format!("La versión no trae «{file}».")))
    };
    let (package_url, sums_url) = (url(&name)?, url("SHA256SUMS.txt")?);
    let folder = storage::data()?.join("actualizaciones");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder)?;
    let path = folder.join(&name);
    let status = curl()
        .arg("--output")
        .arg(&path)
        .arg(&package_url)
        .status()?;
    if !status.success() {
        return Err(io::Error::other("No se pudo bajar la actualización."));
    }
    let sums = fetch(&sums_url)?;
    let expected = expected_sum(&sums, &name)
        .ok_or_else(|| io::Error::other("La versión no trae la suma del paquete."))?;
    if sum_of(&path)? != expected {
        let _ = fs::remove_file(&path);
        return Err(io::Error::other(
            "El paquete llegó dañado: no se instala. Vuelve a intentarlo.",
        ));
    }
    Ok(path)
}

// ------------------------------------------------------------------ Instalar

/// Pone en marcha la instalación. La app debe cerrarse justo después.
fn launch(package: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Inno Setup cierra lo que quede abierto. En modo silencioso no abre la app al
        // terminar, así que `cmd` espera al instalador y la vuelve a abrir.
        let exe = std::env::current_exe()?;
        Command::new("cmd.exe")
            .raw_arg(relaunch_script(package, &exe))
            .creation_flags(0x0800_0000)
            .spawn()?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let exe = std::env::current_exe()?;
        let Some(bundle) = exe
            .ancestors()
            .find(|p| p.extension().is_some_and(|e| e == "app"))
        else {
            return Err(io::Error::other(
                "Esta copia no está dentro de una app: abre la descarga y cámbiala a mano.",
            ));
        };
        let mount = package.with_extension("montado");
        // Espera a que la app se cierre, cambia el paquete y la vuelve a abrir.
        let script = r#"
            while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
            hdiutil attach -nobrowse -quiet -mountpoint "$3" "$2" || exit 1
            app=$(find "$3" -maxdepth 1 -name '*.app' | head -n 1)
            if [ -n "$app" ]; then
                rm -rf "$4.nueva" && cp -R "$app" "$4.nueva" && rm -rf "$4" && mv "$4.nueva" "$4"
            fi
            hdiutil detach -quiet "$3"
            open "$4"
        "#;
        Command::new("/bin/sh")
            .args(["-c", script, "actualizar"])
            .arg(std::process::id().to_string())
            .arg(package)
            .arg(&mount)
            .arg(bundle)
            .spawn()?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        let exe = std::env::current_exe()?;
        let folder = package.with_extension("").with_extension("");
        fs::create_dir_all(&folder)?;
        let status = Command::new("tar")
            .arg("-xzf")
            .arg(package)
            .arg("-C")
            .arg(&folder)
            .status()?;
        if !status.success() {
            return Err(io::Error::other("No se pudo abrir el paquete."));
        }
        let new =
            find_binary(&folder).ok_or_else(|| io::Error::other("El paquete no trae la app."))?;
        // Junto a la actual y luego encima: Linux deja reemplazar un programa abierto.
        let next = exe.with_extension("nueva");
        fs::copy(&new, &next).map_err(|_| {
            io::Error::other(
                "No se puede escribir donde está instalada (¿con el paquete .deb?). \
                 Descarga la nueva desde la página de versiones.",
            )
        })?;
        fs::rename(&next, &exe)?;
        Command::new(&exe).spawn()?;
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = package;
        Err(io::Error::other("Este sistema se actualiza a mano."))
    }
}

/// Órdenes para `cmd`: instala en silencio, espera a que termine y abre la app otra vez.
/// `/s` hace que `cmd` quite solo las comillas de fuera y deje las de las rutas.
// Solo Windows la usa; la prueba la comprueba en todos los sistemas.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn relaunch_script(package: &Path, exe: &Path) -> String {
    format!(
        r#"/d /s /c "start "" /wait "{}" /SILENT /SUPPRESSMSGBOXES /CLOSEAPPLICATIONS /NORESTART & start "" "{}""#,
        package.display(),
        exe.display()
    )
}

#[cfg(target_os = "linux")]
fn find_binary(folder: &Path) -> Option<PathBuf> {
    let mut pending = vec![folder.to_owned()];
    while let Some(dir) = pending.pop() {
        for item in fs::read_dir(&dir).ok()?.flatten() {
            let path = item.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.file_name().is_some_and(|n| n == "yggdrasil") {
                return Some(path);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Baja de verdad el paquete de la última versión para este sistema y comprueba su suma.
    /// Necesita red: `cargo test -- --ignored downloads_and_verifies`.
    #[test]
    #[ignore]
    fn downloads_and_verifies_the_real_latest_package() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        // Unsafe solo porque cambia el entorno; ninguna otra prueba lee esta variable.
        unsafe { std::env::set_var("YGGDRASIL_DATA", dir.path()) };
        let release = latest()?;
        let package = download(&release)?;
        assert!(package.metadata()?.len() > 1_000_000);
        Ok(())
    }

    #[test]
    fn reads_the_release_github_gives() {
        let json = r#"{"tag_name": "v1.3.0", "body": "- Algo nuevo",
            "assets": [{"name": "SHA256SUMS.txt", "browser_download_url": "https://x/s"},
                       {"name": "yggdrasil-1.3.0-macos-universal.dmg", "browser_download_url": "https://x/d"}]}"#;
        let release = parse(json).unwrap();
        assert_eq!(release.version, "1.3.0");
        assert_eq!(release.notes, "- Algo nuevo");
        assert_eq!(release.assets.len(), 2);
        assert!(parse("{}").is_err());
        assert!(parse("no es json").is_err());
    }

    #[test]
    fn the_notice_offers_each_version_once_and_shows_install_errors() {
        let release = |version: &str| Release {
            version: version.into(),
            notes: String::new(),
            assets: vec![],
        };
        let available = State::Available(release("9.0.0"));
        let fresh = Notice::default();
        assert_eq!(
            shown(&available, &fresh),
            Some(Shown::Available("9.0.0".into()))
        );
        let dismissed = Notice {
            dismissed: Some("9.0.0".into()),
            error: None,
        };
        assert_eq!(shown(&available, &dismissed), None);
        assert_eq!(
            shown(&State::Available(release("9.1.0")), &dismissed),
            Some(Shown::Available("9.1.0".into()))
        );
        assert_eq!(
            shown(&State::Installing("9.0.0".into()), &dismissed),
            Some(Shown::Installing("9.0.0".into()))
        );
        // Un fallo al buscar en segundo plano no avisa; uno al instalar, sí.
        assert_eq!(shown(&State::Failed("sin red".into()), &fresh), None);
        let failed = Notice {
            dismissed: None,
            error: Some("dañado".into()),
        };
        assert_eq!(
            shown(&State::Failed("dañado".into()), &failed),
            Some(Shown::Failed("dañado".into()))
        );
        assert_eq!(shown(&State::UpToDate, &fresh), None);
    }

    #[test]
    fn the_installer_reopens_the_app_when_it_finishes() {
        let script = relaunch_script(
            Path::new(r"C:\Datos\Mi app\setup.exe"),
            Path::new(r"C:\Programas\Yggdrasil\yggdrasil.exe"),
        );
        assert!(script.starts_with(r#"/d /s /c ""#));
        assert!(script.contains(r#"start "" /wait "C:\Datos\Mi app\setup.exe" /SILENT"#));
        assert!(script.ends_with(r#"& start "" "C:\Programas\Yggdrasil\yggdrasil.exe""#));
    }

    #[test]
    fn picks_the_package_of_each_system() {
        assert_eq!(
            package("1.3.0", "windows").as_deref(),
            Some("yggdrasil-1.3.0-windows-x64-setup.exe")
        );
        assert_eq!(
            package("1.3.0", "macos").as_deref(),
            Some("yggdrasil-1.3.0-macos-universal.dmg")
        );
        assert_eq!(
            package("1.3.0", "linux").as_deref(),
            Some("yggdrasil-1.3.0-linux-x64.tar.gz")
        );
        assert_eq!(package("1.3.0", "freebsd"), None);
    }

    #[test]
    fn only_a_package_with_the_published_sum_passes() -> io::Result<()> {
        let sums = "ABC123  yggdrasil-1.3.0-linux-x64.tar.gz\n\
                    def456 *yggdrasil-1.3.0-windows-x64-setup.exe\n";
        assert_eq!(
            expected_sum(sums, "yggdrasil-1.3.0-linux-x64.tar.gz").as_deref(),
            Some("abc123")
        );
        assert_eq!(
            expected_sum(sums, "yggdrasil-1.3.0-windows-x64-setup.exe").as_deref(),
            Some("def456")
        );
        assert_eq!(expected_sum(sums, "otro"), None);
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("a");
        fs::write(&file, "hola")?;
        assert_eq!(
            sum_of(&file)?,
            "b221d9dbb083a7f33428d7c2a3c3198ae925614d70210e28716ccaa7cd4ddb79"
        );
        Ok(())
    }
}

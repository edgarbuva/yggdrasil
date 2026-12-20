use gpui::{App, PathPromptOptions, Task};
use std::path::PathBuf;

pub fn choose(cx: &App) -> Task<Result<Option<PathBuf>, String>> {
    #[cfg(target_os = "linux")]
    if std::env::var_os("WSL_DISTRO_NAME").is_some() {
        return cx
            .background_executor()
            .spawn(async { windows_folder().map_err(|e| e.to_string()) });
    }
    let dialog = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some("Elegir carpeta".into()),
    });
    cx.background_executor().spawn(async move {
        let paths = dialog
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        Ok(paths.and_then(|mut paths| paths.pop()))
    })
}

pub fn image(cx: &App) -> Task<Result<Option<PathBuf>, String>> {
    let dialog = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("Elegir imagen".into()),
    });
    cx.background_executor().spawn(async move {
        let paths = dialog
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        Ok(paths.and_then(|mut paths| paths.pop()))
    })
}

/// Un archivo cualquiera, con el texto dado en el botón del diálogo.
pub fn file(cx: &App, prompt: &'static str) -> Task<Result<Option<PathBuf>, String>> {
    let dialog = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(prompt.into()),
    });
    cx.background_executor().spawn(async move {
        let paths = dialog
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        Ok(paths.and_then(|mut paths| paths.pop()))
    })
}

pub fn package(cx: &App) -> Task<Result<Option<PathBuf>, String>> {
    let dialog = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("Elegir paquete .tar.gz".into()),
    });
    cx.background_executor().spawn(async move {
        let paths = dialog
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        Ok(paths.and_then(|mut paths| paths.pop()))
    })
}

// WSLg can display the window without providing a Linux desktop portal.
#[cfg(target_os = "linux")]
fn windows_folder() -> std::io::Result<Option<PathBuf>> {
    use std::{io, process::Command};
    let dialog = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-STA",
            "-Command",
            r#"
        $ErrorActionPreference = 'Stop'
        Add-Type -AssemblyName System.Windows.Forms
        $folder = [System.Windows.Forms.FolderBrowserDialog]::new()
        $folder.ShowNewFolderButton = $false
        if ($folder.ShowDialog() -eq 'OK') {
            [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
            [Console]::Write($folder.SelectedPath)
        }
    "#,
        ])
        .output()?;
    if !dialog.status.success() {
        return Err(io::Error::other("Error del selector de Windows"));
    }
    if dialog.stdout.is_empty() {
        return Ok(None);
    }
    let path = String::from_utf8(dialog.stdout).map_err(io::Error::other)?;
    let result = Command::new("wslpath").args(["-u", &path]).output()?;
    if !result.status.success() {
        return Err(io::Error::other("Ruta inaccesible desde WSL"));
    }
    let path = String::from_utf8(result.stdout).map_err(io::Error::other)?;
    Ok(Some(PathBuf::from(path.trim_end_matches('\n'))))
}

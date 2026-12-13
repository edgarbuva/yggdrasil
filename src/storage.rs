use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub fn registry() -> io::Result<PathBuf> {
    dirs::data_local_dir()
        .map(|p| p.join("yggdrasil/vaults.json"))
        .ok_or_else(|| io::Error::other("Directorio de datos no disponible"))
}

pub fn load(file: &Path) -> io::Result<Vec<PathBuf>> {
    let bytes = match fs::read(file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    if bytes.is_empty() {
        return Ok(vec![]);
    }
    let paths: Vec<PathBuf> = serde_json::from_slice(&bytes)?;
    if paths
        .iter()
        .any(|p| !p.is_absolute() || p.file_name().is_none())
    {
        return Err(io::Error::other("Ruta inválida en el registro"));
    }
    Ok(paths)
}

pub fn register(file: &Path, path: &Path) -> io::Result<Vec<PathBuf>> {
    let dir = file
        .parent()
        .ok_or_else(|| io::Error::other("Registro sin directorio"))?;
    fs::create_dir_all(dir)?;
    let lock = fs::File::create(dir.join("vaults.lock"))?;
    lock.lock()?;
    let mut paths = load(file)?;
    if !paths.iter().any(|p| p == path) {
        paths.push(path.to_owned());
        let mut temp = NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut temp, &paths)?;
        temp.flush()?;
        temp.as_file().sync_all()?;
        temp.persist(file)?;
    }
    Ok(paths)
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

#[cfg(test)]
mod tests {
    use super::*;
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

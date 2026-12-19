//! Notas diarias, notas únicas y plantillas: dónde van, cómo se llaman y con qué empiezan.
//!
//! Lo usan la app y el servidor MCP, para que una nota de hoy creada por la IA sea la
//! misma que abre la persona con su atajo.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

use jiff::{Zoned, civil::Date};

/// Carpeta de las notas diarias, desde la raíz de la bóveda.
pub const DAILY_FOLDER: &str = "daily_folder";
/// Formato del nombre de la nota diaria, como el de `strftime`.
pub const DAILY_FORMAT: &str = "daily_format";
/// Plantilla con la que nace cada nota diaria: su nombre, sin `.md`.
pub const DAILY_TEMPLATE: &str = "daily_template";
/// Carpeta de plantillas de antes, desde la raíz de la bóveda. Ya no se ofrece en
/// Configuración: sus plantillas se siguen leyendo, junto a las de la carpeta de sistema.
pub const TEMPLATES: &str = "templates_folder";
/// La carpeta de sistema de las plantillas, desde la raíz de la bóveda. Empieza por un punto:
/// no sale en el explorador, ni en la búsqueda, ni en el índice.
pub const TEMPLATES_DIR: [&str; 2] = [".yggdrasil", "templates"];
/// Carpeta de las notas únicas, desde la raíz de la bóveda. Vacía: la raíz.
pub const UNIQUE_FOLDER: &str = "unique_folder";

const DEFAULT_DAILY: &str = "Diario";
const DEFAULT_FORMAT: &str = "%Y-%m-%d";
const DEFAULT_TEMPLATES: &str = "Plantillas";
/// Una plantilla mayor que esto no es una plantilla: no se lee entera.
const MAX_TEMPLATE: u64 = 256 * 1024;

/// Los ajustes de Escritura que deciden dónde nacen estas notas.
#[derive(Clone, Debug, PartialEq)]
pub struct Kit {
    pub daily_folder: String,
    pub daily_format: String,
    pub daily_template: String,
    pub templates: String,
    pub unique_folder: String,
}

impl Default for Kit {
    fn default() -> Self {
        Kit {
            daily_folder: DEFAULT_DAILY.into(),
            daily_format: DEFAULT_FORMAT.into(),
            daily_template: String::new(),
            templates: DEFAULT_TEMPLATES.into(),
            unique_folder: String::new(),
        }
    }
}

impl Kit {
    /// Los ajustes guardados en la carpeta de datos `data`.
    pub fn load(data: &Path) -> Kit {
        Kit::from(|key| crate::storage::setting_in(data, key))
    }

    /// Los ajustes de la carpeta de datos de siempre.
    pub fn current() -> Kit {
        Kit::from(crate::storage::setting)
    }

    fn from(read: impl Fn(&str) -> Option<serde_json::Value>) -> Kit {
        let text = |key: &str, default: &str| {
            read(key)
                .and_then(|value| value.as_str().map(str::to_owned))
                .unwrap_or_else(|| default.to_owned())
        };
        let format = text(DAILY_FORMAT, DEFAULT_FORMAT);
        Kit {
            daily_folder: text(DAILY_FOLDER, DEFAULT_DAILY),
            daily_format: if format.trim().is_empty() {
                DEFAULT_FORMAT.into()
            } else {
                format
            },
            daily_template: text(DAILY_TEMPLATE, ""),
            templates: Some(text(TEMPLATES, DEFAULT_TEMPLATES))
                .filter(|folder| !folder.trim().is_empty())
                .unwrap_or_else(|| DEFAULT_TEMPLATES.into()),
            unique_folder: text(UNIQUE_FOLDER, ""),
        }
    }
}

/// Partes de una carpeta escrita a mano (`Diario/2026`), sin saltar fuera de la bóveda.
pub fn folder(written: &str) -> io::Result<Vec<String>> {
    let parts: Vec<String> = written
        .split(['/', '\\'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    if parts
        .iter()
        .any(|part| part == "." || part == ".." || !crate::storage::valid(part))
    {
        return Err(io::Error::other(format!(
            "«{written}» no es una carpeta válida de la bóveda."
        )));
    }
    Ok(parts)
}

/// `dir` es una carpeta de verdad dentro de `root`: ningún tramo es un enlace.
pub fn real_folder(root: &Path, dir: &Path) -> bool {
    dir.starts_with(root)
        && dir
            .ancestors()
            .take_while(|at| at.starts_with(root))
            .all(|at| fs::symlink_metadata(at).is_ok_and(|meta| meta.is_dir()))
}

fn join(root: &Path, parts: &[String]) -> PathBuf {
    parts
        .iter()
        .fold(root.to_owned(), |path, part| path.join(part))
}

/// Lee una fecha `AAAA-MM-DD`.
pub fn date(written: &str) -> io::Result<Date> {
    written
        .trim()
        .parse()
        .map_err(|_| io::Error::other(format!("«{written}» no es una fecha AAAA-MM-DD.")))
}

/// Ruta de la nota diaria de `day`. El formato puede llevar «/» para repartir por carpetas.
pub fn daily_path(root: &Path, kit: &Kit, day: Date) -> io::Result<PathBuf> {
    let name = jiff::fmt::strtime::format(kit.daily_format.as_str(), day).map_err(|_| {
        io::Error::other(format!(
            "El formato «{}» de las notas diarias no se entiende.",
            kit.daily_format
        ))
    })?;
    let mut parts = folder(&kit.daily_folder)?;
    let mut named = folder(&name)?;
    let Some(last) = named.pop() else {
        return Err(io::Error::other(
            "El formato de las notas diarias da un nombre vacío.",
        ));
    };
    parts.extend(named);
    Ok(join(root, &parts).join(format!("{}.md", last.trim_end_matches(".md"))))
}

/// Nombre de una nota única: la fecha y la hora hasta el minuto, `AAAAMMDDHHmm`.
pub fn unique_stem(now: &Zoned) -> String {
    now.strftime("%Y%m%d%H%M").to_string()
}

/// Ruta libre para una nota única creada en `now`: si ya hay una en ese minuto, «-2», «-3»…
pub fn unique_path(root: &Path, kit: &Kit, now: &Zoned) -> io::Result<PathBuf> {
    let dir = join(root, &folder(&kit.unique_folder)?);
    let stem = unique_stem(now);
    (1..1000)
        .map(|n| match n {
            1 => dir.join(format!("{stem}.md")),
            n => dir.join(format!("{stem}-{n}.md")),
        })
        .find(|path| !path.exists())
        .ok_or_else(|| io::Error::other("No queda un nombre libre para la nota única."))
}

/// Una plantilla de la bóveda.
#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub name: String,
    pub path: PathBuf,
}

/// La carpeta de sistema de las plantillas de la bóveda `root`.
pub fn template_dir(root: &Path) -> PathBuf {
    TEMPLATES_DIR
        .iter()
        .fold(root.to_owned(), |path, part| path.join(part))
}

/// Crea la carpeta de sistema de las plantillas si falta, sin seguir enlaces.
pub fn ensure_template_dir(root: &Path) -> io::Result<PathBuf> {
    let dir = template_dir(root);
    fs::create_dir_all(&dir)?;
    if !real_folder(root, &dir) {
        return Err(io::Error::other(
            "La carpeta de plantillas no es una carpeta de la bóveda.",
        ));
    }
    Ok(dir)
}

/// Las plantillas por nombre: las de la carpeta de sistema y las de la carpeta de antes
/// (`kit.templates`). Si dos se llaman igual, gana la de sistema. Sin bajar a subcarpetas.
pub fn templates(root: &Path, kit: &Kit) -> Vec<Template> {
    let mut found = templates_in(root, &template_dir(root));
    if let Ok(parts) = folder(&kit.templates) {
        for old in templates_in(root, &join(root, &parts)) {
            let name = old.name.to_lowercase();
            if !found.iter().any(|t| t.name.to_lowercase() == name) {
                found.push(old);
            }
        }
    }
    found.sort_by_key(|template| template.name.to_lowercase());
    found
}

fn templates_in(root: &Path, dir: &Path) -> Vec<Template> {
    // Una carpeta que sea un enlace podría llevar fuera de la bóveda.
    if !real_folder(root, dir) {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| fs::symlink_metadata(entry.path()).is_ok_and(|meta| meta.is_file()))
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("md"))
        })
        .filter_map(|path| {
            let name = path.file_stem()?.to_string_lossy().into_owned();
            Some(Template { name, path })
        })
        .collect()
}

/// El nombre de una plantilla escrito a mano, sin `.md` ni espacios de los lados.
fn template_name(name: &str) -> io::Result<String> {
    let name = name.trim();
    let name = name.strip_suffix(".md").unwrap_or(name).trim();
    if !crate::storage::valid(name) || name.starts_with('.') {
        return Err(io::Error::other(format!(
            "«{name}» no sirve como nombre de plantilla."
        )));
    }
    Ok(name.to_owned())
}

/// Guarda `text` como la plantilla `name` en la carpeta de sistema, sin pisar ninguna.
pub fn save_template(root: &Path, name: &str, text: &str) -> io::Result<PathBuf> {
    let name = template_name(name)?;
    let wanted = name.to_lowercase();
    if templates_in(root, &template_dir(root))
        .iter()
        .any(|t| t.name.to_lowercase() == wanted)
    {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("Ya hay una plantilla «{name}»."),
        ));
    }
    let path = ensure_template_dir(root)?.join(format!("{name}.md"));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                io::Error::new(e.kind(), format!("Ya hay una plantilla «{name}»."))
            } else {
                e
            }
        })?;
    io::Write::write_all(&mut file, text.as_bytes())?;
    Ok(path)
}

/// `base` si no hay una plantilla con ese nombre en la carpeta de sistema; si la hay,
/// «base 2», «base 3»…
pub fn free_template_name(root: &Path, base: &str) -> String {
    let taken: Vec<String> = templates_in(root, &template_dir(root))
        .into_iter()
        .map(|t| t.name.to_lowercase())
        .collect();
    let base = base.trim();
    (1..)
        .map(|n| {
            if n == 1 {
                base.to_owned()
            } else {
                format!("{base} {n}")
            }
        })
        .find(|name| !taken.contains(&name.to_lowercase()))
        .unwrap_or_else(|| base.to_owned())
}

/// La plantilla que se llama `name` (sin distinguir mayúsculas), o un error que lo explica.
pub fn template(root: &Path, kit: &Kit, name: &str) -> io::Result<Template> {
    let wanted = name.trim().trim_end_matches(".md").to_lowercase();
    templates(root, kit)
        .into_iter()
        .find(|template| template.name.to_lowercase() == wanted)
        .ok_or_else(|| {
            io::Error::other(format!(
                "No hay una plantilla «{name}». Se guardan en la carpeta de sistema {}.",
                TEMPLATES_DIR.join("/")
            ))
        })
}

/// El texto de una plantilla, sin leer archivos enormes.
pub fn read_template(path: &Path) -> io::Result<String> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() {
        return Err(io::Error::other(
            "La plantilla no es una nota de la bóveda.",
        ));
    }
    if meta.len() > MAX_TEMPLATE {
        return Err(io::Error::other("La plantilla es demasiado grande."));
    }
    fs::read_to_string(path)
}

/// Rellena las variables de una plantilla: `{{fecha}}`, `{{hora}}` y `{{titulo}}`, con sus
/// nombres en inglés (`{{date}}`, `{{time}}`, `{{title}}`), y `{{fecha:%d/%m/%Y}}` para elegir
/// el formato. Lo que no se reconoce se deja tal cual.
pub fn fill(text: &str, title: &str, now: &Zoned) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let inner = after[..end].trim();
        let (name, format) = match inner.split_once(':') {
            Some((name, format)) => (name.trim(), Some(format)),
            None => (inner, None),
        };
        let value = match (name.to_lowercase().as_str(), format) {
            ("titulo" | "título" | "title", None) => Some(title.to_owned()),
            ("fecha" | "date", None) => Some(now.strftime("%Y-%m-%d").to_string()),
            ("hora" | "time", None) => Some(now.strftime("%H:%M").to_string()),
            ("fecha" | "date" | "hora" | "time", Some(format)) => {
                jiff::fmt::strtime::format(format, now).ok()
            }
            _ => None,
        };
        match value {
            Some(value) => out.push_str(&value),
            None => out.push_str(&rest[start..start + 2 + end + 2]),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

/// Texto con el que nace una nota: la plantilla rellenada, o nada si no hay plantilla.
pub fn starting_text(template: Option<&Path>, title: &str, now: &Zoned) -> io::Result<String> {
    match template {
        Some(path) => Ok(fill(&read_template(path)?, title, now)),
        None => Ok(String::new()),
    }
}

/// Texto con el que nace la nota diaria: su plantilla, si está elegida y existe.
pub fn daily_text(root: &Path, kit: &Kit, title: &str, now: &Zoned) -> io::Result<String> {
    if kit.daily_template.trim().is_empty() {
        return Ok(String::new());
    }
    let template = template(root, kit, &kit.daily_template)?;
    starting_text(Some(&template.path), title, now)
}

/// Crea las carpetas que falten hasta `path`, sin salir de `root`.
pub fn ensure_parent(root: &Path, path: &Path) -> io::Result<()> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    let Ok(rest) = parent.strip_prefix(root) else {
        return Err(io::Error::other("La nota quedaría fuera de la bóveda."));
    };
    // Tramo a tramo: ninguna carpeta puede ser un enlace que saque de la bóveda.
    let mut at = root.to_owned();
    for part in rest.components() {
        if !matches!(part, std::path::Component::Normal(_)) {
            return Err(io::Error::other("La nota quedaría fuera de la bóveda."));
        }
        at.push(part);
        match fs::symlink_metadata(&at) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                return Err(io::Error::other(
                    "Una carpeta del camino no es una carpeta.",
                ));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => fs::create_dir(&at)?,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Los días que tienen nota diaria, del más reciente al más antiguo. Un archivo cuenta si su
/// ruta dentro de la carpeta del diario se lee con el formato de los ajustes.
pub fn days(root: &Path, kit: &Kit) -> Vec<(Date, PathBuf)> {
    let Ok(parts) = folder(&kit.daily_folder) else {
        return Vec::new();
    };
    let base = join(root, &parts);
    // Como en las plantillas: un enlace podría listar notas de fuera de la bóveda.
    if !real_folder(root, &base) {
        return Vec::new();
    }
    let format = kit.daily_format.trim_end_matches(".md");
    let mut out = Vec::new();
    let mut pending = vec![base.clone()];
    // El formato puede repartir por carpetas («%Y/%m/%d»): no se baja más de lo que pide.
    let depth = format.matches('/').count();
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let level = path
                .strip_prefix(&base)
                .map_or(0, |p| p.components().count());
            if kind.is_dir() {
                if level <= depth {
                    pending.push(path);
                }
                continue;
            }
            if !kind.is_file() || path.extension().is_none_or(|e| e != "md") {
                continue;
            }
            let Ok(inner) = path
                .with_extension("")
                .strip_prefix(&base)
                .map(Path::to_owned)
            else {
                continue;
            };
            let written = inner
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            if let Ok(day) = jiff::fmt::strtime::parse(format, &written).and_then(|t| t.to_date()) {
                out.push((day, path));
            }
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    out.dedup_by_key(|(day, _)| *day);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moment() -> Zoned {
        "2026-12-17T09:05:00[UTC]".parse().unwrap()
    }

    #[test]
    fn fills_spanish_and_english_variables_and_keeps_the_rest() {
        let text = "# {{titulo}}\n{{fecha}} {{hora}} · {{date:%d/%m/%Y}} {{ title }}\n{{otra}} {{";
        assert_eq!(
            fill(text, "Reunión", &moment()),
            "# Reunión\n2026-12-17 09:05 · 17/12/2026 Reunión\n{{otra}} {{"
        );
    }

    #[test]
    fn daily_notes_follow_the_folder_and_format() {
        let root = Path::new("bóveda");
        let mut kit = Kit::default();
        let day = date("2026-12-17").unwrap();
        assert_eq!(
            daily_path(root, &kit, day).unwrap(),
            root.join("Diario").join("2026-12-17.md")
        );
        kit.daily_format = "%Y/%m-%d".into();
        kit.daily_folder = "Diario/Trabajo".into();
        assert_eq!(
            daily_path(root, &kit, day).unwrap(),
            root.join("Diario")
                .join("Trabajo")
                .join("2026")
                .join("12-17.md")
        );
        kit.daily_folder = "../fuera".into();
        assert!(daily_path(root, &kit, day).is_err());
        assert!(date("17/12/2026").is_err());
    }

    #[test]
    fn unique_notes_never_repeat_a_name() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let kit = Kit {
            unique_folder: "Ideas".into(),
            ..Kit::default()
        };
        let first = unique_path(dir.path(), &kit, &moment())?;
        assert_eq!(first, dir.path().join("Ideas").join("202612170905.md"));
        ensure_parent(dir.path(), &first)?;
        fs::write(&first, "")?;
        let second = unique_path(dir.path(), &kit, &moment())?;
        assert_eq!(second, dir.path().join("Ideas").join("202612170905-2.md"));
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn linked_folders_never_lead_out_of_the_vault() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let (root, outside) = (dir.path().join("bóveda"), dir.path().join("fuera"));
        fs::create_dir_all(&root)?;
        fs::create_dir_all(&outside)?;
        fs::write(outside.join("Secreto.md"), "clave")?;
        std::os::unix::fs::symlink(&outside, root.join("Plantillas"))?;
        std::os::unix::fs::symlink(&outside, root.join("Diario"))?;
        fs::write(outside.join("2026-12-16.md"), "ajena")?;
        assert!(templates(&root, &Kit::default()).is_empty());
        assert!(days(&root, &Kit::default()).is_empty());
        let path = daily_path(&root, &Kit::default(), date("2026-12-17")?)?;
        assert!(ensure_parent(&root, &path).is_err());
        Ok(())
    }

    #[test]
    fn templates_are_listed_by_name_and_found_without_case() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let folder = template_dir(dir.path());
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("Reunión.md"), "# {{titulo}}")?;
        fs::write(folder.join("diario.md"), "{{fecha}}")?;
        fs::write(folder.join("nota.txt"), "no")?;
        let kit = Kit::default();
        let names: Vec<_> = templates(dir.path(), &kit)
            .into_iter()
            .map(|t| t.name)
            .collect();
        assert_eq!(names, ["diario", "Reunión"]);
        let found = template(dir.path(), &kit, "reunión")?;
        assert_eq!(
            starting_text(Some(&found.path), "Lunes", &moment())?,
            "# Lunes"
        );
        assert!(template(dir.path(), &kit, "Otra").is_err());
        let daily = Kit {
            daily_template: "Diario".into(),
            ..Kit::default()
        };
        assert_eq!(
            daily_text(dir.path(), &daily, "x", &moment())?,
            "2026-12-17"
        );
        Ok(())
    }

    /// Las plantillas viven en la carpeta de sistema; las de la carpeta de antes se siguen
    /// leyendo, y si se llaman igual gana la de sistema.
    #[test]
    fn templates_live_in_the_system_folder() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let kit = Kit::default();
        assert!(templates(root, &kit).is_empty());
        let saved = save_template(root, "Reunión", "# {{titulo}}")?;
        assert_eq!(
            saved,
            root.join(".yggdrasil").join("templates").join("Reunión.md")
        );
        assert_eq!(fs::read_to_string(&saved)?, "# {{titulo}}");
        // No pisa una que ya existe y rechaza nombres que saldrían de la carpeta.
        let error = save_template(root, "reunión.md", "otra").unwrap_err();
        assert!(
            error.to_string().contains("Ya hay una plantilla"),
            "{error}"
        );
        assert!(save_template(root, "../fuera", "x").is_err());
        assert!(save_template(root, "  ", "x").is_err());
        assert_eq!(free_template_name(root, "Reunión"), "Reunión 2");
        assert_eq!(free_template_name(root, "Libro"), "Libro");
        fs::create_dir(root.join("Plantillas"))?;
        fs::write(root.join("Plantillas/Reunión.md"), "vieja")?;
        fs::write(root.join("Plantillas/Diario.md"), "{{fecha}}")?;
        let found = templates(root, &kit);
        let names: Vec<_> = found.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Diario", "Reunión"]);
        assert_eq!(found[1].path, saved);
        Ok(())
    }

    #[test]
    fn days_are_found_with_the_daily_format_newest_first() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let kit = Kit {
            daily_folder: "Diario".into(),
            daily_format: "%Y/%m/%Y-%m-%d".into(),
            ..Kit::default()
        };
        for day in ["2026-03-14", "2026-01-02", "2025-12-31"] {
            let path = daily_path(root, &kit, date(day)?)?;
            ensure_parent(root, &path)?;
            fs::write(path, day)?;
        }
        fs::write(root.join("Diario/2026/03/Suelta.md"), "no es un día")?;
        let found: Vec<String> = days(root, &kit)
            .into_iter()
            .map(|(d, _)| d.to_string())
            .collect();
        assert_eq!(found, ["2026-03-14", "2026-01-02", "2025-12-31"]);
        Ok(())
    }
}

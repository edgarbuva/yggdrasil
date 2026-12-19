//! Temas propios: archivos JSON con los colores, el redondeo y la letra de la app. Viven en la
//! carpeta «temas» de los datos, y un plugin activo puede traer los suyos en su carpeta
//! `themes`. Lo que un tema no diga se queda como en el de fábrica.
use crate::{
    plugins::registry::Registry,
    storage,
    theme::{DARK, LIGHT, Theme},
};
use gpui::{Hsla, Rgba, SharedString};
use serde_json::{Map, Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Un tema es texto corto: algo mayor no es un tema.
const MAX: u64 = 64 * 1024;
const MOST: usize = 100;

/// Un archivo de tema que se puede elegir.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Con lo que se recuerda: el nombre del archivo, o `plugin/archivo`.
    pub id: String,
    pub name: String,
    pub path: PathBuf,
}

pub fn folder(data: &Path) -> PathBuf {
    data.join("temas")
}

fn inside(dir: &Path, prefix: &str, out: &mut Vec<Entry>) {
    for item in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = item.path();
        if path.extension().is_none_or(|e| e != "json")
            || !item.file_type().is_ok_and(|kind| kind.is_file())
        {
            continue;
        }
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        out.push(Entry {
            id: format!("{prefix}{stem}"),
            name: stem.clone().into_owned(),
            path: path.clone(),
        });
    }
}

/// Los temas que hay, por nombre: los de la persona y los de los plugins activos.
pub fn list(data: &Path, plugins: &[(String, PathBuf)]) -> Vec<Entry> {
    let mut out = Vec::new();
    inside(&folder(data), "", &mut out);
    for (id, dir) in plugins {
        inside(&dir.join("themes"), &format!("{id}/"), &mut out);
    }
    out.sort_by_cached_key(|e| (e.name.to_lowercase(), e.id.clone()));
    out.truncate(MOST);
    out
}

/// Carpetas de los plugins activos, de donde pueden salir temas.
pub fn plugins(cx: &gpui::App) -> Vec<(String, PathBuf)> {
    cx.try_global::<Registry>()
        .map(|registry| {
            registry
                .plugins
                .iter()
                .filter(|p| p.enabled && p.manifest.is_ok())
                .map(|p| (p.id.clone(), p.dir.clone()))
                .collect()
        })
        .unwrap_or_default()
}

/// Los dos tonos de un tema.
#[derive(Clone)]
pub struct Pair {
    pub light: Theme,
    pub dark: Theme,
}

/// `#rrggbb` o `#rrggbbaa`.
fn color(text: &str) -> Option<Hsla> {
    let hex = text.strip_prefix('#')?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(gpui::rgb(value).into()),
        8 => Some(gpui::rgba(value).into()),
        _ => None,
    }
}

fn written(color: Hsla) -> String {
    let c = Rgba::from(color);
    let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    let mut out = format!("#{:02x}{:02x}{:02x}", byte(c.r), byte(c.g), byte(c.b));
    if c.a < 1. {
        out += &format!("{:02x}", byte(c.a));
    }
    out
}

/// Cada color del tema con la clave con la que se escribe en el archivo.
fn colors(theme: &mut Theme) -> [(&'static str, &mut Hsla); 20] {
    [
        ("canvas", &mut theme.canvas),
        ("side", &mut theme.side),
        ("raised", &mut theme.raised),
        ("hover", &mut theme.hover),
        ("active", &mut theme.active),
        ("line", &mut theme.line),
        ("line_strong", &mut theme.line_strong),
        ("text", &mut theme.text),
        ("muted", &mut theme.muted),
        ("faint", &mut theme.faint),
        ("accent", &mut theme.accent),
        ("on_accent", &mut theme.on_accent),
        ("accent_text", &mut theme.accent_text),
        ("accent_soft", &mut theme.accent_soft),
        ("danger", &mut theme.danger),
        ("danger_fill", &mut theme.danger_fill),
        ("code", &mut theme.code),
        ("selection", &mut theme.selection),
        ("scrim", &mut theme.scrim),
        ("shadow", &mut theme.shadow),
    ]
}

fn tone(mut theme: Theme, values: &Value, name: &str) -> Result<Theme, String> {
    let empty = Map::new();
    let values = match values {
        Value::Null => &empty,
        Value::Object(values) => values,
        _ => return Err(format!("«{name}» debe ser un objeto con colores.")),
    };
    let mut known = colors(&mut theme);
    for (key, value) in values {
        let Some((_, slot)) = known.iter_mut().find(|(k, _)| k == key) else {
            return Err(format!("«{name}.{key}» no es un color de la app."));
        };
        **slot = value
            .as_str()
            .and_then(color)
            .ok_or_else(|| format!("«{name}.{key}» debe ser un color como #e5a33d."))?;
    }
    Ok(theme)
}

/// Entiende un archivo de tema. El error dice qué clave está mal.
pub fn parse(text: &str) -> Result<Pair, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|e| format!("No es un JSON válido: {e}."))?;
    if !value.is_object() {
        return Err("Un tema es un objeto JSON con «light» y «dark».".into());
    }
    let mut pair = Pair {
        light: tone(LIGHT.clone(), &value["light"], "light")?,
        dark: tone(DARK.clone(), &value["dark"], "dark")?,
    };
    let radius = match &value["radius"] {
        Value::Null => 1.,
        n => n
            .as_f64()
            .filter(|n| (0. ..=3.).contains(n))
            .ok_or("«radius» va de 0 (esquinas rectas) a 3; 1 es lo normal.")? as f32,
    };
    let font = match &value["font"] {
        Value::Null => None,
        Value::String(name) if !name.trim().is_empty() => {
            Some(SharedString::from(name.trim().to_owned()))
        }
        _ => return Err("«font» debe ser el nombre de una letra instalada.".into()),
    };
    for theme in [&mut pair.light, &mut pair.dark] {
        theme.radius = radius;
        theme.font = font.clone();
    }
    Ok(pair)
}

/// El texto de un archivo de tema.
pub fn text(path: &Path) -> Result<String, String> {
    let say = |e: io::Error| e.to_string();
    if fs::metadata(path).map_err(say)?.len() > MAX {
        return Err("El archivo es demasiado grande para ser un tema.".into());
    }
    fs::read_to_string(path).map_err(say)
}

/// Un tema completo con los colores de fábrica, para cambiarlos a gusto.
fn sample() -> Value {
    let tone = |theme: &Theme| {
        let mut theme = theme.clone();
        let all: Map<String, Value> = colors(&mut theme)
            .into_iter()
            .map(|(key, color)| (key.to_owned(), written(*color).into()))
            .collect();
        Value::Object(all)
    };
    json!({ "radius": 1, "font": null, "light": tone(&LIGHT), "dark": tone(&DARK) })
}

/// Crea un tema de partida sin pisar ninguno y devuelve dónde.
pub fn create(data: &Path) -> io::Result<PathBuf> {
    let dir = folder(data);
    fs::create_dir_all(&dir)?;
    let text = serde_json::to_string_pretty(&sample())?;
    for n in 1.. {
        let name = match n {
            1 => "Mi tema.json".to_owned(),
            n => format!("Mi tema {n}.json"),
        };
        let path = dir.join(name);
        match fs::File::create_new(&path) {
            Ok(mut file) => {
                io::Write::write_all(&mut file, text.as_bytes())?;
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

/// Abre la carpeta de los temas, creándola si falta.
pub fn explore(data: &Path) -> io::Result<()> {
    let dir = folder(data);
    fs::create_dir_all(&dir)?;
    storage::explore(&dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_changes_only_what_it_says_and_names_its_mistakes() {
        let pair = parse(
            r##"{"dark": {"canvas": "#102030", "hover": "#ffffff80"}, "radius": 0, "font": "Georgia"}"##,
        )
        .unwrap();
        assert_eq!(written(pair.dark.canvas), "#102030");
        assert_eq!(written(pair.dark.hover), "#ffffff80");
        assert_eq!(pair.dark.text, DARK.text);
        assert_eq!(pair.light.canvas, LIGHT.canvas);
        assert_eq!(pair.light.round(8.), gpui::px(0.));
        assert_eq!(pair.dark.font.as_deref(), Some("Georgia"));
        for (text, piece) in [
            ("[", "JSON"),
            ("3", "objeto"),
            (r#"{"light": {"fondo": "x"}}"#, "light.fondo"),
            (r##"{"dark": {"text": "#12"}}"##, "dark.text"),
            (r##"{"dark": {"text": "#ñ2345"}}"##, "dark.text"),
            (r#"{"radius": 9}"#, "radius"),
            (r#"{"font": 3}"#, "font"),
        ] {
            let error = parse(text).err().unwrap();
            assert!(error.contains(piece), "{text}: {error}");
        }
    }

    #[test]
    fn the_sample_is_the_built_in_theme_and_never_overwrites() -> io::Result<()> {
        let data = tempfile::tempdir()?;
        let first = create(data.path())?;
        let pair = parse(&text(&first).unwrap()).unwrap();
        assert_eq!(written(pair.dark.accent_soft), written(DARK.accent_soft));
        assert_ne!(create(data.path())?, first);
        let plugin = data.path().join("plugin");
        fs::create_dir_all(plugin.join("themes"))?;
        fs::write(plugin.join("themes/Añil.json"), "{}")?;
        fs::write(plugin.join("themes/nota.txt"), "{}")?;
        let ids: Vec<_> = list(data.path(), &[("mar".into(), plugin)])
            .into_iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(ids, ["mar/Añil", "Mi tema", "Mi tema 2"]);
        Ok(())
    }
}

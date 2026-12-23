//! Tipos o «supertags»: una etiqueta como `#persona` que declara sus campos y su
//! plantilla. Cada tipo es una nota de la carpeta de sistema `.yggdrasil/types`: su
//! nombre es la etiqueta, cada clave de su principio YAML es un campo (con el nombre de
//! un tipo de propiedad como valor, o un valor por defecto) y el cuerpo es la plantilla.
//! Sin GPUI: lo comparten la app y el servidor MCP. El formato está en `docs/tipos.md`.
//!
//! ```markdown
//! ---
//! empresa: texto
//! cumpleaños: fecha
//! estado: pendiente
//! ---
//! ## Notas sobre {{titulo}}
//! ```
use crate::properties::{self, Kind, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Dónde se guardan los tipos, dentro de la bóveda.
pub const TYPES_DIR: [&str; 2] = [".yggdrasil", "types"];
/// Claves que no son campos: las lleva cualquier nota.
const NOT_FIELDS: [&str; 5] = ["tags", "aliases", "icon", "cover", "title"];
/// Lo más que se lee de un tipo.
const MAX_TYPE: u64 = 256 * 1024;
/// Tipos que se leen como mucho: una carpeta con miles no llena la memoria.
const MOST: usize = 200;

/// Un campo de un tipo.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub key: String,
    pub kind: Kind,
    /// El valor con el que nace, si el tipo lo da.
    pub default: Option<Value>,
    /// Si el tipo pide que toda hoja lo lleve (`empresa: texto obligatorio`).
    pub required: bool,
}

/// «texto», «fecha obligatoria» o «texto!»: el tipo del campo y si hay que rellenarlo.
fn declared(text: &str) -> Option<(Kind, bool)> {
    let text = text.trim();
    let (name, required) = match text.strip_suffix('!') {
        Some(name) => (name, true),
        None => match text.rsplit_once(char::is_whitespace) {
            Some((name, "obligatorio" | "obligatoria" | "required")) => (name, true),
            _ => (text, false),
        },
    };
    Some((Kind::parse(name.trim())?, required))
}

/// Un tipo, ya leído.
#[derive(Debug, Clone, PartialEq)]
pub struct Type {
    /// La etiqueta, sin `#`, tal como se escribió el nombre del archivo.
    pub name: String,
    pub path: PathBuf,
    pub fields: Vec<Field>,
    /// La plantilla: el cuerpo del archivo, sin el principio.
    pub template: String,
}

impl Type {
    /// Si una nota con estas etiquetas es de este tipo: la etiqueta o una suya
    /// (`persona/cliente`), sin mayúsculas.
    pub fn tags(&self, tags: &[String]) -> bool {
        let name = self.name.to_lowercase();
        tags.iter().any(|t| {
            let t = t.to_lowercase();
            t == name || t.starts_with(&format!("{name}/"))
        })
    }

    pub fn field(&self, key: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.key.eq_ignore_ascii_case(key))
    }
}

/// La carpeta de los tipos de la bóveda `root`.
pub fn dir(root: &Path) -> PathBuf {
    TYPES_DIR
        .iter()
        .fold(root.to_owned(), |path, part| path.join(part))
}

/// Si `path` es un archivo de la carpeta de los tipos.
pub fn is_type_file(root: &Path, path: &Path) -> bool {
    path.parent() == Some(dir(root).as_path())
}

/// Lee un tipo desde su texto.
pub fn parse(name: &str, path: PathBuf, text: &str) -> Type {
    let fields = properties::parse(text)
        .into_iter()
        .filter(|p| !NOT_FIELDS.contains(&p.key.to_lowercase().as_str()))
        .map(|p| match &p.value {
            // «empresa: texto» declara el tipo; lo demás es un valor por defecto.
            Value::Text(t) if declared(t).is_some() => {
                let (kind, required) = declared(t).unwrap_or((Kind::Text, false));
                Field {
                    key: p.key,
                    kind,
                    default: None,
                    required,
                }
            }
            Value::Text(t) if t.trim().is_empty() => Field {
                key: p.key,
                kind: Kind::Text,
                default: None,
                required: false,
            },
            value => Field {
                key: p.key.clone(),
                kind: value.kind(),
                default: Some(value.clone()),
                required: false,
            },
        })
        .collect();
    Type {
        name: name.to_owned(),
        path,
        fields,
        template: properties::body(text)
            .trim_start_matches(['\r', '\n'])
            .to_owned(),
    }
}

/// Los tipos de la bóveda, por nombre. Sin bajar a subcarpetas ni seguir enlaces.
pub fn list(root: &Path) -> Vec<Type> {
    let dir = dir(root);
    if !crate::journal::real_folder(root, &dir) {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut found: Vec<Type> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("md")))
        .filter(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_file() && m.len() <= MAX_TYPE))
        .take(MOST)
        .filter_map(|path| {
            let name = path.file_stem()?.to_string_lossy().into_owned();
            let text = fs::read_to_string(&path).ok()?;
            Some(parse(&name, path, &text))
        })
        .collect();
    found.sort_by_key(|t| t.name.to_lowercase());
    found
}

/// El tipo que se llama `name` (sin `#` ni mayúsculas), o un error que lo explica.
pub fn get(root: &Path, name: &str) -> io::Result<Type> {
    let wanted = name.trim().trim_start_matches('#').to_lowercase();
    list(root)
        .into_iter()
        .find(|t| t.name.to_lowercase() == wanted)
        .ok_or_else(|| {
            io::Error::other(format!(
                "No hay un tipo «{name}». Se guardan en la carpeta de sistema {}.",
                TYPES_DIR.join("/")
            ))
        })
}

/// Los campos que le tocan a una nota con estas etiquetas, sin repetir claves: los de
/// cada tipo que lleva, en el orden de los tipos.
pub fn fields_for<'a>(types: &'a [Type], tags: &[String]) -> Vec<&'a Field> {
    let mut out: Vec<&Field> = Vec::new();
    for ty in types.iter().filter(|t| t.tags(tags)) {
        for field in &ty.fields {
            match out
                .iter_mut()
                .find(|f| f.key.eq_ignore_ascii_case(&field.key))
            {
                // Basta con que uno de sus tipos lo pida.
                Some(same) if field.required && !same.required => *same = field,
                Some(_) => {}
                None => out.push(field),
            }
        }
    }
    out
}

/// Comprueba unos valores contra los campos del tipo: los de un campo se leen con su
/// tipo; los demás se aceptan como vienen. El primer error lo dice todo.
pub fn validate(ty: &Type, given: Vec<(String, Value)>) -> Result<Vec<(String, Value)>, String> {
    given
        .into_iter()
        .map(|(key, value)| match ty.field(&key) {
            Some(field) if field.kind != value.kind() => {
                properties::read(field.kind, &value.plain())
                    .map(|v| (field.key.clone(), v))
                    .map_err(|e| format!("{}: {e} (tipo {})", field.key, field.kind.name()))
            }
            Some(field) => Ok((field.key.clone(), value)),
            None => Ok((key, value)),
        })
        .collect()
}

/// Los campos obligatorios que una hoja con estos valores no rellena.
pub fn unfilled<'a>(ty: &'a Type, given: &[(String, Value)]) -> Vec<&'a str> {
    ty.fields
        .iter()
        .filter(|f| f.required && f.default.is_none())
        .filter(|f| {
            !given
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case(&f.key) && !v.plain().trim().is_empty())
        })
        .map(|f| f.key.as_str())
        .collect()
}

/// El texto con el que nace una nota de este tipo: la etiqueta en `tags`, los valores
/// dados (ya validados) o los de por defecto, y la plantilla rellenada. Los campos sin
/// valor no se escriben: se ven vacíos bajo el título hasta que se rellenan.
pub fn note_text(
    ty: &Type,
    title: &str,
    now: &jiff::Zoned,
    given: Vec<(String, Value)>,
) -> Result<String, String> {
    let given = validate(ty, given)?;
    let mut text = crate::journal::fill(&ty.template, title, now);
    let tag = Value::List(vec![ty.name.to_lowercase()]);
    let mut values: Vec<(String, Value)> = vec![("tags".to_owned(), tag)];
    for field in &ty.fields {
        let value = given
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(&field.key))
            .map(|(_, v)| v.clone())
            .or_else(|| field.default.clone());
        if let Some(value) = value {
            values.push((field.key.clone(), value));
        }
    }
    for (key, value) in given {
        if ty.field(&key).is_none() && !key.eq_ignore_ascii_case("tags") {
            values.push((key, value));
        }
    }
    // `set` añade cada clave al final del principio: quedan en el orden del tipo.
    for (key, value) in &values {
        text = properties::set(&text, key, Some(value))?;
    }
    Ok(text)
}

/// Un nombre de tipo escrito a mano: una sola palabra de etiqueta, sin `#`.
fn type_name(name: &str) -> io::Result<String> {
    let name = name.trim().trim_start_matches('#').trim();
    let name = name.strip_suffix(".md").unwrap_or(name);
    let ok = !name.is_empty()
        && name.len() <= 60
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-');
    if !ok {
        return Err(io::Error::other(format!(
            "«{name}» no sirve como tipo: tiene que ser una etiqueta, letras, cifras, «-» o «_»."
        )));
    }
    Ok(name.to_owned())
}

/// Crea el tipo `name` con unos campos de ejemplo, sin pisar ninguno.
pub fn create(root: &Path, name: &str) -> io::Result<PathBuf> {
    let name = type_name(name)?;
    if get(root, &name).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("Ya hay un tipo «{name}»."),
        ));
    }
    let dir = dir(root);
    fs::create_dir_all(&dir)?;
    if !crate::journal::real_folder(root, &dir) {
        return Err(io::Error::other(
            "La carpeta de los tipos no es una carpeta de la rama.",
        ));
    }
    let path = dir.join(format!("{name}.md"));
    let text = "---\nestado: pendiente\nfecha: fecha\nenlace: enlace\n---\n## Hojas\n\n";
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    io::Write::write_all(&mut file, text.as_bytes())?;
    Ok(path)
}

/// Cambia el nombre de un tipo: su archivo y su Base, con el filtro por la etiqueta nueva.
/// La etiqueta de las hojas la cambia quien llama. Devuelve el nombre nuevo.
pub fn rename(root: &Path, from: &Type, to: &str) -> io::Result<String> {
    let to = type_name(to)?;
    if to == from.name {
        return Err(io::Error::other("El nombre nuevo es igual al actual."));
    }
    if get(root, &to).is_ok_and(|other| other.path != from.path) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("Ya hay un tipo «{to}»."),
        ));
    }
    let path = from.path.with_file_name(format!("{to}.md"));
    let (old_base, base) = (base_path(from), path.with_extension("base"));
    let same = to.to_lowercase() == from.name.to_lowercase();
    if !same && base.try_exists()? {
        return Err(io::Error::other(format!(
            "Ya hay una Base «{to}» junto a los tipos: muévela o bórrala antes."
        )));
    }
    let text = match fs::read_to_string(&old_base) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    fs::rename(&from.path, &path)?;
    if let Some(text) = text {
        // Si la Base no se puede mover, el tipo vuelve a su nombre: nada a medias.
        if let Err(e) = fs::rename(&old_base, &base) {
            let _ = fs::rename(&path, &from.path);
            return Err(e);
        }
        let old = from.name.as_str();
        // Según cómo se escribió el YAML, las comillas de dentro llevan barra o no.
        let mut new = text.clone();
        for quote in ["\"", "\\\"", "'"] {
            new = new.replace(
                &format!("hasTag({quote}{old}{quote})"),
                &format!("hasTag({quote}{to}{quote})"),
            );
        }
        if new != text {
            fs::write(&base, new)?;
        }
    }
    Ok(to)
}

/// El YAML de la Base de un tipo: las notas con su etiqueta y sus campos como columnas. Si
/// tiene campos obligatorios, otra vista con las hojas a las que les falta alguno.
pub fn base_yaml(ty: &Type) -> String {
    let tag = ty.name.replace('\\', "\\\\").replace('"', "\\\"");
    let mut order = vec![serde_json::json!("file.name")];
    order.extend(ty.fields.iter().map(|f| serde_json::json!(f.key)));
    let mut views = vec![serde_json::json!({ "type": "table", "name": ty.name, "order": order })];
    let missing: Vec<String> = ty
        .fields
        .iter()
        .filter(|f| f.required)
        .map(|f| {
            let key = f.key.replace('\\', "\\\\").replace('"', "\\\"");
            format!("note[\"{key}\"].isEmpty()")
        })
        .collect();
    if !missing.is_empty() {
        views.push(serde_json::json!({
            "type": "table",
            "name": "Por completar",
            "filters": { "or": missing },
            "order": views[0]["order"],
        }));
    }
    let definition = serde_json::json!({
        "filters": format!("file.hasTag(\"{tag}\")"),
        "views": views,
    });
    crate::bases::query::to_yaml(&definition)
        .unwrap_or_else(|_| "views:\n  - type: table\n".to_owned())
}

/// Dónde se guarda la Base de un tipo: junto a él, con el mismo nombre.
pub fn base_path(ty: &Type) -> PathBuf {
    ty.path.with_extension("base")
}

/// La Base de un tipo: la crea la primera vez y después se respeta como la deje la
/// persona.
pub fn ensure_base(ty: &Type) -> io::Result<PathBuf> {
    let path = base_path(ty);
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => io::Write::write_all(&mut file, base_yaml(ty).as_bytes())?,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERSONA: &str = "---\nempresa: texto\ncumpleaños: date\nestado: pendiente\nhoras: 3\ntags: [x]\n---\n## Notas sobre {{titulo}}\n";

    fn persona() -> Type {
        parse("persona", PathBuf::from("persona.md"), PERSONA)
    }

    #[test]
    fn a_type_declares_fields_kinds_and_defaults() {
        let ty = persona();
        let fields: Vec<_> = ty
            .fields
            .iter()
            .map(|f| (f.key.as_str(), f.kind, f.default.clone()))
            .collect();
        assert_eq!(
            fields,
            [
                ("empresa", Kind::Text, None),
                ("cumpleaños", Kind::Date, None),
                ("estado", Kind::Text, Some(Value::Text("pendiente".into()))),
                ("horas", Kind::Number, Some(Value::Number("3".into()))),
            ]
        );
        assert_eq!(ty.template, "## Notas sobre {{titulo}}\n");
        assert!(ty.tags(&["Persona".into()]) && ty.tags(&["persona/cliente".into()]));
        assert!(!ty.tags(&["personaje".into()]));
    }

    #[test]
    fn a_new_note_gets_the_tag_values_defaults_and_template() {
        let now: jiff::Zoned = "2026-03-14T10:00[UTC]".parse().unwrap();
        let text = note_text(
            &persona(),
            "Ana",
            &now,
            vec![
                ("Cumpleaños".into(), Value::Text("1990-05-01".into())),
                ("ciudad".into(), Value::Text("Lima".into())),
            ],
        )
        .unwrap();
        assert_eq!(
            text,
            "---\ntags: [persona]\ncumpleaños: 1990-05-01\nestado: pendiente\nhoras: 3\nciudad: Lima\n---\n## Notas sobre Ana\n"
        );
        let bad = note_text(
            &persona(),
            "Ana",
            &now,
            vec![("cumpleaños".into(), Value::Text("ayer".into()))],
        );
        assert!(bad.unwrap_err().contains("cumpleaños"));
    }

    #[test]
    fn required_fields_are_asked_for() {
        let ty = parse(
            "cliente",
            PathBuf::from("cliente.md"),
            "---\nempresa: texto obligatorio\nalta: fecha obligatoria\nplan: lista!\nzona: texto\nlema: hecho obligatorio\n---\n",
        );
        let required: Vec<_> = ty.fields.iter().map(|f| (f.kind, f.required)).collect();
        assert_eq!(
            required,
            [
                (Kind::Text, true),
                (Kind::Date, true),
                (Kind::List, true),
                (Kind::Text, false),
                (Kind::Text, false)
            ]
        );
        // «hecho obligatorio» no nombra un tipo de propiedad: es un valor de partida.
        assert!(ty.fields[4].default.is_some());
        let given = [
            ("Empresa".to_owned(), Value::Text("Acme".into())),
            ("alta".to_owned(), Value::Text(" ".into())),
        ];
        assert_eq!(unfilled(&ty, &given), ["alta", "plan"]);
        let base = crate::bases::Base::parse(&base_yaml(&ty)).unwrap();
        assert_eq!(base.views[1].name, "Por completar");
        assert!(base.views[1].warnings.is_empty());
        // Si otro tipo de la hoja lo pide, es obligatorio.
        let loose = parse("a", PathBuf::new(), "---\nempresa: texto\n---\n");
        let types = [loose, ty];
        let fields = fields_for(&types, &["a".into(), "cliente".into()]);
        assert!(fields[0].key == "empresa" && fields[0].required);
    }

    #[test]
    fn renaming_a_type_takes_its_base_along() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        create(root, "libro").unwrap();
        create(root, "otro").unwrap();
        let ty = get(root, "libro").unwrap();
        ensure_base(&ty).unwrap();
        assert!(rename(root, &ty, "otro").is_err());
        assert!(rename(root, &ty, "dos palabras").is_err());
        assert!(rename(root, &ty, "libro").is_err());
        assert_eq!(rename(root, &ty, "#obra").unwrap(), "obra");
        assert!(get(root, "libro").is_err());
        let ty = get(root, "obra").unwrap();
        let base = fs::read_to_string(base_path(&ty)).unwrap();
        assert!(base.contains("hasTag(\\\"obra\\\")") || base.contains("hasTag(\"obra\")"));
        assert!(!base.contains("hasTag(\\\"libro") && !base.contains("hasTag(\"libro"));
    }

    #[test]
    fn fields_of_a_note_join_its_types() {
        let otro = parse(
            "cliente",
            PathBuf::new(),
            "---\nempresa: texto\nplan: lista\n---\n",
        );
        let types = [persona(), otro];
        let keys: Vec<_> = fields_for(&types, &["persona".into(), "cliente".into()])
            .iter()
            .map(|f| f.key.as_str())
            .collect();
        assert_eq!(keys, ["empresa", "cumpleaños", "estado", "horas", "plan"]);
        assert!(fields_for(&types, &["nada".into()]).is_empty());
    }

    #[test]
    fn types_are_created_listed_and_get_a_base() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert!(list(root).is_empty());
        let path = create(root, "#libro").unwrap();
        assert!(path.ends_with(".yggdrasil/types/libro.md"));
        assert!(create(root, "Libro").is_err());
        assert!(create(root, "dos palabras").is_err());
        assert!(create(root, "../fuera").is_err());
        assert!(is_type_file(root, &path));
        let ty = get(root, "LIBRO").unwrap();
        assert_eq!(ty.fields.len(), 3);
        let base = ensure_base(&ty).unwrap();
        let parsed = crate::bases::Base::parse(&fs::read_to_string(&base).unwrap()).unwrap();
        assert_eq!(
            parsed.views[0].order,
            ["file.name", "estado", "fecha", "enlace"]
        );
        // La segunda vez no la pisa.
        fs::write(&base, "views:\n  - type: table\n").unwrap();
        ensure_base(&ty).unwrap();
        assert_eq!(
            fs::read_to_string(&base).unwrap(),
            "views:\n  - type: table\n"
        );
        assert!(get(root, "nada").is_err());
    }
}

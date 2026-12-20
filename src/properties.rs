//! Propiedades de una nota: el frontmatter YAML del principio, leído como pares clave-valor
//! con tipo. Solo se reescriben las líneas de la clave que cambia: lo demás, aunque no se
//! entienda (bloques `|`, objetos anidados, comentarios), queda tal cual.
use crate::input::visual::front;
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    ops::Range,
    path::{Path, PathBuf},
};

/// Lo que se lee de cada nota para conocer sus propiedades: el principio cabe de sobra.
const HEAD: u64 = 16 * 1024;

/// Las notas Markdown de la bóveda, sin bajar lo que solo está en la nube.
pub fn notes(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for (path, folder) in crate::workspace::children(&dir).unwrap_or_default() {
            if folder {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "md")
                && !fs::metadata(&path).is_ok_and(|m| crate::storage::remote(&m))
            {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// El principio de una nota, sin leerla entera.
pub fn head(path: &Path) -> String {
    let mut bytes = Vec::new();
    if let Ok(file) = fs::File::open(path) {
        let _ = file.take(HEAD).read_to_end(&mut bytes);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Una clave de la bóveda: en cuántas notas sale y con qué tipos.
#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub key: String,
    pub notes: usize,
    pub kinds: BTreeMap<&'static str, usize>,
    /// El tipo de la mayoría.
    pub kind: Kind,
}

/// Las claves de toda la bóveda, por orden alfabético. Lee el disco: la app usa el índice
/// (`links::Graph::properties`) y esto queda para el servidor MCP y las pruebas.
pub fn summary(root: &Path) -> Vec<Key> {
    let all: Vec<Vec<(String, Kind)>> = notes(root)
        .into_iter()
        .map(|path| keys_of(&head(&path)))
        .collect();
    tally(
        all.iter()
            .map(|keys| keys.iter().map(|(k, kind)| (k.as_str(), *kind))),
    )
}

/// Las claves de una nota con su tipo, sin los valores.
pub fn keys_of(text: &str) -> Vec<(String, Kind)> {
    parse(text)
        .into_iter()
        .map(|prop| {
            let kind = prop.value.kind();
            (prop.key, kind)
        })
        .collect()
}

/// Cuenta las claves de varias notas: en cuántas sale cada una y con qué tipos.
pub fn tally<'a, N, K>(notes: N) -> Vec<Key>
where
    N: IntoIterator<Item = K>,
    K: IntoIterator<Item = (&'a str, Kind)>,
{
    let mut keys: BTreeMap<&'a str, (usize, BTreeMap<Kind, usize>)> = BTreeMap::new();
    for note in notes {
        for (key, kind) in note {
            let entry = keys.entry(key).or_default();
            entry.0 += 1;
            *entry.1.entry(kind).or_default() += 1;
        }
    }
    keys.into_iter()
        .map(|(key, (notes, kinds))| Key {
            key: key.to_owned(),
            notes,
            // En un empate gana el primer tipo del orden de `Kind`, siempre el mismo.
            kind: kinds
                .iter()
                .max_by_key(|(kind, n)| (**n, std::cmp::Reverse(**kind)))
                .map_or(Kind::Text, |(k, _)| *k),
            kinds: kinds.into_iter().map(|(k, n)| (k.name(), n)).collect(),
        })
        .collect()
}

/// Las notas que tienen la propiedad `key`.
pub fn with_key(root: &Path, key: &str) -> Vec<PathBuf> {
    notes(root)
        .into_iter()
        .filter(|path| parse(&head(path)).iter().any(|p| p.key == key))
        .collect()
}

/// Claves que la cabecera ya muestra a su manera: el icono, la portada y el título propio.
pub const HIDDEN: [&str; 3] = ["icon", "cover", "title"];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Kind {
    Text,
    Number,
    Date,
    Check,
    List,
    Link,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Text => "texto",
            Self::Number => "número",
            Self::Date => "fecha",
            Self::Check => "casilla",
            Self::List => "lista",
            Self::Link => "enlace",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "list-number",
            Self::Date => "calendar",
            Self::Check => "check",
            Self::List => "list",
            Self::Link => "link",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [
            Self::Text,
            Self::Number,
            Self::Date,
            Self::Check,
            Self::List,
            Self::Link,
        ]
        .into_iter()
        .find(|kind| {
            kind.name() == name
                || matches!(
                    (kind, name),
                    (Self::Text, "text")
                        | (Self::Number, "number")
                        | (Self::Date, "date")
                        | (Self::Check, "checkbox" | "bool")
                        | (Self::List, "list")
                        | (Self::Link, "link")
                )
        })
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    Text(String),
    /// Se guarda como se escribió («3,50» no; «3.50» sí, y sigue siendo «3.50»).
    Number(String),
    /// `AAAA-MM-DD`, con hora opcional.
    Date(String),
    Check(bool),
    List(Vec<String>),
    /// El nombre de la nota, sin los `[[ ]]`.
    Link(String),
}

impl Value {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Text(_) => Kind::Text,
            Self::Number(_) => Kind::Number,
            Self::Date(_) => Kind::Date,
            Self::Check(_) => Kind::Check,
            Self::List(_) => Kind::List,
            Self::Link(_) => Kind::Link,
        }
    }

    /// Cómo se escribe en un campo para editarlo.
    pub fn plain(&self) -> String {
        match self {
            Self::Text(s) | Self::Number(s) | Self::Date(s) => s.clone(),
            Self::Check(on) => if *on { "sí" } else { "no" }.to_owned(),
            Self::List(items) => items.join(", "),
            Self::Link(name) => name.clone(),
        }
    }

    pub fn json(&self) -> serde_json::Value {
        use serde_json::json;
        match self {
            Self::Number(s) => s
                .parse::<f64>()
                .ok()
                .and_then(serde_json::Number::from_f64)
                .map_or_else(|| json!(s), serde_json::Value::Number),
            Self::Check(on) => json!(on),
            Self::List(items) => json!(items),
            Self::Link(name) => json!(format!("[[{name}]]")),
            Self::Text(s) | Self::Date(s) => json!(s),
        }
    }

    /// El lado derecho de `clave: …` en YAML.
    fn yaml(&self) -> String {
        match self {
            Self::Text(s) => scalar(s),
            Self::Number(s) | Self::Date(s) => s.clone(),
            Self::Check(on) => on.to_string(),
            Self::List(items) => format!(
                "[{}]",
                items.iter().map(|i| item(i)).collect::<Vec<_>>().join(", ")
            ),
            Self::Link(name) => quoted(&format!("[[{name}]]")),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Prop {
    pub key: String,
    pub value: Value,
    /// Las líneas que ocupa en el texto, con su salto final.
    pub lines: Range<usize>,
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Texto que YAML leería como otra cosa (número, fecha, casilla, lista) va entre comillas.
fn scalar(s: &str) -> String {
    let safe = !s.is_empty()
        && s.trim() == s
        && !s.starts_with(['-', '[', '{', '!', '&', '*', '>', '|', '%', '@', '`', '?'])
        && !s.contains(": ")
        && !s.contains(" #")
        && !s.ends_with(':')
        && !s.contains(['"', '\'', '\n'])
        && infer(s).kind() == Kind::Text;
    if safe { s.to_owned() } else { quoted(s) }
}

fn item(s: &str) -> String {
    if s.contains([',', '[', ']', '{', '}', '"', '\'', '#', ':']) || s.trim() != s || s.is_empty() {
        quoted(s)
    } else {
        s.to_owned()
    }
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        s[1..s.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\")
    } else if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') {
        s[1..s.len() - 1].replace("''", "'")
    } else {
        s.to_owned()
    }
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    let digits = |r: Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    let day = b.len() >= 10
        && digits(0..4)
        && b[4] == b'-'
        && digits(5..7)
        && b[7] == b'-'
        && digits(8..10)
        && (1..=12).contains(&s[5..7].parse::<u8>().unwrap_or(0))
        && (1..=31).contains(&s[8..10].parse::<u8>().unwrap_or(0));
    // Con hora: `2026-01-05T10:30` o `2026-01-05 10:30`.
    day && (b.len() == 10
        || matches!(b[10], b'T' | b' ')
            && b.len() >= 16
            && digits(11..13)
            && b[13] == b':'
            && digits(14..16))
}

fn is_number(s: &str) -> bool {
    !s.is_empty()
        && s.parse::<f64>().is_ok_and(f64::is_finite)
        && s.chars().all(|c| c.is_ascii_digit() || ".-+eE".contains(c))
}

/// El tipo que tiene un valor escrito sin comillas.
pub fn infer(raw: &str) -> Value {
    let s = raw.trim();
    match s {
        "true" | "True" | "TRUE" => return Value::Check(true),
        "false" | "False" | "FALSE" => return Value::Check(false),
        _ => {}
    }
    if let Some(name) = s.strip_prefix("[[").and_then(|r| r.strip_suffix("]]")) {
        return Value::Link(name.to_owned());
    }
    if let Some(inner) = s.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        return Value::List(split_list(inner));
    }
    if is_date(s) {
        return Value::Date(s.to_owned());
    }
    if is_number(s) {
        return Value::Number(s.to_owned());
    }
    Value::Text(s.to_owned())
}

/// `a, "b, c", d` → tres elementos.
fn split_list(inner: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for c in inner.chars() {
        match (quote, c) {
            (None, '"' | '\'') => {
                quote = Some(c);
                current.push(c);
            }
            (Some(q), c) if c == q => {
                quote = None;
                current.push(c);
            }
            (None, ',') => out.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    out.push(current);
    out.into_iter()
        .map(|s| unquote(&s))
        .filter(|s| !s.is_empty())
        .collect()
}

/// Lo que se escribe a mano en el campo de una propiedad, leído como su tipo.
pub fn read(kind: Kind, input: &str) -> Result<Value, String> {
    let s = input.trim();
    match kind {
        Kind::Text => Ok(Value::Text(s.to_owned())),
        Kind::Number => {
            let normal = s.replace(',', ".");
            if is_number(&normal) {
                Ok(Value::Number(normal))
            } else {
                Err(format!("«{s}» no es un número."))
            }
        }
        Kind::Date => {
            if is_date(s) {
                Ok(Value::Date(s.to_owned()))
            } else {
                Err("Escribe la fecha como AAAA-MM-DD, p. ej. 2026-03-14.".into())
            }
        }
        Kind::Check => match s.to_lowercase().as_str() {
            "sí" | "si" | "true" | "x" | "1" | "yes" => Ok(Value::Check(true)),
            "no" | "false" | "" | "0" => Ok(Value::Check(false)),
            _ => Err("Una casilla es «sí» o «no».".into()),
        },
        Kind::List => Ok(Value::List(
            s.split(',')
                .map(|i| i.trim().to_owned())
                .filter(|i| !i.is_empty())
                .collect(),
        )),
        Kind::Link => {
            let name = s.trim_start_matches("[[").trim_end_matches("]]").trim();
            if name.is_empty() {
                Err("Escribe el nombre de la hoja.".into())
            } else {
                Ok(Value::Link(name.to_owned()))
            }
        }
    }
}

fn eol(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.trim() == key
        && !key.starts_with(['-', '#', '"', '\''])
        && !key.contains([':', '\n', '[', ']', '{', '}'])
}

/// Las propiedades del principio, en orden. Las que no se entienden no salen, pero se quedan
/// en el texto.
pub fn parse(text: &str) -> Vec<Prop> {
    let end = front(text);
    if end == 0 {
        return Vec::new();
    }
    let mut out: Vec<Prop> = Vec::new();
    // La clave en curso: inicio, clave, valor de su línea y líneas de debajo.
    let mut open: Option<(usize, String, String, Vec<String>)> = None;
    let mut at = 0;
    let close = |out: &mut Vec<Prop>, open: (usize, String, String, Vec<String>), at: usize| {
        let (start, key, rest, below) = open;
        let rest = rest.trim();
        let value = if rest.is_empty() {
            if below.is_empty() {
                Value::Text(String::new())
            } else if below.iter().all(|l| l.trim_start().starts_with("- ")) {
                Value::List(
                    below
                        .iter()
                        .map(|l| unquote(l.trim_start().trim_start_matches("- ")))
                        .filter(|s| !s.is_empty())
                        .collect(),
                )
            } else {
                // Un objeto anidado: no se sabe editar, no se muestra.
                return;
            }
        } else if rest.starts_with(['|', '>']) {
            Value::Text(
                below
                    .iter()
                    .map(|l| l.trim())
                    .collect::<Vec<_>>()
                    .join(if rest.starts_with('|') { "\n" } else { " " }),
            )
        } else if rest.starts_with(['"', '\'']) {
            let inner = unquote(rest);
            match infer(&inner) {
                Value::Link(name) => Value::Link(name),
                _ => Value::Text(inner),
            }
        } else {
            infer(rest.split(" #").next().unwrap_or(rest))
        };
        out.push(Prop {
            key,
            value,
            lines: start..at,
        });
    };
    for (i, line) in text[..end].split_inclusive('\n').enumerate() {
        let start = at;
        at += line.len();
        let body = line.trim_end_matches(['\r', '\n']);
        if i == 0 || body.trim() == "---" {
            if let Some(o) = open.take() {
                close(&mut out, o, start);
            }
            continue;
        }
        let nested = body.starts_with([' ', '\t']) || body.starts_with("- ");
        if nested || body.trim().is_empty() {
            if let Some((_, _, _, below)) = &mut open
                && !body.trim().is_empty()
            {
                below.push(body.to_owned());
            }
            continue;
        }
        if let Some(o) = open.take() {
            close(&mut out, o, start);
        }
        if body.starts_with('#') {
            continue;
        }
        if let Some((key, rest)) = body.split_once(':') {
            let key = unquote(key);
            if valid_key(&key) {
                open = Some((start, key, rest.to_owned(), Vec::new()));
            }
        }
    }
    out
}

/// El texto que va tras el principio YAML.
pub fn body(text: &str) -> &str {
    &text[front(text)..]
}

/// Las propiedades que se muestran en la cabecera de la nota.
pub fn shown(text: &str) -> Vec<Prop> {
    parse(text)
        .into_iter()
        .filter(|p| !HIDDEN.contains(&p.key.as_str()))
        .collect()
}

pub fn get(text: &str, key: &str) -> Option<Value> {
    parse(text)
        .into_iter()
        .find(|p| p.key.eq_ignore_ascii_case(key))
        .map(|p| p.value)
}

/// Cambia (o quita, con `None`) una propiedad. Si no estaba, va al final del principio; si
/// no había principio, se crea. Un principio que se queda vacío desaparece.
pub fn set(text: &str, key: &str, value: Option<&Value>) -> Result<String, String> {
    if !valid_key(key) {
        return Err(format!("«{key}» no sirve como nombre de propiedad."));
    }
    let nl = eol(text);
    let line = value.map(|v| format!("{key}: {}{nl}", v.yaml()));
    let end = front(text);
    let found = parse(text).into_iter().find(|p| p.key == key);
    let out = match (found, line) {
        (Some(prop), line) => format!(
            "{}{}{}",
            &text[..prop.lines.start],
            line.unwrap_or_default(),
            &text[prop.lines.end..]
        ),
        (None, None) => return Ok(text.to_owned()),
        (None, Some(line)) if end == 0 => format!("---{nl}{line}---{nl}{text}"),
        (None, Some(line)) => {
            // Antes de la raya que cierra.
            let close = text[..end]
                .trim_end_matches(['\r', '\n'])
                .rfind('\n')
                .map_or(0, |i| i + 1);
            format!("{}{line}{}", &text[..close], &text[close..])
        }
    };
    let new_end = front(&out);
    let empty = |head: &str| {
        head.lines()
            .all(|l| l.trim() == "---" || l.trim().is_empty())
    };
    if new_end > 0 && empty(&out[..new_end]) {
        return Ok(out[new_end..].to_owned());
    }
    // `front` no reconoce «---\n---»: dos rayas seguidas también son un principio vacío.
    if new_end == 0 && out.starts_with("---") {
        let mut lines = out.splitn(3, '\n');
        if let (Some(_), Some(second)) = (lines.next(), lines.next())
            && second.trim() == "---"
        {
            return Ok(lines.next().unwrap_or("").to_owned());
        }
    }
    Ok(out)
}

/// Cambia el nombre de una propiedad sin tocar su valor. `None` si la nota no la tiene o ya
/// tiene una con el nombre nuevo.
pub fn rename(text: &str, from: &str, to: &str) -> Option<String> {
    if !valid_key(to) {
        return None;
    }
    let props = parse(text);
    if props.iter().any(|p| p.key == to) {
        return None;
    }
    let prop = props.into_iter().find(|p| p.key == from)?;
    let line = &text[prop.lines.clone()];
    let colon = line.find(':')?;
    Some(format!(
        "{}{to}{}",
        &text[..prop.lines.start],
        &text[prop.lines.start + colon..]
    ))
}

/// Una condición de búsqueda: `clave`, `clave = valor`, `clave >= valor`…
#[derive(Debug, PartialEq)]
pub struct Filter {
    pub key: String,
    pub op: Option<(&'static str, String)>,
}

impl Filter {
    pub fn parse(text: &str) -> Result<Self, String> {
        for op in [">=", "<=", "!=", "=", ">", "<", "~"] {
            if let Some((key, value)) = text.split_once(op) {
                let key = key.trim().to_owned();
                if !valid_key(&key) {
                    return Err(format!(
                        "No entiendo «{text}». Escribe «clave», «clave = valor» o «clave >= valor»."
                    ));
                }
                return Ok(Self {
                    key,
                    op: Some((op, value.trim().trim_matches(['"', '\'']).to_owned())),
                });
            }
        }
        let key = text.trim();
        if valid_key(key) {
            Ok(Self {
                key: key.to_owned(),
                op: None,
            })
        } else {
            Err(format!(
                "No entiendo «{text}». Escribe «clave», «clave = valor» o «clave >= valor»."
            ))
        }
    }

    pub fn matches(&self, text: &str) -> bool {
        let Some(value) = get(text, &self.key) else {
            return matches!(&self.op, Some(("!=", _)));
        };
        let Some((op, want)) = &self.op else {
            return true;
        };
        let fold = |s: &str| s.to_lowercase();
        let order = match &value {
            Value::Number(n) => match (n.parse::<f64>(), want.replace(',', ".").parse::<f64>()) {
                (Ok(a), Ok(b)) => a.partial_cmp(&b),
                _ => None,
            },
            Value::Check(on) => {
                let want = read(Kind::Check, want).ok();
                return match *op {
                    "=" => want == Some(Value::Check(*on)),
                    "!=" => want != Some(Value::Check(*on)),
                    _ => false,
                };
            }
            Value::List(items) => {
                let has = items.iter().any(|i| fold(i) == fold(want));
                return match *op {
                    "=" | "~" => has,
                    "!=" => !has,
                    _ => false,
                };
            }
            // Las fechas AAAA-MM-DD se ordenan bien como texto.
            other => Some(fold(&other.plain()).cmp(&fold(want))),
        };
        use std::cmp::Ordering::*;
        match (*op, order) {
            ("~", _) => fold(&value.plain()).contains(&fold(want)),
            ("=", Some(o)) => o == Equal,
            ("!=", o) => o != Some(Equal),
            (">", Some(o)) => o == Greater,
            (">=", Some(o)) => o != Less,
            ("<", Some(o)) => o == Less,
            ("<=", Some(o)) => o != Greater,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "---\ntitle: Viaje a Ñuñoa\nprecio: 3.50\nhecho: true\nfecha: 2026-03-14\n\
                        tags: [viaje, chile]\nautor: \"[[Ana]]\"\ninvitados:\n  - Luis\n  - \"Eva, M.\"\n\
                        notas: |\n  línea uno\n  línea dos\nraro:\n  a: 1\n# comentario\n---\nTexto.\n";

    #[test]
    fn reads_each_kind_and_keeps_what_it_does_not_understand() {
        let props = parse(NOTE);
        let get = |k: &str| props.iter().find(|p| p.key == k).map(|p| p.value.clone());
        assert_eq!(get("title"), Some(Value::Text("Viaje a Ñuñoa".into())));
        assert_eq!(get("precio"), Some(Value::Number("3.50".into())));
        assert_eq!(get("hecho"), Some(Value::Check(true)));
        assert_eq!(get("fecha"), Some(Value::Date("2026-03-14".into())));
        assert_eq!(
            get("tags"),
            Some(Value::List(vec!["viaje".into(), "chile".into()]))
        );
        assert_eq!(get("autor"), Some(Value::Link("Ana".into())));
        assert_eq!(
            get("invitados"),
            Some(Value::List(vec!["Luis".into(), "Eva, M.".into()]))
        );
        assert_eq!(
            get("notas"),
            Some(Value::Text("línea uno\nlínea dos".into()))
        );
        assert_eq!(get("raro"), None);
        // Cambiar una no toca las demás ni lo que no se entiende.
        let new = set(NOTE, "precio", Some(&Value::Number("4".into()))).unwrap();
        assert_eq!(new, NOTE.replace("precio: 3.50", "precio: 4"));
        let new = set(NOTE, "invitados", Some(&Value::List(vec!["Luis".into()]))).unwrap();
        assert!(new.contains("invitados: [Luis]\nnotas: |\n  línea uno"));
        assert!(new.contains("raro:\n  a: 1\n# comentario\n---\nTexto."));
    }

    #[test]
    fn adds_quotes_only_when_yaml_would_misread_the_value() {
        let text = "Hola\n";
        let new = set(text, "estado", Some(&Value::Text("en curso".into()))).unwrap();
        assert_eq!(new, "---\nestado: en curso\n---\nHola\n");
        let new = set(&new, "código", Some(&Value::Text("2026".into()))).unwrap();
        assert!(new.contains("código: \"2026\"\n"));
        assert_eq!(get(&new, "código"), Some(Value::Text("2026".into())));
        let new = set(&new, "nota", Some(&Value::Link("Plan: fase 2".into()))).unwrap();
        assert_eq!(get(&new, "nota"), Some(Value::Link("Plan: fase 2".into())));
        // Quitarlas todas deja la nota sin principio.
        let mut out = new;
        for key in ["estado", "código", "nota"] {
            out = set(&out, key, None).unwrap();
        }
        assert_eq!(out, "Hola\n");
    }

    #[test]
    fn typed_input_is_checked_and_keys_are_renamed() {
        assert_eq!(read(Kind::Number, "3,5"), Ok(Value::Number("3.5".into())));
        assert!(read(Kind::Number, "tres").is_err());
        assert!(read(Kind::Date, "14/03/2026").is_err());
        assert_eq!(read(Kind::Check, "Sí"), Ok(Value::Check(true)));
        let new = rename(NOTE, "precio", "coste").unwrap();
        assert!(new.contains("\ncoste: 3.50\n"));
        assert_eq!(rename(NOTE, "precio", "hecho"), None);
        assert_eq!(rename(NOTE, "falta", "otra"), None);
    }

    #[test]
    fn filters_compare_by_kind() {
        let f = |s: &str| Filter::parse(s).unwrap().matches(NOTE);
        assert!(f("precio > 3"));
        assert!(!f("precio >= 10"));
        assert!(f("fecha >= 2026-01-01"));
        assert!(!f("fecha < 2026-01-01"));
        assert!(f("hecho = sí"));
        assert!(f("tags = Chile"));
        assert!(f("title ~ ñuñoa"));
        assert!(f("autor"));
        assert!(!f("falta"));
        assert!(f("falta != x"));
    }
}

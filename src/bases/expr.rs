//! Expresiones de filtro de las Bases, el subconjunto de Obsidian descrito en
//! `docs/bases.md`: literales, propiedades de la nota, campos `file.*`, comparaciones,
//! `!`, `&&`, `||` y unas pocas funciones. Lo demás es un error con su posición: nunca
//! se filtra a medias.
use crate::properties::{Prop, Value};
use jiff::civil::DateTime;
use std::{cmp::Ordering, path::PathBuf, rc::Rc};

/// Un valor al evaluar.
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Null,
    Bool(bool),
    Num(f64),
    Text(String),
    Date(DateTime),
    List(Vec<Val>),
}

/// Una nota enlazada desde una propiedad, ya leída: su ruta y sus propiedades.
#[derive(Debug, Clone, PartialEq)]
pub struct Linked {
    pub path: PathBuf,
    pub props: Vec<Prop>,
}

/// Sigue un enlace: el destino tal como se escribió y la ruta de la nota que enlaza.
pub type Follow<'a> = &'a dyn Fn(&str, &str) -> Option<Rc<Linked>>;

/// Lo que una expresión puede preguntar de una nota.
pub struct Note<'a> {
    /// Ruta dentro de la bóveda, con `/` y extensión.
    pub path: &'a str,
    pub props: &'a [Prop],
    /// Etiquetas sin `#`, si se leyeron.
    pub tags: Option<&'a [String]>,
    /// Destinos de los `[[enlaces]]`, si se leyeron.
    pub links: Option<&'a [String]>,
    /// El texto de la nota (hasta 256 KB), si se leyó.
    pub text: Option<&'a str>,
    pub size: u64,
    pub mtime: Option<DateTime>,
    pub ctime: Option<DateTime>,
    /// Para seguir las relaciones (`proyecto.estado`); sin él valen vacío.
    pub follow: Option<Follow<'a>>,
}

/// Campos de `file.` que se pueden leer.
const FILE_FIELDS: [&str; 9] = [
    "name", "basename", "path", "folder", "ext", "size", "mtime", "ctime", "tags",
];

#[derive(Debug, Clone, PartialEq)]
enum Node {
    Lit(Val),
    Prop(String),
    /// Una propiedad de la nota enlazada desde otra: `proyecto.estado`.
    Rel(String, String),
    File(&'static str),
    FileFn(&'static str, Vec<Node>),
    Method(Box<Node>, &'static str, Vec<Node>),
    Global(&'static str, Vec<Node>),
    Not(Box<Node>),
    And(Box<Node>, Box<Node>),
    Or(Box<Node>, Box<Node>),
    Cmp(&'static str, Box<Node>, Box<Node>),
}

/// Una expresión ya leída. Evaluarla solo recorre este árbol: no ejecuta código.
#[derive(Debug, Clone, PartialEq)]
pub struct Expr(Node);

/// Lo que queda a medio leer tras un identificador.
enum Partial {
    Value(Node),
    File,
    NoteObj,
    /// `proyecto.asFile()`
    Linked(String),
    /// `proyecto.asFile().properties`
    LinkedProps(String),
}

/// Cuántos paréntesis o «!» seguidos se admiten: más agotaría la pila.
const MAX_DEPTH: usize = 64;

struct Parser<'a> {
    chars: Vec<char>,
    at: usize,
    source: &'a str,
    depth: usize,
}

impl Parser<'_> {
    fn error<T>(&self, what: &str, at: usize) -> Result<T, String> {
        Err(format!(
            "{what} en «{}» (posición {}).",
            self.source.trim(),
            at + 1
        ))
    }

    fn skip(&mut self) {
        while self.chars.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
    }

    fn eat(&mut self, token: &str) -> bool {
        self.skip();
        let len = token.chars().count();
        let found = self.chars.len() >= self.at + len
            && self.chars[self.at..self.at + len]
                .iter()
                .copied()
                .eq(token.chars());
        if found {
            self.at += len;
        }
        found
    }

    fn peek(&mut self) -> Option<char> {
        self.skip();
        self.chars.get(self.at).copied()
    }

    fn or(&mut self) -> Result<Node, String> {
        self.deeper()?;
        let node = self.or_inner();
        self.depth -= 1;
        node
    }

    fn deeper(&mut self) -> Result<(), String> {
        if self.depth == MAX_DEPTH {
            return self.error("Demasiados niveles de paréntesis o «!»", self.at);
        }
        self.depth += 1;
        Ok(())
    }

    fn or_inner(&mut self) -> Result<Node, String> {
        let mut left = self.and()?;
        while self.eat("||") {
            left = Node::Or(Box::new(left), Box::new(self.and()?));
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Node, String> {
        let mut left = self.unary()?;
        while self.eat("&&") {
            left = Node::And(Box::new(left), Box::new(self.unary()?));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Node, String> {
        self.skip();
        if self.peek() == Some('!') && self.chars.get(self.at + 1) != Some(&'=') {
            self.at += 1;
            self.deeper()?;
            let inner = self.unary();
            self.depth -= 1;
            return Ok(Node::Not(Box::new(inner?)));
        }
        self.comparison()
    }

    fn comparison(&mut self) -> Result<Node, String> {
        let left = self.postfix()?;
        for op in ["==", "!=", ">=", "<=", ">", "<"] {
            if self.eat(op) {
                let right = self.postfix()?;
                return Ok(Node::Cmp(op, Box::new(left), Box::new(right)));
            }
        }
        Ok(left)
    }

    fn ident(&mut self) -> Option<String> {
        self.skip();
        let start = self.at;
        while self
            .chars
            .get(self.at)
            .is_some_and(|c| c.is_alphanumeric() || *c == '_')
        {
            self.at += 1;
        }
        (self.at > start).then(|| self.chars[start..self.at].iter().collect())
    }

    fn args(&mut self) -> Result<Vec<Node>, String> {
        // Ya se comió «(».
        let mut out = Vec::new();
        if self.eat(")") {
            return Ok(out);
        }
        loop {
            out.push(self.or()?);
            if self.eat(")") {
                return Ok(out);
            }
            let at = self.at;
            if !self.eat(",") {
                return self.error("Falta «,» o «)»", at);
            }
        }
    }

    fn string(&mut self, quote: char) -> Result<String, String> {
        let start = self.at;
        self.at += 1;
        let mut out = String::new();
        while let Some(&c) = self.chars.get(self.at) {
            self.at += 1;
            match c {
                '\\' => {
                    if let Some(&next) = self.chars.get(self.at) {
                        out.push(next);
                        self.at += 1;
                    }
                }
                c if c == quote => return Ok(out),
                c => out.push(c),
            }
        }
        self.error("Falta cerrar las comillas", start)
    }

    fn primary(&mut self) -> Result<Partial, String> {
        self.skip();
        let start = self.at;
        let Some(c) = self.peek() else {
            return self.error("Falta un valor", start);
        };
        if c == '"' || c == '\'' {
            return Ok(Partial::Value(Node::Lit(Val::Text(self.string(c)?))));
        }
        if c == '(' {
            self.at += 1;
            let inner = self.or()?;
            let at = self.at;
            if !self.eat(")") {
                return self.error("Falta «)»", at);
            }
            return Ok(Partial::Value(inner));
        }
        if c.is_ascii_digit() {
            while self
                .chars
                .get(self.at)
                .is_some_and(|c| c.is_ascii_digit() || *c == '.')
            {
                self.at += 1;
            }
            let text: String = self.chars[start..self.at].iter().collect();
            return match text.parse::<f64>() {
                Ok(n) => Ok(Partial::Value(Node::Lit(Val::Num(n)))),
                Err(_) => self.error("Número mal escrito", start),
            };
        }
        if matches!(c, '+' | '-' | '*' | '/' | '%') {
            return self.error("La aritmética aún no se admite", start);
        }
        let Some(name) = self.ident() else {
            return self.error(&format!("No se espera «{c}»"), start);
        };
        if self.eat("(") {
            let global = match name.as_str() {
                "date" => "date",
                "today" => "today",
                "now" => "now",
                _ => return self.error(&format!("La función «{name}» no se admite"), start),
            };
            let args = self.args()?;
            let want = usize::from(global == "date");
            if args.len() != want {
                return self.error(&format!("«{name}» lleva {want} valores"), start);
            }
            // Una fecha escrita a mano que no se lee es un error al escribirla.
            if let [Node::Lit(Val::Text(text))] = args.as_slice()
                && date(text).is_none()
            {
                return self.error(&format!("«{text}» no es una fecha AAAA-MM-DD"), start);
            }
            return Ok(Partial::Value(Node::Global(global, args)));
        }
        Ok(match name.as_str() {
            "true" => Partial::Value(Node::Lit(Val::Bool(true))),
            "false" => Partial::Value(Node::Lit(Val::Bool(false))),
            "null" => Partial::Value(Node::Lit(Val::Null)),
            "file" => Partial::File,
            "note" => Partial::NoteObj,
            "this" | "formula" => {
                return self.error(&format!("«{name}» aún no se admite"), start);
            }
            _ => Partial::Value(Node::Prop(name)),
        })
    }

    fn postfix(&mut self) -> Result<Node, String> {
        let start = self.at;
        let mut partial = self.primary()?;
        loop {
            let at = self.at;
            if self.eat(".") {
                let Some(name) = self.ident() else {
                    return self.error("Falta un nombre tras «.»", at);
                };
                let call = self.eat("(");
                partial = match (partial, call) {
                    (Partial::File, true) => {
                        let Some(f) = ["inFolder", "hasTag", "hasLink", "hasProperty", "hasText"]
                            .into_iter()
                            .find(|f| *f == name)
                        else {
                            return self.error(&format!("«file.{name}» no se admite"), at);
                        };
                        let args = self.args()?;
                        if args.is_empty() || (f != "hasTag" && args.len() != 1) {
                            return self.error(&format!("Faltan valores en «file.{f}»"), at);
                        }
                        Partial::Value(Node::FileFn(f, args))
                    }
                    (Partial::File, false) => {
                        let Some(field) = FILE_FIELDS.into_iter().find(|f| *f == name) else {
                            return self.error(&format!("«file.{name}» no existe"), at);
                        };
                        Partial::Value(Node::File(field))
                    }
                    (Partial::NoteObj, false) => Partial::Value(Node::Prop(name)),
                    (Partial::Value(Node::Prop(link)), true) if name == "asFile" => {
                        if !self.eat(")") {
                            return self.error("«.asFile()» no lleva valores", at);
                        }
                        Partial::Linked(link)
                    }
                    (Partial::Value(Node::Prop(link)), false) => {
                        Partial::Value(Node::Rel(link, name))
                    }
                    (Partial::Linked(link), false) if name == "properties" => {
                        Partial::LinkedProps(link)
                    }
                    (Partial::Linked(_), _) => {
                        return self.error(
                            "De la hoja enlazada solo se leen sus propiedades («.properties»)",
                            at,
                        );
                    }
                    (Partial::LinkedProps(link), false) => Partial::Value(Node::Rel(link, name)),
                    (Partial::Value(Node::Rel(..)), false) => {
                        return self.error("Solo se sigue un nivel de relación", at);
                    }
                    (Partial::Value(node), true) => {
                        let Some(m) = ["contains", "isEmpty"].into_iter().find(|m| *m == name)
                        else {
                            return self.error(&format!("«.{name}()» no se admite"), at);
                        };
                        let args = self.args()?;
                        if args.len() != usize::from(m == "contains") {
                            return self.error(&format!("«.{m}()» lleva otros valores"), at);
                        }
                        Partial::Value(Node::Method(Box::new(node), m, args))
                    }
                    _ => return self.error(&format!("«.{name}» no se admite aquí"), at),
                };
                continue;
            }
            if matches!(partial, Partial::NoteObj | Partial::LinkedProps(_)) && self.eat("[") {
                let q = self.peek();
                let Some(quote) = q.filter(|c| *c == '"' || *c == '\'') else {
                    return self.error("Falta el nombre entre comillas", self.at);
                };
                let name = self.string(quote)?;
                let close = self.at;
                if !self.eat("]") {
                    return self.error("Falta «]»", close);
                }
                partial = Partial::Value(match partial {
                    Partial::LinkedProps(link) => Node::Rel(link, name),
                    _ => Node::Prop(name),
                });
                continue;
            }
            break;
        }
        match partial {
            Partial::Value(node) => Ok(node),
            _ => self.error("Falta el campo", start),
        }
    }
}

fn date(text: &str) -> Option<DateTime> {
    let text = text.trim();
    // Primero con hora: la fecha sola también aceptaría «2026-03-01 10:00» sin la hora.
    if text.len() > 10
        && let Ok(t) = text.replacen(' ', "T", 1).parse::<DateTime>()
    {
        return Some(t);
    }
    text.parse::<jiff::civil::Date>()
        .ok()
        .map(|d| d.to_datetime(jiff::civil::Time::midnight()))
}

fn fold(s: &str) -> String {
    s.to_lowercase()
}

fn plain(v: &Val) -> String {
    match v {
        Val::Null => String::new(),
        Val::Bool(b) => b.to_string(),
        Val::Num(n) => n.to_string(),
        Val::Text(t) => t.clone(),
        Val::Date(d) => d.to_string(),
        Val::List(items) => items.iter().map(plain).collect::<Vec<_>>().join(", "),
    }
}

fn truthy(v: &Val) -> bool {
    match v {
        Val::Null => false,
        Val::Bool(b) => *b,
        Val::Num(n) => *n != 0.,
        Val::Text(t) => !t.is_empty(),
        Val::Date(_) => true,
        Val::List(items) => !items.is_empty(),
    }
}

fn eval(node: &Node, note: &Note) -> Result<Val, String> {
    let path = note.path;
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    Ok(match node {
        Node::Lit(v) => v.clone(),
        Node::Prop(key) => note
            .props
            .iter()
            .find(|p| p.key == *key)
            .map_or(Val::Null, |p| value_of(&p.value)),
        Node::Rel(link, field) => {
            let (Some(follow), Some(prop)) =
                (note.follow, note.props.iter().find(|p| p.key == *link))
            else {
                return Ok(Val::Null);
            };
            let mut found = Vec::new();
            for target in targets(&prop.value) {
                let Some(linked) = follow(&target, path) else {
                    continue;
                };
                match linked
                    .props
                    .iter()
                    .find(|p| p.key == *field)
                    .map(|p| value_of(&p.value))
                {
                    Some(Val::List(items)) => found.extend(items),
                    Some(value) => found.push(value),
                    None => {}
                }
            }
            // Un enlace da su valor; una lista de enlaces, la lista de sus valores.
            if matches!(prop.value, Value::List(_)) {
                Val::List(found)
            } else {
                found.into_iter().next().unwrap_or(Val::Null)
            }
        }
        Node::File(field) => match *field {
            "name" => Val::Text(name.to_owned()),
            "basename" => Val::Text(name.rsplit_once('.').map_or(name, |(b, _)| b).to_owned()),
            "path" => Val::Text(path.to_owned()),
            "folder" => Val::Text(folder.to_owned()),
            "ext" => Val::Text(name.rsplit_once('.').map_or("", |(_, e)| e).to_owned()),
            "size" => Val::Num(note.size as f64),
            "mtime" => note.mtime.map_or(Val::Null, Val::Date),
            "ctime" => note.ctime.map_or(Val::Null, Val::Date),
            _ => Val::List(
                note.tags
                    .unwrap_or_default()
                    .iter()
                    .map(|t| Val::Text(t.clone()))
                    .collect(),
            ),
        },
        Node::FileFn(f, args) => {
            let mut wanted = Vec::new();
            for a in args {
                wanted.push(plain(&eval(a, note)?));
            }
            Val::Bool(match *f {
                "inFolder" => {
                    let want = wanted[0].trim_matches('/');
                    want.is_empty() || folder == want || folder.starts_with(&format!("{want}/"))
                }
                "hasTag" => note.tags.unwrap_or_default().iter().any(|t| {
                    let t = fold(t);
                    wanted.iter().any(|w| {
                        let w = fold(w.trim_start_matches('#'));
                        t == w || t.starts_with(&format!("{w}/"))
                    })
                }),
                "hasLink" => {
                    let want = fold(wanted[0].trim_start_matches("[[").trim_end_matches("]]"));
                    note.links.unwrap_or_default().iter().any(|l| {
                        let target = fold(l.split(['#', '|']).next().unwrap_or(l).trim());
                        target == want || crate::links::name(&target) == want
                    })
                }
                "hasText" => {
                    let want = fold(wanted[0].trim());
                    !want.is_empty() && note.text.is_some_and(|t| fold(t).contains(&want))
                }
                _ => note.props.iter().any(|p| p.key == wanted[0]),
            })
        }
        Node::Method(target, m, args) => {
            let value = eval(target, note)?;
            match *m {
                "isEmpty" => {
                    Val::Bool(!truthy(&value) && !matches!(value, Val::Num(_) | Val::Bool(_)))
                }
                _ => {
                    let arg = eval(&args[0], note)?;
                    Val::Bool(match &value {
                        Val::List(items) => items
                            .iter()
                            .any(|i| compare(i, &arg) == Some(Ordering::Equal)),
                        Val::Null => false,
                        other => fold(&plain(other)).contains(&fold(&plain(&arg))),
                    })
                }
            }
        }
        Node::Global(g, args) => match *g {
            "today" => Val::Date(
                jiff::Zoned::now()
                    .date()
                    .to_datetime(jiff::civil::Time::midnight()),
            ),
            "now" => Val::Date(jiff::Zoned::now().datetime()),
            _ => {
                // La de una propiedad que falta o no se lee no cumple nada, como un vacío.
                let text = plain(&eval(&args[0], note)?);
                date(&text).map_or(Val::Null, Val::Date)
            }
        },
        Node::Not(inner) => Val::Bool(!truthy(&eval(inner, note)?)),
        Node::And(a, b) => Val::Bool(truthy(&eval(a, note)?) && truthy(&eval(b, note)?)),
        Node::Or(a, b) => Val::Bool(truthy(&eval(a, note)?) || truthy(&eval(b, note)?)),
        Node::Cmp(op, a, b) => {
            let (a, b) = (eval(a, note)?, eval(b, note)?);
            match (&a, &b) {
                (Val::Null, Val::Null) => return Ok(Val::Bool(*op == "==")),
                (Val::Null, _) | (_, Val::Null) => return Ok(Val::Bool(*op == "!=")),
                _ => {}
            }
            let order = compare(&a, &b);
            Val::Bool(match *op {
                "==" => order == Some(Ordering::Equal),
                "!=" => order != Some(Ordering::Equal),
                ">" => order == Some(Ordering::Greater),
                ">=" => matches!(order, Some(Ordering::Greater | Ordering::Equal)),
                "<" => order == Some(Ordering::Less),
                _ => matches!(order, Some(Ordering::Less | Ordering::Equal)),
            })
        }
    })
}

fn walk(node: &Node, found: &mut dyn FnMut(&Node) -> bool) -> bool {
    if found(node) {
        return true;
    }
    match node {
        Node::FileFn(_, args) | Node::Global(_, args) => args.iter().any(|a| walk(a, found)),
        Node::Method(target, _, args) => walk(target, found) || args.iter().any(|a| walk(a, found)),
        Node::Not(a) => walk(a, found),
        Node::And(a, b) | Node::Or(a, b) | Node::Cmp(_, a, b) => walk(a, found) || walk(b, found),
        _ => false,
    }
}

impl Expr {
    pub fn parse(text: &str) -> Result<Expr, String> {
        let mut parser = Parser {
            chars: text.chars().collect(),
            at: 0,
            source: text,
            depth: 0,
        };
        let node = parser.or()?;
        parser.skip();
        if parser.at < parser.chars.len() {
            let at = parser.at;
            let c = parser.chars[at];
            return match c {
                '=' => parser.error("Para comparar se escribe «==»", at),
                '+' | '-' | '*' | '/' | '%' => parser.error("La aritmética aún no se admite", at),
                _ => parser.error(&format!("No se espera «{c}»"), at),
            };
        }
        Ok(Expr(node))
    }

    pub fn eval(&self, note: &Note) -> Result<Val, String> {
        eval(&self.0, note)
    }

    pub fn truthy(&self, note: &Note) -> Result<bool, String> {
        self.eval(note).map(|v| truthy(&v))
    }

    /// Si hay que leer la nota entera: usa sus etiquetas o sus enlaces.
    pub fn needs_body(&self) -> bool {
        walk(&self.0, &mut |n| {
            matches!(
                n,
                Node::File("tags") | Node::FileFn("hasTag" | "hasLink" | "hasText", _)
            )
        })
    }

    /// Si sigue alguna relación: hay que saber resolver enlaces.
    pub fn follows(&self) -> bool {
        walk(&self.0, &mut |n| matches!(n, Node::Rel(..)))
    }

    /// La propiedad de enlace, si la expresión es exactamente una relación.
    pub fn relation(&self) -> Option<&str> {
        match &self.0 {
            Node::Rel(link, _) => Some(link),
            _ => None,
        }
    }

    /// La carpeta, si la expresión es exactamente `file.inFolder("X")`.
    pub fn folder(&self) -> Option<String> {
        match &self.0 {
            Node::FileFn("inFolder", args) => match args.as_slice() {
                [Node::Lit(Val::Text(f))] => Some(f.trim_matches('/').to_owned()),
                _ => None,
            },
            _ => None,
        }
    }
}

/// Los destinos de los enlaces de una propiedad, sin `[[ ]]` ni lo que va tras «|».
pub fn targets(value: &Value) -> Vec<String> {
    let clean = |t: &str| t.split('|').next().unwrap_or(t).trim().to_owned();
    match value {
        Value::Link(name) => vec![clean(name)],
        Value::List(items) => items
            .iter()
            .filter_map(|i| i.trim().strip_prefix("[[")?.strip_suffix("]]").map(clean))
            .filter(|t| !t.is_empty())
            .collect(),
        Value::Text(t) => t
            .trim()
            .strip_prefix("[[")
            .and_then(|r| r.strip_suffix("]]"))
            .map(clean)
            .into_iter()
            .filter(|t| !t.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

/// El valor de una propiedad para comparar.
pub fn value_of(value: &Value) -> Val {
    match value {
        Value::Number(n) => n
            .replace(',', ".")
            .parse()
            .map_or_else(|_| Val::Text(n.clone()), Val::Num),
        Value::Check(b) => Val::Bool(*b),
        Value::Date(d) => date(d).map_or_else(|| Val::Text(d.clone()), Val::Date),
        Value::List(items) => Val::List(items.iter().map(|i| Val::Text(i.clone())).collect()),
        Value::Text(t) | Value::Link(t) => Val::Text(t.clone()),
    }
}

/// Orden entre dos valores del mismo tipo; `None` si no se pueden comparar.
pub fn compare(a: &Val, b: &Val) -> Option<Ordering> {
    match (a, b) {
        (Val::Num(x), Val::Num(y)) => x.partial_cmp(y),
        (Val::Date(x), Val::Date(y)) => Some(x.cmp(y)),
        (Val::Text(x), Val::Text(y)) => Some(fold(x).cmp(&fold(y))),
        (Val::Bool(x), Val::Bool(y)) => (x == y).then_some(Ordering::Equal),
        (Val::List(x), Val::List(y)) => (x.len() == y.len()
            && x.iter()
                .zip(y)
                .all(|(a, b)| compare(a, b) == Some(Ordering::Equal)))
        .then_some(Ordering::Equal),
        (Val::Null, Val::Null) => Some(Ordering::Equal),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::properties::parse;

    fn props(text: &str) -> Vec<Prop> {
        parse(&format!("---\n{text}\n---\n"))
    }

    fn note<'a>(props: &'a [Prop], tags: &'a [String], links: &'a [String]) -> Note<'a> {
        Note {
            path: "Libros/Año ñandú.md",
            props,
            tags: Some(tags),
            links: Some(links),
            text: Some("Un texto con Ñandú dentro."),
            size: 10,
            mtime: None,
            ctime: None,
            follow: None,
        }
    }

    fn is(source: &str, note: &Note) -> bool {
        Expr::parse(source)
            .unwrap_or_else(|e| panic!("{source}: {e}"))
            .truthy(note)
            .unwrap_or_else(|e| panic!("{source}: {e}"))
    }

    #[test]
    fn operators_and_literals() {
        let p = props("estado: hecho\npaginas: 320\nleido: true");
        let n = note(&p, &[], &[]);
        for yes in [
            "estado == \"hecho\"",
            "estado != 'x'",
            "paginas > 300",
            "paginas <= 320",
            "leido == true",
            "!(paginas < 10) && estado == \"Hecho\"",
            "paginas > 1000 || leido",
        ] {
            assert!(is(yes, &n), "{yes}");
        }
        assert!(!is("paginas > \"abc\"", &n));
    }

    #[test]
    fn references_and_file_fields() {
        let p = props("estado: hecho");
        let n = note(&p, &[], &[]);
        for yes in [
            "note.estado == \"hecho\"",
            "note[\"estado\"] == \"hecho\"",
            "file.name == \"Año ñandú.md\"",
            "file.basename == \"Año ñandú\"",
            "file.ext == \"md\"",
            "file.folder == \"Libros\"",
            "file.path == \"Libros/Año ñandú.md\"",
            "file.size == 10",
        ] {
            assert!(is(yes, &n), "{yes}");
        }
    }

    #[test]
    fn functions() {
        let p = props("estado: hecho\nautores: [Ana, Luis]\nfecha: 2026-03-01");
        let tags = ["novela/negra".to_owned()];
        let links = ["Plan#Hoy".to_owned()];
        let n = note(&p, &tags, &links);
        for yes in [
            "file.inFolder(\"Libros\")",
            "file.hasTag(\"novela\")",
            "file.hasTag(\"a\", \"#novela/negra\")",
            "file.hasLink(\"Plan\")",
            "file.hasProperty(\"estado\")",
            "file.hasText(\"ñandú DENTRO\")",
            "estado.contains(\"ech\")",
            "autores.contains(\"ana\")",
            "!estado.isEmpty()",
            "falta.isEmpty()",
            "fecha >= date(\"2026-01-01\")",
            "fecha < date(\"2026-03-01 10:00\")",
        ] {
            assert!(is(yes, &n), "{yes}");
        }
        assert!(!is("file.hasTag(\"nove\")", &n));
        assert!(!is("file.hasText(\"\")", &n) && !is("file.hasText(\"otro\")", &n));
        assert!(Expr::parse("file.hasText(\"x\")").unwrap().needs_body());
        let sub = Note {
            path: "Libros/Sub/x.md",
            ..note(&p, &tags, &links)
        };
        assert!(is("file.inFolder(\"Libros\")", &sub));
        let near = Note {
            path: "Librosa/x.md",
            ..note(&p, &tags, &links)
        };
        assert!(!is("file.inFolder(\"Libros\")", &near));
        let e = Expr::parse("today()").unwrap();
        assert!(matches!(e.eval(&n), Ok(Val::Date(_))));
        let e = Expr::parse("now()").unwrap();
        assert!(matches!(e.eval(&n), Ok(Val::Date(_))));
    }

    #[test]
    fn missing_property_compares_false_except_not_equal() {
        let n = note(&[], &[], &[]);
        assert!(!is("estado == \"x\"", &n));
        assert!(!is("estado > 3", &n));
        assert!(is("estado != \"x\"", &n));
    }

    #[test]
    fn unsupported_is_an_error_with_position() {
        for bad in [
            "precio * 2 > 3",
            "if(a, b)",
            "file.mtime > now() - \"1 week\"",
            "estado ==",
            "estado = 3",
            "\"sin cerrar",
            "file.nada",
            "",
        ] {
            let error = Expr::parse(bad).unwrap_err();
            assert!(error.contains("posición"), "{bad}: {error}");
        }
    }

    #[test]
    fn needs_body_and_folder() {
        assert!(Expr::parse("file.hasTag(\"x\")").unwrap().needs_body());
        assert!(
            Expr::parse("file.tags.contains(\"x\")")
                .unwrap()
                .needs_body()
        );
        assert!(Expr::parse("!file.hasLink(\"x\")").unwrap().needs_body());
        assert!(!Expr::parse("estado == 1").unwrap().needs_body());
        assert_eq!(
            Expr::parse("file.inFolder(\"Ñu\")").unwrap().folder(),
            Some("Ñu".to_owned())
        );
        assert_eq!(
            Expr::parse("!file.inFolder(\"Ñu\")").unwrap().folder(),
            None
        );
    }

    #[test]
    fn values_and_order() {
        assert_eq!(value_of(&Value::Number("3.5".into())), Val::Num(3.5));
        assert_eq!(value_of(&Value::Check(true)), Val::Bool(true));
        assert!(matches!(
            value_of(&Value::Date("2026-01-02".into())),
            Val::Date(_)
        ));
        assert_eq!(
            compare(&Val::Text("Ñu".into()), &Val::Text("ñu".into())),
            Some(Ordering::Equal)
        );
        assert_eq!(compare(&Val::Num(1.), &Val::Text("1".into())), None);
    }

    /// Una nota sin la fecha, o con una que no se lee, no cumple; no rompe la tabla.
    #[test]
    fn a_date_that_cannot_be_read_is_null() {
        let e = Expr::parse("date(fecha) < today()").unwrap();
        for text in ["", "fecha: pronto", "fecha: 2020-01-01"] {
            let p = props(text);
            let n = note(&p, &[], &[]);
            assert_eq!(e.truthy(&n), Ok(text.contains("2020")), "{text}");
        }
        let error = Expr::parse("fecha > date(\"ayer\")").unwrap_err();
        assert!(error.contains("posición"), "{error}");
    }

    #[test]
    fn null_compares_with_null() {
        let p = props("estado: hecho");
        let full = note(&p, &[], &[]);
        let empty = note(&[], &[], &[]);
        assert!(is("estado == null", &empty));
        assert!(!is("estado != null", &empty));
        assert!(!is("estado == null", &full));
        assert!(is("estado != null", &full));
    }

    /// `proyecto.estado` y la forma de Obsidian siguen el enlace; un enlace da su valor
    /// y una lista de enlaces, la lista de valores.
    #[test]
    fn relations_follow_one_link() {
        let linked = |name: &str| {
            let text = match name {
                "Alfa" => "estado: activo\nhoras: 3\nequipo: [Ana, Luis]",
                "Beta" => "estado: parado",
                _ => return None,
            };
            Some(Rc::new(Linked {
                path: PathBuf::from(format!("{name}.md")),
                props: props(text),
            }))
        };
        let follow = |target: &str, _: &str| linked(target);
        let p = props(
            "proyecto: \"[[Alfa|el proyecto]]\"\nvarios: [\"[[Alfa]]\", \"[[Beta]]\", \"[[Nada]]\"]\nroto: \"[[Nada]]\"",
        );
        let n = Note {
            follow: Some(&follow),
            ..note(&p, &[], &[])
        };
        for yes in [
            "proyecto.estado == \"activo\"",
            "note.proyecto.estado == \"activo\"",
            "proyecto.asFile().properties.estado == \"activo\"",
            "proyecto.asFile().properties[\"horas\"] > 2",
            "proyecto.equipo.contains(\"ana\")",
            "varios.estado.contains(\"parado\")",
            "roto.estado == null",
            "falta.estado == null",
            "!proyecto.estado.isEmpty()",
        ] {
            assert!(is(yes, &n), "{yes}");
        }
        assert_eq!(
            Expr::parse("varios.estado").unwrap().eval(&n),
            Ok(Val::List(vec![
                Val::Text("activo".into()),
                Val::Text("parado".into())
            ]))
        );
        // Sin quien siga los enlaces, una relación vale vacío.
        assert!(is("proyecto.estado == null", &note(&p, &[], &[])));
        let e = Expr::parse("proyecto.asFile().properties.estado").unwrap();
        assert_eq!(e.relation(), Some("proyecto"));
        assert!(e.follows());
        assert!(!Expr::parse("estado == 1").unwrap().follows());
        for bad in [
            "proyecto.cliente.estado",
            "proyecto.asFile().name",
            "proyecto.asFile(1)",
        ] {
            let error = Expr::parse(bad).unwrap_err();
            assert!(error.contains("posición"), "{bad}: {error}");
        }
    }

    #[test]
    fn link_targets_of_a_value() {
        assert_eq!(targets(&Value::Link("A|alias".into())), ["A"]);
        assert_eq!(
            targets(&Value::List(vec![
                "[[A]]".into(),
                "texto".into(),
                "[[B#x]]".into()
            ])),
            ["A", "B#x"]
        );
        assert_eq!(targets(&Value::Text("[[C]]".into())), ["C"]);
        assert!(targets(&Value::Text("C".into())).is_empty());
        assert!(targets(&Value::Number("3".into())).is_empty());
    }

    /// Miles de paréntesis o de «!» dan un error, no acaban con la pila.
    #[test]
    fn deep_nesting_is_an_error() {
        for text in [
            format!("{}1{}", "(".repeat(20_000), ")".repeat(20_000)),
            format!("{}a", "!".repeat(20_000)),
        ] {
            let error = Expr::parse(&text).unwrap_err();
            assert!(error.contains("posición"), "{error}");
        }
        assert!(Expr::parse(&format!("{}1{}", "(".repeat(30), ")".repeat(30))).is_ok());
    }

    /// Todo estado intermedio de lo que se escribe es una entrada válida (observación
    /// 0020): ninguna combinación de piezas hace fallar al programa.
    #[test]
    fn no_combination_of_pieces_panics() {
        const PIECES: [&str; 24] = [
            "estado",
            " ",
            "==",
            "!=",
            ">=",
            "\"",
            "'",
            "(",
            ")",
            "!",
            "&&",
            "||",
            "file.",
            "inFolder",
            "hasTag",
            ",",
            "ñ",
            "3",
            ".5",
            ".asFile()",
            ".properties",
            "[",
            "]",
            "note",
        ];
        let p = props("estado: hecho\npaginas: 3");
        let n = note(&p, &[], &[]);
        let count = PIECES.len();
        let mut text = String::new();
        for code in 0..count.pow(4) {
            text.clear();
            let mut c = code;
            for _ in 0..4 {
                text.push_str(PIECES[c % count]);
                c /= count;
            }
            match Expr::parse(&text) {
                Ok(e) => {
                    let _ = e.eval(&n);
                }
                Err(error) => assert!(error.contains("posición"), "{text:?}: {error}"),
            }
        }
    }
}

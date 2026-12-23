//! Expresiones de filtro de las Bases, el subconjunto de Obsidian descrito en
//! `docs/bases.md`: literales, propiedades de la nota, campos `file.*`, aritmética,
//! comparaciones, `!`, `&&`, `||`, `if()`, `formula.x` y unas pocas funciones. Lo demás es
//! un error con su posición: nunca se filtra a medias.
use crate::properties::{Prop, Value};
use jiff::civil::DateTime;
use std::{
    cell::{Cell, RefCell},
    cmp::Ordering,
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    rc::Rc,
};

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

/// Las fórmulas de una Base, por su nombre; una que no se entiende guarda por qué.
pub type Formulas = BTreeMap<String, Result<Expr, String>>;

/// Fórmulas que se llaman unas a otras como mucho: más agotaría la pila.
const MAX_CHAIN: usize = 24;
/// Lo más largo que puede salir un texto de sumar otros: sin tope, unas pocas fórmulas que
/// se doblan una a otra llenarían la memoria.
const MAX_TEXT: usize = 10_000;

/// Las fórmulas al evaluar una nota: cada una se calcula una vez, aunque salga en varias
/// columnas, filtros u otras fórmulas.
pub struct Computed<'a> {
    formulas: &'a Formulas,
    /// `None` mientras se está calculando: si se vuelve a pedir, se llama a sí misma.
    done: RefCell<HashMap<&'a str, Option<Result<Val, String>>>>,
    depth: Cell<usize>,
}

impl<'a> Computed<'a> {
    pub fn new(formulas: &'a Formulas) -> Self {
        Self {
            formulas,
            done: RefCell::default(),
            depth: Cell::new(0),
        }
    }

    fn get(&self, name: &str, note: &Note) -> Result<Val, String> {
        let Some((name, expr)) = self.formulas.get_key_value(name) else {
            return Err(format!("La Base no tiene la fórmula «{name}»."));
        };
        if let Some(done) = self.done.borrow().get(name.as_str()) {
            return done
                .clone()
                .unwrap_or_else(|| Err(format!("La fórmula «{name}» se llama a sí misma.")));
        }
        let expr = expr
            .as_ref()
            .map_err(|e| format!("La fórmula «{name}» no se entiende. {e}"))?;
        if self.depth.get() == MAX_CHAIN {
            return Err(format!("La fórmula «{name}» depende de demasiadas otras."));
        }
        self.done.borrow_mut().insert(name, None);
        self.depth.set(self.depth.get() + 1);
        let value = expr.eval(note);
        self.depth.set(self.depth.get() - 1);
        self.done.borrow_mut().insert(name, Some(value.clone()));
        value
    }
}

/// Lo que una expresión puede preguntar de una nota.
#[derive(Default)]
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
    /// Las fórmulas de la Base, para `formula.x`.
    pub formulas: Option<&'a Computed<'a>>,
    /// Los valores de una columna, para un resumen propio (`values.mean()`).
    pub values: Option<&'a Val>,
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
    Formula(String),
    Arith(char, Box<Node>, Box<Node>),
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
    FormulaObj,
    /// `proyecto.asFile()`
    Linked(String),
    /// `proyecto.asFile().properties`
    LinkedProps(String),
}

/// Métodos de un valor y cuántos argumentos admiten.
const METHODS: [(&str, usize, usize); 26] = [
    ("contains", 1, 1),
    ("isEmpty", 0, 0),
    ("startsWith", 1, 1),
    ("endsWith", 1, 1),
    ("lower", 0, 0),
    ("upper", 0, 0),
    ("title", 0, 0),
    ("trim", 0, 0),
    ("replace", 2, 2),
    ("round", 0, 1),
    ("floor", 0, 0),
    ("ceil", 0, 0),
    ("abs", 0, 0),
    ("toFixed", 1, 1),
    ("toString", 0, 0),
    ("join", 1, 1),
    ("unique", 0, 0),
    ("sum", 0, 0),
    ("mean", 0, 0),
    ("average", 0, 0),
    ("median", 0, 0),
    ("min", 0, 0),
    ("max", 0, 0),
    ("format", 1, 1),
    ("date", 0, 0),
    ("length", 0, 0),
];

/// Campos que se leen sin paréntesis de un valor: lo largo de un texto o una lista y las
/// partes de una fecha. `days` deja tal cual una diferencia de fechas, que ya son días.
const FIELDS: [&str; 7] = ["length", "year", "month", "day", "hour", "minute", "days"];

/// Funciones sueltas y cuántos argumentos admiten.
const GLOBALS: [(&str, usize, usize); 7] = [
    ("date", 1, 1),
    ("today", 0, 0),
    ("now", 0, 0),
    ("if", 2, 3),
    ("min", 1, 32),
    ("max", 1, 32),
    ("number", 1, 1),
];

/// Cuántos paréntesis o «!» seguidos se admiten: más agotaría la pila.
const MAX_DEPTH: usize = 64;
/// Condiciones seguidas con «&&» o «||»: cada una también es un nivel del árbol.
const MAX_LINKED: usize = 200;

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
        let mut count = 0;
        while self.eat("||") {
            count += 1;
            if count > MAX_LINKED {
                return self.error("Demasiadas condiciones seguidas", self.at);
            }
            left = Node::Or(Box::new(left), Box::new(self.and()?));
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Node, String> {
        let mut left = self.unary()?;
        let mut count = 0;
        while self.eat("&&") {
            count += 1;
            if count > MAX_LINKED {
                return self.error("Demasiadas condiciones seguidas", self.at);
            }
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
        let left = self.sum()?;
        for op in ["==", "!=", ">=", "<=", ">", "<"] {
            if self.eat(op) {
                let right = self.sum()?;
                return Ok(Node::Cmp(op, Box::new(left), Box::new(right)));
            }
        }
        Ok(left)
    }

    /// Una cadena de operaciones del mismo nivel. Cada una mete el árbol un nivel más, y
    /// al recorrerlo gasta pila: cuentan para el mismo tope que los paréntesis.
    fn chain(
        &mut self,
        ops: [char; 3],
        part: fn(&mut Self) -> Result<Node, String>,
    ) -> Result<Node, String> {
        let mut left = part(self)?;
        let mut count = 0;
        while let Some(op) = self.peek().filter(|c| ops.contains(c)) {
            count += 1;
            if count > MAX_DEPTH {
                return self.error("Demasiadas operaciones seguidas", self.at);
            }
            self.at += 1;
            left = Node::Arith(op, Box::new(left), Box::new(part(self)?));
        }
        Ok(left)
    }

    fn sum(&mut self) -> Result<Node, String> {
        self.chain(['+', '-', '-'], Self::product)
    }

    fn product(&mut self) -> Result<Node, String> {
        self.chain(['*', '/', '%'], Self::signed)
    }

    /// `-3` o `-horas`: se lee como `0 - x`.
    fn signed(&mut self) -> Result<Node, String> {
        if self.peek() != Some('-') {
            return self.postfix();
        }
        self.at += 1;
        self.deeper()?;
        let inner = self.signed();
        self.depth -= 1;
        Ok(match inner? {
            Node::Lit(Val::Num(n)) => Node::Lit(Val::Num(-n)),
            inner => Node::Arith('-', Box::new(Node::Lit(Val::Num(0.))), Box::new(inner)),
        })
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
            // El punto solo es del número si detrás va otra cifra: `3.round()` no.
            while self.chars.get(self.at).is_some_and(|c| {
                c.is_ascii_digit()
                    || *c == '.'
                        && self
                            .chars
                            .get(self.at + 1)
                            .is_some_and(char::is_ascii_digit)
            }) {
                self.at += 1;
            }
            let text: String = self.chars[start..self.at].iter().collect();
            return match text.parse::<f64>() {
                Ok(n) => Ok(Partial::Value(Node::Lit(Val::Num(n)))),
                Err(_) => self.error("Número mal escrito", start),
            };
        }
        let Some(name) = self.ident() else {
            return self.error(&format!("No se espera «{c}»"), start);
        };
        if self.eat("(") {
            let Some((global, least, most)) = GLOBALS.into_iter().find(|(g, ..)| *g == name) else {
                return self.error(&format!("La función «{name}» no se admite"), start);
            };
            let args = self.args()?;
            if !(least..=most).contains(&args.len()) {
                return self.error(&format!("«{name}» lleva otros valores"), start);
            }
            // Una fecha escrita a mano que no se lee es un error al escribirla.
            if global == "date"
                && let [Node::Lit(Val::Text(text))] = args.as_slice()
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
            "formula" => Partial::FormulaObj,
            "this" => {
                return self.error(&format!("«{name}» aún no se admite"), start);
            }
            _ => Partial::Value(Node::Prop(name)),
        })
    }

    fn postfix(&mut self) -> Result<Node, String> {
        let start = self.at;
        let mut partial = self.primary()?;
        let mut count = 0;
        loop {
            let at = self.at;
            if self.eat(".") {
                count += 1;
                if count > MAX_DEPTH {
                    return self.error("Demasiadas funciones seguidas", at);
                }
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
                    (Partial::FormulaObj, false) => Partial::Value(Node::Formula(name)),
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
                    (Partial::Value(node), false)
                        if let Some(field) = FIELDS.into_iter().find(|f| *f == name) =>
                    {
                        Partial::Value(Node::Method(Box::new(node), field, Vec::new()))
                    }
                    (Partial::Value(Node::Rel(..)), false) => {
                        return self.error("Solo se sigue un nivel de relación", at);
                    }
                    (Partial::Value(node), true) => {
                        let Some((m, least, most)) = METHODS.into_iter().find(|(m, ..)| *m == name)
                        else {
                            return self.error(&format!("«.{name}()» no se admite"), at);
                        };
                        let args = self.args()?;
                        if !(least..=most).contains(&args.len()) {
                            return self.error(&format!("«.{m}()» lleva otros valores"), at);
                        }
                        Partial::Value(Node::Method(Box::new(node), m, args))
                    }
                    _ => return self.error(&format!("«.{name}» no se admite aquí"), at),
                };
                continue;
            }
            if matches!(
                partial,
                Partial::NoteObj | Partial::FormulaObj | Partial::LinkedProps(_)
            ) && self.eat("[")
            {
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
                    Partial::FormulaObj => Node::Formula(name),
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

/// Un número como se lee: sin los decimales de más que deja sumar 0,1 y 0,2.
pub fn number(n: f64) -> String {
    let near = (n * 1e10).round() / 1e10;
    if near.is_finite() { near + 0. } else { n }.to_string()
}

/// Un número, o vacío si la cuenta no tiene resultado (dividir entre cero).
fn finite(n: f64) -> Val {
    if n.is_finite() {
        Val::Num(n)
    } else {
        Val::Null
    }
}

/// Un texto que no pasa de `MAX_TEXT` letras.
fn capped(mut text: String) -> Val {
    if let Some((cut, _)) = text.char_indices().nth(MAX_TEXT) {
        text.truncate(cut);
    }
    Val::Text(text)
}

/// Una duración como las de Obsidian: `1d`, `-2 weeks`, `1 mes`, `3h`.
fn duration(text: &str) -> Option<jiff::Span> {
    let text = text.trim();
    let split = text.find(|c: char| !(c.is_ascii_digit() || c == '-' || c == '+'))?;
    let (count, unit) = text.split_at(split);
    let count: i64 = count.parse().ok()?;
    let span = jiff::Span::new();
    match unit.trim() {
        "M" => return span.try_months(count).ok(),
        "m" => return span.try_minutes(count).ok(),
        _ => {}
    }
    match unit.trim().to_lowercase().as_str() {
        "y" | "year" | "years" | "año" | "años" => span.try_years(count),
        "month" | "months" | "mes" | "meses" => span.try_months(count),
        "w" | "week" | "weeks" | "semana" | "semanas" => span.try_weeks(count),
        "d" | "day" | "days" | "día" | "días" => span.try_days(count),
        "h" | "hour" | "hours" | "hora" | "horas" => span.try_hours(count),
        "minute" | "minutes" | "minuto" | "minutos" => span.try_minutes(count),
        "s" | "second" | "seconds" | "segundo" | "segundos" => span.try_seconds(count),
        _ => return None,
    }
    .ok()
}

/// Suma o resta. Con fechas: una duración escrita (`"1d"`) o un número, que son días, y
/// la resta de dos fechas son los días que hay entre ellas.
fn arith(op: char, a: Val, b: Val) -> Val {
    let moved = |d: DateTime, span: Option<jiff::Span>, back: bool| {
        let span = span?;
        if back {
            d.checked_sub(span)
        } else {
            d.checked_add(span)
        }
        .ok()
    };
    let days = |n: f64| {
        jiff::Span::new()
            .try_minutes((n * 1440.).round() as i64)
            .ok()
    };
    match (op, a, b) {
        (_, Val::Num(a), Val::Num(b)) => finite(match op {
            '+' => a + b,
            '-' => a - b,
            '*' => a * b,
            '/' => a / b,
            _ => a % b,
        }),
        ('-', Val::Date(a), Val::Date(b)) => finite(a.duration_since(b).as_secs_f64() / 86_400.),
        ('+' | '-', Val::Date(d), Val::Num(n)) => {
            moved(d, days(n), op == '-').map_or(Val::Null, Val::Date)
        }
        ('+', Val::Num(n), Val::Date(d)) => moved(d, days(n), false).map_or(Val::Null, Val::Date),
        // «+ 1d»: con una cifra delante es una duración, y si no se entiende, nada.
        ('+' | '-', Val::Date(d), Val::Text(t))
            if t.trim()
                .starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+') =>
        {
            moved(d, duration(&t), op == '-').map_or(Val::Null, Val::Date)
        }
        ('+', a, b) if matches!(a, Val::Text(_)) || matches!(b, Val::Text(_)) => {
            capped(shown(&a) + &shown(&b))
        }
        _ => Val::Null,
    }
}

/// Los números de una lista; los que se escribieron como texto también cuentan.
fn numbers(v: &Val) -> Vec<f64> {
    let one = |v: &Val| match v {
        Val::Num(n) => Some(*n),
        Val::Text(t) => t.trim().replace(',', ".").parse().ok(),
        _ => None,
    };
    match v {
        Val::List(items) => items.iter().filter_map(one).collect::<Vec<f64>>(),
        v => one(v).into_iter().collect(),
    }
    .into_iter()
    .filter(|n: &f64| n.is_finite())
    .collect()
}

/// El menor o el mayor, de números, fechas o textos que se puedan comparar con el primero.
fn extreme(items: &[Val], want: Ordering) -> Val {
    let mut found: Option<&Val> = None;
    for item in items.iter().filter(|v| !matches!(v, Val::Null)) {
        if found.is_none_or(|f| compare(item, f) == Some(want)) {
            found = Some(item);
        }
    }
    found.cloned().unwrap_or(Val::Null)
}

fn rounded(n: f64, digits: i32) -> f64 {
    let by = 10f64.powi(digits.clamp(0, 10));
    (n * by).round() / by
}

/// Una fecha con las letras de Obsidian: YYYY, YY, MM, DD, HH, mm y ss. Lo demás, igual.
fn formatted(d: DateTime, pattern: &str) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    'next: while let Some(c) = rest.chars().next() {
        for (token, value) in [
            ("YYYY", format!("{:04}", d.year())),
            ("YY", format!("{:02}", d.year().rem_euclid(100))),
            ("MM", format!("{:02}", d.month())),
            ("DD", format!("{:02}", d.day())),
            ("HH", format!("{:02}", d.hour())),
            ("mm", format!("{:02}", d.minute())),
            ("ss", format!("{:02}", d.second())),
        ] {
            if let Some(after) = rest.strip_prefix(token) {
                out.push_str(&value);
                rest = after;
                continue 'next;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// Un método o un campo de un valor. Lo que no tiene sentido para su tipo es vacío.
fn method(value: Val, m: &str, args: &[Val]) -> Val {
    let digits = || match args.first() {
        Some(Val::Num(n)) => *n as i32,
        _ => 0,
    };
    let text = |i: usize| args.get(i).map(plain).unwrap_or_default();
    match (m, value) {
        ("isEmpty", v) => Val::Bool(!truthy(&v) && !matches!(v, Val::Num(_) | Val::Bool(_))),
        ("contains", Val::List(items)) => Val::Bool(
            items
                .iter()
                .any(|i| compare(i, &args[0]) == Some(Ordering::Equal)),
        ),
        ("contains" | "startsWith" | "endsWith", Val::Null) => Val::Bool(false),
        ("contains", v) => Val::Bool(fold(&plain(&v)).contains(&fold(&text(0)))),
        ("startsWith", v) => Val::Bool(fold(&plain(&v)).starts_with(&fold(&text(0)))),
        ("endsWith", v) => Val::Bool(fold(&plain(&v)).ends_with(&fold(&text(0)))),
        ("toString", v) => capped(shown(&v)),
        ("lower", Val::Text(t)) => capped(t.to_lowercase()),
        ("upper", Val::Text(t)) => capped(t.to_uppercase()),
        ("trim", Val::Text(t)) => Val::Text(t.trim().to_owned()),
        ("title", Val::Text(t)) => {
            let mut start = true;
            let mut out = String::new();
            for c in t.chars() {
                if start {
                    out.extend(c.to_uppercase());
                } else {
                    out.push(c);
                }
                start = c.is_whitespace();
            }
            capped(out)
        }
        ("replace", Val::Text(t)) => {
            let from = text(0);
            if from.is_empty() {
                return Val::Text(t);
            }
            // Se corta antes de juntar: cambiar una letra por un texto largo lo multiplica.
            let mut out = String::new();
            for (i, part) in t.split(from.as_str()).enumerate() {
                if out.len() > MAX_TEXT * 4 {
                    break;
                }
                if i > 0 {
                    out.push_str(&text(1));
                }
                out.push_str(part);
            }
            capped(out)
        }
        ("round", Val::Num(n)) => finite(rounded(n, digits())),
        ("floor", Val::Num(n)) => finite(n.floor()),
        ("ceil", Val::Num(n)) => finite(n.ceil()),
        ("abs", Val::Num(n)) => finite(n.abs()),
        ("toFixed", Val::Num(n)) => {
            let digits = digits().clamp(0, 10);
            Val::Text(format!("{:.*}", digits as usize, rounded(n, digits)))
        }
        ("length", Val::Text(t)) => Val::Num(t.chars().count() as f64),
        ("length", Val::List(items)) => Val::Num(items.len() as f64),
        ("join", Val::List(items)) => {
            let parts: Vec<String> = items.iter().map(shown).collect();
            capped(parts.join(&text(0)))
        }
        ("unique", Val::List(items)) => {
            let mut seen = std::collections::HashSet::new();
            Val::List(
                items
                    .into_iter()
                    .filter(|v| seen.insert(fold(&plain(v))))
                    .collect(),
            )
        }
        ("sum", v @ Val::List(_)) => finite(numbers(&v).iter().sum()),
        ("mean" | "average", v @ Val::List(_)) => {
            let n = numbers(&v);
            finite(n.iter().sum::<f64>() / n.len() as f64)
        }
        ("median", v @ Val::List(_)) => {
            let mut n = numbers(&v);
            n.sort_by(f64::total_cmp);
            match n.len() {
                0 => Val::Null,
                len if len % 2 == 1 => Val::Num(n[len / 2]),
                len => finite((n[len / 2 - 1] + n[len / 2]) / 2.),
            }
        }
        ("min", Val::List(items)) => extreme(&items, Ordering::Less),
        ("max", Val::List(items)) => extreme(&items, Ordering::Greater),
        ("format", Val::Date(d)) => capped(formatted(d, &text(0))),
        ("date", Val::Date(d)) => Val::Date(d.date().to_datetime(jiff::civil::Time::midnight())),
        ("year", Val::Date(d)) => Val::Num(d.year().into()),
        ("month", Val::Date(d)) => Val::Num(d.month().into()),
        ("day", Val::Date(d)) => Val::Num(d.day().into()),
        ("hour", Val::Date(d)) => Val::Num(d.hour().into()),
        ("minute", Val::Date(d)) => Val::Num(d.minute().into()),
        ("days", Val::Num(n)) => Val::Num(n),
        _ => Val::Null,
    }
}

/// Un valor como se enseña en una celda.
pub fn shown(v: &Val) -> String {
    match v {
        Val::Num(n) => number(*n),
        Val::Bool(b) => if *b { "sí" } else { "no" }.to_owned(),
        Val::Date(d) if d.time() == jiff::civil::Time::midnight() => d.date().to_string(),
        Val::Date(d) => d.strftime("%Y-%m-%d %H:%M").to_string(),
        Val::List(items) => items.iter().map(shown).collect::<Vec<_>>().join(", "),
        other => plain(other),
    }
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
        Node::Prop(key) if key == "values" && note.values.is_some() => {
            note.values.cloned().unwrap_or(Val::Null)
        }
        Node::Formula(name) => match note.formulas {
            Some(formulas) => formulas.get(name, note)?,
            None => return Err(format!("Aquí no hay fórmulas («formula.{name}»).")),
        },
        Node::Arith(op, a, b) => arith(*op, eval(a, note)?, eval(b, note)?),
        Node::Prop(key) => note
            .props
            .iter()
            .find(|p| p.key == *key)
            .map_or(Val::Null, |p| value_of(&p.value)),
        Node::Rel(link, field) => {
            let own = |value: Val| match FIELDS.into_iter().find(|f| f == field) {
                Some(f) => method(value, f, &[]),
                None => Val::Null,
            };
            let Some(prop) = note.props.iter().find(|p| p.key == *link) else {
                return Ok(match note.values.filter(|_| link == "values") {
                    Some(values) => own(values.clone()),
                    None => Val::Null,
                });
            };
            // `fecha.year` o `autores.length`: sin enlaces que seguir, es un campo del valor.
            let links = targets(&prop.value);
            if links.is_empty() {
                return Ok(own(value_of(&prop.value)));
            }
            let Some(follow) = note.follow else {
                return Ok(Val::Null);
            };
            let mut found = Vec::new();
            for target in links {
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
            let args = args
                .iter()
                .map(|a| eval(a, note))
                .collect::<Result<Vec<_>, _>>()?;
            method(value, m, &args)
        }
        Node::Global(g, args) => match *g {
            "today" => Val::Date(
                jiff::Zoned::now()
                    .date()
                    .to_datetime(jiff::civil::Time::midnight()),
            ),
            "now" => Val::Date(jiff::Zoned::now().datetime()),
            "if" => {
                let chosen = if truthy(&eval(&args[0], note)?) { 1 } else { 2 };
                match args.get(chosen) {
                    Some(value) => eval(value, note)?,
                    None => Val::Null,
                }
            }
            "number" => match eval(&args[0], note)? {
                Val::Bool(b) => Val::Num(b.into()),
                v => numbers(&v).first().map_or(Val::Null, |n| Val::Num(*n)),
            },
            "min" | "max" => {
                let values = args
                    .iter()
                    .map(|a| eval(a, note))
                    .collect::<Result<Vec<_>, _>>()?;
                let want = if *g == "min" {
                    Ordering::Less
                } else {
                    Ordering::Greater
                };
                extreme(&values, want)
            }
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
        Node::And(a, b) | Node::Or(a, b) | Node::Cmp(_, a, b) | Node::Arith(_, a, b) => {
            walk(a, found) || walk(b, found)
        }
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

    /// Si usa alguna fórmula de la Base.
    pub fn uses_formulas(&self) -> bool {
        walk(&self.0, &mut |n| matches!(n, Node::Formula(_)))
    }

    /// Lo que tiene que llevar una nota nueva para cumplirla: `(propiedad, valor)` de un
    /// `estado == "hecho"`, o `("tags", etiqueta)` de un `file.hasTag("x")`.
    pub fn demands(&self) -> Vec<(String, Val)> {
        let mut out = Vec::new();
        let mut todo = vec![&self.0];
        while let Some(node) = todo.pop() {
            match node {
                Node::And(a, b) => todo.extend([&**b, &**a]),
                Node::Cmp("==", a, b) => match (&**a, &**b) {
                    (Node::Prop(key), Node::Lit(v)) | (Node::Lit(v), Node::Prop(key)) => {
                        out.push((key.clone(), v.clone()))
                    }
                    _ => {}
                },
                Node::FileFn("hasTag", args) => {
                    if let Some(Node::Lit(v @ Val::Text(_))) = args.first() {
                        out.push(("tags".to_owned(), v.clone()));
                    }
                }
                _ => {}
            }
        }
        out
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
            formulas: None,
            values: None,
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
            "precio * ",
            "* 2",
            "if(a)",
            "this.estado",
            "a.nada()",
            "a.round(1, 2)",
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
        const PIECES: [&str; 32] = [
            "-",
            "+",
            "*",
            "if",
            "formula",
            ".round(",
            ".length",
            ".max()",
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
        // De tres en tres: 32 no es múltiplo de 3, así que salen todas las piezas en todos
        // los sitios sin el triple de tiempo.
        for code in (0..count.pow(4)).step_by(3) {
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

    fn eval_of(source: &str, note: &Note) -> Val {
        Expr::parse(source)
            .unwrap_or_else(|e| panic!("{source}: {e}"))
            .eval(note)
            .unwrap_or_else(|e| panic!("{source}: {e}"))
    }

    #[test]
    fn arithmetic_and_functions() {
        let p = props(
            "precio: 12.5\ncantidad: 4\nfecha: 2026-03-01\nautores: [Ana, Luis, ana]\nnombre: el quijote\nnotas: [3, \"4,5\", x]",
        );
        let n = note(&p, &[], &[]);
        for (source, want) in [
            ("1 + 2 * 3", "7"),
            ("(1 + 2) * 3", "9"),
            ("10 - 2 - 3", "5"),
            ("-precio + 1", "-11.5"),
            ("2 - -3", "5"),
            ("7 % 4", "3"),
            ("0.1 + 0.2", "0.3"),
            ("precio * cantidad", "50"),
            ("(precio * 1.21).round(1)", "15.1"),
            ("precio.toFixed(2)", "12.50"),
            ("precio / 0", ""),
            ("falta * 2", ""),
            ("\"a\" * 2", ""),
            ("\"Total: \" + precio", "Total: 12.5"),
            ("if(precio > 10, \"caro\", \"barato\")", "caro"),
            ("if(precio > 100, \"caro\")", ""),
            ("fecha + \"1d\"", "2026-03-02"),
            ("fecha - \"1 month\"", "2026-02-01"),
            ("fecha + \"2 semanas\"", "2026-03-15"),
            ("fecha + 1", "2026-03-02"),
            ("fecha + \"99999999999 years\"", ""),
            ("(date(\"2026-03-11\") - fecha).days", "10"),
            ("fecha.year", "2026"),
            ("fecha.month + 1", "4"),
            ("fecha.format(\"DD/MM/YYYY\")", "01/03/2026"),
            ("fecha.format(\"%Q %\")", "%Q %"),
            ("autores.length", "3"),
            ("autores.unique().length", "2"),
            ("autores.join(\" y \")", "Ana y Luis y ana"),
            ("notas.sum()", "7.5"),
            ("notas.mean()", "3.75"),
            ("nombre.title()", "El Quijote"),
            ("nombre.replace(\"el \", \"\").upper()", "QUIJOTE"),
            ("nombre.length", "10"),
            ("max(precio, cantidad, 3)", "12.5"),
            ("min(precio, falta, 3)", "3"),
            ("number(\"3,5\") + 1", "4.5"),
            ("3.round()", "3"),
        ] {
            assert_eq!(shown(&eval_of(source, &n)), want, "{source}");
        }
        assert!(is(
            "file.mtime == null || file.mtime > now() - \"1 week\"",
            &n
        ));
        assert!(is("precio * 2 > 3 && !(cantidad - 4 > 0)", &n));
    }

    #[test]
    fn formulas_call_each_other_but_not_themselves() {
        let mut formulas = Formulas::new();
        for (name, source) in [
            ("base", "precio * 2"),
            ("total", "formula.base + 1"),
            ("con espacios", "formula[\"total\"] + 1"),
            ("yo", "formula.yo + 1"),
            ("a", "formula.b"),
            ("b", "formula.a"),
            ("mala", "precio +"),
        ] {
            formulas.insert(name.to_owned(), Expr::parse(source));
        }
        let p = props("precio: 5");
        let computed = Computed::new(&formulas);
        let n = Note {
            formulas: Some(&computed),
            ..note(&p, &[], &[])
        };
        assert_eq!(eval_of("formula.total", &n), Val::Num(11.));
        assert_eq!(eval_of("formula[\"con espacios\"]", &n), Val::Num(12.));
        for (source, why) in [
            ("formula.yo", "a sí misma"),
            ("formula.a", "a sí misma"),
            ("formula.mala", "no se entiende"),
            ("formula.nada", "no tiene la fórmula"),
        ] {
            let error = Expr::parse(source).unwrap().eval(&n).unwrap_err();
            assert!(error.contains(why), "{source}: {error}");
        }
    }

    /// Fórmulas que se doblan una a otra ni tardan ni llenan la memoria.
    #[test]
    fn doubling_formulas_stay_small() {
        let mut formulas = Formulas::new();
        formulas.insert("f0".into(), Expr::parse("\"texto largo\""));
        formulas.insert("n0".into(), Expr::parse("1"));
        for i in 1..40 {
            let before = i - 1;
            formulas.insert(
                format!("f{i}"),
                Expr::parse(&format!("formula.f{before} + formula.f{before}")),
            );
            formulas.insert(
                format!("n{i}"),
                Expr::parse(&format!("formula.n{before} + formula.n{before}")),
            );
        }
        let computed = Computed::new(&formulas);
        let n = Note {
            formulas: Some(&computed),
            ..note(&[], &[], &[])
        };
        assert_eq!(eval_of("formula.n20", &n), Val::Num(1_048_576.));
        let Val::Text(text) = eval_of("formula.f20", &n) else {
            panic!()
        };
        assert_eq!(text.chars().count(), MAX_TEXT);
        // Una cadena demasiado larga es un error, no una pila agotada.
        let fresh = Computed::new(&formulas);
        let n = Note {
            formulas: Some(&fresh),
            ..note(&[], &[], &[])
        };
        assert!(Expr::parse("formula.n39").unwrap().eval(&n).is_err());
        let long = format!("1{}", " + 1".repeat(20_000));
        assert!(Expr::parse(&long).unwrap_err().contains("posición"));
        let long = format!("a{}", ".trim()".repeat(20_000));
        assert!(Expr::parse(&long).unwrap_err().contains("posición"));
        let long = format!("{}1", "-".repeat(20_000));
        assert!(Expr::parse(&long).unwrap_err().contains("posición"));
    }

    #[test]
    fn what_a_new_note_needs_to_match() {
        let e = Expr::parse(
            "file.hasTag(\"libro\") && estado == \"leer\" && paginas > 3 && file.inFolder(\"L\")",
        )
        .unwrap();
        assert_eq!(
            e.demands(),
            [
                ("tags".to_owned(), Val::Text("libro".into())),
                ("estado".to_owned(), Val::Text("leer".into()))
            ]
        );
        let either = Expr::parse("estado == 1 || estado == 2").unwrap();
        assert!(either.demands().is_empty());
    }
}

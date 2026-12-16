//! Lector de DDL: encuentra los `CREATE TABLE` y las claves foráneas de
//! `ALTER TABLE`, y deja pasar todo lo demás sin trocearlo.

use super::{Column, Relation, Schema, Table};
use std::ops::Range;

/// Lee el texto SQL y devuelve las tablas y relaciones que entiende.
/// Nunca falla: de un texto a medias saca lo que se pueda.
pub fn parse(text: &str) -> Schema {
    let mut schema = Schema::default();
    for span in statements(text) {
        let stmt = &text[span.clone()];
        // Solo las primeras palabras deciden; un volcado de `INSERT` no se trocea.
        let head = tokenize(stmt, 6);
        match head_kind(&head) {
            Kind::CreateTable => parse_create(&tokenize(stmt, usize::MAX), span, &mut schema),
            Kind::AlterTable => parse_alter(&tokenize(stmt, usize::MAX), span, &mut schema),
            Kind::Other => {}
        }
    }
    schema
}

/// Parte el texto por los `;` de nivel superior, respetando comillas y
/// comentarios. Cada rango empieza en lo primero que no es espacio ni comentario
/// e incluye el `;`.
fn statements(text: &str) -> Vec<Range<usize>> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        match c {
            b'-' if b.get(i + 1) == Some(&b'-') => {
                i = line_end(b, i);
                continue;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i = block_end(b, i);
                continue;
            }
            b'\'' | b'"' | b'`' => {
                start.get_or_insert(i);
                i = quote_end(b, i, c);
                continue;
            }
            b';' => {
                if let Some(s) = start.take() {
                    out.push(s..i + 1);
                }
            }
            c if c.is_ascii_whitespace() => {}
            _ => {
                start.get_or_insert(i);
            }
        }
        i += 1;
    }
    if let Some(s) = start {
        let end = text.trim_end().len();
        if end > s {
            out.push(s..end);
        }
    }
    out
}

/// Posición del salto de línea que cierra un comentario `--` (o el final).
fn line_end(b: &[u8], from: usize) -> usize {
    b[from..]
        .iter()
        .position(|&c| c == b'\n')
        .map_or(b.len(), |p| from + p + 1)
}

/// Posición justo después de `*/` (o el final si no se cierra).
fn block_end(b: &[u8], from: usize) -> usize {
    let mut i = from + 2;
    while i + 1 < b.len() {
        if b[i] == b'*' && b[i + 1] == b'/' {
            return i + 2;
        }
        i += 1;
    }
    b.len()
}

/// Posición justo después de la comilla que cierra; la comilla doble repetida
/// es un escape. Si no se cierra, el final.
fn quote_end(b: &[u8], from: usize, q: u8) -> usize {
    let mut i = from + 1;
    while i < b.len() {
        // MySQL escapa con barra invertida (`'O\'Brien'`).
        if q == b'\'' && b[i] == b'\\' {
            i += 2;
            continue;
        }
        if b[i] == q {
            if b.get(i + 1) == Some(&q) {
                i += 2;
                continue;
            }
            return i + 1;
        }
        i += 1;
    }
    b.len()
}

#[derive(Clone, Debug, PartialEq)]
enum Tok<'a> {
    /// Palabra o número sin comillas.
    Word(&'a str),
    /// Identificador entre comillas, ya sin ellas.
    Quoted(String),
    /// Cadena entre comillas simples, tal cual.
    Str(&'a str),
    Sym(char),
}

impl Tok<'_> {
    fn is_kw(&self, kw: &str) -> bool {
        matches!(self, Tok::Word(w) if w.eq_ignore_ascii_case(kw))
    }
    fn is_sym(&self, c: char) -> bool {
        matches!(self, Tok::Sym(s) if *s == c)
    }
}

fn is_word_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$' || c == b'@' || c == b'#' || c >= 0x80
}

/// Parte la sentencia en fichas, saltando comentarios; se detiene tras `limit`.
fn tokenize(s: &str, limit: usize) -> Vec<Tok<'_>> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() && out.len() < limit {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'-' && b.get(i + 1) == Some(&b'-') {
            i = line_end(b, i);
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            i = block_end(b, i);
        } else if c == b'\'' {
            let end = quote_end(b, i, c);
            out.push(Tok::Str(&s[i..end]));
            i = end;
        } else if c == b'"' || c == b'`' {
            let end = quote_end(b, i, c);
            let closed = end > i + 1 && b[end - 1] == c;
            let inner = &s[i + 1..if closed { end - 1 } else { end }];
            let doubled = (c as char).to_string().repeat(2);
            out.push(Tok::Quoted(
                inner.replace(&doubled, &(c as char).to_string()),
            ));
            i = end;
        } else if c == b'['
            && b.get(i + 1).is_some_and(|&n| n != b']')
            && !(i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b')'))
        {
            // `[nombre]` de SQL Server; `int[]` y `int[3]` son símbolos.
            let end = b[i..].iter().position(|&x| x == b']').map(|p| i + p);
            let inner_end = end.unwrap_or(b.len());
            out.push(Tok::Quoted(s[i + 1..inner_end].to_string()));
            i = end.map_or(b.len(), |e| e + 1);
        } else if is_word_byte(c) {
            let end = b[i..]
                .iter()
                .position(|&x| !is_word_byte(x))
                .map_or(b.len(), |p| i + p);
            out.push(Tok::Word(&s[i..end]));
            i = end;
        } else {
            // Un carácter suelto; avanza por su longitud en UTF-8.
            let ch = s[i..].chars().next().unwrap_or(' ');
            out.push(Tok::Sym(ch));
            i += ch.len_utf8();
        }
    }
    out
}

enum Kind {
    CreateTable,
    AlterTable,
    Other,
}

/// Qué clase de sentencia es, por sus primeras palabras clave.
fn head_kind(t: &[Tok]) -> Kind {
    if t.first().is_some_and(|x| x.is_kw("alter")) && t.get(1).is_some_and(|x| x.is_kw("table")) {
        return Kind::AlterTable;
    }
    if t.first().is_some_and(|x| x.is_kw("create")) {
        let modifiers = [
            "temp",
            "temporary",
            "unlogged",
            "global",
            "local",
            "or",
            "replace",
        ];
        let mut i = 1;
        while t
            .get(i)
            .is_some_and(|x| modifiers.iter().any(|m| x.is_kw(m)))
        {
            i += 1;
        }
        if t.get(i).is_some_and(|x| x.is_kw("table")) {
            return Kind::CreateTable;
        }
    }
    Kind::Other
}

/// Cursor sobre las fichas de una sentencia.
struct Cur<'a, 'b> {
    t: &'b [Tok<'a>],
    i: usize,
}

impl<'a, 'b> Cur<'a, 'b> {
    fn peek(&self) -> Option<&'b Tok<'a>> {
        self.t.get(self.i)
    }
    /// Avanza sin pasarse del final de las fichas.
    fn bump(&mut self, n: usize) {
        self.i = (self.i + n).min(self.t.len());
    }
    fn eat_kw(&mut self, kw: &str) -> bool {
        if self.peek().is_some_and(|x| x.is_kw(kw)) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn eat_sym(&mut self, c: char) -> bool {
        if self.peek().is_some_and(|x| x.is_sym(c)) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    /// Un identificador, con comillas o sin ellas.
    fn ident(&mut self) -> Option<String> {
        let name = match self.peek()? {
            Tok::Word(w) => w.to_string(),
            Tok::Quoted(q) => q.clone(),
            _ => return None,
        };
        self.i += 1;
        Some(name)
    }
    /// Un nombre posiblemente calificado (`a.b.c`); se queda con el último.
    fn name(&mut self) -> Option<String> {
        let mut last = self.ident()?;
        while self.peek().is_some_and(|x| x.is_sym('.')) {
            self.i += 1;
            match self.ident() {
                Some(n) => last = n,
                None => break,
            }
        }
        Some(last)
    }
    /// Salta un grupo entre paréntesis; el cursor debe estar en `(`.
    fn skip_group(&mut self) {
        let mut depth = 0usize;
        while let Some(t) = self.peek() {
            self.i += 1;
            if t.is_sym('(') {
                depth += 1;
            } else if t.is_sym(')') {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return;
                }
            }
        }
    }
    /// `(a, b, c)`: los nombres de columna; lo que sigue a cada uno (`DESC`,
    /// `(10)`) se ignora.
    fn columns(&mut self) -> Vec<String> {
        let mut cols = Vec::new();
        if !self.eat_sym('(') {
            return cols;
        }
        loop {
            if let Some(c) = self.ident() {
                cols.push(c);
            }
            let mut depth = 0usize;
            loop {
                match self.peek() {
                    None => return cols,
                    Some(t) if t.is_sym('(') => depth += 1,
                    Some(t) if t.is_sym(')') && depth == 0 => {
                        self.i += 1;
                        return cols;
                    }
                    Some(t) if t.is_sym(')') => depth -= 1,
                    Some(t) if t.is_sym(',') && depth == 0 => {
                        self.i += 1;
                        break;
                    }
                    _ => {}
                }
                self.i += 1;
            }
        }
    }
}

/// `REFERENCES tabla [(cols)]` ya tras la palabra `REFERENCES`: una relación por columna.
fn references(
    c: &mut Cur,
    table: &str,
    from: &[String],
    span: Option<Range<usize>>,
) -> Vec<Relation> {
    let Some(target) = c.name() else {
        return Vec::new();
    };
    let to = c.columns();
    from.iter()
        .enumerate()
        .map(|(n, f)| Relation {
            from: (table.to_string(), f.clone()),
            to: (
                target.clone(),
                to.get(n).cloned().unwrap_or_else(|| "id".into()),
            ),
            span: span.clone(),
        })
        .collect()
}

fn parse_alter(t: &[Tok], span: Range<usize>, schema: &mut Schema) {
    let mut c = Cur { t, i: 2 };
    c.eat_kw("if");
    c.eat_kw("exists");
    c.eat_kw("only");
    let Some(table) = c.name() else { return };
    while c.i < t.len() {
        if c.eat_kw("foreign") && c.eat_kw("key") {
            if c.peek().is_some_and(|x| !x.is_sym('(')) {
                c.ident(); // nombre del índice
            }
            let from = c.columns();
            if c.eat_kw("references") {
                let rels = references(&mut c, &table, &from, Some(span.clone()));
                schema.relations.extend(rels);
            }
        } else {
            c.bump(1);
        }
    }
}

fn parse_create(t: &[Tok], span: Range<usize>, schema: &mut Schema) {
    let mut c = Cur { t, i: 0 };
    while c.peek().is_some_and(|x| !x.is_kw("table")) {
        c.bump(1);
    }
    c.bump(1);
    if c.eat_kw("if") {
        c.eat_kw("not");
        c.eat_kw("exists");
    }
    let Some(name) = c.name() else { return };
    let mut table = Table {
        name: name.clone(),
        columns: Vec::new(),
        span,
    };
    if c.eat_sym('(') {
        let mut primaries: Vec<String> = Vec::new();
        let mut uniques: Vec<String> = Vec::new();
        for item in split_items(&t[c.i..]) {
            if is_constraint(item) {
                parse_constraint(
                    item,
                    &name,
                    &mut primaries,
                    &mut uniques,
                    &mut schema.relations,
                );
            } else if let Some(col) = parse_column(item, &name, &mut schema.relations) {
                table.columns.push(col);
            }
        }
        for col in &mut table.columns {
            if primaries.iter().any(|p| p.eq_ignore_ascii_case(&col.name)) {
                col.primary = true;
                col.nullable = false;
            }
            if uniques.iter().any(|p| p.eq_ignore_ascii_case(&col.name)) {
                col.unique = true;
            }
        }
    }
    schema.tables.push(table);
}

/// Parte el cuerpo del `CREATE TABLE` (tras el `(`) por las comas de nivel
/// superior; se detiene en el `)` que lo cierra o al acabarse las fichas.
fn split_items<'a, 'b>(t: &'b [Tok<'a>]) -> Vec<&'b [Tok<'a>]> {
    let mut items = Vec::new();
    let mut depth = 0usize;
    let mut from = 0;
    for (i, tok) in t.iter().enumerate() {
        if tok.is_sym('(') {
            depth += 1;
        } else if tok.is_sym(')') {
            if depth == 0 {
                if i > from {
                    items.push(&t[from..i]);
                }
                return items;
            }
            depth -= 1;
        } else if tok.is_sym(',') && depth == 0 {
            if i > from {
                items.push(&t[from..i]);
            }
            from = i + 1;
        }
    }
    if from < t.len() {
        items.push(&t[from..]);
    }
    items
}

/// ¿El elemento es una restricción de tabla y no una columna?
fn is_constraint(item: &[Tok]) -> bool {
    let Some(Tok::Word(w)) = item.first() else {
        return false;
    };
    [
        "constraint",
        "primary",
        "foreign",
        "unique",
        "check",
        "key",
        "index",
        "fulltext",
        "exclude",
        "like",
    ]
    .iter()
    .any(|k| w.eq_ignore_ascii_case(k))
}

fn parse_constraint(
    item: &[Tok],
    table: &str,
    primaries: &mut Vec<String>,
    uniques: &mut Vec<String>,
    relations: &mut Vec<Relation>,
) {
    let mut c = Cur { t: item, i: 0 };
    if c.eat_kw("constraint") {
        c.ident();
    }
    if c.eat_kw("primary") {
        c.eat_kw("key");
        primaries.extend(c.columns());
    } else if c.eat_kw("unique") {
        if !c.eat_kw("key") {
            c.eat_kw("index");
        }
        if c.peek().is_some_and(|x| !x.is_sym('(')) {
            c.ident();
        }
        let cols = c.columns();
        if cols.len() == 1 {
            uniques.extend(cols);
        }
    } else if c.eat_kw("foreign") {
        c.eat_kw("key");
        if c.peek().is_some_and(|x| !x.is_sym('(')) {
            c.ident();
        }
        let from = c.columns();
        if c.eat_kw("references") {
            relations.extend(references(&mut c, table, &from, None));
        }
    }
}

/// Palabras que cierran el tipo de una columna y abren sus restricciones.
const STOPS: [&str; 17] = [
    "not",
    "null",
    "primary",
    "unique",
    "default",
    "references",
    "check",
    "constraint",
    "auto_increment",
    "autoincrement",
    "generated",
    "collate",
    "comment",
    "identity",
    "on",
    "as",
    "key",
];

fn parse_column(item: &[Tok], table: &str, relations: &mut Vec<Relation>) -> Option<Column> {
    let mut c = Cur { t: item, i: 0 };
    let name = c.ident()?;
    let ty_start = c.i;
    while let Some(tok) = c.peek() {
        if matches!(tok, Tok::Word(w) if STOPS.iter().any(|s| w.eq_ignore_ascii_case(s))) {
            break;
        }
        if tok.is_sym('(') {
            c.skip_group();
        } else {
            c.bump(1);
        }
    }
    let mut col = Column {
        name: name.clone(),
        ty: join(&item[ty_start..c.i]),
        primary: false,
        nullable: true,
        unique: false,
        default: None,
    };
    while let Some(tok) = c.peek() {
        c.bump(1);
        if tok.is_kw("not") && c.eat_kw("null") {
            col.nullable = false;
        } else if tok.is_kw("primary") {
            c.eat_kw("key");
            col.primary = true;
            col.nullable = false;
        } else if tok.is_kw("unique") {
            col.unique = true;
        } else if tok.is_kw("default") {
            let from = c.i;
            skip_default(&mut c);
            col.default = Some(join(&item[from..c.i]));
        } else if tok.is_kw("references") {
            relations.extend(references(&mut c, table, std::slice::from_ref(&name), None));
        } else if tok.is_sym('(') {
            c.i -= 1;
            c.skip_group();
        }
    }
    Some(col)
}

/// Avanza sobre la expresión de un `DEFAULT`: un valor, quizá con signo,
/// llamada o conversión `::tipo`.
fn skip_default(c: &mut Cur) {
    while c.peek().is_some_and(|x| x.is_sym('-') || x.is_sym('+')) {
        c.bump(1);
    }
    match c.peek() {
        Some(t) if t.is_sym('(') => c.skip_group(),
        Some(_) => {
            c.bump(1);
            // Las partes de un número con decimales (`1.5`).
            while c.peek().is_some_and(|x| x.is_sym('.')) {
                c.bump(2);
            }
            if c.peek().is_some_and(|x| x.is_sym('(')) {
                c.skip_group();
            }
        }
        None => return,
    }
    while c.peek().is_some_and(|x| x.is_sym(':')) {
        c.bump(1);
        if !c.eat_sym(':') {
            break;
        }
        c.bump(1);
        if c.peek().is_some_and(|x| x.is_sym('(')) {
            c.skip_group();
        }
    }
}

/// Une fichas en texto: un espacio solo entre dos palabras o cadenas seguidas.
fn join(t: &[Tok]) -> String {
    let mut out = String::new();
    let mut prev_word = false;
    for tok in t {
        let (text, word) = match tok {
            Tok::Word(w) | Tok::Str(w) => (w.to_string(), true),
            Tok::Quoted(q) => (q.clone(), true),
            Tok::Sym(s) => (s.to_string(), false),
        };
        if word && prev_word {
            out.push(' ');
        }
        out.push_str(&text);
        prev_word = word;
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    pub(crate) const SHOP: &str = "\
CREATE TABLE clientes (
  id int PRIMARY KEY,
  nombre varchar(100),
  correo varchar(150),
  telefono varchar(20),
  registro date
);
CREATE TABLE pedidos (
  id int PRIMARY KEY,
  cliente_id int REFERENCES clientes(id),
  fecha date,
  estado varchar(30),
  total decimal(10,2)
);
CREATE TABLE categorias (
  id int PRIMARY KEY,
  nombre varchar(80),
  descripcion text
);
CREATE TABLE productos (
  id int PRIMARY KEY,
  categoria_id int,
  nombre varchar(120),
  precio decimal(10,2),
  stock int,
  activo boolean,
  FOREIGN KEY (categoria_id) REFERENCES categorias(id)
);
CREATE TABLE direcciones (
  id int PRIMARY KEY,
  cliente_id int REFERENCES clientes(id),
  calle varchar(150),
  ciudad varchar(80),
  codigo_postal varchar(10)
);
CREATE TABLE detalle_pedido (
  id int PRIMARY KEY,
  pedido_id int REFERENCES pedidos(id),
  producto_id int REFERENCES productos(id),
  cantidad int,
  precio decimal(10,2)
);
";

    fn rel(a: &str, b: &str, c: &str, d: &str) -> (String, String, String, String) {
        (a.into(), b.into(), c.into(), d.into())
    }

    #[test]
    fn reads_the_shop_example() {
        let s = parse(SHOP);
        assert_eq!(s.tables.len(), 6);
        let names: Vec<_> = s.tables.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "clientes",
                "pedidos",
                "categorias",
                "productos",
                "direcciones",
                "detalle_pedido"
            ]
        );
        let mut got: Vec<_> = s
            .relations
            .iter()
            .map(|r| {
                assert_eq!(r.span, None);
                rel(&r.from.0, &r.from.1, &r.to.0, &r.to.1)
            })
            .collect();
        got.sort();
        let mut want = vec![
            rel("pedidos", "cliente_id", "clientes", "id"),
            rel("direcciones", "cliente_id", "clientes", "id"),
            rel("detalle_pedido", "pedido_id", "pedidos", "id"),
            rel("detalle_pedido", "producto_id", "productos", "id"),
            rel("productos", "categoria_id", "categorias", "id"),
        ];
        want.sort();
        assert_eq!(got, want);
        let productos = &s.tables[3];
        let precio = productos
            .columns
            .iter()
            .find(|c| c.name == "precio")
            .unwrap();
        assert_eq!(precio.ty, "decimal(10,2)");
        assert!(s.tables[0].columns[0].primary);
        assert!(!s.tables[0].columns[0].nullable);
        assert!(!s.tables[0].columns[1].primary);
        assert!(s.tables[0].columns[1].nullable);
        // El rango de la tabla es su sentencia entera, con el `;`.
        let span = s.tables[0].span.clone();
        assert!(SHOP[span.clone()].starts_with("CREATE TABLE clientes"));
        assert!(SHOP[span].ends_with(");"));
    }

    #[test]
    fn understands_each_dialect() {
        let s = parse(
            "CREATE TABLE \"ñandú\" (año int);\n\
             CREATE TABLE \"Order Items\" (id SERIAL PRIMARY KEY);\n\
             CREATE TABLE `Clientes` (id INT AUTO_INCREMENT PRIMARY KEY, n varchar(5) NOT NULL UNIQUE DEFAULT 'x');\n\
             CREATE TABLE [dbo].[x] (a int, b int, PRIMARY KEY (a, b));\n\
             CREATE TABLE IF NOT EXISTS public.pedidos (id int);",
        );
        let names: Vec<_> = s.tables.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["ñandú", "Order Items", "Clientes", "x", "pedidos"]);
        assert_eq!(s.tables[0].columns[0].name, "año");
        assert_eq!(s.tables[1].columns[0].ty, "SERIAL");
        assert!(s.tables[1].columns[0].primary);
        assert!(s.tables[2].columns[0].primary);
        assert_eq!(s.tables[2].columns[0].ty, "INT");
        let n = &s.tables[2].columns[1];
        assert!(!n.nullable && n.unique);
        assert_eq!(n.default.as_deref(), Some("'x'"));
        assert!(s.tables[3].columns.iter().all(|c| c.primary));
        assert_eq!(s.tables[4].columns.len(), 1);
    }

    #[test]
    fn reads_foreign_keys_added_later() {
        let text = "CREATE TABLE p (c int);\n-- fk\nALTER TABLE p ADD CONSTRAINT fk FOREIGN KEY (c) REFERENCES q(id);\nSELECT 1;";
        let s = parse(text);
        assert_eq!(s.relations.len(), 1);
        let r = &s.relations[0];
        assert_eq!(r.from, ("p".to_string(), "c".to_string()));
        assert_eq!(r.to, ("q".to_string(), "id".to_string()));
        let start = text.find("ALTER").unwrap();
        let end = text.find("(id);").unwrap() + "(id);".len();
        assert_eq!(r.span, Some(start..end));
    }

    #[test]
    fn ignores_other_statements_and_semicolons_in_strings() {
        let s = parse(
            "INSERT INTO t VALUES ('a;b', 'CREATE TABLE falsa (x int);');\n\
             -- CREATE TABLE comentada (x int);\n\
             /* ; CREATE TABLE bloque (x int); */\n\
             CREATE INDEX i ON t (a);\n\
             CREATE VIEW v AS SELECT 1;\n\
             CREATE TABLE real (id int); -- ; final\n",
        );
        assert_eq!(s.tables.len(), 1);
        assert_eq!(s.tables[0].name, "real");
        assert!(s.relations.is_empty());
    }

    #[test]
    fn parses_what_it_can_from_unfinished_text() {
        let s = parse("CREATE TABLE a (id int);\nCREATE TABLE b (");
        assert_eq!(s.tables.len(), 2);
        assert_eq!(s.tables[0].columns.len(), 1);
        assert_eq!(s.tables[1].name, "b");
        assert!(s.tables[1].columns.is_empty());
        parse("CREATE TABLE");
        parse("ALTER TABLE x ADD FOREIGN KEY (");
        parse("CREATE TABLE \"abc");
        parse("/* sin cerrar");
    }

    #[test]
    fn skips_big_insert_dumps_quickly() {
        let mut text = String::from("CREATE TABLE t (id int);\n");
        let row = "INSERT INTO t VALUES (1, 'una fila con texto; y punto y coma', 2);\n";
        while text.len() < 10 * 1024 * 1024 {
            text.push_str(row);
        }
        let limit = if cfg!(debug_assertions) {
            Duration::from_secs(2)
        } else {
            Duration::from_millis(200)
        };
        let start = Instant::now();
        let s = parse(&text);
        assert!(start.elapsed() < limit, "tardó {:?}", start.elapsed());
        assert_eq!(s.tables.len(), 1);
    }

    #[test]
    fn unfinished_defaults_do_not_panic() {
        for text in [
            "CREATE TABLE t (a numeric DEFAULT 1.",
            "CREATE TABLE t (a text DEFAULT 'x'::",
            "CREATE TABLE t (a text DEFAULT",
            "CREATE TABLE t (a text DEFAULT -",
        ] {
            let s = parse(text);
            assert_eq!(s.tables.len(), 1, "{text}");
            assert_eq!(s.tables[0].columns.len(), 1, "{text}");
        }
    }

    #[test]
    fn mysql_backslash_escapes_do_not_break_statements() {
        let text = "INSERT INTO t VALUES ('O\\'Brien; CREATE TABLE fake (x int);');\nCREATE TABLE real (id int);";
        let s = parse(text);
        assert_eq!(s.tables.len(), 1);
        assert_eq!(s.tables[0].name, "real");
        let start = text.find("CREATE TABLE real").unwrap();
        assert_eq!(s.tables[0].span, start..text.len());
    }
}

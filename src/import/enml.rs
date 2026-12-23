//! El texto de Evernote (ENML, un XHTML con sus propias etiquetas) pasado a Markdown.
use quick_xml::{Reader, events::Event};

/// Más anidado que esto se lee como si estuviera al mismo nivel.
const DEEP: usize = 64;

/// Lo que ENML nombra y no lleva dentro.
pub trait Extras {
    /// Un adjunto, por su huella, ya escrito en Markdown.
    fn media(&mut self, hash: &str) -> String;
    /// Las tareas de un grupo, como lista de casillas.
    fn tasks(&mut self, group: &str) -> String;
    /// A dónde lleva un enlace: su Markdown entero, si no es el de siempre.
    fn link(&mut self, href: &str, text: &str) -> Option<String>;
    /// Un trozo cifrado con contraseña.
    fn locked(&mut self) -> String;
}

enum Node {
    Text(String),
    El(El),
}

#[derive(Default)]
struct El {
    tag: String,
    attrs: Vec<(String, String)>,
    kids: Vec<Node>,
}

impl El {
    fn attr(&self, name: &str) -> &str {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map_or("", |(_, value)| value)
    }

    /// El valor de una propiedad de `style`.
    fn style(&self, name: &str) -> Option<&str> {
        self.attr("style").split(';').find_map(|rule| {
            let (key, value) = rule.split_once(':')?;
            // Unas versiones escriben `--en-x` y otras `-en-x`.
            (key.trim().trim_start_matches('-') == name.trim_start_matches('-'))
                .then(|| value.trim())
        })
    }

    fn block(&self) -> bool {
        matches!(
            self.tag.as_str(),
            "div"
                | "p"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "ul"
                | "ol"
                | "li"
                | "table"
                | "pre"
                | "blockquote"
                | "hr"
                | "center"
                | "section"
                | "article"
                | "dl"
                | "dt"
                | "dd"
                | "en-note"
                | "tr"
                | "tbody"
                | "thead"
        )
    }
}

/// Un nombre de carácter de HTML. Los raros se quedan como estaban: Markdown los entiende.
pub fn entity(name: &str) -> String {
    let known = match name {
        "nbsp" => " ",
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "hellip" => "…",
        "mdash" => "—",
        "ndash" => "–",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "laquo" => "«",
        "raquo" => "»",
        "bull" => "•",
        "middot" => "·",
        "euro" => "€",
        "copy" => "©",
        "iquest" => "¿",
        "iexcl" => "¡",
        "aacute" => "á",
        "eacute" => "é",
        "iacute" => "í",
        "oacute" => "ó",
        "uacute" => "ú",
        "uuml" => "ü",
        "ntilde" => "ñ",
        "Aacute" => "Á",
        "Eacute" => "É",
        "Iacute" => "Í",
        "Oacute" => "Ó",
        "Uacute" => "Ú",
        "Ntilde" => "Ñ",
        _ => return format!("&{name};"),
    };
    known.to_owned()
}

fn parse(text: &str) -> El {
    let mut reader = Reader::from_str(text);
    let config = reader.config_mut();
    config.check_end_names = false;
    config.allow_unmatched_ends = true;
    config.expand_empty_elements = true;
    let mut open = vec![El::default()];
    // Lo que se abrió por debajo de `DEEP`: sus cierres no cierran nada.
    let mut below = 0;
    // Un XML roto a la mitad deja lo leído hasta ahí.
    while let Ok(event) = reader.read_event() {
        let text = |open: &mut Vec<El>, text: String| {
            let kids = &mut open.last_mut().unwrap().kids;
            match kids.last_mut() {
                Some(Node::Text(last)) => last.push_str(&text),
                _ => kids.push(Node::Text(text)),
            }
        };
        match event {
            Event::Eof => break,
            Event::Start(start) if open.len() < DEEP => {
                let attrs = start
                    .html_attributes()
                    .with_checks(false)
                    .flatten()
                    .map(|attr| {
                        let raw = String::from_utf8_lossy(&attr.value).into_owned();
                        let value = quick_xml::escape::unescape_with(&raw, |name| match name {
                            "amp" => Some("&"),
                            "lt" => Some("<"),
                            "gt" => Some(">"),
                            "quot" => Some("\""),
                            "apos" => Some("'"),
                            _ => Some(" "),
                        })
                        .map(|v| v.into_owned())
                        .unwrap_or(raw.clone());
                        let key = String::from_utf8_lossy(attr.key.as_ref()).to_lowercase();
                        (key, value)
                    })
                    .collect();
                open.push(El {
                    tag: String::from_utf8_lossy(start.name().as_ref()).to_lowercase(),
                    attrs,
                    kids: Vec::new(),
                });
            }
            Event::Start(_) => below += 1,
            Event::End(_) if below > 0 => below -= 1,
            Event::End(_) if open.len() > 1 => {
                let done = open.pop().unwrap();
                open.last_mut().unwrap().kids.push(Node::El(done));
            }
            Event::Text(t) => text(&mut open, String::from_utf8_lossy(&t).into_owned()),
            Event::CData(t) => text(&mut open, String::from_utf8_lossy(&t).into_owned()),
            Event::GeneralRef(name) => {
                let new = match name.resolve_char_ref() {
                    Ok(Some(c)) => c.to_string(),
                    _ => entity(&String::from_utf8_lossy(&name)),
                };
                text(&mut open, new);
            }
            _ => {}
        }
    }
    while open.len() > 1 {
        let done = open.pop().unwrap();
        open.last_mut().unwrap().kids.push(Node::El(done));
    }
    open.pop().unwrap()
}

pub fn markdown(enml: &str, extras: &mut dyn Extras) -> String {
    let root = parse(enml);
    let mut blocks = Vec::new();
    Render { extras }.blocks(&root.kids, &mut blocks);
    joined(&blocks)
}

/// Un bloque ya escrito; los elementos de lista van juntos.
struct Block {
    text: String,
    item: bool,
}

fn joined(blocks: &[Block]) -> String {
    let mut out = String::new();
    for (i, block) in blocks.iter().enumerate() {
        if i > 0 {
            out.push_str(if block.item && blocks[i - 1].item {
                "\n"
            } else {
                "\n\n"
            });
        }
        out.push_str(&block.text);
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

struct Render<'a> {
    extras: &'a mut dyn Extras,
}

/// Lo que se añade a cada línea que sigue a la primera de un elemento de lista.
fn indented(text: &str, by: usize) -> String {
    let pad = " ".repeat(by);
    text.trim_end()
        .split('\n')
        .enumerate()
        .map(|(i, line)| match (i, line) {
            (0, line) => line.to_owned(),
            (_, "") => String::new(),
            (_, line) => format!("{pad}{line}"),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Los signos que en Markdown harían otra cosa, y las almohadillas que serían etiquetas.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut before = ' ';
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let next = chars.peek().copied().unwrap_or(' ');
        let special = match c {
            '\\' | '`' | '*' | '[' | ']' | '$' => true,
            '<' => next.is_alphabetic() || matches!(next, '/' | '!'),
            '_' => !(before.is_alphanumeric() && next.is_alphanumeric()),
            '~' => next == '~' || before == '~',
            '#' => !before.is_alphanumeric() && (next.is_alphanumeric() || next == '_'),
            _ => false,
        };
        if special {
            out.push('\\');
        }
        out.push(c);
        before = c;
    }
    out
}

/// Una línea que empieza como una lista, un título o una cita sin serlo.
fn started(line: String) -> String {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let tail = &line[digits..];
    let numbered = (1..10).contains(&digits) && (tail.starts_with(". ") || tail.starts_with(") "));
    if numbered {
        return format!("{}\\{tail}", &line[..digits]);
    }
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    let marks = ["- ", "+ ", "> ", "---", "==="]
        .iter()
        .any(|m| line.starts_with(m));
    if marks || (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') || line == "-" {
        return format!("\\{line}");
    }
    line
}

/// Rodea un texto con marcas, dejando fuera los espacios de las puntas.
fn wrapped(text: &str, open: &str, close: &str) -> String {
    let body = text.trim();
    if body.is_empty() || body.contains("\n\n") {
        return text.to_owned();
    }
    let start = text.len() - text.trim_start().len();
    let end = text.trim_end().len();
    format!("{}{open}{body}{close}{}", &text[..start], &text[end..])
}

/// Lo escrito, sin formato: para el código.
fn raw(nodes: &[Node], out: &mut String) {
    for node in nodes {
        match node {
            Node::Text(text) => out.push_str(&text.replace('\u{a0}', " ")),
            Node::El(el) if el.tag == "br" => {
                // `<div>línea<br/></div>` es una sola línea.
                if !out.ends_with('\n') || nodes.len() == 1 {
                    out.push('\n');
                }
            }
            Node::El(el) => {
                if el.block() && !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                raw(&el.kids, out);
                if el.block() && !out.ends_with('\n') {
                    out.push('\n');
                }
            }
        }
    }
}

fn fenced(code: &str, language: &str) -> String {
    let longest = code
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or_default();
    let fence = "`".repeat(longest.max(2) + 1);
    let language: String = language
        .chars()
        .filter(|c| c.is_alphanumeric() || "+-#".contains(*c))
        .collect();
    format!("{fence}{language}\n{}\n{fence}", code.trim_matches('\n'))
}

impl Render<'_> {
    fn blocks(&mut self, nodes: &[Node], out: &mut Vec<Block>) {
        let mut line = Vec::new();
        for node in nodes {
            match node {
                Node::El(el) if el.block() || holds_block(el) => {
                    self.line(&mut line, out);
                    self.block(el, out);
                }
                node => line.push(node),
            }
        }
        self.line(&mut line, out);
    }

    /// Un renglón de texto suelto, con su casilla si la lleva.
    fn line(&mut self, nodes: &mut Vec<&Node>, out: &mut Vec<Block>) {
        let task = nodes.iter().find_map(|node| match node {
            Node::El(el) => todo(el),
            _ => None,
        });
        let mut text = String::new();
        for node in nodes.drain(..) {
            self.inline(node, &mut text);
        }
        let text = tidy(&text);
        if text.is_empty() {
            return;
        }
        out.push(match task {
            Some(done) => Block {
                text: format!("- [{}] {text}", if done { "x" } else { " " }),
                item: true,
            },
            None => Block {
                text: text
                    .split('\n')
                    .map(|l| started(l.to_owned()))
                    .collect::<Vec<_>>()
                    .join("\n"),
                item: false,
            },
        });
    }

    fn block(&mut self, el: &El, out: &mut Vec<Block>) {
        if let Some(group) = el.style("en-task-group").and_then(|_| el.style("en-id")) {
            let text = self.extras.tasks(group);
            if !text.is_empty() {
                out.push(Block { text, item: true });
            }
            return;
        }
        let code = el.style("en-codeblock") == Some("true");
        match el.tag.as_str() {
            _ if code => {
                let mut text = String::new();
                raw(&el.kids, &mut text);
                out.push(Block {
                    text: fenced(&text, el.style("en-syntaxLanguage").unwrap_or_default()),
                    item: false,
                });
            }
            "pre" => {
                let mut text = String::new();
                raw(&el.kids, &mut text);
                out.push(Block {
                    text: fenced(&text, ""),
                    item: false,
                });
            }
            "hr" => out.push(Block {
                text: "---".into(),
                item: false,
            }),
            tag @ ("h1" | "h2" | "h3" | "h4" | "h5" | "h6") => {
                let mut text = String::new();
                for node in &el.kids {
                    self.inline(node, &mut text);
                }
                let text = tidy(&text).replace('\n', " ");
                if !text.is_empty() {
                    let level = tag[1..].parse().unwrap_or(1);
                    out.push(Block {
                        text: format!("{} {text}", "#".repeat(level)),
                        item: false,
                    });
                }
            }
            "blockquote" => {
                let mut inner = Vec::new();
                self.blocks(&el.kids, &mut inner);
                let text = joined(&inner);
                if !text.is_empty() {
                    let lines: Vec<_> = text
                        .trim_end()
                        .split('\n')
                        .map(|l| {
                            if l.is_empty() {
                                ">".into()
                            } else {
                                format!("> {l}")
                            }
                        })
                        .collect();
                    out.push(Block {
                        text: lines.join("\n"),
                        item: false,
                    });
                }
            }
            "ul" | "ol" => {
                let mut items = Vec::new();
                self.list(el, &mut items);
                if !items.is_empty() {
                    // Tras otra lista, sin esto las dos serían una.
                    out.push(Block {
                        text: items.join("\n"),
                        item: false,
                    });
                }
            }
            "table" => {
                if let Some(text) = self.table(el) {
                    out.push(Block { text, item: false });
                }
            }
            _ => self.blocks(&el.kids, out),
        }
    }

    fn list(&mut self, list: &El, out: &mut Vec<String>) {
        let mut number = list.attr("start").parse().unwrap_or(1u64);
        let ordered = list.tag == "ol";
        for node in &list.kids {
            let Node::El(el) = node else { continue };
            if matches!(el.tag.as_str(), "ul" | "ol") {
                // Evernote cuelga la lista de dentro junto al elemento, no en él.
                let mut inner = Vec::new();
                self.list(el, &mut inner);
                let by = if ordered { 3 } else { 2 };
                let pad = if out.is_empty() { 0 } else { by };
                out.extend(
                    inner
                        .iter()
                        .map(|item| format!("{}{}", " ".repeat(pad), indented(item, pad))),
                );
                continue;
            }
            let mut inner = Vec::new();
            self.blocks(&el.kids, &mut inner);
            let text = inner
                .iter()
                .map(|b| b.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let mark = if ordered {
                format!("{number}. ")
            } else {
                "- ".into()
            };
            let check = match el.style("en-checked") {
                Some("true") => "[x] ",
                Some(_) => "[ ] ",
                None => "",
            };
            // Una casilla suelta ya trae su raya.
            let text = match text.strip_prefix("- [") {
                Some(rest) if check.is_empty() && !ordered => format!("[{rest}"),
                _ => text,
            };
            out.push(format!("{mark}{check}{}", indented(&text, mark.len())));
            number += 1;
        }
    }

    fn table(&mut self, table: &El) -> Option<String> {
        fn rows<'a>(el: &'a El, out: &mut Vec<&'a El>) {
            for node in &el.kids {
                if let Node::El(el) = node {
                    match el.tag.as_str() {
                        "tr" => out.push(el),
                        "table" => {}
                        _ => rows(el, out),
                    }
                }
            }
        }
        let mut found = Vec::new();
        rows(table, &mut found);
        let mut cells: Vec<Vec<String>> = Vec::new();
        for row in found {
            let mut line = Vec::new();
            for node in &row.kids {
                let Node::El(cell) = node else { continue };
                let mut inner = Vec::new();
                self.blocks(&cell.kids, &mut inner);
                let text = inner
                    .iter()
                    .map(|b| b.text.replace('\n', " "))
                    .collect::<Vec<_>>()
                    .join(" ");
                line.push(text.replace('|', "\\|"));
                let span = cell.attr("colspan").parse::<usize>().unwrap_or(1);
                line.extend((1..span.min(50)).map(|_| String::new()));
            }
            cells.push(line);
        }
        let columns = cells.iter().map(Vec::len).max().filter(|n| *n > 0)?;
        let mut out = Vec::new();
        for (i, mut row) in cells.into_iter().enumerate() {
            row.resize(columns, String::new());
            out.push(format!("| {} |", row.join(" | ")));
            if i == 0 {
                out.push(format!("|{}", " --- |".repeat(columns)));
            }
        }
        Some(out.join("\n"))
    }

    fn inline(&mut self, node: &Node, out: &mut String) {
        let el = match node {
            Node::Text(text) => {
                // Los saltos del XML son espacios; el duro también, menos entre palabras.
                let mut last = out.chars().next_back().is_none_or(|c| c == '\n');
                let mut flat = String::with_capacity(text.len());
                for c in text.chars() {
                    let c = if c.is_whitespace() { ' ' } else { c };
                    if c != ' ' || !last {
                        flat.push(c);
                    }
                    last = c == ' ';
                }
                out.push_str(&escaped(&flat));
                return;
            }
            Node::El(el) => el,
        };
        let mut inner = String::new();
        match el.tag.as_str() {
            "br" => return out.push('\n'),
            "en-todo" => return,
            "en-media" => return out.push_str(&self.extras.media(el.attr("hash"))),
            "en-crypt" => return out.push_str(&self.extras.locked()),
            "style" | "script" | "title" | "head" => return,
            "code" | "tt" => {
                raw(&el.kids, &mut inner);
                let ticks = if inner.contains('`') { "`` " } else { "`" };
                let close: String = ticks.chars().rev().collect();
                return out.push_str(&wrapped(&inner.replace('\n', " "), ticks, &close));
            }
            "img" => {
                let src = el.attr("src");
                if src.starts_with("http") {
                    let alt = super::relink::label(el.attr("alt"));
                    out.push_str(&format!(
                        "![{alt}](<{}>)",
                        src.replace(['<', '>', '\n'], "")
                    ));
                }
                return;
            }
            _ => {}
        }
        for node in &el.kids {
            self.inline(node, &mut inner);
        }
        let bold = matches!(el.tag.as_str(), "b" | "strong")
            || el
                .style("font-weight")
                .is_some_and(|w| w.starts_with("bold") || w.parse::<u32>().is_ok_and(|w| w >= 600));
        let italic = matches!(el.tag.as_str(), "i" | "em")
            || el.style("font-style").is_some_and(|s| s == "italic");
        let strike = matches!(el.tag.as_str(), "s" | "strike" | "del")
            || el
                .style("text-decoration")
                .is_some_and(|s| s.contains("line-through"));
        if el.tag == "a" {
            let href = el.attr("href").trim();
            let text = inner.trim().replace('\n', " ");
            if !href.is_empty() && !text.is_empty() {
                let link = self.extras.link(href, &text).unwrap_or_else(|| {
                    format!("[{text}](<{}>)", href.replace(['<', '>', '\n'], ""))
                });
                return out.push_str(&link);
            }
        }
        for (on, mark) in [(strike, "~~"), (italic, "*"), (bold, "**")] {
            // Dentro de otra igual, las marcas se cerrarían entre sí.
            if on && !inner.contains(mark) {
                inner = wrapped(&inner, mark, mark);
            }
        }
        out.push_str(&inner);
    }
}

/// Un `<span>` o un `<a>` que envuelve bloques cuenta como bloque.
fn holds_block(el: &El) -> bool {
    !matches!(el.tag.as_str(), "a" | "code" | "en-crypt")
        && el.kids.iter().any(|node| match node {
            Node::El(el) => el.block() || holds_block(el),
            Node::Text(_) => false,
        })
}

fn todo(el: &El) -> Option<bool> {
    if el.tag == "en-todo" {
        return Some(el.attr("checked") == "true");
    }
    el.kids.iter().find_map(|node| match node {
        Node::El(el) => todo(el),
        Node::Text(_) => None,
    })
}

/// Un párrafo sin renglones vacíos ni espacios en las puntas.
fn tidy(text: &str) -> String {
    text.split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        // Dos espacios al final: un salto dentro del mismo párrafo.
        .join("  \n")
}

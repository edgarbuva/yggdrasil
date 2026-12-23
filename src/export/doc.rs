//! La nota leída una sola vez: párrafos, listas, tablas, código e imágenes. Cada formato de
//! salida escribe esta misma estructura.
use crate::input::visual::{Effect, closes_effect};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};
use std::iter::Peekable;
use std::rc::Rc;

pub struct Document {
    pub title: String,
    pub blocks: Vec<Block>,
    /// Notas al pie, numeradas desde 1 en el orden en que se citan por primera vez. Cada
    /// marca del texto es un tramo con `Style::note`.
    pub notes: List,
}

#[derive(Debug, PartialEq)]
pub enum Block {
    Heading(u8, Inline),
    Paragraph(Inline),
    List(List),
    Quote(Vec<Block>),
    Code {
        language: String,
        text: String,
    },
    Table(Table),
    /// Gráfico de la tabla que lo sigue, o diagrama Mermaid ya colocado.
    Figure(Figure),
    Image(Picture),
    /// Fórmula de bloque ya compuesta; el LaTeX va en `formula` solo como descripción.
    Math(Rc<Formula>),
    Rule,
}

/// Una fórmula compuesta para exportar, con su LaTeX para quien no ve la imagen.
#[derive(Debug, PartialEq)]
pub struct Formula {
    pub latex: String,
    pub display: bool,
    /// Con las macros y los números de la nota, para traducirla a otra notación.
    pub applied: String,
    pub made: crate::math::Formula,
}

/// Color de la tinta con que se componen las fórmulas exportadas. Cada formato lo cambia
/// por el suyo: el HTML por el del texto, para que se vean también con el tema oscuro.
pub const INK: u32 = 0x010203;

/// `#010203`, tal como aparece en el SVG.
pub const INK_SVG: &str = "#010203";

/// Compone una fórmula para exportarla, con las macros y la numeración de la nota.
/// `None` si no se puede: entonces sale como LaTeX.
fn formula(latex: &str, display: bool) -> Option<Rc<Formula>> {
    let applied = NOTATION.with(|n| {
        let mut n = n.borrow_mut();
        let (notation, displays, next) = n.as_mut()?;
        let at = display.then(|| {
            let at = displays.get(*next).copied();
            *next += 1;
            at
        });
        Some(notation.apply(latex, at.flatten()).into_owned())
    });
    let applied = applied.unwrap_or_else(|| latex.to_owned());
    let made = crate::math::compose(&applied, display, INK).ok()?;
    Some(Rc::new(Formula {
        latex: latex.trim().to_owned(),
        display,
        applied,
        made,
    }))
}

impl Formula {
    /// La fórmula que solo define macros: no se ve.
    pub fn is_empty(&self) -> bool {
        self.made.svg.is_empty()
    }
}

#[derive(Debug, PartialEq)]
pub enum Figure {
    Chart(crate::chart::Kind, crate::chart::Data),
    Diagram(crate::scene::Scene),
}

impl Figure {
    /// La escena para un ancho dado. Los diagramas nunca crecen; solo se reducen.
    pub fn scene(&self, width: f32) -> crate::scene::Scene {
        match self {
            Figure::Chart(kind, data) => crate::chart::scene(*kind, data, width, width * 0.44),
            Figure::Diagram(scene) => scene.clone().fit(width),
        }
    }

    /// Descripción para quien no ve la imagen.
    pub fn label(&self) -> String {
        match self {
            Figure::Chart(kind, _) => format!("Gráfico de {} de la tabla", kind.word()),
            Figure::Diagram(_) => "Diagrama".into(),
        }
    }

    pub fn is_diagram(&self) -> bool {
        matches!(self, Figure::Diagram(_))
    }
}

pub type Inline = Vec<Span>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    /// Solo direcciones que se pueden abrir fuera de la nota.
    pub link: Option<String>,
    /// Animación del texto; solo el HTML la reproduce, los demás formatos la ignoran.
    pub effect: Option<Effect>,
    /// Marca de una nota al pie: su número, que es también el texto del tramo.
    pub note: Option<String>,
    /// Fórmula en línea ya compuesta; el texto del tramo es su LaTeX.
    pub math: Option<Rc<Formula>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

#[derive(Debug, PartialEq)]
pub struct List {
    /// Número del primer elemento, o `None` si son viñetas.
    pub start: Option<u64>,
    pub items: Vec<Item>,
}

#[derive(Debug, PartialEq)]
pub struct Item {
    /// Casilla de una tarea: `Some(true)` si está hecha.
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, PartialEq)]
pub struct Table {
    pub aligns: Vec<Align>,
    /// La primera fila es la cabecera.
    pub rows: Vec<Vec<Inline>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// Tal como está escrita en la nota.
    pub src: String,
    pub alt: String,
}

/// Lee `text`, sin sus propiedades del principio.
#[cfg(test)]
pub fn parse(title: &str, text: &str) -> Document {
    parse_with(title, text, "")
}

/// Lee `text` con `macros`, las de la bóveda para sus fórmulas.
pub fn parse_with(title: &str, text: &str, macros: &str) -> Document {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_WIKILINKS
        | Options::ENABLE_MATH;
    // Los comentarios son para quien edita: no salen en lo exportado.
    let text = &crate::comments::without(text);
    let body = &text[crate::input::visual::front(text)..];
    let options = options | Options::ENABLE_FOOTNOTES;
    let mut events = Parser::new_ext(body, options).peekable();
    DEFINITIONS.with(|d| d.borrow_mut().clear());
    let notation = crate::math::Notation::read(body, macros);
    let displays = crate::math::displays(body);
    NOTATION.with(|n| *n.borrow_mut() = Some((notation, displays, 0)));
    let mut blocks = blocks(&mut events);
    NOTATION.with(|n| n.borrow_mut().take());
    let definitions = DEFINITIONS.with(|d| std::mem::take(&mut *d.borrow_mut()));
    let notes = number_notes(&mut blocks, definitions);
    Document {
        title: title.to_owned(),
        blocks,
        notes,
    }
}

thread_local! {
    /// Macros y numeración de la nota que se exporta, dónde empieza cada fórmula de bloque
    /// y cuántas van.
    static NOTATION: std::cell::RefCell<Option<(crate::math::Notation, Vec<usize>, usize)>> =
        const { std::cell::RefCell::new(None) };
    /// Definiciones de notas al pie que va encontrando `blocks`, estén donde estén.
    static DEFINITIONS: std::cell::RefCell<Vec<(String, Vec<Block>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Numera las marcas por orden de aparición y devuelve las notas en ese orden. Las
/// definiciones que nadie cita no salen; una marca sin definición sale con la nota vacía.
fn number_notes(blocks: &mut [Block], mut definitions: Vec<(String, Vec<Block>)>) -> List {
    fn walk(blocks: &mut [Block], order: &mut Vec<String>) {
        for block in blocks {
            match block {
                Block::Heading(_, line) | Block::Paragraph(line) => mark(line, order),
                Block::Quote(inner) => walk(inner, order),
                Block::List(list) => {
                    for item in &mut list.items {
                        walk(&mut item.blocks, order);
                    }
                }
                Block::Table(table) => {
                    for cell in table.rows.iter_mut().flatten() {
                        mark(cell, order);
                    }
                }
                _ => {}
            }
        }
    }
    fn mark(line: &mut Inline, order: &mut Vec<String>) {
        for span in line {
            let Some(label) = span.style.note.take() else {
                continue;
            };
            let number = match order.iter().position(|l| *l == label) {
                Some(i) => i + 1,
                None => {
                    order.push(label);
                    order.len()
                }
            };
            span.text = number.to_string();
            span.style.note = Some(span.text.clone());
        }
    }
    let mut order = Vec::new();
    walk(blocks, &mut order);
    // Lo que se cita dentro de una nota también cuenta, después de lo del texto.
    let mut i = 0;
    while i < definitions.len() {
        let (label, inner) = &mut definitions[i];
        if order.contains(label) {
            walk(inner, &mut order);
        }
        i += 1;
    }
    let items = order
        .iter()
        .map(|label| {
            let found = definitions.iter().position(|(l, _)| l == label);
            Item {
                task: None,
                blocks: found.map_or_else(Vec::new, |i| std::mem::take(&mut definitions[i].1)),
            }
        })
        .collect();
    List {
        start: Some(1),
        items,
    }
}

type Events<'a> = Peekable<Parser<'a>>;

/// Bloques hasta el final del que los contiene.
fn blocks(events: &mut Events) -> Vec<Block> {
    let mut out = Vec::new();
    while let Some(event) = events.peek() {
        if inline_event(event) {
            // En una lista compacta, el texto del elemento llega sin párrafo.
            let pieces = inline(events, None);
            out.extend(paragraph(pieces));
            continue;
        }
        let Some(event) = events.next() else { break };
        match event {
            Event::End(_) => break,
            Event::Rule => out.push(Block::Rule),
            Event::Start(Tag::Paragraph) => {
                let pieces = inline(events, Some(TagEnd::Paragraph));
                out.extend(paragraph(pieces));
            }
            Event::Start(Tag::Heading { level, .. }) => {
                let pieces = inline(events, Some(TagEnd::Heading(level)));
                out.push(Block::Heading(level as u8, flatten(pieces)));
            }
            Event::Start(Tag::BlockQuote(_)) => out.push(Block::Quote(blocks(events))),
            Event::Start(Tag::List(start)) => out.push(Block::List(list(events, start))),
            Event::Start(Tag::CodeBlock(kind)) => {
                let language = match kind {
                    CodeBlockKind::Fenced(info) => {
                        info.split_whitespace().next().unwrap_or("").to_owned()
                    }
                    CodeBlockKind::Indented => String::new(),
                };
                let mut text = String::new();
                for event in events.by_ref() {
                    match event {
                        Event::Text(part) => text.push_str(&part),
                        Event::End(_) => break,
                        _ => {}
                    }
                }
                let text = text.strip_suffix('\n').unwrap_or(&text).to_owned();
                // Un diagrama Mermaid que se entiende sale dibujado; si no, como código.
                if language == "mermaid"
                    && let Ok(diagram) = crate::diagram::parse(&text)
                {
                    out.push(Block::Figure(Figure::Diagram(crate::diagram::scene(
                        &diagram,
                    ))));
                } else if language == crate::sketch::LANGUAGE
                    && let Ok(sketch) = crate::sketch::parse(&text)
                {
                    // Un dibujo a mano alzada sale como figura, igual que un diagrama.
                    out.push(Block::Figure(Figure::Diagram(crate::sketch::scene(
                        &sketch,
                    ))));
                } else if language == crate::math::LANGUAGE
                    && let Some(made) = formula(&text, true)
                {
                    if !made.is_empty() {
                        out.push(Block::Math(made));
                    }
                } else {
                    out.push(Block::Code { language, text });
                }
            }
            Event::Start(Tag::Table(aligns)) => out.push(Block::Table(table(events, aligns))),
            Event::Start(Tag::HtmlBlock) => {
                // El HTML de la nota se ve como texto: nunca se interpreta.
                let mut text = String::new();
                for event in events.by_ref() {
                    match event {
                        Event::Html(part) | Event::Text(part) => text.push_str(&part),
                        Event::End(_) => break,
                        _ => {}
                    }
                }
                let text = text.trim_end().to_owned();
                let chart = crate::chart::kind(&text);
                if let (Some(kind), Some(Event::Start(Tag::Table(_)))) = (chart, events.peek()) {
                    let Some(Event::Start(Tag::Table(aligns))) = events.next() else {
                        continue;
                    };
                    let table = table(events, aligns);
                    let rows: Vec<Vec<String>> = table
                        .rows
                        .iter()
                        .map(|row| row.iter().map(words).collect())
                        .collect();
                    // Un kanban se exporta como la tabla que es.
                    if kind != crate::chart::Kind::Board {
                        out.push(Block::Figure(Figure::Chart(
                            kind,
                            crate::chart::data(&rows),
                        )));
                    }
                    out.push(Block::Table(table));
                    continue;
                }
                // Los comentarios no se ven en ningún visor de Markdown.
                let comment = text.starts_with("<!--") && text.ends_with("-->");
                if !text.is_empty() && !comment {
                    out.push(Block::Paragraph(vec![plain(text)]));
                }
            }
            Event::Start(Tag::FootnoteDefinition(label)) => {
                let inner = blocks(events);
                DEFINITIONS.with(|d| d.borrow_mut().push((label.into_string(), inner)));
            }
            // Lo demás que no se conoce: su contenido, sin más.
            Event::Start(_) => out.extend(blocks(events)),
            _ => {}
        }
    }
    out
}

fn list(events: &mut Events, start: Option<u64>) -> List {
    let mut items = Vec::new();
    while let Some(event) = events.next() {
        match event {
            Event::Start(Tag::Item) => {
                let task = match events.peek() {
                    Some(Event::TaskListMarker(done)) => {
                        let done = *done;
                        events.next();
                        Some(done)
                    }
                    _ => None,
                };
                items.push(Item {
                    task,
                    blocks: blocks(events),
                });
            }
            Event::End(TagEnd::List(_)) => break,
            _ => {}
        }
    }
    List { start, items }
}

fn table(events: &mut Events, aligns: Vec<Alignment>) -> Table {
    let aligns = aligns
        .into_iter()
        .map(|align| match align {
            Alignment::Center => Align::Center,
            Alignment::Right => Align::Right,
            _ => Align::Left,
        })
        .collect();
    let mut rows: Vec<Vec<Inline>> = Vec::new();
    while let Some(event) = events.next() {
        match event {
            Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(Vec::new()),
            Event::Start(Tag::TableCell) => {
                let cell = flatten(inline(events, Some(TagEnd::TableCell)));
                if let Some(row) = rows.last_mut() {
                    row.push(cell);
                }
            }
            Event::End(TagEnd::Table) => break,
            _ => {}
        }
    }
    Table { aligns, rows }
}

fn inline_event(event: &Event) -> bool {
    match event {
        Event::Text(_)
        | Event::Code(_)
        | Event::InlineHtml(_)
        | Event::SoftBreak
        | Event::HardBreak
        | Event::InlineMath(_)
        | Event::DisplayMath(_)
        | Event::FootnoteReference(_) => true,
        Event::Start(tag) => matches!(
            tag,
            Tag::Emphasis
                | Tag::Strong
                | Tag::Strikethrough
                | Tag::Link { .. }
                | Tag::Image { .. }
                | Tag::Superscript
                | Tag::Subscript
        ),
        _ => false,
    }
}

/// Lo que cabe en una línea: texto con formato o una imagen.
enum Piece {
    Text(Span),
    Image(Picture),
}

/// Texto con formato hasta `end`, o hasta lo primero que no sea de línea si no lo hay.
fn inline(events: &mut Events, end: Option<TagEnd>) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut styles = vec![Style::default()];
    loop {
        if end.is_none() && !events.peek().is_some_and(inline_event) {
            break;
        }
        let Some(event) = events.next() else { break };
        let style = styles.last().cloned().unwrap_or_default();
        let mut text = |text: String, style: Style| out.push(Piece::Text(Span { text, style }));
        match event {
            Event::End(tag) if Some(tag) == end => break,
            Event::Start(Tag::Image { dest_url, .. }) => {
                let mut alt = String::new();
                for event in events.by_ref() {
                    match event {
                        Event::Text(part) | Event::Code(part) => alt.push_str(&part),
                        Event::End(TagEnd::Image) => break,
                        _ => {}
                    }
                }
                out.push(Piece::Image(Picture {
                    src: dest_url.into_string(),
                    alt,
                }));
            }
            Event::Start(tag) => {
                let mut next = style;
                match tag {
                    Tag::Strong => next.bold = true,
                    Tag::Emphasis => next.italic = true,
                    Tag::Strikethrough => next.strike = true,
                    Tag::Link {
                        link_type,
                        dest_url,
                        ..
                    } if !matches!(link_type, LinkType::WikiLink { .. }) => {
                        let web = ["https://", "http://", "mailto:"]
                            .iter()
                            .any(|scheme| dest_url.starts_with(scheme));
                        if web {
                            next.link = Some(dest_url.into_string());
                        }
                    }
                    _ => {}
                }
                styles.push(next);
            }
            Event::End(_) => {
                if styles.len() > 1 {
                    styles.pop();
                }
            }
            Event::InlineHtml(part) if Effect::opened_by(&part).is_some() => {
                styles.push(Style {
                    effect: Effect::opened_by(&part),
                    ..style
                });
            }
            Event::InlineHtml(part)
                if closes_effect(&part) && styles.len() > 1 && style.effect.is_some() =>
            {
                styles.pop();
            }
            Event::Text(part) | Event::InlineHtml(part) => text(part.into_string(), style),
            // Lo que no se compone se queda como estaba escrito.
            event @ (Event::InlineMath(_) | Event::DisplayMath(_)) => {
                let (display, part) = match event {
                    Event::DisplayMath(part) => (true, part),
                    Event::InlineMath(part) => (false, part),
                    _ => unreachable!(),
                };
                let marks = if display { "$$" } else { "$" };
                match formula(&part, display) {
                    Some(made) if made.is_empty() => {}
                    Some(made) => text(
                        part.into_string(),
                        Style {
                            math: Some(made),
                            ..style
                        },
                    ),
                    None => text(format!("{marks}{part}{marks}"), style),
                }
            }
            Event::Code(part) => text(
                part.into_string(),
                Style {
                    code: true,
                    ..style
                },
            ),
            Event::SoftBreak => text(" ".into(), style),
            Event::HardBreak => text("\n".into(), style),
            // Se numera al final, cuando se sabe el orden de todas.
            Event::FootnoteReference(name) => text(
                name.to_string(),
                Style {
                    note: Some(name.into_string()),
                    ..style
                },
            ),
            _ => {}
        }
    }
    out
}

/// Un párrafo con solo imágenes se convierte en ellas; en medio del texto, en su descripción.
fn paragraph(pieces: Vec<Piece>) -> Vec<Block> {
    let pictures = pieces.iter().any(|p| matches!(p, Piece::Image(_)));
    let alone = pieces.iter().all(|piece| match piece {
        Piece::Image(_) => true,
        Piece::Text(span) => span.text.trim().is_empty(),
    });
    if pictures && alone {
        return pieces
            .into_iter()
            .filter_map(|piece| match piece {
                Piece::Image(picture) => Some(Block::Image(picture)),
                Piece::Text(_) => None,
            })
            .collect();
    }
    let line = flatten(pieces);
    if line.iter().all(|span| span.text.trim().is_empty()) {
        return Vec::new();
    }
    // Un párrafo `$$…$$` solo es una fórmula de bloque, como en el editor.
    let mut formulas = line
        .iter()
        .filter(|span| span.style.math.is_some() || !span.text.trim().is_empty());
    if let (Some(only), None) = (formulas.next(), formulas.next())
        && let Some(made) = only.style.math.as_ref().filter(|m| m.display)
    {
        return vec![Block::Math(made.clone())];
    }
    vec![Block::Paragraph(line)]
}

/// Texto seguido, con los tramos del mismo formato juntos.
fn flatten(pieces: Vec<Piece>) -> Inline {
    let mut out: Inline = Vec::new();
    for piece in pieces {
        let span = match piece {
            Piece::Text(span) => span,
            Piece::Image(picture) => plain(picture.alt),
        };
        if span.text.is_empty() {
            continue;
        }
        match out.last_mut() {
            // Dos fórmulas seguidas son dos fórmulas.
            Some(last) if last.style == span.style && span.style.math.is_none() => {
                last.text.push_str(&span.text)
            }
            _ => out.push(span),
        }
    }
    out
}

fn plain(text: String) -> Span {
    Span {
        text,
        style: Style::default(),
    }
}

/// Texto sin formato de una línea, para descripciones y títulos.
pub fn words(line: &Inline) -> String {
    line.iter().map(|span| span.text.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Span {
        plain(text.into())
    }

    #[test]
    fn the_note_becomes_blocks() {
        let note = "---\nicon: x\n---\n# Título\n\nUno **dos** [web](https://a.b) y [[Plan|plan]].\n\n\
- a\n- [x] hecha\n  1. sub\n\n> cita\n\n```rs\nlet x;\n```\n\n| A | B |\n|:-:|--:|\n| *c* | d |\n\n\
![foto](img/a.png)\n\n---\n\n<b>no</b>\n";
        let doc = parse("Nota", note);
        let bold = Style {
            bold: true,
            ..Default::default()
        };
        let link = Style {
            link: Some("https://a.b".into()),
            ..Default::default()
        };
        assert_eq!(doc.blocks[0], Block::Heading(1, vec![text("Título")]));
        assert_eq!(
            doc.blocks[1],
            Block::Paragraph(vec![
                text("Uno "),
                Span {
                    text: "dos".into(),
                    style: bold
                },
                text(" "),
                Span {
                    text: "web".into(),
                    style: link
                },
                text(" y plan."),
            ])
        );
        let Block::List(list) = &doc.blocks[2] else {
            panic!("lista")
        };
        assert_eq!(list.start, None);
        assert_eq!(list.items[1].task, Some(true));
        assert!(matches!(&list.items[1].blocks[1], Block::List(sub) if sub.start == Some(1)));
        assert!(matches!(&doc.blocks[3], Block::Quote(inner) if inner.len() == 1));
        assert_eq!(
            doc.blocks[4],
            Block::Code {
                language: "rs".into(),
                text: "let x;".into()
            }
        );
        let Block::Table(table) = &doc.blocks[5] else {
            panic!("tabla")
        };
        assert_eq!(table.aligns, [Align::Center, Align::Right]);
        assert_eq!(table.rows.len(), 2);
        assert!(table.rows[1][0][0].style.italic);
        assert_eq!(
            doc.blocks[6],
            Block::Image(Picture {
                src: "img/a.png".into(),
                alt: "foto".into()
            })
        );
        assert_eq!(doc.blocks[7], Block::Rule);
        assert_eq!(doc.blocks[8], Block::Paragraph(vec![text("<b>no</b>")]));
        assert_eq!(doc.blocks.len(), 9);
    }

    #[test]
    fn a_chart_comment_brings_its_table_and_others_are_hidden() {
        let note = "<!-- nota -->\n\n<!-- gráfico: líneas -->\n| Mes | A |\n|---|---|\n| Enero | **3** |\n";
        let doc = parse("x", note);
        assert_eq!(doc.blocks.len(), 2);
        let Block::Figure(Figure::Chart(kind, data)) = &doc.blocks[0] else {
            panic!("gráfico")
        };
        assert_eq!(*kind, crate::chart::Kind::Lines);
        assert_eq!(data.series[0].values, [Some(3.)]);
        assert!(matches!(doc.blocks[1], Block::Table(_)));
    }

    #[test]
    fn mermaid_blocks_are_drawn_unless_they_fail() {
        let note = "```mermaid\ngraph TD\nA-->B\n```\n\n```mermaid\nclassDiagram\nA <|-- B\n```\n";
        let doc = parse("x", note);
        assert!(matches!(&doc.blocks[0], Block::Figure(f) if f.is_diagram()));
        assert!(matches!(&doc.blocks[1], Block::Code { language, .. } if language == "mermaid"));
    }

    #[test]
    fn sketches_are_drawn_unless_they_fail() {
        let note = "```sketch\n{\"width\":100,\"height\":50,\"strokes\":[{\"color\":1,\"points\":[0,0,9,9]}]}\n```\n\n```sketch\n{roto\n```\n";
        let doc = parse("x", note);
        assert!(matches!(&doc.blocks[0], Block::Figure(f) if f.is_diagram()));
        assert!(matches!(&doc.blocks[1], Block::Code { language, .. } if language == "sketch"));
    }

    #[test]
    fn footnotes_are_numbered_in_the_order_they_are_cited() {
        let doc = parse(
            "x",
            "Primero[^b] y luego[^a], otra vez[^b].\n\n[^a]: Nota A.\n[^b]: Nota B.\n[^c]: Nadie la cita.\n",
        );
        let Block::Paragraph(line) = &doc.blocks[0] else {
            panic!("{:?}", doc.blocks);
        };
        let marks: Vec<_> = line
            .iter()
            .filter_map(|span| span.style.note.as_deref())
            .collect();
        assert_eq!(marks, ["1", "2", "1"]);
        assert_eq!(doc.blocks.len(), 1, "las definiciones no van en el cuerpo");
        assert_eq!(doc.notes.items.len(), 2);
        assert_eq!(
            doc.notes.items[0].blocks,
            [Block::Paragraph(vec![text("Nota B.")])]
        );
    }

    #[test]
    fn half_written_notes_never_fail() {
        for note in [
            "",
            "**",
            "- ",
            "| a |\n|",
            "```",
            "> - [ ] ",
            "![](",
            "[[",
            "a  \nb",
            "1. a\n\n   b\n2. c",
            "[^",
            "a[^1]",
            "[^1]:",
        ] {
            parse("x", note);
        }
    }

    #[test]
    fn formulas_are_composed_or_kept_as_latex() {
        let note = "Masa $E=mc^2$ y $\\frac{1}{$ y 5 $ o 10 $.\n\n$$\n\\int_0^1 x\\,dx\n$$\n\n\
```math\na^2\n```\n\n```math\n\\frac{\n```\n";
        let doc = parse("x", note);
        let Block::Paragraph(line) = &doc.blocks[0] else {
            panic!("{:?}", doc.blocks[0]);
        };
        let math: Vec<_> = line.iter().filter(|s| s.style.math.is_some()).collect();
        assert_eq!(math.len(), 1);
        assert_eq!(math[0].text, "E=mc^2");
        // Lo que no se compone y los precios se quedan como estaban escritos.
        assert!(words(line).contains("$\\frac{1}{$"));
        assert!(words(line).contains("5 $ o 10 $"));
        assert!(matches!(&doc.blocks[1], Block::Math(f) if f.display && f.latex.contains("int_0")));
        assert!(matches!(&doc.blocks[2], Block::Math(f) if f.latex == "a^2"));
        assert!(matches!(&doc.blocks[3], Block::Code { language, .. } if language == "math"));
    }

    #[test]
    fn formulas_use_the_macros_and_numbers_of_the_note() {
        let note = "$\\newcommand{\\R}{\\mathbb{R}}$Sea $x\\in\\R$, ver $\\eqref{e}$.\n\n\
                    $$\\begin{equation}a\\label{e}\\end{equation}$$\n\n\
                    $$\\V$$\n";
        let doc = parse_with("x", note, "\\newcommand{\\V}{\\mathbf{v}}");
        let Block::Paragraph(line) = &doc.blocks[0] else {
            panic!("{:?}", doc.blocks[0]);
        };
        // La fórmula que solo define no deja nada; las otras se componen con la macro.
        let math: Vec<_> = line.iter().filter_map(|s| s.style.math.as_ref()).collect();
        assert_eq!(math.len(), 2, "{line:?}");
        assert!(!words(line).contains("newcommand"), "{}", words(line));
        assert!(matches!(&doc.blocks[1], Block::Math(_)));
        // La macro de la bóveda: sin ella, `\\V` no se compondría y quedaría como texto.
        assert!(matches!(&doc.blocks[2], Block::Math(f) if f.latex == "\\V"));
    }
}

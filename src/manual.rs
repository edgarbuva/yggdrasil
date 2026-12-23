//! Manual de usuario dentro de la app. El texto es `docs/guia.md`, el mismo que se lee en
//! el repositorio: se incrusta al compilar y solo se analiza mientras el panel está abierto.
use crate::{input, motion, theme, theme::Theme, ui, workspace::palette::fold};
use gpui::{prelude::*, *};
use std::{borrow::Cow, collections::HashMap, ops::Range, sync::Arc};

const TEXT: &str = include_str!("../docs/guia.md");

/// Las capturas que salen en la guía. Van dentro del programa; solo se abren las del capítulo
/// que se lee.
const PICTURES: &[(&str, &[u8])] = &[
    (
        "images/manual-kanban.png",
        include_bytes!("../docs/images/manual-kanban.png"),
    ),
    (
        "images/manual-base.png",
        include_bytes!("../docs/images/manual-base.png"),
    ),
    (
        "images/manual-audio.png",
        include_bytes!("../docs/images/manual-audio.png"),
    ),
    (
        "images/manual-lista.png",
        include_bytes!("../docs/images/manual-lista.png"),
    ),
];

const DOCS: &str = "https://github.com/edgarbuva/yggdrasil/blob/main/docs/";

actions!(yggdrasil, [OpenManual]);

/// Un capítulo es un título `##` con todo lo que hay hasta el siguiente.
#[derive(Debug, PartialEq)]
pub struct Chapter {
    pub title: &'static str,
    pub blocks: Vec<Block>,
}

#[derive(Debug, PartialEq)]
pub enum Block {
    /// Un título `###` dentro del capítulo.
    Heading(&'static str),
    Paragraph(String),
    /// Una viñeta; `Some(n)` si es numerada.
    Item(Option<u32>, String),
    Code(String),
    /// La primera fila es la cabecera.
    Table(Vec<Vec<String>>),
    /// Una captura: su archivo, como lo escribe la guía, y lo que se ve en ella.
    Image(&'static str, &'static str),
}

/// Parte el texto en capítulos. Lo que va antes del primer `##` (el título del documento y
/// el enlace de vuelta) no se enseña.
pub fn chapters(text: &'static str) -> Vec<Chapter> {
    let mut out: Vec<Chapter> = Vec::new();
    let mut lines = text.lines().peekable();
    let mut paragraph: Vec<&str> = Vec::new();
    let flush = |paragraph: &mut Vec<&str>, out: &mut Vec<Chapter>| {
        if paragraph.is_empty() {
            return;
        }
        let joined = paragraph.join(" ");
        paragraph.clear();
        if let Some(chapter) = out.last_mut() {
            chapter.blocks.push(Block::Paragraph(joined));
        }
    };
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if let Some(title) = trimmed.strip_prefix("## ") {
            flush(&mut paragraph, &mut out);
            out.push(Chapter {
                title: title.trim(),
                blocks: Vec::new(),
            });
            continue;
        }
        let Some(chapter) = out.last_mut() else {
            continue;
        };
        if trimmed.is_empty() {
            flush(&mut paragraph, &mut out);
        } else if let Some(title) = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("#### "))
        {
            flush(&mut paragraph, &mut out);
            push(&mut out, Block::Heading(title.trim()));
        } else if trimmed.starts_with("```") {
            flush(&mut paragraph, &mut out);
            let mut code = Vec::new();
            for line in lines.by_ref() {
                if line.trim_start().starts_with("```") {
                    break;
                }
                code.push(line);
            }
            push(&mut out, Block::Code(code.join("\n")));
        } else if trimmed.starts_with('|') {
            flush(&mut paragraph, &mut out);
            let mut rows = vec![cells(trimmed)];
            while let Some(next) = lines.peek().map(|l| l.trim()) {
                if !next.starts_with('|') {
                    break;
                }
                lines.next();
                let row = cells(next);
                // La fila de guiones solo separa la cabecera.
                if !row
                    .iter()
                    .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':')))
                {
                    rows.push(row);
                }
            }
            push(&mut out, Block::Table(rows));
        } else if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            flush(&mut paragraph, &mut out);
            push(&mut out, Block::Item(None, item.trim().to_owned()));
        } else if let Some((n, item)) = numbered(trimmed) {
            flush(&mut paragraph, &mut out);
            push(&mut out, Block::Item(Some(n), item.to_owned()));
        } else if let Some((alt, file)) = (trimmed.strip_prefix("![")).and_then(|rest| {
            rest.strip_suffix(')')
                .and_then(|rest| rest.split_once("]("))
        }) {
            flush(&mut paragraph, &mut out);
            push(&mut out, Block::Image(file, alt));
        } else if trimmed.starts_with("[←") {
            // El enlace de vuelta del repositorio no lleva a ningún sitio dentro de la app.
        } else if trimmed == "En Linux y Windows usa Ctrl en lugar de ⌘." {
            // Dentro de la app los atajos ya salen con las teclas del sistema (ver `keys`).
        } else if line.starts_with("  ") && paragraph.is_empty() {
            // La continuación sangrada de una viñeta.
            if let Some(Block::Item(_, text)) = chapter.blocks.last_mut() {
                text.push(' ');
                text.push_str(trimmed);
            } else {
                paragraph.push(trimmed);
            }
        } else {
            paragraph.push(trimmed);
        }
    }
    flush(&mut paragraph, &mut out);
    out
}

fn push(out: &mut [Chapter], block: Block) {
    if let Some(chapter) = out.last_mut() {
        chapter.blocks.push(block);
    }
}

fn numbered(line: &str) -> Option<(u32, &str)> {
    let digits = line.find(|c: char| !c.is_ascii_digit())?;
    let rest = line[digits..].strip_prefix(". ")?;
    Some((line[..digits].parse().ok()?, rest.trim()))
}

/// Las celdas de una fila de tabla; `\|` es una barra dentro de la celda.
fn cells(line: &str) -> Vec<String> {
    let inner = line.trim().trim_start_matches('|');
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut out = vec![String::new()];
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                out.last_mut().expect("siempre hay una celda").push('|');
                chars.next();
            }
            '|' => out.push(String::new()),
            c => out.last_mut().expect("siempre hay una celda").push(c),
        }
    }
    out.iter().map(|c| c.trim().to_owned()).collect()
}

/// Qué marca lleva cada tramo del texto ya limpio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Span {
    Bold,
    Code,
    Link,
}

/// La guía escribe los atajos como en macOS; en los demás sistemas se leen con sus teclas:
/// «⌘⇧N» es «Ctrl+Mayús+N».
fn keys(text: &str, mac: bool) -> Cow<'_, str> {
    if mac || !text.contains(['⌘', '⇧', '⌥', '⌃']) {
        return text.into();
    }
    let mut out = String::with_capacity(text.len() + 16);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        out.push_str(match c {
            '⌘' | '⌃' => "Ctrl",
            '⇧' => "Mayús",
            '⌥' => "Alt",
            _ => {
                out.push(c);
                continue;
            }
        });
        if (chars.peek()).is_some_and(|n| n.is_alphanumeric() || "⌘⇧⌥⌃←→↑↓,".contains(*n))
        {
            out.push('+');
        }
    }
    out.into()
}

/// Quita las marcas de `**negrita**`, `` `código` `` y `[texto](enlace)` y dice dónde iban.
pub fn inline(text: &str) -> (String, Vec<(Range<usize>, Span)>) {
    let (text, spans, _) = marked(text);
    (text, spans)
}

/// El texto limpio, sus marcas y a dónde lleva cada enlace.
type Marked = (
    String,
    Vec<(Range<usize>, Span)>,
    Vec<(Range<usize>, String)>,
);

/// Lo que hay entre un grupo de acentos graves y otro igual de largo, y lo que sigue. Con
/// varios acentos, el texto puede llevar otros dentro.
fn code(text: &str) -> Option<(&str, &str)> {
    let ticks = |s: &str| s.len() - s.trim_start_matches('`').len();
    let open = ticks(text);
    let body = &text[open..];
    let mut at = 0;
    while open > 0
        && let Some(found) = body[at..].find('`')
    {
        let (start, run) = (at + found, ticks(&body[at + found..]));
        at = start + run;
        if run == open {
            let inside = &body[..start];
            let bare = (inside.strip_prefix(' ')).and_then(|s| s.strip_suffix(' '));
            return Some((bare.unwrap_or(inside), &body[at..]));
        }
    }
    None
}

fn marked(text: &str) -> Marked {
    let text = &*keys(text, cfg!(target_os = "macos"));
    let mut out = String::with_capacity(text.len());
    let mut spans = Vec::new();
    let mut links = Vec::new();
    let mut bold: Option<usize> = None;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some((inside, after)) = code(rest) {
            let start = out.len();
            out.push_str(inside);
            spans.push((start..out.len(), Span::Code));
            rest = after;
        } else if let Some(after) = rest.strip_prefix("**") {
            match bold.take() {
                Some(start) => spans.push((start..out.len(), Span::Bold)),
                // Solo abre si cierra más adelante: un `**` suelto se queda como está.
                None if after.contains("**") => bold = Some(out.len()),
                None => out.push_str("**"),
            }
            rest = after;
        } else if let Some(after) = rest.strip_prefix('[')
            && !after.starts_with('[')
            && let Some(close) = after.find("](")
            && !after[..close].contains(['[', ']'])
            && let Some(end) = after[close + 2..].find(')')
        {
            let start = out.len();
            out.push_str(&after[..close]);
            spans.push((start..out.len(), Span::Link));
            let to = &after[close + 2..close + 2 + end];
            links.push((start..out.len(), to.to_owned()));
            rest = &after[close + 2 + end + 1..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    spans.sort_by_key(|(range, _)| range.start);
    (out, spans, links)
}

/// A dónde lleva un enlace de la guía.
#[derive(Clone, Debug, PartialEq)]
enum Goal {
    /// Un capítulo, o uno de sus apartados.
    Here(usize, Option<usize>),
    Web(String),
}

fn goal(chapters: &[Chapter], to: &str) -> Option<Goal> {
    if to.starts_with("https://") {
        return Some(Goal::Web(to.to_owned()));
    }
    if let Some(name) = to.strip_prefix('#') {
        let slug = |title: &str| -> String {
            (title.to_lowercase().chars())
                .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-'))
                .map(|c| if c == ' ' { '-' } else { c })
                .collect()
        };
        if let Some(at) = chapters.iter().position(|c| slug(c.title) == name) {
            return Some(Goal::Here(at, None));
        }
        return chapters.iter().enumerate().find_map(|(c, chapter)| {
            let mut blocks = chapter.blocks.iter();
            let at = blocks.position(|b| matches!(b, Block::Heading(t) if slug(t) == name))?;
            Some(Goal::Here(c, Some(at)))
        });
    }
    // Los demás documentos no van dentro de la app: se leen en el repositorio.
    let file = to.split('#').next()?;
    (file.ends_with(".md") && !file.contains('/')).then(|| Goal::Web(format!("{DOCS}{to}")))
}

fn styled(text: &str, t: &Theme) -> StyledText {
    let (text, spans) = inline(text);
    let highlights = spans
        .into_iter()
        .filter(|(range, _)| range.start < range.end)
        .map(|(range, span)| {
            let style = match span {
                Span::Bold => HighlightStyle {
                    font_weight: Some(FontWeight::SEMIBOLD),
                    color: Some(t.text),
                    ..Default::default()
                },
                Span::Code => HighlightStyle {
                    color: Some(t.accent_text),
                    background_color: Some(t.code),
                    ..Default::default()
                },
                Span::Link => HighlightStyle {
                    color: Some(t.accent_text),
                    underline: Some(UnderlineStyle {
                        thickness: px(1.),
                        color: Some(t.accent_text.opacity(0.5)),
                        wavy: false,
                    }),
                    ..Default::default()
                },
            };
            (range, style)
        });
    // Los tramos de código y negrita pueden solaparse: GPUI los quiere ordenados y sin
    // pisarse, así que el que empieza dentro de otro se recorta.
    let mut list: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    for (mut range, style) in highlights {
        if let Some((last, _)) = list.last()
            && range.start < last.end
        {
            range.start = last.end;
        }
        if range.start < range.end {
            list.push((range, style));
        }
    }
    StyledText::new(text).with_highlights(list)
}

/// Un sitio del manual que contiene lo buscado.
#[derive(Debug, PartialEq)]
pub struct Hit {
    pub chapter: usize,
    /// El bloque al que se va; `None` es el principio del capítulo.
    pub block: Option<usize>,
    pub title: &'static str,
    /// El trozo donde sale lo buscado.
    pub text: String,
}

/// Lo que se lee en un bloque, sin marcas.
fn plain(block: &Block) -> String {
    match block {
        Block::Heading(text) | Block::Image(_, text) => (*text).to_owned(),
        Block::Paragraph(text) | Block::Item(_, text) => inline(text).0,
        Block::Code(text) => text.replace('\n', " "),
        Block::Table(rows) => rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|c| inline(c).0)
                    .collect::<Vec<_>>()
                    .join(" · ")
            })
            .collect::<Vec<_>>()
            .join(" / "),
    }
}

/// Los apartados con todas las palabras de `query`, sin mirar tildes ni mayúsculas. Primero
/// los que la llevan en el título.
pub fn search(chapters: &[Chapter], query: &str) -> Vec<Hit> {
    let hits = find(chapters, query);
    if !hits.is_empty() {
        return hits;
    }
    // «eliminando fotos» no sale tal cual: se prueba con el principio de cada palabra.
    let stems: Vec<String> = (query.split_whitespace())
        .map(|word| match word.chars().count() {
            n @ 5.. => word.chars().take((n * 2 / 3).max(4)).collect(),
            _ => word.to_owned(),
        })
        .collect();
    find(chapters, &stems.join(" "))
}

fn find(chapters: &[Chapter], query: &str) -> Vec<Hit> {
    let folded = |text: &str| text.chars().map(fold).collect::<String>();
    let query = folded(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<(u8, Hit)> = Vec::new();
    for (c, chapter) in chapters.iter().enumerate() {
        let mut starts = vec![None];
        starts.extend(
            (chapter.blocks.iter().enumerate())
                .filter_map(|(i, b)| matches!(b, Block::Heading(_)).then_some(Some(i))),
        );
        for (n, start) in starts.iter().enumerate() {
            let from = start.map_or(0, |i| i + 1);
            let to = (starts.get(n + 1).copied().flatten()).unwrap_or(chapter.blocks.len());
            let title = match start.map(|i| &chapter.blocks[i]) {
                Some(Block::Heading(title)) => title,
                _ => chapter.title,
            };
            let head = folded(title);
            let texts: Vec<String> = chapter.blocks[from..to].iter().map(plain).collect();
            let folds: Vec<String> = texts.iter().map(|text| folded(text)).collect();
            let found =
                |word: &&str| head.contains(*word) || folds.iter().any(|text| text.contains(*word));
            if !words.iter().all(found) {
                continue;
            }
            let titled = words.iter().all(|word| head.contains(word));
            // El bloque con más palabras de las buscadas es el que se enseña.
            let count = |i: usize| words.iter().filter(|w| folds[i].contains(**w)).count();
            let best = (0..texts.len()).rev().max_by_key(|i| count(*i));
            let text = best.map_or(String::new(), |i| excerpt(&texts[i], &folds[i], words[0]));
            let block = match (titled, best) {
                (false, Some(i)) => Some(from + i),
                _ => *start,
            };
            out.push((
                u8::from(!titled) * 2 + u8::from(start.is_some()),
                Hit {
                    chapter: c,
                    block,
                    title,
                    text,
                },
            ));
        }
    }
    out.sort_by_key(|(rank, _)| *rank);
    out.into_iter().map(|(_, hit)| hit).collect()
}

/// Unas palabras alrededor de `word`. `folded` tiene los mismos caracteres que `text`.
fn excerpt(text: &str, folded: &str, word: &str) -> String {
    const AROUND: usize = 28;
    const LONG: usize = 110;
    let at = (folded.find(word)).map_or(0, |i| folded[..i].chars().count());
    let mut from = at.saturating_sub(AROUND);
    if from > 0 {
        // Empieza en una palabra entera.
        from += (text.chars().skip(from).take(AROUND))
            .position(char::is_whitespace)
            .map_or(0, |i| i + 1);
    }
    let mut out: String = text.chars().skip(from).take(LONG).collect();
    if from > 0 {
        out.insert(0, '…');
    }
    if text.chars().count() > from + LONG {
        out.push('…');
    }
    out
}

/// El icono de cada capítulo, por palabras de su título.
fn chapter_icon(title: &str) -> &'static str {
    let title = title.to_lowercase();
    [
        ("primeros", "spark"),
        ("rama", "vault"),
        ("canvas", "canvas"),
        ("bloque", "list"),
        ("kanban", "kanban"),
        ("base", "table"),
        ("tabla", "table"),
        ("audio", "mic"),
        ("pdf", "book"),
        ("enlace", "link"),
        ("diario", "calendar"),
        ("calma", "focus"),
        ("diagrama", "graph"),
        ("fórmula", "sigma"),
        ("icono", "image"),
        ("espacio", "monitor"),
        ("avanzada", "sidebar"),
        ("papelera", "trash"),
        ("ia", "spark"),
        ("paleta", "search"),
        ("exportar", "export"),
        ("programas", "shuffle"),
        ("historial", "clock"),
        ("tema", "sun"),
        ("atajo", "key"),
    ]
    .iter()
    .find(|(word, _)| {
        title
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w.starts_with(word))
    })
    .map(|(_, icon)| *icon)
    .filter(|icon| crate::assets::exists(icon))
    .unwrap_or("book")
}

pub struct Manual {
    chapters: Vec<Chapter>,
    at: usize,
    /// El bloque al que se saltó, que queda resaltado.
    mark: Option<usize>,
    /// Los capítulos desplegados en el índice.
    open: Vec<bool>,
    field: Entity<input::TextInput>,
    hits: Vec<Hit>,
    picked: usize,
    scroll: ScrollHandle,
    /// Dónde está cada bloque del capítulo, para saltar a él.
    anchors: Vec<ScrollAnchor>,
    /// El índice, para que el capítulo elegido quede a la vista.
    nav: ScrollHandle,
    pictures: HashMap<&'static str, Arc<RenderImage>>,
}

/// Abre el manual encima de la ventana activa; al cerrarse se suelta todo lo leído.
pub fn open(cx: &mut App) {
    crate::overlay::open(
        "manual",
        |_, cx| {
            let field = cx.new(|cx| {
                let mut field = input::new(cx);
                field.placeholder = "Buscar en el manual".into();
                field.bare = true;
                field
            });
            let focus = field.focus_handle(cx);
            let view = cx.new(|cx| {
                cx.observe(&field, |view: &mut Manual, _, cx| view.look(cx))
                    .detach();
                cx.on_release(|view: &mut Manual, cx| view.drop_pictures(cx))
                    .detach();
                let chapters = chapters(TEXT);
                let mut view = Manual {
                    open: vec![false; chapters.len()],
                    chapters,
                    at: 0,
                    mark: None,
                    field,
                    hits: Vec::new(),
                    picked: 0,
                    scroll: ScrollHandle::new(),
                    anchors: Vec::new(),
                    nav: ScrollHandle::new(),
                    pictures: HashMap::new(),
                };
                view.enter(cx);
                view
            });
            (view.into(), focus)
        },
        cx,
    );
}

/// Lo que ocupa una captura: su tamaño, o menos si no cabe a lo ancho. Nunca se agranda.
fn fitted(wide: i32, tall: i32, room: f32) -> (f32, f32) {
    let (wide, tall) = (wide.max(1) as f32, tall.max(1) as f32);
    let scale = (room / wide).clamp(0.05, 1.);
    (wide * scale, tall * scale)
}

/// Una captura lista para pintar.
fn picture(file: &str) -> Option<Arc<RenderImage>> {
    let (_, bytes) = PICTURES.iter().find(|(name, _)| *name == file)?;
    let mut frame = image::load_from_memory(bytes).ok()?.into_rgba8();
    // GPUI espera los canales en orden BGRA.
    for pixel in frame.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(frame)])))
}

impl Manual {
    fn drop_pictures(&mut self, cx: &mut App) {
        for (_, picture) in self.pictures.drain() {
            cx.drop_image(picture, None);
        }
    }

    /// Prepara el capítulo de ahora: sus capturas y los sitios a los que saltar.
    fn enter(&mut self, cx: &mut Context<Self>) {
        self.drop_pictures(cx);
        let Some(chapter) = self.chapters.get(self.at) else {
            return;
        };
        self.anchors = (chapter.blocks.iter())
            .map(|_| ScrollAnchor::for_handle(self.scroll.clone()))
            .collect();
        for block in &chapter.blocks {
            if let Block::Image(file, _) = block
                && let Some(made) = picture(file)
            {
                self.pictures.insert(file, made);
            }
        }
    }

    /// Lo escrito en el buscador cambió.
    fn look(&mut self, cx: &mut Context<Self>) {
        self.hits = search(&self.chapters, &self.field.read(cx).content);
        self.picked = 0;
        self.nav.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    fn searching(&self, cx: &App) -> bool {
        !self.field.read(cx).content.trim().is_empty()
    }

    fn go(&mut self, to: usize, cx: &mut Context<Self>) {
        let to = to.min(self.chapters.len().saturating_sub(1));
        self.mark = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
        if to != self.at {
            self.at = to;
            self.enter(cx);
        }
        if !self.searching(cx) {
            self.nav.scroll_to_item(to);
        }
        cx.notify();
    }

    /// Va a un bloque de un capítulo y lo resalta.
    fn jump(
        &mut self,
        chapter: usize,
        block: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.go(chapter, cx);
        self.open[self.at] = true;
        self.mark = block;
        // Se sube hasta el título del apartado, si está justo encima; lo primero del capítulo
        // ya se ve sin mover nada.
        let blocks = &self.chapters[self.at].blocks;
        let top = block.filter(|i| *i > 0).map(|i| match blocks.get(i - 1) {
            Some(Block::Heading(_)) => i - 1,
            _ => i,
        });
        let Some(anchor) = top.and_then(|i| self.anchors.get(i)).cloned() else {
            return;
        };
        // El capítulo tiene que haberse dibujado una vez para saber dónde está el bloque.
        cx.on_next_frame(window, move |_, window, cx| {
            anchor.scroll_to(window, cx);
            cx.on_next_frame(window, |_, _, cx| cx.notify());
            cx.notify();
        });
    }

    fn open_hit(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(hit) = self.hits.get(i) {
            let (chapter, block) = (hit.chapter, hit.block);
            self.picked = i;
            self.jump(chapter, block, window, cx);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let searching = self.searching(cx);
        let last = self.hits.len().saturating_sub(1);
        match event.keystroke.key.as_str() {
            "escape" if searching => self.field.update(cx, |field, cx| {
                field.sync("".into(), cx);
            }),
            "escape" => crate::overlay::close(cx),
            "up" if searching => self.pick(self.picked.saturating_sub(1), cx),
            "down" if searching => self.pick((self.picked + 1).min(last), cx),
            "enter" if searching => self.open_hit(self.picked, window, cx),
            "up" => self.go(self.at.saturating_sub(1), cx),
            "down" => self.go(self.at + 1, cx),
            "pageup" => self.turn(-0.85, cx),
            "pagedown" => self.turn(0.85, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn pick(&mut self, i: usize, cx: &mut Context<Self>) {
        self.picked = i;
        self.nav.scroll_to_item(i);
        cx.notify();
    }

    /// Pasa página dentro del capítulo.
    fn turn(&mut self, pages: f32, cx: &mut Context<Self>) {
        let mut offset = self.scroll.offset();
        let most = self.scroll.max_offset().y;
        offset.y = (offset.y - self.scroll.bounds().size.height * pages).clamp(-most, px(0.));
        self.scroll.set_offset(offset);
        cx.notify();
    }

    /// El índice: cada capítulo con sus apartados, que se despliegan.
    fn index(&self, narrow: bool, t: &'static Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        (self.chapters.iter().enumerate())
            .map(|(i, chapter)| {
                let on = i == self.at;
                let topics: Vec<(usize, &'static str)> = (chapter.blocks.iter().enumerate())
                    .filter_map(|(b, block)| match block {
                        Block::Heading(title) => Some((b, *title)),
                        _ => None,
                    })
                    .collect();
                let open = self.open[i] && !narrow;
                let row = div()
                    .id(("manual-chapter", i))
                    .role(Role::Tab)
                    .aria_label(SharedString::new_static(chapter.title))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .pl(px(10.))
                    .pr(px(4.))
                    .h(px(31.))
                    .rounded(t.round(7.))
                    .text_size(px(13.))
                    .cursor_pointer()
                    .text_color(if on { t.text } else { t.muted })
                    .when(on, |d| d.bg(t.accent_soft).font_weight(FontWeight::MEDIUM))
                    .when(!on, |d| d.hover(|s| s.bg(t.hover)))
                    .child(ui::icon(
                        chapter_icon(chapter.title),
                        15.,
                        if on { t.accent_text } else { t.faint },
                    ))
                    .when(!narrow, |d| {
                        d.child(div().flex_1().min_w_0().truncate().child(chapter.title))
                    })
                    .when(!narrow && !topics.is_empty(), |d| {
                        d.child(
                            ui::icon_button(
                                ("manual-fold", i),
                                if open {
                                    "chevron-down"
                                } else {
                                    "chevron-right"
                                },
                                if open {
                                    "Plegar los apartados"
                                } else {
                                    "Ver los apartados"
                                },
                                None,
                                t,
                            )
                            .size(px(22.))
                            .on_click(cx.listener(
                                move |view, _, _, cx| {
                                    cx.stop_propagation();
                                    view.open[i] = !view.open[i];
                                    cx.notify();
                                },
                            )),
                        )
                    })
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.open[i] = view.at != i || !view.open[i];
                        view.go(i, cx);
                    }));
                div()
                    .child(row)
                    .when(open, |d| {
                        d.child(
                            div()
                                .ml(px(17.))
                                .my(px(2.))
                                .pl(px(9.))
                                .border_l_1()
                                .border_color(t.line)
                                .children(topics.into_iter().map(|(b, title)| {
                                    let here = on && self.mark == Some(b);
                                    div()
                                        .id(("manual-topic", i * 1000 + b))
                                        .role(Role::Link)
                                        .aria_label(SharedString::new_static(title))
                                        .px(px(8.))
                                        .py(px(4.))
                                        .rounded(t.round(6.))
                                        .text_size(px(12.5))
                                        .cursor_pointer()
                                        .truncate()
                                        .text_color(if here { t.accent_text } else { t.muted })
                                        .hover(|s| s.bg(t.hover))
                                        .child(title)
                                        .on_click(cx.listener(move |view, _, window, cx| {
                                            view.jump(i, Some(b), window, cx)
                                        }))
                                })),
                        )
                    })
                    .into_any_element()
            })
            .collect()
    }

    /// Lo encontrado, en el sitio del índice.
    fn results(&self, t: &'static Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        if self.hits.is_empty() {
            return vec![
                div()
                    .px(px(10.))
                    .py(px(12.))
                    .text_size(px(13.))
                    .text_color(t.muted)
                    .child("El manual no dice nada de eso. Prueba con otra palabra.")
                    .into_any_element(),
            ];
        }
        (self.hits.iter().enumerate())
            .map(|(i, hit)| {
                let chapter = self.chapters[hit.chapter].title;
                div()
                    .id(("manual-hit", i))
                    .role(Role::Link)
                    .aria_label(SharedString::new_static(hit.title))
                    .px(px(10.))
                    .py(px(7.))
                    .mb(px(2.))
                    .rounded(t.round(7.))
                    .cursor_pointer()
                    .when(i == self.picked, |d| d.bg(t.accent_soft))
                    .when(i != self.picked, |d| d.hover(|s| s.bg(t.hover)))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.text)
                            .child(hit.title),
                    )
                    .when(hit.title != chapter, |d| {
                        d.child(
                            div()
                                .truncate()
                                .text_size(px(11.5))
                                .text_color(t.accent_text)
                                .child(chapter),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(17.))
                            .text_color(t.muted)
                            .line_clamp(2)
                            .text_ellipsis()
                            .child(hit.text.clone()),
                    )
                    .on_click(cx.listener(move |view, _, window, cx| view.open_hit(i, window, cx)))
                    .into_any_element()
            })
            .collect()
    }

    /// Un texto con sus enlaces, que se pulsan.
    fn rich(&self, id: usize, text: &str, t: &'static Theme, cx: &Context<Self>) -> AnyElement {
        let mut links = marked(text).2;
        links.retain(|(_, to)| goal(&self.chapters, to).is_some());
        if links.is_empty() {
            return styled(text, t).into_any_element();
        }
        let (ranges, goals): (Vec<_>, Vec<_>) = links
            .into_iter()
            .filter_map(|(range, to)| Some((range, goal(&self.chapters, &to)?)))
            .unzip();
        let view = cx.weak_entity();
        InteractiveText::new(("manual-text", id), styled(text, t))
            .on_click(ranges, move |i, window, cx| match &goals[i] {
                Goal::Web(url) => cx.open_url(url),
                Goal::Here(chapter, block) => {
                    let (chapter, block) = (*chapter, *block);
                    view.update(cx, |view, cx| view.jump(chapter, block, window, cx))
                        .ok();
                }
            })
            .into_any_element()
    }

    /// El capítulo abierto; `room` es el ancho que tiene.
    fn page(&self, room: f32, t: &'static Theme, cx: &Context<Self>) -> Div {
        let Some(chapter) = self.chapters.get(self.at) else {
            return div();
        };
        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .text_size(px(14.))
            .line_height(relative(1.55))
            .text_color(t.muted)
            .child(
                div()
                    .text_size(px(26.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .mb(px(4.))
                    .child(chapter.title),
            );
        for (i, block) in chapter.blocks.iter().enumerate() {
            let shown = match block {
                Block::Heading(title) => div()
                    .mt(px(14.))
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child(*title)
                    .into_any_element(),
                Block::Paragraph(text) => div().child(self.rich(i, text, t, cx)).into_any_element(),
                Block::Item(mark, text) => div()
                    .flex()
                    .gap(px(10.))
                    .pl(px(4.))
                    .child(
                        div()
                            .flex_none()
                            .min_w(px(18.))
                            .text_color(t.accent_text)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(match mark {
                                Some(n) => format!("{n}."),
                                None => "•".to_owned(),
                            }),
                    )
                    .child(div().flex_1().min_w_0().child(self.rich(i, text, t, cx)))
                    .into_any_element(),
                Block::Code(code) => div()
                    .px(px(14.))
                    .py(px(10.))
                    .rounded(t.round(8.))
                    .bg(t.code)
                    .font_family(ui::mono())
                    .text_size(px(12.5))
                    .text_color(t.text)
                    .child(code.clone())
                    .into_any_element(),
                Block::Table(rows) => table(i, rows, t).into_any_element(),
                Block::Image(file, alt) => match self.pictures.get(file) {
                    Some(picture) => {
                        let size = picture.size(0);
                        let (wide, tall) = fitted(size.width.0, size.height.0, room - 2.);
                        div()
                            .id(("manual-picture", i))
                            .role(Role::Image)
                            .aria_label(SharedString::new_static(alt))
                            .flex_none()
                            .w(px(wide + 2.))
                            .h(px(tall + 2.))
                            .rounded(t.round(10.))
                            .border_1()
                            .border_color(t.line)
                            .overflow_hidden()
                            .child(
                                img(picture.clone())
                                    .w(px(wide))
                                    .h(px(tall))
                                    .rounded(t.round(9.)),
                            )
                            .into_any_element()
                    }
                    None => div().into_any_element(),
                },
            };
            let on = self.mark == Some(i) && !matches!(block, Block::Heading(_));
            page = page.child(
                div()
                    .id(("manual-block", i))
                    .anchor_scroll(self.anchors.get(i).cloned())
                    .when(on, |d| {
                        d.bg(t.accent_soft)
                            .rounded(t.round(6.))
                            .mx(px(-8.))
                            .px(px(8.))
                    })
                    .child(shown),
            );
        }
        page.child(div().h(px(24.)))
    }
}

fn table(id: usize, rows: &[Vec<String>], t: &'static Theme) -> Stateful<Div> {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    div()
        .id(("manual-table", id))
        .rounded(t.round(8.))
        .border_1()
        .border_color(t.line)
        .overflow_hidden()
        .text_size(px(13.))
        .children(rows.iter().enumerate().map(|(r, row)| {
            div()
                .flex()
                .when(r == 0, |d| d.bg(t.raised).text_color(t.text))
                .when(r > 0, |d| d.border_t_1().border_color(t.line))
                .children((0..columns).map(|c| {
                    let text = row.get(c).map(String::as_str).unwrap_or("");
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(12.))
                        .py(px(7.))
                        .when(r == 0, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .child(styled(text, t))
                }))
        }))
}

impl Render for Manual {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        let view = window.viewport_size();
        let (width, height) = (
            ui::fit(f32::from(view.width), 980.),
            ui::fit(f32::from(view.height), 680.),
        );
        let narrow = width < 640.;
        let (index, edge) = if narrow { (56., 22.) } else { (268., 40.) };
        // El borde de la tarjeta se queda con un punto a cada lado.
        let room = width - 2. - index - 2. * edge;
        let at = self.at;
        let total = self.chapters.len();
        let searching = self.searching(cx) && !narrow;
        let listed = match searching {
            true => self.results(t, cx),
            false => self.index(narrow, t, cx),
        };
        let nav = div()
            .id("manual-nav")
            .flex_none()
            .w(px(index))
            .h_full()
            .flex()
            .flex_col()
            .bg(t.side)
            .rounded_l(t.round(24.))
            .border_r_1()
            .border_color(t.line)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(16.))
                    .pt(px(20.))
                    .pb(px(14.))
                    .child(
                        div()
                            .flex_none()
                            .size(px(28.))
                            .rounded(t.round(8.))
                            .bg(t.accent_soft)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ui::icon("book", 16., t.accent_text)),
                    )
                    .when(!narrow, |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text)
                                        .child("Manual de usuario"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(t.faint)
                                        .child(format!("{total} capítulos")),
                                ),
                        )
                    }),
            )
            .when(!narrow, |d| {
                d.child(
                    div()
                        .flex_none()
                        .mx(px(10.))
                        .mb(px(8.))
                        .h(px(32.))
                        .px(px(9.))
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .rounded(t.round(7.))
                        .bg(t.hover)
                        .child(ui::icon("search", 14., t.muted))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(13.))
                                .child(self.field.clone()),
                        )
                        .when(searching, |d| {
                            d.child(
                                ui::icon_button("manual-clear", "close", "Borrar", None, t)
                                    .size(px(20.))
                                    .on_click(cx.listener(|view, _, _, cx| {
                                        view.field
                                            .update(cx, |field, cx| field.sync("".into(), cx));
                                    })),
                            )
                        }),
                )
            })
            .child(
                div()
                    .id("manual-chapters")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.nav)
                    .px(px(8.))
                    .pb(px(12.))
                    .children(listed),
            );
        let foot = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(24.))
            .py(px(12.))
            .border_t_1()
            .border_color(t.line)
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(t.faint)
                    .child(format!("{} de {total}", at + 1)),
            )
            .child(div().flex_1())
            .when(at > 0, |d| {
                d.child(
                    ui::button("manual-back", "Anterior", ui::Kind::Plain, true, t)
                        .on_click(cx.listener(move |view, _, _, cx| view.go(at - 1, cx))),
                )
            })
            .when(at + 1 < total, |d| {
                d.child(
                    ui::button("manual-next", "Siguiente", ui::Kind::Primary, true, t)
                        .on_click(cx.listener(move |view, _, _, cx| view.go(at + 1, cx))),
                )
            });
        let content = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("manual-page")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px(px(edge))
                    .pt(px(32.))
                    .child(motion::rise(
                        ("manual-at", at),
                        200,
                        6.,
                        self.page(room, t, cx),
                    )),
            )
            .child(foot);
        ui::float_card(t)
            .id("manual")
            .role(Role::Dialog)
            .aria_label("Manual de usuario")
            .w(px(width))
            .h(px(height))
            .overflow_hidden()
            .flex()
            .capture_key_down(cx.listener(|view, event, window, cx| view.key(event, window, cx)))
            .child(nav)
            .child(content)
            .child(
                div().absolute().top(px(12.)).right(px(12.)).child(
                    ui::icon_button("manual-close", "close", "Cerrar el manual", None, t)
                        .on_click(|_, _, cx| crate::overlay::close(cx)),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Block, Goal, PICTURES, Span, TEXT, chapter_icon, chapters, fitted, goal, inline, keys,
        marked, picture, search,
    };

    #[test]
    fn the_guide_splits_into_chapters_with_content() {
        let all = chapters(TEXT);
        assert!(all.len() > 10);
        assert_eq!(all[0].title, "Primeros pasos");
        assert!(all.iter().all(|c| !c.blocks.is_empty()), "capítulo vacío");
        for title in [
            "Vista avanzada",
            "Papelera de Drasil",
            "Cambios de la IA",
            "Atajos",
        ] {
            assert!(all.iter().any(|c| c.title == title), "falta {title}");
        }
    }

    #[test]
    fn blocks_are_read_by_kind() {
        let text = "# Doc\n\n[← Volver](README.md)\n\n## Uno\n\nPrimera línea\nsigue aquí.\n\n\
                    ### Sub\n\n- viñeta\n  con continuación\n2. numerada\n\n\
                    | A | B |\n| --- | :-: |\n| `[[x\\|y]]` | dos |\n\n```\nlet a = 1;\n```\n## Dos\ntexto";
        let all = chapters(text);
        assert_eq!(all.len(), 2);
        assert_eq!(
            all[0].blocks,
            vec![
                Block::Paragraph("Primera línea sigue aquí.".into()),
                Block::Heading("Sub"),
                Block::Item(None, "viñeta con continuación".into()),
                Block::Item(Some(2), "numerada".into()),
                Block::Table(vec![
                    vec!["A".into(), "B".into()],
                    vec!["`[[x|y]]`".into(), "dos".into()],
                ]),
                Block::Code("let a = 1;".into()),
            ]
        );
        assert_eq!(all[1].blocks, vec![Block::Paragraph("texto".into())]);
    }

    #[test]
    fn inline_marks_are_removed_and_located() {
        let (text, spans) = inline("Pulsa **Nueva hoja** y `⌘N`, mira [Bases](bases.md).");
        let key = keys("⌘N", cfg!(target_os = "macos"));
        assert_eq!(text, format!("Pulsa Nueva hoja y {key}, mira Bases."));
        let got: Vec<_> = spans.iter().map(|(r, s)| (&text[r.clone()], *s)).collect();
        assert_eq!(
            got,
            vec![
                ("Nueva hoja", Span::Bold),
                (&*key, Span::Code),
                ("Bases", Span::Link)
            ]
        );
        // Lo que no cierra se deja tal cual, y los enlaces internos [[…]] no son enlaces web.
        assert_eq!(inline("2 ** 3 y `suelto").0, "2 ** 3 y `suelto");
        assert_eq!(inline("[[Hoja]] y [a](b)").0, "[[Hoja]] y a");
        assert_eq!(inline("").0, "");
        // Con varios acentos, los de dentro son texto.
        let (text, spans) = inline("Un ```` ```mermaid ````, y `otro`");
        assert_eq!(text, "Un ```mermaid, y otro");
        let got: Vec<_> = spans.iter().map(|(r, _)| &text[r.clone()]).collect();
        assert_eq!(got, ["```mermaid", "otro"]);
    }

    #[test]
    fn shortcuts_are_written_with_the_keys_of_each_system() {
        let other = |text| keys(text, false).into_owned();
        assert_eq!(other("`⌘⇧N` y ⌥⇧↓"), "`Ctrl+Mayús+N` y Alt+Mayús+↓");
        assert_eq!(
            other("**Configuración** (⌘,)"),
            "**Configuración** (Ctrl+,)"
        );
        assert_eq!(
            other("⌘ + clic, o pulsas ⌘."),
            "Ctrl + clic, o pulsas Ctrl."
        );
        assert_eq!(keys("⌘N", true), "⌘N");
    }

    #[test]
    fn what_testers_looked_for_is_found() {
        let all = chapters(TEXT);
        for (query, title) in [
            ("kanban", "Kanban"),
            ("KANBAN hoja", "Kanban"),
            ("borrar carpeta", "Carpetas"),
            ("microfono", "Grabar audio"),
            ("pegar imagen", "Imágenes"),
            ("bases", "Bases"),
            ("eliminando carpetas", "Carpetas"),
        ] {
            let hits = search(&all, query);
            let near = |t: &str| {
                hits.iter()
                    .take(4)
                    .any(|h| h.title.contains(t) || all[h.chapter].title.contains(t))
            };
            assert!(near(title), "{query}: {hits:#?}");
            for hit in &hits {
                assert!(hit.block.is_none_or(|b| b < all[hit.chapter].blocks.len()));
            }
        }
        assert!(search(&all, "   ").is_empty());
        assert!(search(&all, "zzzyx").is_empty());
    }

    #[test]
    fn the_guide_has_no_loose_marks_nor_dead_links() {
        let all = chapters(TEXT);
        let mut texts: Vec<&str> = Vec::new();
        for block in all.iter().flat_map(|c| &c.blocks) {
            match block {
                Block::Paragraph(text) | Block::Item(_, text) => texts.push(text),
                Block::Table(rows) => {
                    let cells = rows.iter().flatten();
                    texts.extend(cells.map(|cell| {
                        assert!(marked(cell).2.is_empty(), "enlace en una tabla: {cell}");
                        cell.as_str()
                    }));
                }
                _ => {}
            }
        }
        for source in texts {
            let (text, spans, links) = marked(source);
            for (_, to) in links {
                assert!(goal(&all, &to).is_some(), "{to} no lleva a ningún sitio");
            }
            let mut rest = text.clone();
            for (range, span) in spans.iter().rev() {
                if *span == Span::Code {
                    rest.replace_range(range.clone(), "");
                }
            }
            for mark in ["`", "**", "](", " *", "Windows y Linux)"] {
                assert!(!rest.contains(mark), "«{mark}» suelto en: {text}");
            }
        }
        for name in ["memoria.md", "tipos.md", "bases.md"] {
            let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs");
            assert!(docs.join(name).exists());
        }
        assert_eq!(goal(&all, "#no-existe"), None);
        assert!(matches!(
            goal(&all, "#las-vistas"),
            Some(Goal::Here(_, Some(_)))
        ));
    }

    #[test]
    fn a_picture_keeps_its_shape_and_is_never_enlarged() {
        assert_eq!(fitted(300, 600, 628.), (300., 600.));
        assert_eq!(fitted(1000, 250, 500.), (500., 125.));
        assert_eq!(fitted(0, 0, 500.), (1., 1.));
    }

    #[test]
    fn every_picture_of_the_guide_is_inside_the_app() {
        let mut used = Vec::new();
        for block in chapters(TEXT).iter().flat_map(|c| &c.blocks) {
            if let Block::Image(file, alt) = block {
                assert!(picture(file).is_some(), "falta {file}");
                assert!(!alt.is_empty(), "{file} no dice qué enseña");
                used.push(*file);
            }
        }
        // Y ninguna de más, ni una que pese.
        for (file, bytes) in PICTURES {
            assert!(used.contains(file), "{file} no sale en la guía");
            assert!(bytes.len() < 120_000, "{file}: {} bytes", bytes.len());
        }
    }

    #[test]
    fn every_chapter_has_an_icon_that_exists() {
        for chapter in chapters(TEXT) {
            let icon = chapter_icon(chapter.title);
            assert!(crate::assets::exists(icon), "{icon}");
        }
    }
}

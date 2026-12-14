use super::*;
use crate::{motion, theme::Theme, ui};
use gpui::{
    Corners, FontStyle, FontWeight, HighlightStyle, ScrollHandle, StyledText, TextLayout, canvas,
};
use gpui::{StrikethroughStyle, transparent_black};
use pulldown_cmark::{CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};
use std::{
    cell::Cell,
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

const LINE: f32 = 27.;
const CODE: f32 = 21.;
const BLANK: f32 = 20.;
const CARET: f32 = 20.;
/// Tamaño e interlineado de cada nivel de encabezado.
const HEADINGS: [(f32, f32); 6] = [
    (28., 38.),
    (22., 31.),
    (18.5, 28.),
    (16.5, 27.),
    (15.5, 27.),
    (15., 27.),
];

pub(super) struct Body {
    pieces: Vec<Piece>,
    parsed: Option<(SharedString, Rc<Vec<Block>>)>,
    previews: HashMap<String, Preview>,
    // Los estilos en caché llevan colores: se descartan al cambiar de tema.
    theme: &'static Theme,
    caret: Cell<Option<Glide>>,
    scroll: ScrollHandle,
    highlight: Option<(Range<usize>, Instant, SharedString)>,
    pub(super) reveal: bool,
}

struct Piece {
    layout: TextLayout,
    height: Pixels,
    range: Range<usize>,
    // Byte offsets in rendered text map back to the unmodified Markdown.
    source: Rc<Vec<usize>>,
}

/// Viaje del cursor entre dos posiciones del texto.
#[derive(Clone, Copy)]
struct Glide {
    from: Point<Pixels>,
    to: Point<Pixels>,
    start: Instant,
}

impl Glide {
    const TIME: Duration = Duration::from_millis(85);

    fn now(&self) -> Point<Pixels> {
        let p = motion::ease(self.start.elapsed().as_secs_f32() / Self::TIME.as_secs_f32());
        self.from + (self.to - self.from) * p
    }
}

impl Body {
    /// Dónde pintar el cursor en este cuadro. Se mide respecto al texto, así que
    /// desplazar el documento no lo hace viajar.
    fn glide(&self, to: Point<Pixels>, window: &mut Window, cx: &App) -> Point<Pixels> {
        let glide = match self.caret.get() {
            Some(glide) if glide.to == to => glide,
            Some(glide) if !cx.reduce_motion() => Glide {
                from: glide.now(),
                to,
                start: Instant::now(),
            },
            _ => Glide {
                from: to,
                to,
                start: Instant::now(),
            },
        };
        self.caret.set(Some(glide));
        if glide.from != glide.to && glide.start.elapsed() < Glide::TIME {
            window.request_animation_frame();
        }
        glide.now()
    }

    pub(super) fn index(&self, pos: Point<Pixels>) -> usize {
        let Some(piece) = self.pieces.iter().min_by_key(|piece| {
            let b = piece.layout.bounds();
            let dx = (b.left() - pos.x).max(pos.x - b.right()).max(px(0.));
            let dy = (b.top() - pos.y).max(pos.y - b.bottom()).max(px(0.));
            // La fila manda: un margen lateral nunca debe ganar a la línea vecina.
            dy * 16. + dx
        }) else {
            return 0;
        };
        let index = piece.layout.index_for_position(pos).unwrap_or_else(|i| i);
        if piece.source.is_empty() {
            return (piece.range.start + index).min(piece.range.end);
        }
        piece
            .source
            .get(index)
            .map_or(piece.range.end, |offset| piece.range.start + offset)
    }

    fn piece_at(&self, index: usize) -> Option<&Piece> {
        self.pieces
            .iter()
            .find(|p| index >= p.range.start && index <= p.range.end)
    }

    pub(super) fn position(&self, index: usize) -> Option<Point<Pixels>> {
        let piece = self.piece_at(index)?;
        let offset = if piece.source.is_empty() {
            index - piece.range.start
        } else {
            piece
                .source
                .partition_point(|i| *i < index - piece.range.start)
        };
        piece.layout.position_for_index(offset)
    }
}

#[derive(Default, Clone)]
struct Preview {
    text: String,
    source: Rc<Vec<usize>>,
    styles: Vec<(Range<usize>, HighlightStyle)>,
    mono: Vec<Range<usize>>,
}

impl Preview {
    fn push(&mut self, text: &str, start: usize, style: HighlightStyle) {
        let from = self.text.len();
        self.text.push_str(text);
        Rc::make_mut(&mut self.source).extend(start..start + text.len());
        self.styles.push((from..self.text.len(), style));
    }

    fn break_line(&mut self, start: usize, style: HighlightStyle) {
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.push("\n", start, style);
        }
    }

    fn trim_end(&mut self) {
        while self.text.ends_with('\n') {
            self.text.pop();
            Rc::make_mut(&mut self.source).pop();
        }
        let len = self.text.len();
        self.styles.retain_mut(|(range, _)| {
            range.end = range.end.min(len);
            range.start < range.end
        });
    }
}

fn inline(raw: &str, offset: usize, t: &Theme) -> Preview {
    let mut out = Preview::default();
    let mut style = HighlightStyle::default();
    let mut stack = Vec::new();
    for (event, span) in Parser::new_ext(raw, Options::ENABLE_STRIKETHROUGH).into_offset_iter() {
        let start = offset + span.start;
        match event {
            Event::Start(tag) => {
                stack.push(style);
                match tag {
                    Tag::Strong => style.font_weight = Some(FontWeight::BOLD),
                    Tag::Emphasis => style.font_style = Some(FontStyle::Italic),
                    Tag::Strikethrough => {
                        style.strikethrough = Some(StrikethroughStyle {
                            thickness: px(1.),
                            color: None,
                        });
                        style.color = Some(t.muted);
                    }
                    Tag::Link { link_type, .. } if link_type != LinkType::Email => {
                        style.color = Some(t.accent_text);
                        style.underline = Some(UnderlineStyle {
                            thickness: px(1.),
                            color: Some(t.accent_text.opacity(0.5)),
                            wavy: false,
                        });
                    }
                    Tag::Item => {
                        out.break_line(start, style);
                        let marker = raw[span.clone()].split_whitespace().next().unwrap_or("-");
                        if marker.ends_with('.') || marker.ends_with(')') {
                            out.push(marker, start, style);
                        } else {
                            out.push("•", start, style);
                        }
                        out.push(" ", start, style);
                    }
                    Tag::Paragraph => {
                        if !matches!(out.text.chars().last(), Some(' ')) {
                            out.break_line(start, style);
                        }
                    }
                    Tag::Heading { .. } | Tag::List(_) | Tag::CodeBlock(_) | Tag::BlockQuote(_) => {
                    }
                    _ => return Preview::default(),
                }
            }
            Event::End(_) => style = stack.pop().unwrap_or_default(),
            Event::Text(_) => out.push(&raw[span], start, style),
            Event::Code(_) => {
                let token = &raw[span];
                let count = token.bytes().take_while(|c| *c == b'`').count();
                if count * 2 > token.len() {
                    return Preview::default();
                }
                let mut code = style;
                code.background_color = Some(t.active);
                let from = out.text.len();
                out.push(&token[count..token.len() - count], start + count, code);
                out.mono.push(from..out.text.len());
            }
            Event::SoftBreak | Event::HardBreak => out.push("\n", start, style),
            _ => return Preview::default(),
        }
    }
    out.trim_end();
    out
}

enum Marker {
    Bullet,
    Number(String),
    /// Casilla y posición del carácter que la marca.
    Task(bool, usize),
}

struct Item {
    depth: usize,
    marker: Marker,
    content: usize,
}

#[derive(Default)]
struct Block {
    range: Range<usize>,
    heading: usize,
    code: bool,
    fenced: bool,
    quote: bool,
    rule: bool,
    item: Option<Item>,
    rows: Vec<Vec<Range<usize>>>,
    literal: bool,
}

// Accept compact ATX headings in ordinary paragraphs only. Keep the original
// byte ranges so editing, copying and saving never insert a synthetic space.
fn compact_level(line: &str) -> Option<usize> {
    let level = line.bytes().take_while(|&b| b == b'#').count();
    ((1..=6).contains(&level) && line[level..].starts_with(|c: char| !c.is_whitespace()))
        .then_some(level)
}

fn paragraph_lines(result: &mut Vec<Block>, text: &str, range: Range<usize>) {
    let mut start = range.start;
    let mut at = start;
    for line in text[range.clone()].split_inclusive('\n') {
        let next = at + line.len();
        if let Some(level) = compact_level(line) {
            if start < at {
                let end = start + text[start..at].trim_end_matches(['\r', '\n']).len();
                result.push(Block {
                    range: start..end,
                    ..Default::default()
                });
            }
            let end = at + line.trim_end_matches(['\r', '\n']).len();
            result.push(Block {
                range: at..end,
                heading: level,
                ..Default::default()
            });
            start = next;
        }
        at = next;
    }
    if start < range.end {
        result.push(Block {
            range: start..range.end,
            ..Default::default()
        });
    }
}

impl Block {
    fn display_range(&self, text: &str, active: bool) -> Range<usize> {
        let mut range = self.range.clone();
        if active {
            return range;
        }
        if self.heading > 0 && compact_level(&text[range.clone()]) == Some(self.heading) {
            range.start += self.heading;
        }
        if let Some(item) = &self.item {
            range.start = item.content.min(range.end);
        }
        range
    }
}

/// Final de la línea que contiene `at`, sin su salto.
fn line_end(text: &str, at: usize) -> usize {
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
    if end > at && text[..end].ends_with('\r') {
        end - 1
    } else {
        end
    }
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |i| i + 1)
}

/// Reúne los bloques en orden. Entre dos consecutivos queda un solo salto de
/// línea, de modo que el cursor siempre cae dentro de alguno.
struct Blocks<'a> {
    text: &'a str,
    list: Vec<Block>,
    end: Option<usize>,
}

impl Blocks<'_> {
    fn next_start(&self) -> usize {
        let Some(end) = self.end else { return 0 };
        let rest = &self.text[end..];
        end + if rest.starts_with("\r\n") {
            2
        } else if rest.starts_with('\n') {
            1
        } else {
            0
        }
    }

    fn fill(&mut self, until: usize) {
        let from = self.next_start();
        if from < until {
            let mut at = from;
            for line in self.text[from..until].split_inclusive('\n') {
                let end = at + line.trim_end_matches(['\r', '\n']).len();
                self.list.push(Block {
                    range: at..end,
                    literal: true,
                    ..Default::default()
                });
                self.end = Some(end);
                at += line.len();
            }
        }
    }

    fn push(&mut self, mut block: Block) {
        let from = self.next_start();
        let line = line_start(self.text, block.range.start).max(from);
        if self.text[line..block.range.start].trim().is_empty() {
            block.range.start = line;
        }
        self.fill(block.range.start);
        self.end = Some(block.range.end);
        if !block.literal
            && block.heading == 0
            && !block.code
            && !block.quote
            && !block.rule
            && block.item.is_none()
            && block.rows.is_empty()
            && self.text[block.range.clone()].contains('#')
        {
            paragraph_lines(&mut self.list, self.text, block.range);
        } else {
            self.list.push(block);
        }
    }

    /// Cada elemento es un bloque: al editar uno, los demás conservan su aspecto.
    fn push_list<'t>(
        &mut self,
        events: &mut impl Iterator<Item = (Event<'t>, Range<usize>)>,
        first: Option<u64>,
    ) {
        let mut lists = vec![first];
        let mut open: Option<(Range<usize>, Item)> = None;
        for (event, mut span) in events.by_ref() {
            // Con sangría de tabulador, la sublista llega incluyendo el salto anterior.
            if matches!(event, Event::Start(Tag::Item | Tag::List(_))) {
                let raw = &self.text[span.clone()];
                span.start += raw.len() - raw.trim_start().len();
            }
            match event {
                Event::Start(Tag::Item) => {
                    let marker = match lists.last_mut() {
                        Some(Some(number)) => {
                            let text = format!("{number}.");
                            *number += 1;
                            Marker::Number(text)
                        }
                        _ => Marker::Bullet,
                    };
                    let raw = &self.text[span.start..line_end(self.text, span.start)];
                    let width = raw.find(char::is_whitespace).unwrap_or(raw.len());
                    let content =
                        span.start + width + (raw[width..].len() - raw[width..].trim_start().len());
                    open = Some((
                        span,
                        Item {
                            depth: lists.len() - 1,
                            marker,
                            content,
                        },
                    ));
                }
                Event::TaskListMarker(done) => {
                    if let Some((_, item)) = &mut open {
                        item.marker = Marker::Task(done, span.start + 1);
                        item.content =
                            span.end + usize::from(self.text[span.end..].starts_with(' '));
                    }
                }
                Event::Start(Tag::List(first)) => {
                    self.close_item(&mut open, Some(span.start));
                    lists.push(first);
                }
                Event::End(TagEnd::Item) => self.close_item(&mut open, None),
                Event::End(TagEnd::List(_)) => {
                    lists.pop();
                    if lists.is_empty() {
                        break;
                    }
                }
                _ => {}
            }
        }
    }

    fn close_item(&mut self, open: &mut Option<(Range<usize>, Item)>, nested: Option<usize>) {
        let Some((span, item)) = open.take() else {
            return;
        };
        let stop = nested.map_or(span.end, |at| line_start(self.text, at).max(span.start));
        let trimmed = span.start + self.text[span.start..stop].trim_end().len();
        let mut end = line_end(self.text, trimmed);
        if let Some(at) = nested
            && end > at
        {
            end = at;
        }
        self.push(Block {
            range: span.start..end,
            item: Some(item),
            ..Default::default()
        });
    }
}

fn blocks(text: &str) -> Vec<Block> {
    let mut out = Blocks {
        text,
        list: vec![],
        end: None,
    };
    let options = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    let mut parser = Parser::new_ext(text, options).into_offset_iter();
    let mut seen = 0;
    while let Some((event, span)) = parser.next() {
        if span.start < seen {
            continue;
        }
        let mut block = Block::default();
        match event {
            Event::Rule => block.rule = true,
            Event::Start(Tag::List(first)) => {
                out.push_list(&mut parser, first);
                seen = span.end.max(out.end.unwrap_or(0));
                continue;
            }
            Event::Start(Tag::Heading { level, .. }) => block.heading = level as usize,
            Event::Start(Tag::CodeBlock(kind)) => {
                block.code = true;
                if let CodeBlockKind::Fenced(_) = kind {
                    block.fenced = true;
                    let raw = text[span.clone()].trim();
                    let fence = raw.chars().next().unwrap_or('`');
                    let count = raw.chars().take_while(|c| *c == fence).count();
                    block.literal = !raw.lines().skip(1).any(|line| {
                        let line = line.trim();
                        line.len() >= count && line.chars().all(|c| c == fence)
                    });
                }
            }
            Event::Start(Tag::Table(_)) => {
                for (event, cell) in parser.by_ref() {
                    match event {
                        Event::Start(Tag::TableHead | Tag::TableRow) => block.rows.push(vec![]),
                        Event::Start(Tag::TableCell) => {
                            if let Some(row) = block.rows.last_mut() {
                                row.push(cell)
                            }
                        }
                        Event::End(TagEnd::Table) => break,
                        _ => {}
                    }
                }
            }
            Event::Start(Tag::BlockQuote(_)) => block.quote = true,
            Event::Start(Tag::Paragraph) => {}
            Event::Start(_) => block.literal = true,
            _ => continue,
        }
        let trimmed = span.start + text[span.clone()].trim_end_matches(['\r', '\n']).len();
        block.range = span.start..line_end(text, trimmed);
        seen = span.end.max(block.range.end);
        out.push(block);
    }
    out.fill(text.len());
    if text.is_empty() || text.ends_with('\n') {
        out.list.push(Block {
            range: text.len()..text.len(),
            literal: true,
            ..Default::default()
        });
    }
    out.list
}

/// Prefijo que hereda la línea siguiente al pulsar Intro dentro de una lista o cita.
/// `None` si la línea no es de lista; cadena vacía si el elemento estaba vacío.
pub(super) fn continuation(line: &str) -> Option<String> {
    let indent = &line[..line.len() - line.trim_start().len()];
    let body = &line[indent.len()..];
    let (marker, rest) = if let Some(rest) = body.strip_prefix("> ") {
        ("> ".to_owned(), rest)
    } else if body.starts_with(['-', '*', '+']) && body[1..].starts_with(' ') {
        (body[..2].to_owned(), &body[2..])
    } else {
        let digits = body.bytes().take_while(u8::is_ascii_digit).count();
        let tail = &body[digits..];
        if digits == 0 || digits > 9 || !(tail.starts_with(". ") || tail.starts_with(") ")) {
            return None;
        }
        let next = body[..digits].parse::<u64>().ok()? + 1;
        (format!("{next}{}", &tail[..2]), &tail[2..])
    };
    let task = ["[ ] ", "[x] ", "[X] "]
        .iter()
        .any(|task| rest.starts_with(task));
    let rest = if task { &rest[4..] } else { rest };
    if rest.trim().is_empty() {
        return Some(String::new());
    }
    Some(format!(
        "{indent}{marker}{}",
        if task { "[ ] " } else { "" }
    ))
}

impl TextInput {
    #[cfg(all(test, any(target_os = "linux", target_os = "windows")))]
    pub fn highlighted_text(&self) -> Option<&str> {
        self.content
            .get(self.body.as_ref()?.highlight.as_ref()?.0.clone())
    }

    pub fn highlight_fragment(&mut self, range: Range<usize>, w: &Window, cx: &mut Context<Self>) {
        self.move_to(range.start, w, cx);
        let started = Instant::now();
        self.body.as_mut().unwrap().highlight = Some((range, started, self.content.clone()));
        let timer = cx.background_executor().timer(Duration::from_secs(3));
        cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |input, cx| {
                if let Some(body) = &mut input.body
                    && body.highlight.as_ref().is_some_and(|h| h.1 == started)
                {
                    body.highlight = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn markdown(content: SharedString, scroll: ScrollHandle, cx: &mut Context<Self>) -> Self {
        let mut input = new(cx);
        input.content = content;
        input.selected_range = 0..0;
        input.placeholder = "Escribe aquí. Markdown se formatea solo.".into();
        input.body = Some(Body {
            pieces: vec![],
            parsed: None,
            previews: HashMap::new(),
            theme: theme::of(cx),
            caret: Cell::new(None),
            scroll,
            highlight: None,
            reveal: false,
        });
        input
    }

    pub fn sync(&mut self, content: SharedString, cx: &mut Context<Self>) {
        if self.content == content {
            return;
        }
        for index in [&mut self.selected_range.start, &mut self.selected_range.end] {
            *index = content.floor_char_boundary((*index).min(content.len()));
        }
        self.content = content;
        self.marked_range = None;
        cx.notify();
    }

    /// Destino del enlace que hay en `offset`, si es una dirección que se pueda abrir.
    pub(super) fn link_at(&self, offset: usize) -> Option<String> {
        Parser::new(&self.content)
            .into_offset_iter()
            .find_map(|(event, span)| match event {
                Event::Start(Tag::Link { dest_url, .. }) if span.contains(&offset) => {
                    ["https://", "http://", "mailto:"]
                        .iter()
                        .any(|scheme| dest_url.starts_with(scheme))
                        .then(|| dest_url.to_string())
                }
                _ => None,
            })
    }

    fn toggle_task(&mut self, at: usize, cx: &mut Context<Self>) {
        let next = match self.content.get(at..at + 1) {
            Some(" ") => "x",
            Some("x" | "X") => " ",
            _ => return,
        };
        self.snapshot(false);
        self.splice(&(at..at + 1), next);
        cx.emit(Edited);
        cx.notify();
    }

    fn new_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cursor = self.cursor_offset();
        let start = line_start(&self.content, cursor);
        let line = &self.content[start..cursor];
        let prefix = if self.selected_range.is_empty() {
            continuation(line)
        } else {
            None
        };
        match prefix {
            // Un segundo Intro sobre un elemento vacío termina la lista.
            Some(prefix) if prefix.is_empty() => {
                self.selected_range = start..cursor;
                self.replace_text_in_range(None, "", window, cx);
            }
            Some(prefix) => self.replace_text_in_range(None, &format!("\n{prefix}"), window, cx),
            None => self.replace_text_in_range(None, "\n", window, cx),
        }
    }

    fn indent(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let cursor = self.cursor_offset();
        let start = line_start(&self.content, cursor);
        let line = &self.content[start..line_end(&self.content, start)];
        if back {
            let spaces = line.bytes().take(2).take_while(|b| *b == b' ').count();
            if spaces > 0 {
                self.snapshot(false);
                self.splice(&(start..start + spaces), "");
                self.move_to(cursor.saturating_sub(spaces).max(start), window, cx);
                cx.emit(Edited);
            }
        } else if continuation(line).is_some() {
            self.snapshot(false);
            self.splice(&(start..start), "  ");
            self.move_to(cursor + 2, window, cx);
            cx.emit(Edited);
        } else {
            self.replace_text_in_range(None, "  ", window, cx);
        }
    }

    pub(super) fn body_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        let held = &key.modifiers;
        if held.platform || held.control || held.alt {
            return;
        }
        match key.key.as_str() {
            "enter" => self.new_line(window, cx),
            "tab" => self.indent(held.shift, window, cx),
            "up" | "down" => {
                let up = key.key == "up";
                let body = self.body.as_ref().unwrap();
                let cursor = self.cursor_offset();
                let Some(pos) = body.position(cursor) else {
                    return;
                };
                let height = body.piece_at(cursor).map_or(px(LINE), |p| p.height);
                // Los bloques llevan márgenes: avanza hasta dar con otra línea.
                let index = [4., 14., 28., 48.].into_iter().find_map(|step| {
                    let mut next = pos;
                    next.y += if up { px(-step) } else { height + px(step) };
                    let index = self.index_for_mouse_position(next);
                    let moved = body
                        .position(index)
                        .is_some_and(|p| if up { p.y < pos.y } else { p.y > pos.y });
                    moved.then_some(index)
                });
                let index = index.unwrap_or(if up { 0 } else { self.content.len() });
                if held.shift {
                    self.select_to(index, window, cx)
                } else {
                    self.move_to(index, window, cx)
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        window.prevent_default();
    }

    pub(super) fn render_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let t = theme::of(cx);
        let focused = self.focus_handle.is_focused(window);
        let cursor = self.cursor_offset();
        let mut pieces = Vec::new();
        let mut body = div()
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .line_height(px(LINE))
            .text_size(px(16.));
        // Keep source offsets tied to the exact text used for this frame.
        let state = self.body.as_mut().unwrap();
        if !std::ptr::eq(state.theme, t) {
            state.theme = t;
            state.previews.clear();
        }
        if state
            .parsed
            .as_ref()
            .is_none_or(|(text, _)| text != &self.content)
        {
            let parsed = blocks(&self.content);
            let mut retained = HashMap::new();
            for block in &parsed {
                let shown = block.display_range(&self.content, false);
                for range in std::iter::once(&shown).chain(block.rows.iter().flatten()) {
                    if let Some(entry) = state.previews.remove_entry(&self.content[range.clone()]) {
                        retained.insert(entry.0, entry.1);
                    }
                }
            }
            state.previews = retained;
            state.parsed = Some((self.content.clone(), Rc::new(parsed)));
        }
        if state
            .highlight
            .as_ref()
            .is_some_and(|h| h.2 != self.content)
        {
            state.highlight = None;
        }
        let highlight = state.highlight.as_ref().map(|h| h.0.clone());
        let parsed = state.parsed.as_ref().unwrap().1.clone();
        for (index, block) in parsed.iter().enumerate() {
            let start = block.range.start;
            let active = highlight
                .as_ref()
                .is_some_and(|h| h.start < block.range.end && h.end > start)
                || focused
                    && self.selected_range.end >= start
                    && self.selected_range.start <= block.range.end;
            let first_piece = pieces.len();
            let blank = block.literal && self.content[block.range.clone()].trim().is_empty();
            let height = if blank {
                BLANK
            } else if block.code {
                CODE
            } else if block.heading > 0 {
                HEADINGS[block.heading - 1].1
            } else {
                LINE
            };
            let mut row = div()
                .min_h(px(height))
                .flex_none()
                .w_full()
                .line_height(px(height));
            if block.heading > 0 {
                row = row
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(HEADINGS[block.heading - 1].0))
                    .when(index > 0, |d| d.pt(px(8.)));
            }
            if block.code {
                // La vista oculta las vallas, pero conserva su alto: entrar no mueve el texto.
                row = row
                    .bg(t.code)
                    .font_family(ui::mono())
                    .text_size(px(13.5))
                    .px(px(14.))
                    .py(px(if block.fenced && !block.literal && !active {
                        CODE
                    } else {
                        0.
                    } + 6.))
                    .rounded_lg();
            }
            if block.quote && !active {
                row = row
                    .border_l_1()
                    .border_color(t.line_strong)
                    .pl(px(16.))
                    .text_color(t.muted);
            }
            if block.rule && !active {
                row = row.relative().text_color(transparent_black()).child(
                    div()
                        .absolute()
                        .top(px(LINE / 2.))
                        .left_0()
                        .w_full()
                        .h(px(1.))
                        .bg(t.line_strong),
                );
            }
            if !active && !block.rows.is_empty() {
                let mut table = div()
                    .flex()
                    .flex_col()
                    .rounded_lg()
                    .border_1()
                    .border_color(t.line)
                    .overflow_hidden()
                    .text_size(px(14.5));
                for (i, cells) in block.rows.iter().enumerate() {
                    let mut line = div().flex().map(|d| {
                        if i == 0 {
                            d.bg(t.code).font_weight(FontWeight::SEMIBOLD)
                        } else {
                            d.border_t_1().border_color(t.line)
                        }
                    });
                    for cell in cells {
                        let piece = self.piece(cell.clone(), false, height, t, &mut pieces);
                        line = line
                            .child(div().flex_1().min_w_0().px(px(12.)).py(px(5.)).child(piece));
                    }
                    table = table.child(line);
                }
                row = row.child(table);
            } else {
                let piece = self.piece(
                    block.display_range(&self.content, active),
                    active || block.literal,
                    height,
                    t,
                    &mut pieces,
                );
                row = match &block.item {
                    Some(item) if !active => row
                        .flex()
                        .pl(px(24. * item.depth as f32))
                        .child(self.marker(item, t, cx))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .when(matches!(item.marker, Marker::Task(true, _)), |d| {
                                    d.text_color(t.muted)
                                })
                                .child(piece),
                        ),
                    _ => row.child(piece),
                };
            }
            debug_assert!(pieces.len() > first_piece || !block.rows.is_empty());
            body = body.child(row);
        }
        self.body.as_mut().unwrap().pieces = pieces;
        let entity = cx.entity();
        body.when(self.content.is_empty(), |d| {
            d.child(
                div()
                    .absolute()
                    .top(px((BLANK - LINE) / 2.))
                    .left(px(1.))
                    .text_color(t.faint)
                    .child(self.placeholder.clone()),
            )
        })
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, cx| {
                    let input = entity.read(cx);
                    window.handle_input(
                        &input.focus_handle,
                        ElementInputHandler::new(bounds, entity.clone()),
                        cx,
                    );
                    let state = input.body.as_ref().unwrap();
                    if !focused {
                        state.caret.set(None);
                        return;
                    }
                    if let Some(pos) = state.position(cursor) {
                        let glide = state.glide(pos - bounds.origin, window, cx);
                        let line = state.piece_at(cursor).map_or(px(LINE), |p| p.height);
                        let caret = px(CARET).max(line - px(10.)).min(line);
                        let top = bounds.origin + glide + point(px(0.), (line - caret) / 2.);
                        window.paint_quad(
                            fill(Bounds::new(top, size(px(2.), caret)), theme::of(cx).accent)
                                .corner_radii(Corners::all(px(1.))),
                        );
                        if state.reveal {
                            let viewport = state.scroll.bounds();
                            let mut offset = state.scroll.offset();
                            let margin = px(24.);
                            let adjustment = (pos.y - margin - viewport.top()).min(px(0.))
                                + (pos.y + line + margin - viewport.bottom()).max(px(0.));
                            if adjustment != px(0.) {
                                offset.y = (offset.y - adjustment).min(px(0.));
                                state.scroll.set_offset(offset);
                                window.refresh();
                            }
                            entity
                                .update(cx, |input, _| input.body.as_mut().unwrap().reveal = false);
                        }
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
    }

    fn marker(&self, item: &Item, t: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let slot = div().flex_none().h(px(LINE)).flex().items_center();
        match &item.marker {
            Marker::Bullet => slot.w(px(22.)).pl(px(4.)).child(
                div()
                    .size(px(5.))
                    .rounded_full()
                    .when(item.depth.is_multiple_of(2), |d| d.bg(t.muted))
                    .when(!item.depth.is_multiple_of(2), |d| {
                        d.border_1().border_color(t.muted)
                    }),
            ),
            Marker::Number(text) => slot
                .min_w(px(22.))
                .pr(px(7.))
                .text_color(t.muted)
                .child(text.clone()),
            Marker::Task(done, at) => {
                let (done, at) = (*done, *at);
                let hover = t.accent_text;
                slot.w(px(26.)).child(
                    div()
                        .id(("task", at))
                        .role(gpui::Role::CheckBox)
                        .aria_label("Tarea")
                        .aria_toggled(done.into())
                        .size(px(17.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(5.))
                        .border_1()
                        .border_color(if done { t.accent } else { t.faint })
                        .child(motion::glow("done", t.accent, 4., done))
                        .when(done, |d| d.child(ui::icon("check", 13., t.on_accent)))
                        .hover(move |s| s.border_color(hover))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, |_, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                        })
                        .on_click(cx.listener(move |input, _, _, cx| input.toggle_task(at, cx))),
                )
            }
        }
    }

    fn piece(
        &mut self,
        range: Range<usize>,
        literal: bool,
        height: f32,
        t: &Theme,
        pieces: &mut Vec<Piece>,
    ) -> StyledText {
        let raw = &self.content[range.clone()];
        let mut preview = if literal {
            Preview::default()
        } else {
            // Relative offsets stay valid when typing above an unchanged paragraph.
            let cache = &mut self.body.as_mut().unwrap().previews;
            if let Some(preview) = cache.get(raw) {
                preview.clone()
            } else {
                let preview = inline(raw, 0, t);
                cache.insert(raw.to_owned(), preview.clone());
                preview
            }
        };
        if preview.text.is_empty() {
            preview = Preview {
                text: if raw.is_empty() {
                    " ".into()
                } else {
                    raw.into()
                },
                ..Default::default()
            };
            let selected = self
                .body
                .as_ref()
                .and_then(|b| b.highlight.as_ref())
                .filter(|_| self.selected_range.is_empty())
                .map_or(&self.selected_range, |h| &h.0);
            let from = selected.start.max(range.start);
            let to = selected.end.min(range.end);
            if literal && from < to {
                preview.styles.push((
                    from - range.start..to - range.start,
                    HighlightStyle {
                        background_color: Some(t.selection),
                        ..Default::default()
                    },
                ));
            }
        }
        let mono = preview.mono.into_iter().map(|r| (r, ui::mono().into()));
        let text = StyledText::new(preview.text)
            .with_highlights(preview.styles)
            .with_font_family_overrides(mono);
        pieces.push(Piece {
            layout: text.layout().clone(),
            height: px(height),
            range,
            source: preview.source,
        });
        text
    }
}

#[cfg(test)]
mod tests {
    use super::{Marker, blocks, continuation};

    fn inline(raw: &str, offset: usize) -> super::Preview {
        super::inline(raw, offset, crate::theme::sample())
    }

    // Si un byte quedara fuera de todos los bloques, el cursor desaparecería en él.
    #[test]
    fn blocks_cover_the_whole_source_in_order() {
        for text in [
            "",
            "\n",
            "hola ",
            "a\n\n\nb",
            "- uno \n- \n- dos\n  - tres\n\n  - cuatro\n\nfin\n",
            "- [ ] x\n- [x] y\r\n- [ ] \r\n",
            "- - doble\n- uno\n\n  párrafo\n  - hijo\n\n  después\n",
            "1. a\n2. b\n   sigue\n\n\n# t \n",
            "> cita\n> dos\n\n---\n***\ntexto\n",
            "    código\n    más\n\nfin",
            "```rs\nlet x;\n\n```\ny\n```\nabierta",
            "| A | B |\n|---|---|\n| x | y |\n\n<div>\nhtml\n</div>\n\nfin",
            "  # con sangría\n   texto\n[ref]: https://x.y\n",
            "título\n===\n\notro\n---\n",
        ] {
            let mut next = 0;
            let list = blocks(text);
            for block in &list {
                assert_eq!(block.range.start, next, "{text:?} {:?}", block.range);
                let end = block.range.end;
                next = end
                    + if text[end..].starts_with("\r\n") {
                        2
                    } else if text[end..].starts_with('\n') {
                        1
                    } else {
                        // Solo una lista que empieza en la línea de otra sigue sin salto.
                        assert!(end == text.len() || text.starts_with("- - "), "{text:?}");
                        usize::from(end == text.len())
                    };
            }
            assert_eq!(list.last().unwrap().range.end, text.len(), "{text:?}");
        }
    }

    /// Cualquier texto a medio escribir debe poder dibujarse: un fallo aquí cierra la
    /// aplicación y la nota no vuelve a abrirse.
    #[test]
    fn any_combination_of_marks_has_valid_blocks() {
        let parts = [
            "- ",
            "1. ",
            "[ ] ",
            "> ",
            "# ",
            "```",
            "---",
            "|",
            "  ",
            "\t",
            "\n",
            "\r\n",
            "ñ",
            "`",
            "**",
            "~~",
            "[a](b)",
            "| a | b |\n|---|---|\n",
            "x ",
        ];
        let valid = |text: &str| {
            std::panic::catch_unwind(|| {
                let mut end = 0;
                for block in &blocks(text) {
                    assert!(block.range.start >= end);
                    assert!(text[end..block.range.start].trim().is_empty());
                    end = block.range.end;
                    for editing in [false, true] {
                        inline(&text[block.display_range(text, editing)], 0);
                    }
                    for cell in block.rows.iter().flatten() {
                        inline(&text[cell.clone()], 0);
                    }
                }
                assert!(text[end..].trim().is_empty());
            })
            .is_ok()
        };
        let mut broken = Vec::new();
        let mut check = |text: String| {
            if !valid(&text) {
                broken.push(text);
            }
        };
        for length in 1..=4 {
            for mut index in 0..parts.len().pow(length) {
                let mut text = String::new();
                for _ in 0..length {
                    text.push_str(parts[index % parts.len()]);
                    index /= parts.len();
                }
                check(text);
            }
        }
        // Generador fijo: los textos largos son siempre los mismos.
        let mut seed = 1_u64;
        for _ in 0..40_000 {
            let mut text = String::new();
            for _ in 0..24 {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                text.push_str(parts[(seed >> 33) as usize % parts.len()]);
            }
            check(text);
        }
        broken.truncate(12);
        assert!(broken.is_empty(), "{broken:?}");
    }

    #[test]
    fn tab_indented_sublists_keep_depth_and_content() {
        let text = "- uno\n\t- dos\n\t\t- [ ] tres\n- \n\t- cuatro";
        let items: Vec<_> = blocks(text)
            .iter()
            .filter_map(|b| {
                let depth = b.item.as_ref()?.depth;
                Some((depth, &text[b.display_range(text, false)]))
            })
            .collect();
        assert_eq!(
            items,
            [(0, "uno"), (1, "dos"), (2, "tres"), (0, ""), (1, "cuatro")]
        );
    }

    #[test]
    fn lists_split_into_items_with_markers_and_depth() {
        let text = "- [x] hecha\n- [ ] por hacer\n  1. uno\n  2. dos\n- normal\n";
        let list = blocks(text);
        let items: Vec<_> = list
            .iter()
            .filter_map(|b| Some((b.item.as_ref()?, &text[b.display_range(text, false)])))
            .collect();
        assert_eq!(
            items.iter().map(|(i, s)| (i.depth, *s)).collect::<Vec<_>>(),
            [
                (0, "hecha"),
                (0, "por hacer"),
                (1, "uno"),
                (1, "dos"),
                (0, "normal")
            ]
        );
        let Marker::Task(true, at) = items[0].0.marker else {
            panic!("tarea hecha")
        };
        assert_eq!(&text[at..at + 1], "x");
        assert!(matches!(&items[3].0.marker, Marker::Number(n) if n == "2."));
    }

    #[test]
    fn enter_continues_lists_and_stops_on_empty_items() {
        assert_eq!(continuation("- pan").as_deref(), Some("- "));
        assert_eq!(continuation("  * [x] pan").as_deref(), Some("  * [ ] "));
        assert_eq!(continuation("9. pan").as_deref(), Some("10. "));
        assert_eq!(continuation("> cita").as_deref(), Some("> "));
        assert_eq!(continuation("- [ ] ").as_deref(), Some(""));
        assert_eq!(continuation("- ").as_deref(), Some(""));
        for plain in ["", "texto", "-sin espacio", "2024 fue", "---"] {
            assert!(continuation(plain).is_none(), "{plain}");
        }
    }

    #[test]
    fn links_quotes_and_strikethrough_render_without_syntax() {
        let link = inline("ver [guía](https://x.y) ya", 0);
        assert_eq!(link.text, "ver guía ya");
        assert_eq!(link.source.len(), link.text.len());
        assert_eq!(inline("> uno\n> dos", 0).text, "uno\ndos");
        assert_eq!(inline("~~no~~ sí", 0).text, "no sí");
        assert_eq!(inline("`a` b", 0).mono.first(), Some(&(0..1)));
        assert!(blocks("a\n\n---\n")[2].rule);
    }

    #[test]
    fn compact_headings_preserve_editor_offsets() {
        let text = "antes\r\n##Hola\r\n#Árbol\r\ndespués\n";
        let parts = blocks(text);
        assert_eq!(
            parts.iter().map(|b| b.heading).collect::<Vec<_>>(),
            [0, 2, 1, 0, 0]
        );
        assert_eq!(&text[parts[1].display_range(text, false)], "Hola");
        assert_eq!(&text[parts[1].display_range(text, true)], "##Hola");
        assert_eq!(&text[parts[2].display_range(text, false)], "Árbol");
        assert_eq!(&text[parts[3].range.clone()], "después");
    }

    #[test]
    fn compact_headings_respect_markdown_context() {
        let text = "texto #tema\n#######siete\n\n```\n##Hola\n```\n\n######Seis";
        assert_eq!(
            blocks(text)
                .iter()
                .filter(|b| b.heading > 0)
                .map(|b| b.heading)
                .collect::<Vec<_>>(),
            [6]
        );
    }

    #[test]
    fn source_positions_and_formatting() {
        let source = "## Título\n\n**Hola** y *día*\n\n| A | B |\n|---|---|\n| x | y |\n\n```rust\nlet x = 1;\n```\n";
        let parts = blocks(source);
        let title = &parts[0];
        assert_eq!(title.heading, 2);
        assert_eq!(&source[title.range.clone()], "## Título");
        let preview = inline(&source[title.range.clone()], 0);
        assert_eq!(preview.text, "Título");
        assert_eq!(preview.source[0], 3);
        let formatted = inline("**Hola** y *día*", 0);
        assert_eq!(formatted.text, "Hola y día");
        assert!(formatted.styles[0].1.font_weight.is_some());
        assert!(formatted.styles.last().unwrap().1.font_style.is_some());
        let table = parts.iter().find(|b| !b.rows.is_empty()).unwrap();
        assert_eq!(table.rows.len(), 2);
        assert_eq!(source[table.rows[1][0].clone()].trim(), "x");
        assert!(source[table.range.clone()].contains("|---|---|"));
        assert_eq!(parts.iter().filter(|b| b.code).count(), 1);
        assert!(blocks("```\ntexto")[0].literal);
        assert_eq!(inline("**incompleto", 0).text, "**incompleto");
    }
}

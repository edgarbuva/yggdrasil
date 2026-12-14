use super::*;
use gpui::prelude::*;
use gpui::{FontStyle, FontWeight, HighlightStyle, ScrollHandle, StyledText, TextLayout, canvas};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::{collections::HashMap, rc::Rc};

pub(super) struct Body {
    pieces: Vec<Piece>,
    parsed: Option<(SharedString, Rc<Vec<Block>>)>,
    previews: HashMap<String, Preview>,
    scroll: ScrollHandle,
    pub(super) reveal: bool,
}

struct Piece {
    layout: TextLayout,
    height: Pixels,
    range: Range<usize>,
    // Byte offsets in rendered text map back to the unmodified Markdown.
    source: Rc<Vec<usize>>,
}

impl Body {
    pub(super) fn index(&self, pos: Point<Pixels>) -> usize {
        let Some(piece) = self.pieces.iter().min_by_key(|piece| {
            let b = piece.layout.bounds();
            let dx = (b.left() - pos.x).max(pos.x - b.right()).max(px(0.));
            let dy = (b.top() - pos.y).max(pos.y - b.bottom()).max(px(0.));
            dy + dx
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

    pub(super) fn position(&self, index: usize) -> Option<Point<Pixels>> {
        let piece = self
            .pieces
            .iter()
            .find(|p| index >= p.range.start && index <= p.range.end)?;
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
}

impl Preview {
    fn push(&mut self, text: &str, start: usize, style: HighlightStyle) {
        let from = self.text.len();
        self.text.push_str(text);
        Rc::make_mut(&mut self.source).extend(start..start + text.len());
        self.styles.push((from..self.text.len(), style));
    }
}

fn inline(raw: &str, offset: usize) -> Preview {
    let mut out = Preview::default();
    let mut style = HighlightStyle::default();
    let mut stack = Vec::new();
    for (event, span) in Parser::new(raw).into_offset_iter() {
        let start = offset + span.start;
        match event {
            Event::Start(tag) => {
                stack.push(style);
                match tag {
                    Tag::Strong => style.font_weight = Some(FontWeight::BOLD),
                    Tag::Emphasis => style.font_style = Some(FontStyle::Italic),
                    Tag::Item => {
                        if !out.text.is_empty() && !out.text.ends_with('\n') {
                            out.push("\n", start, style);
                        }
                        let marker = raw[span.clone()].split_whitespace().next().unwrap_or("-");
                        if marker.ends_with('.') || marker.ends_with(')') {
                            out.push(marker, start, style);
                        } else {
                            out.push("•", start, style);
                        }
                        out.push(" ", start, style);
                    }
                    Tag::Paragraph | Tag::Heading { .. } | Tag::List(_) | Tag::CodeBlock(_) => {}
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
                code.background_color = Some(rgb(0x304044).into());
                out.push(&token[count..token.len() - count], start + count, code);
            }
            Event::SoftBreak | Event::HardBreak => out.push("\n", start, style),
            _ => return Preview::default(),
        }
    }
    out
}

struct Block {
    range: Range<usize>,
    heading: usize,
    code: bool,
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
                    literal: false,
                    ..literal(start..end)
                });
            }
            let end = at + line.trim_end_matches(['\r', '\n']).len();
            result.push(Block {
                heading: level,
                literal: false,
                ..literal(at..end)
            });
            start = next;
        }
        at = next;
    }
    if start < range.end {
        result.push(Block {
            literal: false,
            ..literal(start..range.end)
        });
    }
}

impl Block {
    fn display_range(&self, text: &str, active: bool) -> Range<usize> {
        let mut range = self.range.clone();
        if !active && self.heading > 0 && compact_level(&text[range.clone()]) == Some(self.heading)
        {
            range.start += self.heading;
        }
        range
    }
}

fn blocks(text: &str) -> Vec<Block> {
    let mut result = Vec::new();
    let mut end = 0;
    let mut parser = Parser::new_ext(text, Options::ENABLE_TABLES).into_offset_iter();
    while let Some((event, span)) = parser.next() {
        if span.start < end {
            continue;
        }
        let Event::Start(tag) = event else { continue };
        let mut block = Block {
            range: span.clone(),
            heading: 0,
            code: false,
            rows: vec![],
            literal: false,
        };
        let paragraph = matches!(tag, Tag::Paragraph);
        match tag {
            Tag::Heading { level, .. } => block.heading = level as usize,
            Tag::CodeBlock(kind) => {
                block.code = true;
                if let CodeBlockKind::Fenced(_) = kind {
                    let raw = text[span.clone()].trim();
                    let fence = raw.chars().next().unwrap_or('`');
                    let count = raw.chars().take_while(|c| *c == fence).count();
                    block.literal = !raw.lines().skip(1).any(|line| {
                        let line = line.trim();
                        line.len() >= count && line.chars().all(|c| c == fence)
                    });
                }
            }
            Tag::Table(_) => {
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
            Tag::Paragraph | Tag::List(_) => {}
            _ => block.literal = true,
        }
        if span.start > end {
            literal_gap(&mut result, text, end, span.start);
        }
        end = span.end;
        block.range.end = span.start + text[span].trim_end_matches(['\r', '\n']).len();
        let after = block.range.end;
        if paragraph && text[block.range.clone()].contains('#') {
            paragraph_lines(&mut result, text, block.range);
        } else {
            result.push(block);
        }
        if after < end {
            let extra = after
                + if text[after..].starts_with("\r\n") {
                    2
                } else {
                    1
                };
            literal_gap(&mut result, text, extra, end);
        }
    }
    literal_gap(&mut result, text, end, text.len());
    if text.is_empty() || text.ends_with('\n') {
        result.push(literal(text.len()..text.len()));
    }
    result
}

fn literal(range: Range<usize>) -> Block {
    Block {
        range,
        heading: 0,
        code: false,
        rows: vec![],
        literal: true,
    }
}

fn literal_gap(result: &mut Vec<Block>, text: &str, start: usize, end: usize) {
    let mut at = start;
    for line in text[start..end].split_inclusive('\n') {
        result.push(literal(at..at + line.trim_end_matches(['\r', '\n']).len()));
        at += line.len();
    }
}

impl TextInput {
    pub fn markdown(content: SharedString, scroll: ScrollHandle, cx: &mut Context<Self>) -> Self {
        let mut input = new(cx);
        input.content = content;
        input.body = Some(Body {
            pieces: vec![],
            parsed: None,
            previews: HashMap::new(),
            scroll,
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

    pub(super) fn body_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        match key.key.as_str() {
            "enter" => self.replace_text_in_range(None, "\n", window, cx),
            "up" | "down" => {
                let body = self.body.as_ref().unwrap();
                let cursor = self.cursor_offset();
                let Some(mut pos) = body.position(cursor) else {
                    return;
                };
                let height = body
                    .pieces
                    .iter()
                    .find(|p| p.range.contains(&cursor) || p.range.end == cursor)
                    .map_or(px(26.), |p| p.height);
                pos.y += if key.key == "up" {
                    px(-8.)
                } else {
                    height + px(5.)
                };
                let index = self.index_for_mouse_position(pos);
                if key.modifiers.shift {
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
        let focused = self.focus_handle.is_focused(window);
        let cursor = self.cursor_offset();
        let mut pieces = Vec::new();
        let mut body = div()
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .line_height(px(26.))
            .text_size(px(16.));
        // Keep source offsets tied to the exact text used for this frame.
        let state = self.body.as_mut().unwrap();
        if state
            .parsed
            .as_ref()
            .is_none_or(|(text, _)| text != &self.content)
        {
            let parsed = blocks(&self.content);
            let mut retained = HashMap::new();
            for block in &parsed {
                for range in std::iter::once(&block.range).chain(block.rows.iter().flatten()) {
                    if let Some(entry) = state.previews.remove_entry(&self.content[range.clone()]) {
                        retained.insert(entry.0, entry.1);
                    }
                }
            }
            state.previews = retained;
            state.parsed = Some((self.content.clone(), Rc::new(parsed)));
        }
        let parsed = state.parsed.as_ref().unwrap().1.clone();
        for block in parsed.iter() {
            let start = block.range.start;
            let active = focused
                && self.selected_range.end >= start
                && self.selected_range.start <= block.range.end;
            let first_piece = pieces.len();
            let mut row = div().min_h(px(26.)).flex_none();
            if block.heading > 0 {
                row = row
                    .font_weight(FontWeight::BOLD)
                    .text_size(px([30., 26., 23., 20., 18., 17.][block.heading - 1]))
                    .line_height(px(38.));
            }
            if block.code {
                row = row.bg(rgb(0x1c292c)).px_2().rounded_md();
            }
            if !active && !block.rows.is_empty() {
                for (i, cells) in block.rows.iter().enumerate() {
                    let mut line = div().flex().when(i == 0, |d| {
                        d.bg(rgb(0x263b3b)).font_weight(FontWeight::BOLD)
                    });
                    for cell in cells {
                        let range = cell.clone();
                        let piece = self.piece(range, false, &mut pieces);
                        line = line.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .border_1()
                                .border_color(rgb(0x405152))
                                .px_2()
                                .child(piece),
                        );
                    }
                    row = row.child(line);
                }
            } else {
                row = row.child(self.piece(
                    block.display_range(&self.content, active),
                    active || block.literal,
                    &mut pieces,
                ));
            }
            if block.heading > 0 {
                pieces[first_piece].height = px(38.);
            }
            body = body.child(row);
        }
        self.body.as_mut().unwrap().pieces = pieces;
        let entity = cx.entity();
        body.child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, cx| {
                    let input = entity.read(cx);
                    window.handle_input(
                        &input.focus_handle,
                        ElementInputHandler::new(bounds, entity.clone()),
                        cx,
                    );
                    if !focused {
                        return;
                    }
                    let state = input.body.as_ref().unwrap();
                    if let Some(pos) = state.position(cursor) {
                        window.paint_quad(fill(
                            Bounds::new(pos, size(px(2.), px(24.))),
                            rgb(0x92e3ba),
                        ));
                        if state.reveal {
                            let viewport = state.scroll.bounds();
                            let mut offset = state.scroll.offset();
                            let adjustment = (pos.y - viewport.top()).min(px(0.))
                                + (pos.y + px(30.) - viewport.bottom()).max(px(0.));
                            if adjustment != px(0.) {
                                offset.y -= adjustment;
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

    fn piece(&mut self, range: Range<usize>, literal: bool, pieces: &mut Vec<Piece>) -> StyledText {
        let raw = &self.content[range.clone()];
        let mut preview = if literal {
            Preview::default()
        } else {
            // Relative offsets stay valid when typing above an unchanged paragraph.
            let cache = &mut self.body.as_mut().unwrap().previews;
            if let Some(preview) = cache.get(raw) {
                preview.clone()
            } else {
                let preview = inline(raw, 0);
                cache.insert(raw.to_owned(), preview.clone());
                preview
            }
        };
        if preview.text.is_empty() {
            preview.text = if raw.is_empty() {
                " ".into()
            } else {
                raw.into()
            };
            let from = self.selected_range.start.max(range.start);
            let to = self.selected_range.end.min(range.end);
            if literal && from < to {
                preview.styles.push((
                    from - range.start..to - range.start,
                    HighlightStyle {
                        background_color: Some(rgb(0x355f62).into()),
                        ..Default::default()
                    },
                ));
            }
        }
        let text = StyledText::new(preview.text).with_highlights(preview.styles);
        pieces.push(Piece {
            layout: text.layout().clone(),
            height: px(26.),
            range,
            source: preview.source,
        });
        text
    }
}

#[cfg(test)]
mod tests {
    use super::{blocks, inline};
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

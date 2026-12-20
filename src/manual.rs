//! Manual de usuario dentro de la app. El texto es `docs/guia.md`, el mismo que se lee en
//! el repositorio: se incrusta al compilar y solo se analiza mientras el panel está abierto.
use crate::{motion, theme, theme::Theme, ui};
use gpui::{prelude::*, *};
use std::ops::Range;

const TEXT: &str = include_str!("../docs/guia.md");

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
        } else if trimmed.starts_with("[←") {
            // El enlace de vuelta del repositorio no lleva a ningún sitio dentro de la app.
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

/// Quita las marcas de `**negrita**`, `` `código` `` y `[texto](enlace)` y dice dónde iban.
pub fn inline(text: &str) -> (String, Vec<(Range<usize>, Span)>) {
    let mut out = String::with_capacity(text.len());
    let mut spans = Vec::new();
    let mut bold: Option<usize> = None;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
        {
            let start = out.len();
            out.push_str(&after[..end]);
            spans.push((start..out.len(), Span::Code));
            rest = &after[end + 1..];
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
            rest = &after[close + 2 + end + 1..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    spans.sort_by_key(|(range, _)| range.start);
    (out, spans)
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

/// El icono de cada capítulo, por palabras de su título.
fn chapter_icon(title: &str) -> &'static str {
    let title = title.to_lowercase();
    [
        ("primeros", "spark"),
        ("rama", "vault"),
        ("canvas", "canvas"),
        ("bloque", "list"),
        ("tabla", "table"),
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
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// La lista de capítulos, para que el elegido quede a la vista.
    nav: ScrollHandle,
}

/// Abre el manual encima de la ventana activa; al cerrarse se suelta todo lo leído.
pub fn open(cx: &mut App) {
    crate::overlay::open(
        "manual",
        |_, cx| {
            let focus = cx.focus_handle();
            let view = cx.new(|_| Manual {
                chapters: chapters(TEXT),
                at: 0,
                focus: focus.clone(),
                scroll: ScrollHandle::new(),
                nav: ScrollHandle::new(),
            });
            (view.into(), focus)
        },
        cx,
    );
}

impl Manual {
    fn go(&mut self, to: usize, cx: &mut Context<Self>) {
        let to = to.min(self.chapters.len().saturating_sub(1));
        if to != self.at {
            self.at = to;
            self.scroll.set_offset(point(px(0.), px(0.)));
            self.nav.scroll_to_item(to);
            cx.notify();
        }
    }

    fn page(&self, t: &'static Theme) -> Div {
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
            page = page.child(match block {
                Block::Heading(title) => div()
                    .mt(px(14.))
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child(*title)
                    .into_any_element(),
                Block::Paragraph(text) => div().child(styled(text, t)).into_any_element(),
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
                    .child(div().flex_1().min_w_0().child(styled(text, t)))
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
            });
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
        let at = self.at;
        let total = self.chapters.len();
        let nav = div()
            .id("manual-nav")
            .flex_none()
            .w(px(if narrow { 56. } else { 236. }))
            .h_full()
            .flex()
            .flex_col()
            .bg(t.side)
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
            .child(
                div()
                    .id("manual-chapters")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.nav)
                    .px(px(8.))
                    .pb(px(12.))
                    .children(self.chapters.iter().enumerate().map(|(i, chapter)| {
                        let on = i == at;
                        div()
                            .id(("manual-chapter", i))
                            .role(Role::Tab)
                            .aria_label(SharedString::new_static(chapter.title))
                            .flex()
                            .items_center()
                            .gap(px(9.))
                            .px(px(10.))
                            .py(px(6.))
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
                                d.child(div().min_w_0().truncate().child(chapter.title))
                            })
                            .on_click(cx.listener(move |view, _, _, cx| view.go(i, cx)))
                    })),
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
                    .px(px(if narrow { 22. } else { 40. }))
                    .pt(px(32.))
                    .child(motion::rise(("manual-at", at), 200, 6., self.page(t))),
            )
            .child(foot);
        ui::float_card(t)
            .id("manual")
            .role(Role::Dialog)
            .aria_label("Manual de usuario")
            .track_focus(&self.focus)
            .w(px(width))
            .h(px(height))
            .overflow_hidden()
            .flex()
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, _, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => crate::overlay::close(cx),
                    "up" | "left" => view.go(view.at.saturating_sub(1), cx),
                    "down" | "right" => view.go(view.at + 1, cx),
                    "home" => view.go(0, cx),
                    "end" => view.go(usize::MAX, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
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
    use super::{Block, Span, TEXT, chapter_icon, chapters, inline};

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
        assert_eq!(text, "Pulsa Nueva hoja y ⌘N, mira Bases.");
        let got: Vec<_> = spans.iter().map(|(r, s)| (&text[r.clone()], *s)).collect();
        assert_eq!(
            got,
            vec![
                ("Nueva hoja", Span::Bold),
                ("⌘N", Span::Code),
                ("Bases", Span::Link)
            ]
        );
        // Lo que no cierra se deja tal cual, y los enlaces internos [[…]] no son enlaces web.
        assert_eq!(inline("2 ** 3 y `suelto").0, "2 ** 3 y `suelto");
        assert_eq!(inline("[[Hoja]] y [a](b)").0, "[[Hoja]] y a");
        assert_eq!(inline("").0, "");
    }

    #[test]
    fn every_chapter_has_an_icon_that_exists() {
        for chapter in chapters(TEXT) {
            let icon = chapter_icon(chapter.title);
            assert!(crate::assets::exists(icon), "{icon}");
        }
    }
}

//! Edición por bloques. Cada gesto es una edición del Markdown: no hay otro formato.
//! Todo lo de aquí son funciones puras sobre el texto.
use super::markdown::{Block, Marker, blocks, line_end, line_start};
use crate::links;
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag};
use std::ops::Range;

// ---------------------------------------------------------------- Propiedades

/// Final de las propiedades del principio («---» … «---»), con su salto de línea.
pub fn front(text: &str) -> usize {
    let mut at = 0;
    for (i, line) in text.split_inclusive('\n').enumerate() {
        let body = line.trim_end();
        at += line.len();
        if i == 0 {
            if body != "---" {
                return 0;
            }
        } else if i == 1 && (!body.contains(':') || body.starts_with([' ', '-', '#'])) {
            return 0;
        } else if body == "---" {
            return at;
        } else if !(body.is_empty()
            || body.contains(':')
            || body.starts_with([' ', '\t', '#'])
            || body.starts_with("- "))
        {
            // Una raya, texto y otra raya no son propiedades.
            return 0;
        }
    }
    0
}

pub fn property(text: &str, key: &str) -> Option<String> {
    text[..front(text)].lines().find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix(':')?.trim();
        let value = if value.len() > 1 && value.starts_with('"') && value.ends_with('"') {
            value[1..value.len() - 1]
                .replace("\\\"", "\"")
                .replace("\\\\", "\\")
        } else if value.len() > 1 && value.starts_with('\'') && value.ends_with('\'') {
            value[1..value.len() - 1].replace("''", "'")
        } else {
            value.to_owned()
        };
        (!value.is_empty()).then_some(value)
    })
}

/// Cambia una propiedad y conserva las demás tal como estaban.
pub fn set_property(text: &str, key: &str, value: Option<&str>) -> String {
    let end = front(text);
    let eol = eol(text);
    let line = value.map(|value| {
        let plain = value
            .chars()
            .all(|c| c.is_alphanumeric() || !c.is_ascii() || "-_./ ".contains(c))
            && value.trim() == value
            && !value.starts_with('-');
        if plain {
            format!("{key}: {value}{eol}")
        } else {
            let value = value.replace('\\', "\\\\").replace('"', "\\\"");
            format!("{key}: \"{value}\"{eol}")
        }
    });
    if end == 0 {
        return match line {
            Some(line) => format!("---{eol}{line}---{eol}{text}"),
            None => text.to_owned(),
        };
    }
    let mut out = String::new();
    let mut line = line;
    let mut skipping = false;
    let lines: Vec<_> = text[..end].split_inclusive('\n').collect();
    for (i, old) in lines.iter().enumerate() {
        if i + 1 == lines.len() {
            out.push_str(&line.take().unwrap_or_default());
        } else if skipping && old.starts_with([' ', '\t']) {
            continue;
        } else if i > 0 && old.strip_prefix(key).is_some_and(|r| r.starts_with(':')) {
            out.push_str(&line.take().unwrap_or_default());
            skipping = true;
            continue;
        }
        skipping = false;
        out.push_str(old);
    }
    if out.lines().all(|line| line.trim() == "---") {
        out.clear();
    }
    out + &text[end..]
}

// -------------------------------------------------------------------- Formato

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark {
    Bold,
    Italic,
    Strike,
    Code,
    Link,
    Effect(Effect),
    /// Trozo con un comentario: `<mark data-comment="…">`. Ver `crate::comments`.
    Comment,
    /// Marca de una nota al pie, `[^1]`: se ve el número volado. Ver `crate::footnotes`.
    Footnote,
    /// Etiqueta, `#idea`: se ve como píldora y se pulsa para buscarla. Ver `crate::tags`.
    Tag,
    /// Principio de la definición de una nota al pie, `[^1]:`: se ve solo el número volado.
    Note,
}

/// Animación de un tramo de texto. Se guarda como `<span class="…">`: Markdown la deja
/// pasar como HTML y las apps que no la conocen muestran el texto sin más.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Effect {
    Shake,
    Nod,
    Jitter,
    Ripple,
    Bloom,
}

impl Effect {
    pub const ALL: [Self; 5] = [
        Self::Shake,
        Self::Nod,
        Self::Jitter,
        Self::Ripple,
        Self::Bloom,
    ];

    pub fn class(self) -> &'static str {
        match self {
            Self::Shake => "shake",
            Self::Nod => "nod",
            Self::Jitter => "jitter",
            Self::Ripple => "ripple",
            Self::Bloom => "bloom",
        }
    }

    /// Nombre en el menú de formato. El icono se llama como la clase.
    pub fn label(self) -> &'static str {
        match self {
            Self::Shake => "Sacudir",
            Self::Nod => "Asentir",
            Self::Jitter => "Temblar",
            Self::Ripple => "Ondear",
            Self::Bloom => "Florecer",
        }
    }

    /// El efecto que abre esta etiqueta, si es una de las nuestras.
    pub fn opened_by(html: &str) -> Option<Self> {
        let rest = html.trim().strip_prefix("<span")?.strip_suffix('>')?.trim();
        let value = rest
            .strip_prefix("class")?
            .trim_start()
            .strip_prefix('=')?
            .trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))?;
        Self::ALL.into_iter().find(|e| e.class() == value)
    }
}

/// El texto sin las etiquetas de los efectos, para contar palabras.
pub fn without_effects(text: &str) -> String {
    let mut out = crate::comments::without(text).replace("</span>", "");
    for effect in Effect::ALL {
        for quote in ['"', '\''] {
            out = out.replace(
                &format!("<span class={quote}{}{quote}>", effect.class()),
                "",
            );
        }
    }
    out
}

/// Cierre de un tramo con efecto.
pub fn closes_effect(html: &str) -> bool {
    html.trim() == "</span>"
}

impl Mark {
    /// Símbolos que abren y cierran la marca.
    pub fn tags(self) -> (String, String) {
        let same = |token: &str| (token.to_owned(), token.to_owned());
        match self {
            Self::Bold => same("**"),
            Self::Italic => same("*"),
            Self::Strike => same("~~"),
            Self::Code => same("`"),
            Self::Link => same(""),
            Self::Effect(effect) => (
                format!("<span class=\"{}\">", effect.class()),
                "</span>".to_owned(),
            ),
            // Los comentarios se crean con su número en `crate::comments`.
            Self::Comment => ("<mark>".to_owned(), "</mark>".to_owned()),
            Self::Footnote => ("[^".to_owned(), "]".to_owned()),
            Self::Tag => (String::new(), String::new()),
            Self::Note => ("[^".to_owned(), "]:".to_owned()),
        }
    }
}

/// Tramo con formato: `outer` incluye los símbolos e `inner` solo el contenido.
#[derive(Clone, Debug)]
pub struct Span {
    pub outer: Range<usize>,
    pub inner: Range<usize>,
    pub mark: Mark,
}

/// Lo que se reconoce dentro de una línea.
pub(super) const INLINE: Options = Options::ENABLE_STRIKETHROUGH.union(Options::ENABLE_WIKILINKS);

/// Tramos de `text[range]`, de fuera hacia dentro.
pub(super) fn spans(text: &str, range: Range<usize>) -> Vec<Span> {
    let raw = &text[range.clone()];
    let mut out: Vec<Span> = Vec::new();
    let mut links: Vec<Option<usize>> = Vec::new();
    // Tramos con efecto abiertos: su sitio en `out`, que se completa al cerrarse.
    let mut effects: Vec<usize> = Vec::new();
    let mut comments: Vec<usize> = Vec::new();
    let push = |out: &mut Vec<Span>, outer: Range<usize>, width: usize, mark| {
        let at = range.start;
        if outer.len() >= width * 2 {
            out.push(Span {
                outer: at + outer.start..at + outer.end,
                inner: at + outer.start + width..at + outer.end - width,
                mark,
            });
        }
    };
    for (event, span) in Parser::new_ext(raw, INLINE).into_offset_iter() {
        if !matches!(event, Event::End(_)) {
            let end = match event {
                Event::Start(Tag::Link { .. }) => span.start,
                _ => span.end,
            };
            for index in links.iter().flatten() {
                let inner = &mut out[*index].inner;
                inner.end = inner.end.max(range.start + end);
            }
        }
        match event {
            Event::Start(tag) => {
                let mut link = None;
                match tag {
                    Tag::Strong => push(&mut out, span, 2, Mark::Bold),
                    Tag::Emphasis => push(&mut out, span, 1, Mark::Italic),
                    Tag::Strikethrough => {
                        let width = raw[span.clone()].bytes().take_while(|b| *b == b'~').count();
                        push(&mut out, span, width, Mark::Strike);
                    }
                    Tag::Link {
                        link_type: LinkType::WikiLink { .. },
                        ..
                    } => {
                        // `[[a|]]` no tiene nada que leer: se deja como está.
                        if let Some((_, label)) = links::parts(&raw[span.clone()]) {
                            let start = range.start + span.start;
                            out.push(Span {
                                outer: start..range.start + span.end,
                                inner: start + label.start..start + label.end,
                                mark: Mark::Link,
                            });
                        }
                    }
                    Tag::Link { link_type, .. }
                        if !matches!(link_type, LinkType::Autolink | LinkType::Email) =>
                    {
                        link = Some(out.len());
                        let start = range.start + span.start;
                        out.push(Span {
                            outer: start..range.start + span.end,
                            inner: start + 1..start + 1,
                            mark: Mark::Link,
                        });
                    }
                    _ => {}
                }
                links.push(link);
            }
            Event::End(_) => {
                links.pop();
            }
            Event::Code(_) => {
                let width = raw[span.clone()].bytes().take_while(|b| *b == b'`').count();
                push(&mut out, span, width, Mark::Code);
            }
            Event::InlineHtml(html) => {
                let at = range.start;
                if let Some(effect) = Effect::opened_by(&html) {
                    effects.push(out.len());
                    out.push(Span {
                        outer: at + span.start..usize::MAX,
                        inner: at + span.end..usize::MAX,
                        mark: Mark::Effect(effect),
                    });
                } else if closes_effect(&html)
                    && let Some(index) = effects.pop()
                {
                    out[index].inner.end = at + span.start;
                    out[index].outer.end = at + span.end;
                } else if crate::comments::opened_by(&html).is_some() {
                    comments.push(out.len());
                    out.push(Span {
                        outer: at + span.start..usize::MAX,
                        inner: at + span.end..usize::MAX,
                        mark: Mark::Comment,
                    });
                } else if crate::comments::closes(&html)
                    && let Some(index) = comments.pop()
                {
                    out[index].inner.end = at + span.start;
                    out[index].outer.end = at + span.end;
                }
            }
            _ => {}
        }
    }
    // Una etiqueta sin cerrar no es un efecto: se ve tal cual.
    out.retain(|span| span.outer.end != usize::MAX);
    for tag in crate::tags::find(raw) {
        let at = range.start + tag.range.start..range.start + tag.range.end;
        let taken = out.iter().any(|span| {
            matches!(span.mark, Mark::Code | Mark::Link)
                && span.outer.start < at.end
                && at.start < span.outer.end
        });
        if !taken {
            out.push(Span {
                outer: at.clone(),
                inner: at,
                mark: Mark::Tag,
            });
        }
    }
    // Las definiciones `[^1]: …`: la marca se ve como su número, y lo demás se edita normal.
    for note in crate::footnotes::notes(raw) {
        out.push(Span {
            outer: range.start + note.label.start - 2..range.start + note.label.end + 2,
            inner: range.start + note.label.start..range.start + note.label.end,
            mark: Mark::Note,
        });
    }
    for mark in crate::footnotes::marks(raw) {
        let outer = range.start + mark.outer.start..range.start + mark.outer.end;
        let taken = out.iter().any(|span| {
            matches!(span.mark, Mark::Code | Mark::Link)
                && span.outer.start < outer.end
                && outer.start < span.outer.end
        });
        if !taken {
            out.push(Span {
                outer,
                inner: range.start + mark.label.start..range.start + mark.label.end,
                mark: Mark::Footnote,
            });
        }
    }
    out
}

/// Resultado de una edición: el texto, el cursor y los cierres que quedaron justo detrás.
#[derive(Debug, PartialEq)]
pub struct Edit {
    pub text: String,
    pub caret: usize,
    /// Símbolos de cierre que se apartaron para dejar un espacio fuera del formato.
    pub carry: Option<String>,
}

impl Edit {
    pub fn new(text: String, caret: usize) -> Self {
        Self {
            text,
            caret,
            carry: None,
        }
    }
}

fn blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// Amplía el corte para no dejar símbolos sin contenido entre ellos.
fn widen(spans: &[Span], range: &Range<usize>) -> Range<usize> {
    let mut out = range.clone();
    if out.is_empty() {
        return out;
    }
    loop {
        let before = out.clone();
        for span in spans {
            if out.start <= span.inner.start && out.end >= span.inner.end && !span.inner.is_empty()
            {
                out.start = out.start.min(span.outer.start);
                out.end = out.end.max(span.outer.end);
            }
        }
        if out == before {
            return out;
        }
    }
}

/// Sustituye `range` sin romper el formato que lo rodea. Con `split`, lo nuevo separa
/// bloques: el formato se cierra antes y se vuelve a abrir después.
pub(super) fn replace(
    text: &str,
    spans: &[Span],
    range: &Range<usize>,
    new: &str,
    split: bool,
) -> Edit {
    let Range {
        start: mut a,
        end: mut b,
    } = widen(spans, range);
    let (mut close, mut open) = (String::new(), String::new());
    if split && a == b {
        for span in spans.iter().rev() {
            if a == span.inner.end && span.outer.start < a {
                (a, b) = (span.outer.end, span.outer.end);
            } else if a == span.inner.start {
                (a, b) = (span.outer.start, span.outer.start);
            }
        }
    }
    let mut code = false;
    for span in spans.iter().rev() {
        let inside = span.inner.start <= a && a <= span.inner.end && span.outer.start < a;
        if inside && (b >= span.outer.end || split && b < span.inner.end) && a < span.outer.end {
            close.push_str(&text[span.inner.end..span.outer.end]);
            code |= span.mark == Mark::Code;
        }
    }
    for span in spans {
        let kept = span.inner.start <= b && b < span.inner.end;
        if kept && (a <= span.outer.start || split && span.inner.start <= a) {
            open.push_str(&text[span.outer.start..span.inner.start]);
            code |= span.mark == Mark::Code;
        }
    }
    let mut left = format!("{}{new}", &text[..a]);
    let mut right = text[b..].to_owned();
    // Un espacio pegado a los símbolos anula el formato: pasa al otro lado.
    if !split && !code {
        if close.is_empty() {
            let mut end = b;
            for span in spans.iter().rev() {
                if span.inner.end == end && span.inner.start <= a && a == b.min(a) {
                    if matches!(
                        span.mark,
                        Mark::Code | Mark::Link | Mark::Footnote | Mark::Note
                    ) {
                        end = b;
                        break;
                    }
                    end = span.outer.end;
                }
            }
            if left.ends_with(blank) && end > b {
                close = text[b..end].to_owned();
                right = text[end..].to_owned();
            }
        }
        if !close.is_empty() && left.ends_with(blank) {
            let kept = left.trim_end_matches(blank).len();
            let space = left.split_off(kept);
            let opener: String = close.chars().rev().collect();
            let carry = if left.ends_with(&opener) {
                left.truncate(left.len() - opener.len());
                None
            } else {
                left.push_str(&close);
                Some(close)
            };
            left.push_str(&space);
            let caret = left.len();
            return Edit {
                text: left + &open + &right,
                caret,
                carry,
            };
        }
        if new.is_empty() && right.starts_with(blank) {
            let mut start = a;
            for span in spans.iter().rev() {
                if span.inner.start == start && b < span.inner.end && span.mark != Mark::Link {
                    start = span.outer.start;
                }
            }
            if start < a && close.is_empty() && open.is_empty() {
                let space = right.len() - right.trim_start_matches(blank).len();
                let mut out = text[..start].to_owned();
                out.push_str(&right[..space]);
                out.push_str(&text[start..a]);
                out.push_str(&right[space..]);
                return Edit::new(out, start);
            }
            if !open.is_empty() {
                let space = right.len() - right.trim_start_matches(blank).len();
                let caret = left.len() + close.len();
                let text = format!("{left}{close}{}{open}{}", &right[..space], &right[space..]);
                return Edit::new(text, caret);
            }
        }
    }
    // Cerrar y abrir lo mismo en el mismo punto no aporta nada.
    if new.is_empty() && !close.is_empty() && close.chars().rev().eq(open.chars()) {
        close.clear();
        open.clear();
    }
    let caret = if split {
        left.len() + close.len() + open.len()
    } else if close.is_empty() {
        left.len()
    } else {
        left.len().min(left.len() + close.len())
    };
    if split && !close.is_empty() {
        // Los cierres van antes de lo nuevo.
        left = format!("{}{close}{new}", &text[..a]);
        close.clear();
    }
    Edit::new(left + &close + &open + &right, caret)
}

/// Copia autónoma de una selección, con el formato que la cubre.
pub(super) fn excerpt(text: &str, spans: &[Span], range: &Range<usize>) -> String {
    let cut = widen(spans, range);
    let (mut head, mut tail) = (String::new(), String::new());
    for span in spans {
        if span.inner.start <= cut.start && cut.start < span.inner.end && cut.end > span.inner.end {
            head.push_str(&text[span.outer.start..span.inner.start]);
        }
    }
    for span in spans.iter().rev() {
        if span.inner.start < cut.end && cut.end <= span.inner.end && cut.start < span.inner.start {
            tail.push_str(&text[span.inner.end..span.outer.end]);
        }
    }
    format!("{head}{}{tail}", &text[cut])
}

/// Tramo de `range` que de verdad se ve: sin símbolos ni espacios en los bordes.
pub(super) fn visible(text: &str, spans: &[Span], range: &Range<usize>) -> Range<usize> {
    let mut out = range.clone();
    loop {
        let before = out.clone();
        for span in spans {
            if (span.outer.start..span.inner.start).contains(&out.start) {
                out.start = span.inner.start;
            }
            if (span.inner.end..span.outer.end).contains(&out.start) {
                out.start = span.outer.end;
            }
            if out.end > span.inner.end && out.end <= span.outer.end {
                out.end = span.inner.end;
            }
            if out.end > span.outer.start && out.end <= span.inner.start {
                out.end = span.outer.start;
            }
        }
        if out.start >= out.end {
            return out.start..out.start;
        }
        let raw = &text[out.clone()];
        out.start += raw.len() - raw.trim_start().len();
        out.end -= raw.len() - raw.trim_end().len();
        if out.start >= out.end || out == before {
            return out.start..out.end.max(out.start);
        }
    }
}

pub(super) fn marked(text: &str, spans: &[Span], range: &Range<usize>, mark: Mark) -> bool {
    let range = visible(text, spans, range);
    !range.is_empty()
        && spans.iter().any(|span| {
            span.mark == mark && span.inner.start <= range.start && range.end <= span.inner.end
        })
}

/// Pone o quita `mark` en un tramo de un solo bloque. Devuelve el texto y el tramo.
pub(super) fn toggle(
    text: &str,
    spans: &[Span],
    range: &Range<usize>,
    mark: Mark,
    on: bool,
) -> Option<(String, Range<usize>)> {
    let mut target = visible(text, spans, range);
    if target.is_empty() {
        return None;
    }
    let (same, other): (Vec<_>, Vec<_>) = spans.iter().partition(|span| span.mark == mark);
    if on {
        for span in &other {
            // Dentro del código los símbolos serían texto, y un enlace no se parte.
            let whole = matches!(
                span.mark,
                Mark::Code | Mark::Link | Mark::Footnote | Mark::Note
            );
            let touches = target.start < span.outer.end && span.outer.start < target.end;
            let inside = span.inner.start <= target.start && target.end <= span.inner.end;
            let all = span.inner.start == target.start && target.end == span.inner.end;
            if touches && (whole && !(inside && span.mark == Mark::Link) || all) {
                target.start = target.start.min(span.outer.start);
                target.end = target.end.max(span.outer.end);
            }
        }
    }
    // Trozos con esta marca una vez aplicado el cambio.
    let mut parts: Vec<Range<usize>> = Vec::new();
    for span in &same {
        let touches = span.outer.start <= target.end && target.start <= span.outer.end;
        if !touches {
            continue;
        }
        if on {
            target.start = target.start.min(span.inner.start);
            target.end = target.end.max(span.inner.end);
        } else {
            parts.push(span.inner.start..target.start.max(span.inner.start));
            parts.push(target.end.min(span.inner.end)..span.inner.end);
        }
    }
    if on {
        let mut cuts = vec![target.start];
        for span in &other {
            let starts = target.contains(&span.outer.start) && span.outer.end > target.end;
            let ends = span.outer.start < target.start
                && span.outer.end > target.start
                && span.outer.end <= target.end;
            if starts {
                cuts.extend([span.outer.start, span.inner.start]);
            } else if ends {
                cuts.extend([span.inner.end, span.outer.end]);
            }
        }
        cuts.push(target.end);
        cuts.sort_unstable();
        parts = cuts.chunks(2).map(|cut| cut[0]..cut[1]).collect();
    }
    let (mut open, mut close) = mark.tags();
    if mark == Mark::Code && text[target.clone()].contains('`') {
        (open, close) = ("``".into(), "``".into());
    }
    // Borrados de símbolos viejos e inserciones de los nuevos, por posición.
    let mut changes: Vec<(Range<usize>, String)> = Vec::new();
    for span in &same {
        if span.outer.start <= target.end && target.start <= span.outer.end {
            changes.push((span.outer.start..span.inner.start, String::new()));
            changes.push((span.inner.end..span.outer.end, String::new()));
        }
    }
    for part in parts {
        let raw = &text[part.clone()];
        if raw.trim().is_empty() {
            continue;
        }
        let start = part.start + raw.len() - raw.trim_start().len();
        let end = part.start + raw.trim_end().len();
        changes.push((start..start, open.clone()));
        changes.push((end..end, close.clone()));
    }
    changes.sort_by_key(|(range, _)| (range.start, range.end));
    let shown = |text: &str, range: Range<usize>| -> String {
        Parser::new_ext(&text[range], INLINE)
            .filter_map(|event| match event {
                Event::Text(text) | Event::Code(text) => Some(text.to_string()),
                Event::SoftBreak | Event::HardBreak => Some("\n".into()),
                _ => None,
            })
            .collect()
    };
    let (mut out, mut at) = (String::new(), 0);
    let (mut start, mut end) = (target.start, target.end);
    for (cut, token) in &changes {
        if cut.start < at {
            return None;
        }
        out.push_str(&text[at..cut.start]);
        out.push_str(token);
        at = cut.end;
        let moved = token.len() as isize - cut.len() as isize;
        if cut.end <= target.start && cut.start < target.start || cut.start == target.start {
            start = start.saturating_add_signed(moved);
        }
        if cut.start < target.end {
            end = end.saturating_add_signed(moved);
        }
    }
    out.push_str(&text[at..]);
    let line = line_start(text, range.start);
    let old = line..line_end(text, range.end.max(range.start));
    let new = line..old.end + out.len() - text.len().min(out.len() + old.end);
    let new = new.start..(old.end + out.len()).saturating_sub(text.len()).max(line);
    if shown(text, old) != shown(&out, new) {
        return None;
    }
    let end = out.floor_char_boundary(end.min(out.len()));
    let start = out.floor_char_boundary(start.min(end));
    Some((out, start..end))
}

/// Pone, cambia o quita (con `url` vacía) el enlace de una selección.
pub(super) fn link(
    text: &str,
    spans: &[Span],
    range: &Range<usize>,
    url: &str,
) -> Option<(String, Range<usize>)> {
    let mut range = visible(text, spans, range);
    if range.is_empty() {
        return None;
    }
    let url = if url.contains([' ', '(', ')', '<', '>']) {
        format!("<{}>", url.replace(['<', '>', '\n'], ""))
    } else {
        url.to_owned()
    };
    let old = spans.iter().find(|span| {
        span.mark == Mark::Link && span.outer.start < range.end && range.start < span.outer.end
    });
    let (outer, inner) = match old {
        Some(old) => (old.outer.clone(), old.inner.clone()),
        None => {
            // El enlace envuelve enteros los formatos que solo tocaba en parte.
            loop {
                let before = range.clone();
                for span in spans {
                    let touches = span.outer.start < range.end && range.start < span.outer.end;
                    let inside = span.inner.start <= range.start && range.end <= span.inner.end;
                    if touches && (!inside || span.mark == Mark::Code) {
                        range.start = range.start.min(span.outer.start);
                        range.end = range.end.max(span.outer.end);
                    }
                }
                if range == before {
                    break;
                }
            }
            (range.clone(), range)
        }
    };
    let label = &text[inner];
    let new = if url.is_empty() {
        label.to_owned()
    } else {
        format!("[{label}]({url})")
    };
    let start = outer.start + usize::from(!url.is_empty());
    Some((
        format!("{}{new}{}", &text[..outer.start], &text[outer.end..]),
        start..start + label.len(),
    ))
}

// -------------------------------------------------------------------- Bloques

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Text,
    Heading(usize),
    Bullet,
    Number,
    Task,
    Quote,
    Code,
    /// Separador, imagen, tabla o HTML: se mueve entero, pero no se convierte.
    Other,
}

impl Kind {
    pub fn item(self) -> bool {
        matches!(self, Self::Bullet | Self::Number | Self::Task)
    }
}

pub(super) fn eol(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

pub(super) fn kind(block: &Block) -> Kind {
    match &block.item {
        Some(item) => match item.marker {
            Marker::Bullet => Kind::Bullet,
            Marker::Number(_) => Kind::Number,
            Marker::Task(..) => Kind::Task,
        },
        None if block.heading > 0 => Kind::Heading(block.heading),
        None if block.line => Kind::Quote,
        None if block.inside.is_some() => Kind::Code,
        None if block.quote
            || block.rule
            || block.code
            || block.literal
            || block.image.is_some()
            || block.sound.is_some()
            || !block.rows.is_empty() =>
        {
            Kind::Other
        }
        None => Kind::Text,
    }
}

fn depth(block: &Block) -> usize {
    block.item.as_ref().map_or(0, |item| item.depth)
}

/// El bloque empieza algo que se mueve como una pieza. Las líneas de una cita van juntas.
pub(super) fn head(list: &[Block], i: usize) -> bool {
    let block = &list[i];
    !block.meta && !block.blank && !(block.line && i > 0 && list[i - 1].line)
}

/// Último bloque de la pieza que empieza en `i`: un elemento de lista arrastra a sus hijos.
pub(super) fn last(list: &[Block], i: usize) -> usize {
    let mut end = i;
    for (j, block) in list.iter().enumerate().skip(i + 1) {
        let quote = list[i].line && block.line;
        let child = list[i].item.is_some() && block.item.is_some();
        if quote || (child && depth(block) > depth(&list[i])) {
            end = j;
        } else if !(block.blank && list[i].item.is_some()) {
            break;
        }
    }
    end
}

/// Bloque que contiene el byte `at`.
pub(super) fn block_at(list: &[Block], at: usize) -> usize {
    list.iter()
        .position(|block| at <= block.range.end)
        .unwrap_or(list.len().saturating_sub(1))
}

/// Principio de la pieza a la que pertenece el bloque `i`.
pub(super) fn head_of(list: &[Block], mut i: usize) -> usize {
    while list[i].line && i > 0 && list[i - 1].line {
        i -= 1;
    }
    i
}

fn piece(list: &[Block], i: usize) -> Range<usize> {
    list[i].range.start..list[last(list, i)].range.end
}

fn before(list: &[Block], i: usize) -> Option<usize> {
    (0..i).rev().find(|j| !list[*j].blank && !list[*j].meta)
}

fn after(list: &[Block], i: usize) -> Option<usize> {
    (i + 1..list.len()).find(|j| !list[*j].blank)
}

/// Separación entre dos bloques: respeta la que había si basta para no fundirlos.
fn gap(a: Kind, b: Kind, old: &str, eol: &str) -> String {
    let loose = |kind| matches!(kind, Kind::Heading(_) | Kind::Code);
    let list = a.item() && b.item();
    let need = if list || loose(a) || loose(b) { 1 } else { 2 };
    if old.trim().is_empty() && old.matches('\n').count() >= need {
        return old.to_owned();
    }
    eol.repeat(if list { 1 } else { 2 })
}

fn indent_of<'a>(text: &'a str, block: &Block) -> &'a str {
    let line = &text[block.range.clone()];
    &line[..line.len() - line.trim_start().len()]
}

/// Cambia la sangría `old` por `new` en todas las líneas.
fn reindent(raw: &str, old: &str, new: &str) -> String {
    raw.split_inclusive('\n')
        .map(|line| {
            if line.trim().is_empty() {
                line.to_owned()
            } else if let Some(rest) = line.strip_prefix(old) {
                format!("{new}{rest}")
            } else {
                format!("{new}{}", line.trim_start())
            }
        })
        .collect()
}

/// Número con el que empieza un elemento, y dónde está escrito.
fn number(raw: &str) -> Option<(Range<usize>, u64)> {
    let start = raw.len() - raw.trim_start().len();
    let digits = raw[start..].bytes().take_while(u8::is_ascii_digit).count();
    let range = start..start + digits;
    Some((range.clone(), raw[range].parse().ok()?))
}

fn with_number(raw: &str, value: u64) -> String {
    let mut raw = raw.to_owned();
    if let Some((range, _)) = number(&raw) {
        raw.replace_range(range, &value.to_string());
    }
    raw
}

/// Corrige los números de la lista que hay en `near`, desde el menor que tuviera.
pub(super) fn renumber(text: &mut String, near: usize, caret: &mut usize) {
    let list = blocks(text);
    let i = block_at(&list, near);
    let part = |j: usize| list[j].item.is_some() || list[j].blank;
    if list[i].item.is_none() {
        return;
    }
    let mut first = i;
    while first > 0 && part(first - 1) {
        first -= 1;
    }
    // Cada nivel lleva su cuenta: (números vistos, valor inicial).
    let mut levels: Vec<Vec<(Range<usize>, u64)>> = Vec::new();
    let mut runs: Vec<Vec<(Range<usize>, u64)>> = Vec::new();
    for block in list[first..]
        .iter()
        .take_while(|b| b.item.is_some() || b.blank)
    {
        let Some(item) = &block.item else { continue };
        while levels.len() > item.depth + 1 {
            runs.extend(levels.pop());
        }
        while levels.len() <= item.depth {
            levels.push(Vec::new());
        }
        if matches!(item.marker, Marker::Number(_)) {
            let at = block.range.start;
            if let Some((range, value)) = number(&text[block.range.clone()]) {
                levels[item.depth].push((at + range.start..at + range.end, value));
            }
        } else if let Some(level) = levels.last_mut()
            && !level.is_empty()
        {
            runs.push(std::mem::take(level));
        }
    }
    runs.extend(levels);
    let mut changes: Vec<(Range<usize>, String)> = Vec::new();
    for run in runs {
        let start = run.iter().map(|(_, n)| *n).min().unwrap_or(1);
        for (i, (range, old)) in run.into_iter().enumerate() {
            let new = start + i as u64;
            if new != old {
                changes.push((range, new.to_string()));
            }
        }
    }
    changes.sort_by_key(|(range, _)| range.start);
    for (range, new) in changes.into_iter().rev() {
        if range.end <= *caret {
            *caret = *caret + new.len() - range.len();
        }
        text.replace_range(range, &new);
    }
}

/// Quita la pieza que empieza en `i`. El cursor queda donde estaba.
pub(super) fn remove(text: &str, i: usize) -> Edit {
    let list = blocks(text);
    let range = piece(&list, i);
    let (prev, next) = (before(&list, i), after(&list, last(&list, i)));
    // El siguiente hereda el número: una sublista que no empieza en 1 no se reconoce.
    let heir = |n: &Block| {
        let rest = &text[n.range.start..];
        match number(&text[range.clone()]) {
            Some((_, value))
                if kind(&list[i]) == Kind::Number
                    && kind(n) == Kind::Number
                    && depth(n) == depth(&list[i]) =>
            {
                with_number(rest, value)
            }
            _ => rest.to_owned(),
        }
    };
    let (mut out, caret) = match (prev, next) {
        (Some(p), Some(n)) => {
            let (p, n) = (&list[p], &list[n]);
            let gaps = [
                &text[p.range.end..range.start],
                &text[range.end..n.range.start],
            ];
            let old = gaps.into_iter().min_by_key(|gap| gap.len()).unwrap();
            let gap = gap(kind(p), kind(n), old, eol(text));
            let caret = p.range.end + gap.len();
            let rest = heir(n);
            (format!("{}{gap}{rest}", &text[..p.range.end]), caret)
        }
        (Some(p), None) => {
            let end = list[p].range.end;
            let tail = if text[range.end..].contains('\n') {
                eol(text)
            } else {
                ""
            };
            (format!("{}{tail}", &text[..end]), end)
        }
        (None, Some(n)) => (
            format!("{}{}", &text[..range.start], heir(&list[n])),
            range.start,
        ),
        (None, None) => (text[..range.start].to_owned(), range.start),
    };
    let mut caret = caret;
    renumber(&mut out, caret, &mut caret);
    Edit::new(out, caret)
}

/// Coloca `raw` delante del bloque que empieza en `at`, o al final si no hay ninguno.
fn insert(text: &str, at: Option<usize>, raw: &str, of: Kind) -> Edit {
    let list = blocks(text);
    let eol = eol(text);
    let next = at.and_then(|at| list.iter().position(|b| b.range.start == at && !b.blank));
    let prev = before(&list, next.unwrap_or(list.len()));
    let start = prev.map_or_else(|| front(text), |p| list[p].range.end);
    let raw = if of.item() {
        let near = next
            .filter(|n| list[*n].item.is_some())
            .or(prev.filter(|p| list[*p].item.is_some()));
        let new = near.map_or("", |near| indent_of(text, &list[near]));
        let old = &raw[..raw.len() - raw.trim_start().len()];
        let value = match (next, prev) {
            (Some(n), _) if kind(&list[n]) == Kind::Number => number(&text[list[n].range.clone()]),
            (_, Some(p)) if kind(&list[p]) == Kind::Number && near == prev => {
                number(&text[list[p].range.clone()]).map(|(at, value)| (at, value + 1))
            }
            _ => None,
        };
        let raw = reindent(raw, old, new);
        if of == Kind::Number {
            with_number(&raw, value.map_or(1, |(_, value)| value))
        } else {
            raw
        }
    } else {
        raw.to_owned()
    };
    let end = next.map_or(text.len(), |n| list[n].range.start);
    let old = &text[start..end];
    let mut out = text[..start].to_owned();
    if let Some(p) = prev {
        out.push_str(&gap(kind(&list[p]), of, old, eol));
    }
    let mut caret = out.len();
    out.push_str(&raw);
    if let Some(n) = next {
        out.push_str(&gap(of, kind(&list[n]), "", eol));
        out.push_str(&text[end..]);
    } else if old.contains('\n') {
        out.push_str(eol);
    }
    if of == Kind::Number || next.is_some_and(|n| kind(&list[n]) == Kind::Number) {
        let near = caret + raw.len();
        renumber(&mut out, near, &mut caret);
    }
    Edit::new(out, caret)
}

/// ¿Puede la pieza `i` colocarse delante del bloque `to` (o al final)?
pub(super) fn fits(list: &[Block], i: usize, to: Option<usize>) -> bool {
    let end = last(list, i);
    match to {
        Some(to) => {
            head(list, to)
                && !(i..=end).contains(&to)
                // Un párrafo entre elementos anidados convertiría a los hijos en código.
                && (list[i].item.is_some() || depth(&list[to]) == 0)
        }
        None => true,
    }
}

/// Mueve la pieza `i` delante de `to`, o al final.
pub(super) fn relocate(text: &str, i: usize, to: Option<usize>) -> Option<Edit> {
    let list = blocks(text);
    if !fits(&list, i, to) {
        return None;
    }
    let range = piece(&list, i);
    let next = after(&list, last(&list, i));
    if to == next {
        return None;
    }
    let raw = text[range.clone()].to_owned();
    let rest = remove(text, i).text;
    let shorter = text.len() - rest.len();
    let at = to.map(|to| {
        let at = list[to].range.start;
        if at > range.start { at - shorter } else { at }
    });
    // Al quitar la pieza, renumerar puede desplazar unos bytes el destino.
    let at = at.map(|at| {
        blocks(&rest)
            .iter()
            .filter(|b| !b.blank && !b.meta)
            .map(|b| b.range.start)
            .min_by_key(|start| start.abs_diff(at))
            .unwrap_or(at)
    });
    let edit = insert(&rest, at, &raw, kind(&list[i]));
    (edit.text != text).then_some(edit)
}

/// Un paso arriba o abajo, sin meterse dentro de la pieza vecina.
pub(super) fn step(text: &str, i: usize, up: bool) -> Option<Edit> {
    let list = blocks(text);
    let own = depth(&list[i]);
    if up {
        let to = (0..i)
            .rev()
            .find(|j| head(&list, *j) && depth(&list[*j]) <= own)?;
        return relocate(text, i, Some(to));
    }
    let next = after(&list, last(&list, i))?;
    relocate(text, i, after(&list, last(&list, next)))
}

pub(super) fn duplicate(text: &str, i: usize) -> Edit {
    let list = blocks(text);
    let end = last(&list, i);
    let raw = text[piece(&list, i)].to_owned();
    put_after(text, end, &raw, kind(&list[i]), indent_of(text, &list[i]))
}

fn put_after(text: &str, end: usize, raw: &str, of: Kind, indent: &str) -> Edit {
    let list = blocks(text);
    let eol = eol(text);
    let at = list[end].range.end;
    let mut out = text[..at].to_owned();
    let next = after(&list, end);
    let old = &text[at..next.map_or(text.len(), |n| list[n].range.start)];
    let own = &raw[..raw.len() - raw.trim_start().len()];
    let raw = if of.item() {
        reindent(raw, own, indent)
    } else {
        raw.to_owned()
    };
    let before = if list[end].meta { "" } else { old };
    if !list[end].meta {
        out.push_str(&gap(kind(&list[end]), of, before, eol));
    }
    let mut caret = out.len();
    out.push_str(&raw);
    if let Some(n) = next {
        let old = if raw.is_empty() { "" } else { old };
        out.push_str(&gap(of, kind(&list[n]), old, eol));
        out.push_str(&text[list[n].range.start..]);
    } else if old.contains('\n') {
        out.push_str(eol);
    }
    if of == Kind::Number {
        let near = caret + raw.len();
        renumber(&mut out, near, &mut caret);
    }
    Edit::new(out, caret)
}

/// Añade debajo un bloque vacío. Tras un elemento de lista, otro del mismo tipo.
pub(super) fn add_after(text: &str, i: usize) -> Edit {
    let list = blocks(text);
    let of = kind(&list[i]);
    let end = last(&list, i);
    if !of.item() {
        return put_after(text, end, "", Kind::Text, "");
    }
    let raw = wrap("", of, eol(text));
    let mut edit = put_after(text, end, &raw, of, indent_of(text, &list[i]));
    edit.caret = line_end(&edit.text, edit.caret);
    edit
}

/// Deja debajo de la pieza `i` un párrafo vacío, aunque sea de una lista.
pub(super) fn place_after(text: &str, i: usize) -> Edit {
    put_after(text, last(&blocks(text), i), "", Kind::Text, "")
}

/// Bloque vacío de un tipo y posición del cursor dentro de él.
pub(super) fn template(kind: Kind, eol: &str) -> (String, usize) {
    let raw = if kind == Kind::Other {
        "---".to_owned()
    } else {
        wrap("", kind, eol)
    };
    let caret = match kind {
        Kind::Code => raw.find('\n').map_or(0, |i| i + 1),
        Kind::Other => 0,
        _ => raw.len(),
    };
    (raw, caret)
}

/// Contenido de un bloque sin los símbolos que lo hacen ser lo que es.
fn plain(text: &str, list: &[Block], i: usize) -> String {
    let block = &list[i];
    let own = &text[block.content(text)];
    match kind(block) {
        Kind::Heading(_) => {
            let first = &text[block.range.clone()];
            if !first.trim_start().starts_with('#') {
                let last = first.rfind('\n').unwrap_or(first.len());
                return first[..last].trim_end().to_owned();
            }
            let bare = own.trim_end().trim_end_matches('#');
            if bare.is_empty() || bare.ends_with(blank) {
                bare.trim_end().to_owned()
            } else {
                own.trim_end().to_owned()
            }
        }
        Kind::Quote => list[i..=last(list, i)]
            .iter()
            .map(|line| &text[line.content(text)])
            .collect::<Vec<_>>()
            .join("\n"),
        kind if kind.item() => own
            .lines()
            .map(str::trim_start)
            .collect::<Vec<_>>()
            .join("\n"),
        _ => own.replace("\r\n", "\n"),
    }
}

fn wrap(plain: &str, kind: Kind, eol: &str) -> String {
    let lines = |first: &str, rest: &str| {
        plain
            .split('\n')
            .enumerate()
            .map(|(i, line)| match i {
                0 => format!("{first}{line}"),
                _ if line.is_empty() => rest.trim_end().to_owned(),
                _ => format!("{rest}{line}"),
            })
            .collect::<Vec<_>>()
            .join(eol)
    };
    match kind {
        Kind::Text | Kind::Other => lines("", ""),
        Kind::Heading(level) => {
            let words: Vec<_> = plain
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            format!("{} {}", "#".repeat(level), words.join(" "))
        }
        Kind::Bullet => lines("- ", "  "),
        Kind::Number => lines("1. ", "   "),
        Kind::Task => lines("- [ ] ", "  "),
        Kind::Quote => lines("> ", "> "),
        Kind::Code => {
            let mut fence = "```".to_owned();
            while plain.contains(&fence) {
                fence.push('`');
            }
            format!("{fence}{eol}{}{eol}{fence}", lines("", ""))
        }
    }
}

/// Convierte el bloque `i` en otro tipo. `caret` es la posición dentro de su contenido.
pub(super) fn convert(text: &str, i: usize, to: Kind) -> Edit {
    convert_as(text, i, to, "")
}

/// Como `convert`; si el destino es código, la valla lleva ese lenguaje.
pub(super) fn convert_as(text: &str, i: usize, to: Kind, language: &str) -> Edit {
    let list = blocks(text);
    let eol = eol(text);
    let from = kind(&list[i]);
    let body = plain(text, &list, i);
    let end = if list[i].line { last(&list, i) } else { i };
    let range = list[i].range.start..list[end].range.end;
    let own = if from.item() {
        indent_of(text, &list[i])
    } else {
        ""
    };
    let mut raw = wrap(&body, to, eol);
    if to == Kind::Code
        && !language.is_empty()
        && let Some(at) = raw.find(['\r', '\n'])
    {
        raw.insert_str(at, language);
    }
    let lead = match to {
        Kind::Heading(level) => level + 1,
        Kind::Bullet | Kind::Quote => 2,
        Kind::Number => 3,
        Kind::Task => 6,
        Kind::Code => raw.find('\n').map_or(0, |i| i + 1),
        _ => 0,
    };
    let mut tail = text[range.end..].to_owned();
    let mut base = "";
    if to.item() {
        base = own;
        raw = reindent(&raw, "", own);
    }
    if from.item() {
        // Los hijos siguen al nuevo contenido; si deja de ser lista, suben de nivel.
        let child = i + 1..=last(&list, i);
        let next = after(&list, i).filter(|n| list[*n].item.is_some());
        if to.item() {
            if !child.is_empty() {
                let stop = list[*child.end()].range.end - range.end;
                let first = after(&list, i).unwrap();
                let width = if to == Kind::Number { 3 } else { 2 };
                let new = format!("{own}{}", " ".repeat(width));
                let moved = reindent(&tail[..stop], indent_of(text, &list[first]), &new);
                // La primera línea es el salto que cierra el bloque anterior.
                tail = moved + &tail[stop..];
            }
        } else if let Some(next) = next
            && depth(&list[next]) > 0
        {
            let mut stop = next;
            while let Some(j) = after(&list, stop).filter(|j| depth(&list[*j]) > 0) {
                stop = j;
            }
            let stop = list[stop].range.end - range.end;
            let old = indent_of(text, &list[next]);
            let moved: String = tail[..stop]
                .split_inclusive('\n')
                .map(|line| {
                    line.strip_prefix(old)
                        .unwrap_or(line.trim_start_matches(blank))
                })
                .collect();
            tail = moved + &tail[stop..];
        }
    }
    let mut out = match before(&list, i) {
        Some(p) => {
            let p = &list[p];
            let gap = gap(kind(p), to, &text[p.range.end..range.start], eol);
            format!("{}{gap}", &text[..p.range.end])
        }
        None => text[..range.start].to_owned(),
    };
    let mut caret = out.len() + base.len() + lead;
    out.push_str(&raw);
    match after(&list, end) {
        Some(n) => {
            let rest = tail.trim_start_matches(['\r', '\n']);
            let old = &tail[..tail.len() - rest.len()];
            out.push_str(&gap(to, kind(&list[n]), old, eol));
            out.push_str(rest);
        }
        None => out.push_str(&tail),
    }
    if to == Kind::Number || from == Kind::Number {
        let near = caret;
        renumber(&mut out, near, &mut caret);
    }
    Edit::new(out, caret)
}

/// Mete o saca un elemento de lista un nivel, junto con sus hijos.
pub(super) fn shift(text: &str, i: usize, inward: bool, caret: usize) -> Option<Edit> {
    let list = blocks(text);
    let level = list[i].item.as_ref()?.depth;
    let old = indent_of(text, &list[i]);
    let mut run = (0..i)
        .rev()
        .take_while(|j| list[*j].item.is_some() || list[*j].blank);
    let mut fresh = false;
    let new = if inward {
        let sibling = run.find(|j| !list[*j].blank && depth(&list[*j]) <= level)?;
        if depth(&list[sibling]) < level {
            return None;
        }
        match (sibling + 1..i).find(|j| depth(&list[*j]) == level + 1) {
            Some(child) => indent_of(text, &list[child]).to_owned(),
            None => {
                fresh = true;
                let indent = indent_of(text, &list[sibling]);
                let line = &text[list[sibling].range.start + indent.len()..];
                let marker = line.find(char::is_whitespace).unwrap_or(1);
                format!("{indent}{}", " ".repeat(marker + 1))
            }
        }
    } else {
        let parent = run.find(|j| !list[*j].blank && depth(&list[*j]) < level)?;
        indent_of(text, &list[parent]).to_owned()
    };
    let range = piece(&list, i);
    let mut raw = reindent(&text[range.clone()], old, &new);
    if fresh {
        raw = with_number(&raw, 1);
    }
    let mut out = format!("{}{raw}{}", &text[..range.start], &text[range.end..]);
    let mut caret = (caret + new.len())
        .saturating_sub(old.len())
        .max(range.start);
    renumber(&mut out, range.start + new.len(), &mut caret);
    Some(Edit::new(out, caret))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_that_holds_a_drawing_becomes_a_sketch_fence() {
        let drawing = crate::sketch::write(&crate::sketch::Sketch::default());
        let text = format!("Antes\n\n{drawing}\n\nDespués");
        let edit = convert_as(&text, 2, Kind::Code, crate::sketch::LANGUAGE);
        assert_eq!(
            edit.text,
            format!("Antes\n\n```sketch\n{drawing}\n```\n\nDespués")
        );
    }

    fn all(text: &str) -> Vec<Span> {
        spans(text, 0..text.len())
    }

    #[test]
    fn effects_are_html_spans_that_toggle_on_and_off() {
        let shake = Mark::Effect(Effect::Shake);
        let text = "hola <span class=\"shake\">mundo</span> ya";
        let found = all(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].mark, shake);
        assert_eq!(&text[found[0].inner.clone()], "mundo");
        assert_eq!(
            &text[found[0].outer.clone()],
            "<span class=\"shake\">mundo</span>"
        );
        assert_eq!(all("a <span class='shake'>b</span>")[0].mark, shake);
        // Sin cerrar o con una clase que no es nuestra, es texto como cualquier otro.
        assert!(all("a <span class=\"shake\">b").is_empty());
        assert!(all("a <span class=\"rojo\">b</span>").is_empty());

        let plain = "di hola ya";
        let (on, range) = toggle(plain, &all(plain), &(3..7), shake, true).unwrap();
        assert_eq!(on, "di <span class=\"shake\">hola</span> ya");
        assert_eq!(&on[range.clone()], "hola");
        assert!(marked(&on, &all(&on), &range, shake));
        let (off, _) = toggle(&on, &all(&on), &range, shake, false).unwrap();
        assert_eq!(off, plain);
        assert_eq!(
            without_effects("**<span class=\"shake\">dos</span>** <span class='shake'>y</span>"),
            "**dos** y"
        );
    }

    /// `|` marca el cursor o los extremos de la selección.
    fn edit(source: &str, new: &str, split: bool) -> String {
        let parts: Vec<_> = source.split('|').collect();
        let text = parts.concat();
        let a = parts[0].len();
        let b = if parts.len() > 2 {
            a + parts[1].len()
        } else {
            a
        };
        let mut out = replace(&text, &all(&text), &(a..b), new, split);
        out.text.insert(out.caret, '|');
        out.text
    }

    #[test]
    fn properties_keep_what_they_do_not_touch() {
        let text = "---\ntags: [a, b]\nlista:\n  - x\n---\nhola\n";
        let with = set_property(text, "icon", Some("🌱"));
        assert_eq!(
            with,
            "---\ntags: [a, b]\nlista:\n  - x\nicon: 🌱\n---\nhola\n"
        );
        assert_eq!(property(&with, "icon").as_deref(), Some("🌱"));
        assert_eq!(set_property(&with, "icon", None), text);
        assert_eq!(
            set_property("hola", "icon", Some("🌱")),
            "---\nicon: 🌱\n---\nhola"
        );
        assert_eq!(
            set_property("---\nicon: 🌱\n---\nhola", "icon", None),
            "hola"
        );
        let odd = set_property("", "cover", Some("a \"b\": #c.png"));
        assert_eq!(property(&odd, "cover").as_deref(), Some("a \"b\": #c.png"));
        // Una raya al principio no es una cabecera de propiedades.
        for text in ["---\n\nuna frase\n\n---\n", "---\n", "--- \ntexto", "hola"] {
            assert_eq!(front(text), 0, "{text:?}");
        }
        assert_eq!(set_property("---\r\na: 1\r\n---\r\nx", "a", None), "x");
    }

    #[test]
    fn edits_keep_the_surrounding_format() {
        for (source, new, expected) in [
            ("**bo|ld**", "x", "**box|ld**"),
            ("**bold|**", " ", "**bold** |"),
            ("**a |b|**", "", "**a** |"),
            ("**|a| b**", "", "| **b**"),
            ("x |**bold|** y", "", "x | y"),
            ("**bo|ld** te|xt", "", "**bo|**xt"),
            ("te|xt **bo|ld** y", "", "te|**ld** y"),
            ("**|b|**", "", "|"),
            ("[a|b|](u) c", "", "[a|](u) c"),
            ("`a|`", " ", "`a |`"),
            ("***x|***", " ", "***x*** |"),
        ] {
            assert_eq!(edit(source, new, false), expected, "{source:?}");
        }
        assert_eq!(edit("**bo|ld**", "\n\n", true), "**bo**\n\n**|ld**");
        assert_eq!(edit("**bold|** x", "\n\n", true), "**bold**\n\n| x");
        assert_eq!(edit("a|b", "\n\n", true), "a\n\n|b");
    }

    #[test]
    fn format_is_added_and_removed_by_selection() {
        let run = |source: &str, mark| {
            let parts: Vec<_> = source.split('|').collect();
            let text = parts.concat();
            let range = parts[0].len()..parts[0].len() + parts[1].len();
            let spans = all(&text);
            let on = !marked(&text, &spans, &range, mark);
            toggle(&text, &spans, &range, mark, on).map(|(mut text, range)| {
                text.insert(range.end, '|');
                text.insert(range.start, '|');
                text
            })
        };
        for (source, mark, expected) in [
            ("a |b| c", Mark::Bold, "a **|b|** c"),
            ("a |b |c", Mark::Bold, "a **|b|** c"),
            ("a **|b|** c", Mark::Bold, "a |b| c"),
            ("**a |b| c**", Mark::Bold, "**a** |b| **c**"),
            ("**a** |b|", Mark::Italic, "**a** *|b|*"),
            ("|a **b** c|", Mark::Bold, "**|a b c|**"),
            ("|a *b* c|", Mark::Bold, "**|a *b* c|**"),
            ("*|b|*", Mark::Bold, "***|b|***"),
        ] {
            let got = run(source, mark).map(|t| t.replace('|', ""));
            assert_eq!(
                got.as_deref(),
                Some(&*expected.replace('|', "")),
                "{source:?}"
            );
        }
    }

    #[test]
    fn links_are_added_changed_and_removed() {
        let set = |text: &str, part: &str, url: &str| {
            let start = text.find(part).unwrap();
            link(text, &all(text), &(start..start + part.len()), url)
                .unwrap()
                .0
        };
        assert_eq!(set("a uno b", "uno", "x.y"), "a [uno](x.y) b");
        assert_eq!(set("a [uno](x.y) b", "un", "z"), "a [uno](z) b");
        assert_eq!(set("a [uno](x.y) b", "uno", ""), "a uno b");
        assert_eq!(set("a **uno dos**", "dos", "z"), "a **uno [dos](z)**");
        assert_eq!(set("a", "a", "una ruta"), "[a](<una ruta>)");
    }

    #[test]
    fn blocks_move_without_merging() {
        let text = "# T\n\nuno\n\n- a\n  - hijo\n- b\n\ndos\n";
        let list = blocks(text);
        let find = |word: &str| block_at(&list, text.find(word).unwrap());
        let moved = relocate(text, find("dos"), Some(find("uno"))).unwrap();
        assert_eq!(moved.text, "# T\n\ndos\n\nuno\n\n- a\n  - hijo\n- b\n");
        let moved = relocate(text, find("- a"), None).unwrap();
        assert_eq!(moved.text, "# T\n\nuno\n\n- b\n\ndos\n\n- a\n  - hijo\n");
        // Un párrafo no puede quedar entre un elemento y sus hijos.
        assert!(relocate(text, find("uno"), Some(find("hijo"))).is_none());
        let moved = relocate(text, find("- b"), Some(find("hijo"))).unwrap();
        assert_eq!(moved.text, "# T\n\nuno\n\n- a\n  - b\n  - hijo\n\ndos\n");
        let moved = step("1. a\n2. b\n3. c\n", 0, false).unwrap();
        assert_eq!(moved.text, "1. b\n2. a\n3. c\n");
        let moved = step("1. a\n2. b\n3. c", 2, true).unwrap();
        assert_eq!(moved.text, "1. a\n2. c\n3. b");
    }

    #[test]
    fn blocks_convert_and_come_back() {
        let kinds = [
            Kind::Heading(2),
            Kind::Bullet,
            Kind::Number,
            Kind::Task,
            Kind::Quote,
            Kind::Code,
        ];
        for eol in ["\n", "\r\n"] {
            let text = format!("antes{eol}{eol}un **texto**{eol}{eol}después{eol}");
            for to in kinds {
                let there = convert(&text, 2, to);
                let list = blocks(&there.text);
                let i = block_at(&list, there.caret);
                assert_eq!(kind(&list[i]), to, "{:?}", there.text);
                assert!(there.text[there.caret..].starts_with("un **texto**"));
                let i = head_of(&list, i);
                assert_eq!(convert(&there.text, i, Kind::Text).text, text, "{to:?}");
            }
        }
        let text = "- a\n    - b\n    - c\n- d\n";
        assert_eq!(convert(text, 1, Kind::Text).text, "- a\n\nb\n\n- c\n- d\n");
        assert_eq!(
            convert(text, 0, Kind::Number).text,
            "1. a\n   - b\n   - c\n- d\n"
        );
    }

    #[test]
    fn items_change_level_with_their_children() {
        let text = "1. a\n2. b\n   - hijo\n3. c\n";
        let inward = shift(text, 1, true, 8).unwrap();
        assert_eq!(inward.text, "1. a\n   1. b\n      - hijo\n2. c\n");
        let back = shift(&inward.text, 1, false, inward.caret).unwrap();
        assert_eq!(back.text, text);
        assert!(shift(text, 0, true, 3).is_none());
        assert!(shift(text, 0, false, 3).is_none());
    }

    /// Ninguna operación puede perder contenido ni fallar, sea cual sea la nota.
    #[test]
    fn operations_never_lose_content() {
        let parts = [
            "texto {}\n",
            "\n",
            "\n\n",
            "# título {}\n",
            "- punto {}\n",
            "  - hijo {}\n",
            "    - nieto {}\n",
            "1. uno {}\n",
            "   1. sub {}\n",
            "- [ ] tarea {}\n",
            "> cita {}\n",
            "```\ncódigo {}\n\nfin\n```\n",
            "---\n",
            "| a{} | b |\n|---|---|\n| c | d |\n",
            "\t- tab {}\n",
            "**negra {}** y `x`\n",
            "![i{}](a.png)\n",
            "<div>{}</div>\n",
        ];
        let words = |text: &str| {
            let mut words: Vec<_> = text
                .split(|c: char| !c.is_ascii_digit())
                .filter(|w| w.len() == 4)
                .map(str::to_owned)
                .collect();
            words.sort();
            words
        };
        let mut seed = 7_u64;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize % n
        };
        for round in 0..6_000 {
            let mut text = String::new();
            if next(4) == 0 {
                text.push_str("---\nicon: x\n---\n");
            }
            for n in 0..next(9) + 1 {
                text.push_str(&parts[next(parts.len())].replace("{}", &format!("{}", 1000 + n)));
            }
            if round % 3 == 0 {
                text = text.trim_end().to_owned();
            }
            if round % 5 == 0 {
                text = text.replace('\n', "\r\n");
            }
            let list = blocks(&text);
            let heads: Vec<_> = (0..list.len()).filter(|i| head(&list, *i)).collect();
            if heads.is_empty() {
                continue;
            }
            let i = heads[next(heads.len())];
            let to = heads.get(next(heads.len() + 1)).copied();
            let kinds = [
                Kind::Text,
                Kind::Heading(1),
                Kind::Bullet,
                Kind::Number,
                Kind::Task,
                Kind::Quote,
                Kind::Code,
            ];
            let mut results = vec![
                ("mover", relocate(&text, i, to)),
                ("subir", step(&text, i, true)),
                ("bajar", step(&text, i, false)),
                ("entrar", shift(&text, i, true, list[i].range.start)),
                ("salir", shift(&text, i, false, list[i].range.start)),
                ("añadir", Some(add_after(&text, i))),
            ];
            if kind(&list[i]) != Kind::Other {
                results.push(("convertir", Some(convert(&text, i, kinds[next(7)]))));
            }
            for (name, edit) in results {
                let Some(edit) = edit else { continue };
                assert_eq!(
                    words(&edit.text),
                    words(&text),
                    "{name} {text:?} → {:?}",
                    edit.text
                );
                assert!(edit.text.is_char_boundary(edit.caret), "{name} {text:?}");
                assert_eq!(front(&edit.text), front(&text), "{name} {text:?}");
                blocks(&edit.text);
            }
            let copy = duplicate(&text, i);
            assert!(words(&copy.text).len() >= words(&text).len());
            let gone = remove(&text, i);
            assert!(
                gone.text.len() <= text.len() + 2,
                "{text:?} → {:?}",
                gone.text
            );
            assert!(gone.text.is_char_boundary(gone.caret));
        }
    }
}

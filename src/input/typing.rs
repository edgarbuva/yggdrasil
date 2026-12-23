//! Qué hace cada tecla cuando los símbolos de Markdown no se ven. Funciones puras: el
//! cursor es siempre un byte del texto, en la posición que seguiría el formato visible.
use super::{
    markdown::{Block, line_end, line_start},
    table,
    visual::{self, Edit, Kind, Mark, Span},
};
use std::ops::Range;

/// Tramos de `raw` que no se dibujan: símbolos, escapes y sangrías de continuación.
pub fn hidden(raw: &str, spans: &[Span]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    for span in spans {
        out.push(span.outer.start..span.inner.start);
        out.push(span.inner.end..span.outer.end);
    }
    let literal = |at: usize| {
        spans.iter().any(|span| {
            span.mark == Mark::Code && span.outer.contains(&at)
                || span.mark == Mark::Link && (span.inner.end..span.outer.end).contains(&at)
        })
    };
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\'
                if !literal(i)
                    && bytes
                        .get(i + 1)
                        .is_some_and(|b| b.is_ascii_punctuation() || *b == b'\n') =>
            {
                out.push(i..i + 1);
                i += 1;
            }
            b'\r' => out.push(i..i + 1),
            b'\n' => {
                let end = i
                    + 1
                    + raw[i + 1..]
                        .bytes()
                        .take_while(|b| matches!(b, b' ' | b'\t'))
                        .count();
                out.push(i + 1..end);
            }
            _ => {}
        }
        i += 1;
    }
    out.retain(|range| !range.is_empty());
    out.sort_by_key(|range| (range.start, range.end));
    let mut merged: Vec<Range<usize>> = Vec::new();
    for range in out {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

/// El cursor puede quedarse en él.
fn stop(block: &Block) -> bool {
    !block.meta && !block.gap
}

pub fn next(list: &[Block], i: usize) -> Option<usize> {
    (i + 1..list.len()).find(|j| stop(&list[*j]))
}

pub fn previous(list: &[Block], i: usize) -> Option<usize> {
    (0..i).rev().find(|j| stop(&list[*j]))
}

/// Bloque en el que cae `at`, saltando los que no admiten cursor.
pub fn home(list: &[Block], at: usize) -> usize {
    let i = visual::block_at(list, at);
    if stop(&list[i]) {
        return i;
    }
    next(list, i).or_else(|| previous(list, i)).unwrap_or(i)
}

/// Formato de una celda de tabla.
pub fn cell_spans(text: &str, range: &Range<usize>) -> Vec<Span> {
    visual::spans(text, range.clone())
}

/// Si `at` cae en una tabla, la lista con sus celdas abiertas como bloques de texto.
fn opened(text: &str, list: &[Block], at: usize) -> Option<Vec<Block>> {
    table::is(&list[home(list, at)]).then(|| table::open(text, list, at))
}

/// Principio y final de lo que se edita en `at`: el bloque o la celda.
pub fn bounds(text: &str, list: &[Block], at: usize) -> Range<usize> {
    match opened(text, list, at) {
        Some(open) => edges(text, &open, home(&open, at)),
        None => edges(text, list, home(list, at)),
    }
}

pub fn spans(text: &str, block: &Block) -> Vec<Span> {
    if block.visual() && block.inside.is_none() {
        visual::spans(text, block.content(text))
    } else {
        Vec::new()
    }
}

/// Tramos ocultos de un bloque, en bytes del documento.
fn veiled(text: &str, block: &Block) -> Vec<Range<usize>> {
    if !block.visual() {
        return Vec::new();
    }
    let content = block.content(text);
    let raw = &text[content.clone()];
    if block.inside.is_some() {
        return raw
            .match_indices('\r')
            .map(|(i, _)| content.start + i..content.start + i + 1)
            .collect();
    }
    hidden(raw, &visual::spans(raw, 0..raw.len()))
        .into_iter()
        .map(|range| range.start + content.start..range.end + content.start)
        .collect()
}

/// Lleva `at` a la posición canónica: lo que se escriba continúa el carácter de la izquierda.
pub fn settle(text: &str, list: &[Block], at: usize) -> usize {
    if let Some(open) = opened(text, list, at) {
        return settle(text, &open, at);
    }
    let block = &list[home(list, at)];
    if block.solid() {
        return block.range.start;
    }
    if !block.visual() {
        return at.clamp(block.range.start, block.range.end);
    }
    let content = block.content(text);
    let mut at = at.clamp(content.start, content.end);
    let spans = spans(text, block);
    for _ in 0..8 {
        let from = at;
        for Span { outer, inner, mark } in &spans {
            if outer.start < at && at <= inner.start {
                at = outer.start;
            } else if matches!(mark, Mark::Code | Mark::Link | Mark::Footnote | Mark::Note) {
                // Código, enlaces y notas al pie se terminan solos al salir de ellos.
                if inner.end <= at && at < outer.end && outer.start < at {
                    at = outer.end;
                }
            } else if inner.end < at && at <= outer.end {
                at = inner.end;
            }
        }
        if at == from {
            break;
        }
    }
    for range in veiled(text, block) {
        let inside = range.start < at && at <= range.end;
        if text[range.clone()].starts_with([' ', '\t']) {
            if range.contains(&at) {
                at = range.end;
            }
        } else if inside && text[range.clone()].starts_with(['\\', '\r']) {
            at = range.start;
        }
    }
    at
}

fn cluster(text: &str, at: usize, forward: bool) -> usize {
    let mut cursor = unicode_segmentation::GraphemeCursor::new(at, text.len(), true);
    let found = if forward {
        cursor.next_boundary(text, 0)
    } else {
        cursor.prev_boundary(text, 0)
    };
    found
        .ok()
        .flatten()
        .unwrap_or(if forward { text.len() } else { 0 })
}

/// Carácter visible que sigue a `at` dentro de su bloque, con los símbolos que lo separan.
fn visible_after(text: &str, block: &Block, at: usize) -> Option<Range<usize>> {
    let end = if block.visual() {
        block.content(text).end
    } else {
        block.range.end
    };
    let mut start = at;
    for range in veiled(text, block) {
        if range.start <= start && start < range.end {
            start = range.end;
        }
    }
    (start < end && !block.solid()).then(|| start..cluster(text, start, true).min(end))
}

fn visible_before(text: &str, block: &Block, at: usize) -> Option<Range<usize>> {
    let first = if block.visual() {
        block.content(text).start
    } else {
        block.range.start
    };
    let mut end = at;
    for range in veiled(text, block).iter().rev() {
        if range.start < end && end <= range.end {
            end = range.start;
        }
    }
    (end > first && !block.solid()).then(|| cluster(text, end, false).max(first)..end)
}

/// Principio y final de un bloque para el cursor.
pub fn edges(text: &str, list: &[Block], i: usize) -> Range<usize> {
    if table::is(&list[i]) {
        let mut cells = list[i].rows.iter().flatten();
        let first = cells
            .next()
            .map_or(0, |cell| table::shown(text, cell, 0).start);
        let last = list[i].rows.iter().flatten().last();
        let end = last.map_or(first, |cell| table::end(text, cell));
        return first..end.max(first);
    }
    let content = if list[i].visual() {
        list[i].content(text)
    } else {
        list[i].range.clone()
    };
    settle(text, list, content.start)..settle(text, list, content.end)
}

pub fn step(text: &str, list: &[Block], at: usize, forward: bool) -> usize {
    if let Some(open) = opened(text, list, at) {
        return step(text, &open, at, forward);
    }
    let i = home(list, at);
    if forward {
        if let Some(range) = visible_after(text, &list[i], at) {
            return settle(text, list, range.end);
        }
        next(list, i).map_or(at, |j| edges(text, list, j).start)
    } else {
        if let Some(range) = visible_before(text, &list[i], at) {
            return settle(text, list, range.start);
        }
        previous(list, i).map_or(at, |j| edges(text, list, j).end)
    }
}

fn eols(text: &str) -> usize {
    text.matches('\n').count()
}

/// Escribe en una línea vacía, separándola de sus vecinos para que no se fundan.
fn fill(text: &str, list: &[Block], i: usize, new: &str) -> (String, usize) {
    let loose =
        |block: &Block| block.heading > 0 || block.inside.is_some() || block.meta || block.rule;
    let line = list[i].range.clone();
    let eol = visual::eol(text);
    let full = |j: &usize| !list[*j].blank;
    let before = (0..i).rev().find(full).map_or(0, |p| {
        let need = if loose(&list[p]) { 1 } else { 2 };
        need - eols(&text[list[p].range.end..line.start]).min(need)
    });
    let after = (i + 1..list.len()).find(full).map_or(0, |n| {
        let need = if list[n].heading > 0 || list[n].inside.is_some() {
            1
        } else {
            2
        };
        need - eols(&text[line.end..list[n].range.start]).min(need)
    });
    let head = format!("{}{}", &text[..line.start], eol.repeat(before));
    let at = head.len();
    let out = format!("{head}{new}{}{}", eol.repeat(after), &text[line.end..]);
    (out, at)
}

/// La selección abarca todas las celdas de la tabla.
fn covers(text: &str, block: &Block, range: &Range<usize>) -> bool {
    let edges = {
        let mut cells = block.rows.iter().flatten();
        let first = cells
            .next()
            .map(|cell| table::shown(text, cell, range.start).start);
        let last = block.rows.iter().flatten().last();
        first.zip(last.map(|cell| table::end(text, cell)))
    };
    edges.is_some_and(|(first, last)| range.start <= first && range.end >= last)
}

/// Sustituye `range` por `new` conservando el formato y la estructura de alrededor.
/// En una tabla solo cambian las celdas: la tabla desaparece si se elige entera.
pub fn insert(text: &str, list: &[Block], range: &Range<usize>, new: &str) -> Edit {
    let mut range = range.clone();
    let mut partial = [None, None];
    for (side, at) in [range.start, range.end].into_iter().enumerate() {
        let k = visual::block_at(list, at);
        let block = &list[k];
        if !table::is(block) {
            continue;
        }
        if covers(text, block, &range) {
            range.start = range.start.min(block.range.start);
            range.end = range.end.max(block.range.end);
        } else {
            partial[side] = Some(k);
        }
    }
    match partial {
        [None, None] => {
            let i = home(list, range.start);
            let whole = table::is(&list[i]) && range == list[i].range;
            if whole && new.is_empty() {
                return visual::remove(text, i);
            }
            flow(text, list, &range, new)
        }
        [Some(a), Some(b)] if a == b => table::insert(text, &list[a], &range, new),
        [a, b] => across(text, list, &range, new, a, b),
    }
}

/// Una selección que entra o sale de una tabla: se vacían sus celdas y lo de fuera se
/// borra como siempre. Se edita de atrás hacia delante para no mover lo que falta.
fn across(
    text: &str,
    list: &[Block],
    range: &Range<usize>,
    new: &str,
    a: Option<usize>,
    b: Option<usize>,
) -> Edit {
    let full = |j: &usize| !list[*j].blank && !list[*j].gap && !list[*j].meta;
    let mut out = text.to_owned();
    let mut end = range.end;
    if let Some(b) = b {
        let table = &list[b];
        out = table::insert(&out, table, &(table.range.start..range.end), "").text;
        end = (0..b)
            .rev()
            .find(full)
            .map_or(range.start, |p| list[p].range.end);
    }
    let mut start = range.start;
    if let Some(a) = a {
        start = (a + 1..list.len())
            .find(full)
            .map_or(range.end, |n| list[n].range.start);
    }
    // Entre las dos tablas solo quedan bloques enteros: se borran como siempre.
    let middle = if a.is_some() { "" } else { new };
    let mut caret = range.start;
    if start < end || !middle.is_empty() {
        let cut = start..end.max(start);
        let edit = flow(&out, &super::markdown::blocks(&out), &cut, middle);
        (out, caret) = (edit.text, edit.caret);
    }
    if let Some(a) = a {
        let table = &list[a];
        let edit = table::insert(&out, table, &(range.start..table.range.end), new);
        (out, caret) = (edit.text, edit.caret);
    }
    Edit::new(out, caret)
}

/// Sustituye `range` cuando no corta ninguna tabla.
fn flow(text: &str, list: &[Block], range: &Range<usize>, new: &str) -> Edit {
    let i = home(list, range.start);
    let mut j = visual::block_at(list, range.end);
    if !stop(&list[j]) || j < i {
        j = previous(list, j).unwrap_or(i).max(i);
    }
    let block = &list[i];
    if range.is_empty() {
        if block.blank {
            let (out, at) = fill(text, list, i, new);
            return Edit::new(out, at + new.len());
        }
        if block.solid() {
            let edit = visual::add_after(text, i);
            let list = super::markdown::blocks(&edit.text);
            return insert(&edit.text, &list, &(edit.caret..edit.caret), new);
        }
    }
    let raw = |range: &Range<usize>| {
        let out = format!("{}{new}{}", &text[..range.start], &text[range.end..]);
        Edit::new(out, range.start + new.len())
    };
    if i == j {
        if block.solid() {
            return visual::remove(text, i);
        }
        if !block.visual() || block.inside.is_some() {
            return raw(range);
        }
        return visual::replace(text, &spans(text, block), range, new, new.contains('\n'));
    }
    let flow = |block: &Block| block.visual() && block.inside.is_none() || block.blank;
    let other = &list[j];
    if flow(block) && flow(other) {
        let mut range = range.clone();
        if !other.blank {
            range.end = range.end.max(other.content(text).start);
        }
        let mut all = spans(text, block);
        all.extend(spans(text, other));
        if all.is_empty() {
            return raw(&range);
        }
        return visual::replace(text, &all, &range, new, new.contains('\n'));
    }
    // Una valla o una tabla no se pueden fundir con un párrafo: cada lado pierde lo suyo.
    let eol = visual::eol(text);
    let (mut left, mut right) = (String::new(), String::new());
    if !block.solid() && !block.blank {
        let end = if block.visual() {
            block.content(text).end
        } else {
            block.range.end
        };
        left = text[range.start.min(end)..][..0].to_owned();
        left.push_str(new);
        left.push_str(&text[end..block.range.end]);
    }
    let start = if block.solid() || block.blank {
        block.range.start
    } else {
        range.start
    };
    if !other.solid() && !other.blank && range.end < other.range.end {
        let from = if other.visual() {
            other.content(text).start
        } else {
            other.range.start
        };
        right = format!(
            "{}{}",
            &text[other.range.start..from],
            &text[range.end.max(from)..other.range.end]
        );
    }
    let rest = &text[other.range.end..];
    let sep = if right.is_empty() || (start == 0 && left.is_empty()) {
        String::new()
    } else {
        eol.repeat(2)
    };
    let caret = start + if left.is_empty() { 0 } else { new.len() };
    Edit::new(format!("{}{left}{sep}{right}{rest}", &text[..start]), caret)
}

/// Quita la línea vacía `i` de modo que no quede otra en su lugar.
fn drop_blank(text: &str, list: &[Block], i: usize) -> Option<(String, usize)> {
    let first = (0..=i).rev().take_while(|j| list[*j].blank).last()?;
    let end = (i..list.len()).take_while(|j| list[*j].blank).last()?;
    let (top, bottom) = (first == 0 || list[first - 1].meta, end + 1 == list.len());
    let start = list[first].range.start;
    let mut lines = end - first + 1;
    if top && bottom {
        return None;
    }
    lines -= 1;
    if !top && !bottom && lines == 2 || top && lines == 1 || bottom && lines == 0 {
        lines = usize::from(!top);
    }
    let eol = visual::eol(text);
    let stop = if bottom {
        text.len()
    } else {
        list[end + 1].range.start
    };
    // Un final de archivo sin líneas vacías conserva su último salto.
    let lines = if bottom { lines - 1 } else { lines };
    Some((
        format!("{}{}{}", &text[..start], eol.repeat(lines), &text[stop..]),
        start,
    ))
}

/// Retroceso con el cursor en `at`. `None` si no hay nada que borrar.
pub fn back(text: &str, list: &[Block], at: usize) -> Option<Edit> {
    let i = home(list, at);
    let block = &list[i];
    let prev = previous(list, i);
    if let Some(open) = opened(text, list, at) {
        let cell = &open[home(&open, at)];
        if let Some(range) = visible_before(text, cell, at) {
            return Some(erase(text, list, cell, range));
        }
        let leave = || prev.map(|p| Edit::new(text.to_owned(), edges(text, list, p).end));
        return table::back(text, i, block, at).or_else(leave);
    }
    if block.solid() {
        return Some(visual::remove(text, i));
    }
    if let Some(range) = visible_before(text, block, at) {
        return Some(erase(text, list, block, range));
    }
    if block.blank {
        let end = prev.map(|p| edges(text, list, p).end);
        let (out, start) = drop_blank(text, list, i)?;
        return Some(Edit::new(out, end.unwrap_or(start)));
    }
    if block.inside.is_some() {
        return block
            .content(text)
            .is_empty()
            .then(|| visual::convert(text, i, Kind::Text));
    }
    if !block.visual() {
        return prev.map(|p| Edit::new(text.to_owned(), edges(text, list, p).end));
    }
    if visual::head_of(list, i) == i {
        match visual::kind(block) {
            Kind::Text => {}
            kind if kind.item() => {
                return visual::shift(text, i, false, at)
                    .or_else(|| Some(visual::convert(text, i, Kind::Text)));
            }
            _ => return Some(visual::convert(text, i, Kind::Text)),
        }
    }
    Some(join(text, list, prev?, i))
}

/// Suprimir con el cursor en `at`.
pub fn forward(text: &str, list: &[Block], at: usize) -> Option<Edit> {
    let i = home(list, at);
    let block = &list[i];
    if let Some(open) = opened(text, list, at) {
        // Al final de una celda no hay nada que traer de la siguiente.
        let cell = &open[home(&open, at)];
        return visible_after(text, cell, at).map(|range| erase(text, list, cell, range));
    }
    if block.solid() {
        return Some(visual::remove(text, i));
    }
    if let Some(range) = visible_after(text, block, at) {
        return Some(erase(text, list, block, range));
    }
    let n = next(list, i)?;
    if block.blank {
        let (out, start) = drop_blank(text, list, i)?;
        let list = super::markdown::blocks(&out);
        let at = home(&list, start);
        return Some(Edit::new(out.clone(), edges(&out, &list, at).start));
    }
    if list[n].blank {
        let (out, _) = drop_blank(text, list, n)?;
        return Some(Edit::new(out, at));
    }
    if !block.visual() || block.inside.is_some() {
        return None;
    }
    Some(join(text, list, i, n))
}

/// Borra un carácter visible de `block`, que puede ser una celda de `list`.
fn erase(text: &str, list: &[Block], block: &Block, mut range: Range<usize>) -> Edit {
    if block.visual() && block.inside.is_none() {
        // El escape y la sangría se van con el carácter al que acompañan.
        for veil in veiled(text, block) {
            let raw = &text[veil.clone()];
            if veil.end == range.start && raw == "\\" {
                range.start = veil.start;
            }
            if veil.start == range.end && raw.starts_with([' ', '\t']) {
                range.end = veil.end;
            }
        }
    }
    insert(text, list, &range, "")
}

/// Une el bloque `j` al final de `i`.
fn join(text: &str, list: &[Block], i: usize, j: usize) -> Edit {
    if list[i].blank
        && let Some((out, _)) = drop_blank(text, list, i)
    {
        // Lo borrado queda siempre antes de `j`.
        let caret = out.len() - (text.len() - edges(text, list, j).start);
        return Edit::new(out, caret);
    }
    if list[j].solid() || list[i].solid() || !list[i].visual() || list[i].inside.is_some() {
        return Edit::new(text.to_owned(), edges(text, list, i).end);
    }
    if !list[j].visual() || list[j].inside.is_some() {
        return Edit::new(text.to_owned(), edges(text, list, j).start);
    }
    let range = list[i].content(text).end..list[j].content(text).start;
    let caret = edges(text, list, i).end;
    Edit::new(
        format!("{}{}", &text[..range.start], &text[range.end..]),
        caret,
    )
}

/// Una línea con solo «-», «+» o «1.» ya se ve como viñeta, pero sin espacio detrás dejaría de
/// serlo al escribir («-texto»). Dice si hay que poner ese espacio antes de `typed`.
///
/// No lo pide lo que con ese signo es otra cosa: «--», «->», «+-», «1.5» o el propio espacio.
/// «*» queda fuera porque también empieza una cursiva.
pub fn wants_space(text: &str, list: &[Block], at: usize, typed: &str) -> bool {
    let Some(first) = typed.chars().next() else {
        return false;
    };
    let block = &list[home(list, at)];
    if block.item.is_none() || block.literal || block.code {
        return false;
    }
    let line = text[..at].rfind('\n').map_or(0, |i| i + 1);
    if !text[at..].is_empty() && !text[at..].starts_with(['\n', '\r']) {
        return false;
    }
    let mark = text[line..at].trim_start();
    let digits = mark.bytes().take_while(u8::is_ascii_digit).count();
    match &mark[digits..] {
        "-" | "+" if digits == 0 => {
            !first.is_whitespace() && !matches!(first, '-' | '+' | '>' | '=' | '|')
        }
        "." | ")" if digits > 0 => first.is_alphabetic(),
        _ => false,
    }
}

/// Intro con el cursor en `at`.
pub fn enter(text: &str, list: &[Block], at: usize) -> Edit {
    let eol = visual::eol(text);
    let i = home(list, at);
    let block = &list[i];
    if table::is(block) {
        return table::enter(text, i, block, at);
    }
    let splice = |at: usize, new: &str| {
        Edit::new(
            format!("{}{new}{}", &text[..at], &text[at..]),
            at + new.len(),
        )
    };
    if block.solid() {
        return visual::add_after(text, i);
    }
    if block.inside.is_some() || !block.visual() && !block.blank {
        let line = &text[line_start(text, at)..at];
        let indent = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
        return splice(at, &format!("{eol}{indent}"));
    }
    if block.blank {
        return splice(at, eol);
    }
    let content = block.content(text);
    let empty = text[content.clone()].trim().is_empty();
    let first = at == content.start;
    let spans = spans(text, block);
    let kind = visual::kind(block);
    if kind.item() {
        if empty {
            return visual::shift(text, i, false, at)
                .unwrap_or_else(|| visual::convert(text, i, Kind::Text));
        }
        let line = &text[block.range.start..line_end(text, block.range.start)];
        let Some(prefix) = super::markdown::continuation(line).filter(|p| !p.is_empty()) else {
            return splice(at, eol);
        };
        let mut edit = visual::replace(text, &spans, &(at..at), &format!("{eol}{prefix}"), true);
        let near = edit.caret;
        visual::renumber(&mut edit.text, near, &mut edit.caret);
        return edit;
    }
    if block.line {
        if empty {
            let alone = !(i + 1 < list.len() && list[i + 1].line);
            let start = if i > 0 && list[i - 1].line {
                list[i - 1].range.end
            } else {
                block.range.start
            };
            if alone && start < block.range.start {
                let out = format!("{}{}", &text[..start], &text[block.range.end..]);
                let list = super::markdown::blocks(&out);
                return enter(&out, &list, edges(&out, &list, i - 1).end.min(start)).in_paragraph(
                    start,
                    text,
                    block.range.end,
                    eol,
                );
            }
            if alone {
                return visual::convert(text, i, Kind::Text);
            }
        }
        return visual::replace(text, &spans, &(at..at), &format!("{eol}> "), true);
    }
    if first && !empty {
        let mut edit = splice(block.range.start, &eol.repeat(2));
        edit.caret = at + eol.len() * 2;
        return edit;
    }
    let closed = at >= edges(text, list, i).end;
    if closed {
        // Al final del archivo ya hay un salto: basta con otro.
        let rest = &text[block.range.end..];
        let count = if rest == eol { 1 } else { 2 };
        let mut edit = splice(block.range.end, &eol.repeat(count));
        if count == 1 {
            edit.caret = edit.text.len();
        }
        return edit;
    }
    visual::replace(text, &spans, &(at..at), &eol.repeat(2), true)
}

impl Edit {
    /// Salir de una cita: lo que sigue es un párrafo normal.
    fn in_paragraph(self, start: usize, text: &str, end: usize, eol: &str) -> Self {
        let rest = &text[end..];
        let count = if rest == eol { 1 } else { 2 };
        let out = format!("{}{}{rest}", &text[..start], eol.repeat(count));
        let caret = if count == 1 {
            out.len()
        } else {
            start + eol.len() * 2
        };
        Self::new(out, caret)
    }
}

/// Añade un párrafo vacío al final.
pub fn append(text: &str) -> Edit {
    let eol = visual::eol(text);
    let have = text.len() - text.trim_end_matches(['\r', '\n']).len();
    let count = 2 - eols(&text[text.len() - have..]).min(2);
    let out = format!("{text}{}", eol.repeat(count));
    let caret = out.len();
    Edit::new(out, caret)
}

/// Coloca un bloque vacío de tipo `kind` donde está el cursor, o debajo si hay texto.
pub fn place(text: &str, list: &[Block], at: usize, kind: Kind, raw: Option<&str>) -> Edit {
    let i = home(list, at);
    let block = &list[i];
    if !block.blank {
        let empty = block.visual() && text[block.content(text)].trim().is_empty();
        if empty && kind != Kind::Other {
            return visual::convert(text, i, kind);
        }
        let edit = visual::place_after(text, i);
        let list = super::markdown::blocks(&edit.text);
        return place(&edit.text, &list, edit.caret, kind, raw);
    }
    let (raw, lead) = match raw {
        Some(raw) => (raw.to_owned(), 0),
        None => visual::template(kind, visual::eol(text)),
    };
    let (out, start) = fill(text, list, i, &raw);
    Edit::new(out, start + lead)
}

#[cfg(test)]
mod tests {
    use super::{super::markdown::blocks, *};

    #[test]
    fn a_footnote_definition_shows_its_number_and_edits_its_text() {
        let text = "Hola[^1].\n\n[^1]: Una nota.";
        let list = blocks(text);
        let start = text.find("[^1]:").unwrap();
        let spans = visual::spans(text, start..text.len());
        let note = spans.iter().find(|s| s.mark == Mark::Note).unwrap();
        assert_eq!(&text[note.outer.clone()], "[^1]:");
        assert_eq!(&text[note.inner.clone()], "1");
        // Escribir al final de la nota no entra en la marca ni la rompe.
        let edit = insert(text, &list, &(text.len()..text.len()), "!");
        assert_eq!(edit.text, "Hola[^1].\n\n[^1]: Una nota.!");
    }

    #[test]
    fn writing_after_a_link_to_a_note_stays_out_of_it() {
        let text = "ve a [[Plan]] y [[a/Plan|otro]]";
        let list = blocks(text);
        let end = text.find("]]").unwrap();
        assert_eq!(settle(text, &list, end), end + 2);
        let edit = insert(text, &list, &(end + 2..end + 2), ".");
        assert_eq!(edit.text, "ve a [[Plan]]. y [[a/Plan|otro]]");
        // Con las flechas solo se recorre lo que se ve.
        let mut at = text.find(" y").unwrap();
        for seen in [" ", "y", " "] {
            let next = step(text, &list, at, true);
            assert_eq!(&text[at..next], seen);
            at = next;
        }
        at = step(text, &list, at, true);
        assert_eq!(&text[..at], "ve a [[Plan]] y [[a/Plan|o");
        assert_eq!(
            back(text, &list, text.len()).unwrap().text,
            "ve a [[Plan]] y [[a/Plan|otr]]"
        );
    }

    /// `|` marca el cursor.
    fn run(source: &str, act: impl Fn(&str, &[Block], usize) -> Option<Edit>) -> String {
        let at = source.find('|').unwrap();
        let text = source.replacen('|', "", 1);
        let list = blocks(&text);
        let Some(mut edit) = act(&text, &list, settle(&text, &list, at)) else {
            return "nada".into();
        };
        let list = blocks(&edit.text);
        let caret = settle(&edit.text, &list, edit.caret);
        edit.text.insert(caret, '|');
        edit.text
    }

    #[test]
    fn the_caret_never_stops_on_hidden_marks() {
        let text = "---\nicon: x\n---\n# **uno** y [a](b)\n\n- d\\*s\n\n---\n\n`c`";
        let list = blocks(text);
        let mut at = settle(text, &list, 0);
        let mut seen = vec![at];
        loop {
            let next = step(text, &list, at, true);
            if next == at {
                break;
            }
            assert!(next > at);
            seen.push(next);
            at = next;
        }
        // 7 caracteres del título y 8 posiciones; «d*s», la raya y «c».
        assert_eq!(seen.len(), 8 + 4 + 1 + 2, "{seen:?}");
        for expected in seen.iter().rev().skip(1) {
            at = step(text, &list, at, false);
            assert_eq!(at, *expected);
        }
        assert_eq!(step(text, &list, at, false), at);
    }

    #[test]
    fn a_bare_bullet_gets_its_space_when_writing() {
        let wants = |text: &str, typed: &str| {
            super::wants_space(
                text,
                &super::super::markdown::blocks(text),
                text.len(),
                typed,
            )
        };
        for text in ["-", "+", "1.", "- uno\n-", "Texto\n\n-"] {
            assert!(wants(text, "t"), "{text:?}");
        }
        assert!(wants("-", "5") && wants("-", "["));
        // Lo que ya tiene espacio, o es otra cosa, se queda como está.
        for (text, typed) in [
            ("- ", "t"),
            ("-", " "),
            ("-", "-"),
            ("-", ">"),
            ("1.", "5"),
            ("*", "c"),
            ("hola", "t"),
            ("", "-"),
            ("```\n-", "t"),
        ] {
            assert!(!wants(text, typed), "{text:?} + {typed:?}");
        }
    }

    #[test]
    fn enter_makes_the_next_block() {
        for (source, expected) in [
            ("uno|", "uno\n\n|"),
            ("uno|\n", "uno\n\n|"),
            ("uno|\n\ndos", "uno\n\n|\n\ndos"),
            ("u|no", "u\n\n|no"),
            ("a\n\n|uno", "a\n\n\n\n|uno"),
            ("# tí|tulo", "# tí\n\n|tulo"),
            ("**u|no**", "**u**\n\n|**no**"),
            ("- uno|\n- dos", "- uno\n- |\n- dos"),
            ("- |uno", "- \n- |uno"),
            ("1. uno|\n2. dos", "1. uno\n2. |\n3. dos"),
            ("- [x] uno|", "- [x] uno\n- [ ] |"),
            ("- uno\n- |", "- uno\n\n|"),
            ("- uno\n  - |", "- uno\n- |"),
            ("- uno\n  - |dos", "- uno\n  - \n  - |dos"),
            ("> uno|", "> uno\n> |"),
            ("> uno\n> |", "> uno\n\n|"),
            ("```\n  a|\n```", "```\n  a\n  |\n```"),
        ] {
            let got = run(source, |t, l, at| Some(enter(t, l, at)));
            assert_eq!(got, expected, "{source:?}");
        }
    }

    #[test]
    fn backspace_undoes_the_block_before_the_text() {
        for (source, expected) in [
            ("# |uno", "|uno"),
            ("- |uno", "|uno"),
            ("- a\n  - |b", "- a\n- |b"),
            ("> |uno", "|uno"),
            ("uno\n\n|dos", "uno|dos"),
            ("- a\n\n|b", "- a|b"),
            ("uno\n\n|\n\ndos", "uno|\n\ndos"),
            ("uno\n\n|", "uno|\n"),
            ("uno\n\n---\n\n|dos", "uno\n\n|---\n\ndos"),
            ("**uno**|", "**un|**"),
            ("**u|**", "|"),
            ("a\\*|", "a|"),
            ("```\n|\n```", "|"),
            ("|uno", "nada"),
        ] {
            assert_eq!(run(source, back), expected, "{source:?}");
        }
    }

    #[test]
    fn typing_respects_neighbours() {
        let put =
            |source: &str, new: &str| run(source, |t, l, at| Some(insert(t, l, &(at..at), new)));
        assert_eq!(put("a\n\n|\nb", "x"), "a\n\nx|\n\nb");
        assert_eq!(put("**uno|**", "x"), "**unox|**");
        assert_eq!(put("`uno|`", "x"), "`uno`x|");
        assert_eq!(put("# |", "x"), "# x|");
        let text = "# uno\n\n- dos\n\n```\nabc\n```\n\nfin";
        let list = blocks(text);
        let cut = |a: &str, b: &str| {
            let range = text.find(a).unwrap()..text.find(b).unwrap();
            insert(text, &list, &range, "").text
        };
        assert_eq!(cut("no\n", "os"), "# uos\n\n```\nabc\n```\n\nfin");
        assert_eq!(cut("no\n", "bc"), "# u\n\n```\nbc\n```\n\nfin");
        assert_eq!(cut("bc", "in"), "# uno\n\n- dos\n\n```\na\n```\n\nin");
    }

    /// Ninguna tecla puede fallar ni tocar las propiedades, sea cual sea la nota.
    #[test]
    fn any_key_is_safe_anywhere() {
        let parts = [
            "uno ",
            "**dos**",
            "*",
            "`c`",
            "[a](b)",
            "\\*",
            "\n",
            "\n\n",
            "- ",
            "  - ",
            "1. ",
            "# ",
            "> ",
            "- [ ] ",
            "```\n",
            "---\n",
            "| a | b |\n|---|---|\n| c | d |\n",
            "\r\n",
            "ñ",
            "![i](x.png)\n",
            "~~t~~",
            "título\n===\n",
        ];
        let mut seed = 11_u64;
        let mut random = |n: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize % n
        };
        for round in 0..20_000 {
            let mut text = String::new();
            if round % 4 == 0 {
                text.push_str("---\nicon: x\n---\n");
            }
            for _ in 0..random(10) + 1 {
                text.push_str(parts[random(parts.len())]);
            }
            let list = blocks(&text);
            let mut a = text.floor_char_boundary(random(text.len() + 1));
            let mut b = text.floor_char_boundary(random(text.len() + 1));
            a = settle(&text, &list, a);
            b = settle(&text, &list, b);
            assert!(text.is_char_boundary(a), "{text:?} {a}");
            assert_eq!(settle(&text, &list, a), a, "{text:?}");
            let range = a.min(b)..a.max(b);
            let kinds = [
                Kind::Text,
                Kind::Heading(2),
                Kind::Task,
                Kind::Code,
                Kind::Other,
            ];
            let edits = [
                Some(insert(&text, &list, &range, "x")),
                Some(insert(&text, &list, &range, "")),
                Some(insert(&text, &list, &(a..a), " ")),
                Some(insert(&text, &list, &(a..a), "x\n\ny")),
                Some(enter(&text, &list, a)),
                back(&text, &list, a),
                forward(&text, &list, a),
                Some(place(&text, &list, a, kinds[random(5)], None)),
                Some(append(&text)),
            ];
            for (n, edit) in edits.into_iter().enumerate() {
                let Some(edit) = edit else { continue };
                assert!(
                    edit.text.is_char_boundary(edit.caret),
                    "{n} {text:?} {a} {range:?}"
                );
                assert_eq!(
                    visual::front(&edit.text),
                    visual::front(&text),
                    "{n} {text:?} {a}"
                );
                let list = blocks(&edit.text);
                settle(&edit.text, &list, edit.caret);
            }
            step(&text, &list, a, true);
            step(&text, &list, a, false);
        }
    }
}

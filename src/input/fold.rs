//! Plegar viñetas y entrar en una: qué bloques se ocultan y qué viñetas rodean a otra.
//! Aquí no hay dibujo: lo usa `markdown.rs` al pintar.
use super::markdown::Block;
use std::{collections::HashSet, ops::Range};

/// Lo que identifica una viñeta para recordar que está plegada: su primera línea, sin la marca.
pub(super) fn key(text: &str, block: &Block) -> Option<String> {
    let item = block.item.as_ref()?;
    let line = text
        .get(item.content..block.range.end)?
        .lines()
        .next()?
        .trim();
    (!line.is_empty()).then(|| line.to_owned())
}

/// Bloques que cuelgan de la viñeta `i`: los siguientes con más sangría. Vacío si no es una
/// viñeta o no tiene hijas.
pub(super) fn branch(blocks: &[Block], i: usize) -> Range<usize> {
    let Some(depth) = blocks
        .get(i)
        .and_then(|b| b.item.as_ref())
        .map(|it| it.depth)
    else {
        return i + 1..i + 1;
    };
    let mut end = i + 1;
    for (j, block) in blocks.iter().enumerate().skip(i + 1) {
        match &block.item {
            Some(item) if item.depth > depth => end = j + 1,
            None if block.gap => {}
            _ => break,
        }
    }
    i + 1..end
}

/// Qué bloques no se ven por estar dentro de una viñeta plegada.
pub(super) fn hidden(text: &str, blocks: &[Block], folded: &HashSet<String>) -> Vec<bool> {
    let mut out = vec![false; blocks.len()];
    if folded.is_empty() {
        return out;
    }
    let mut i = 0;
    while i < blocks.len() {
        if key(text, &blocks[i]).is_some_and(|k| folded.contains(&k)) {
            let inner = branch(blocks, i);
            out[inner.clone()].iter_mut().for_each(|h| *h = true);
            i = inner.end;
        } else {
            i += 1;
        }
    }
    out
}

/// Los bloques que se ven al entrar en la viñeta que empieza en `start`: ella y su rama.
pub(super) fn zoomed(blocks: &[Block], start: usize) -> Option<Range<usize>> {
    let i = blocks
        .iter()
        .position(|b| b.range.start == start && b.item.is_some())?;
    Some(i..branch(blocks, i).end)
}

/// Las viñetas que contienen a la `i`, de fuera adentro.
pub(super) fn trail(blocks: &[Block], i: usize) -> Vec<usize> {
    let mut depth = blocks[i].item.as_ref().map_or(0, |it| it.depth);
    let mut out = Vec::new();
    for j in (0..i).rev() {
        if depth == 0 {
            break;
        }
        match &blocks[j].item {
            Some(item) if item.depth < depth => {
                out.push(j);
                depth = item.depth;
            }
            Some(_) => {}
            None if blocks[j].gap => {}
            None => break,
        }
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::super::markdown::parse;
    use super::*;

    const TEXT: &str = "- Casa\n  - Cocina\n    - Ñoquis\n  - Baño\n- Trabajo\n\nFin\n";

    fn find(text: &str, blocks: &[Block], name: &str) -> usize {
        blocks
            .iter()
            .position(|b| key(text, b).as_deref() == Some(name))
            .unwrap()
    }

    #[test]
    fn a_branch_is_everything_more_indented_below() {
        let blocks = parse(TEXT, false);
        let casa = find(TEXT, &blocks, "Casa");
        let names: Vec<_> = branch(&blocks, casa)
            .filter_map(|j| key(TEXT, &blocks[j]))
            .collect();
        assert_eq!(names, ["Cocina", "Ñoquis", "Baño"]);
        assert!(branch(&blocks, find(TEXT, &blocks, "Trabajo")).is_empty());
    }

    #[test]
    fn folding_hides_the_branch_and_nothing_else() {
        let blocks = parse(TEXT, false);
        let folded = HashSet::from(["Cocina".to_owned()]);
        let hidden = hidden(TEXT, &blocks, &folded);
        let shown: Vec<_> = (0..blocks.len())
            .filter(|&j| !hidden[j])
            .filter_map(|j| key(TEXT, &blocks[j]))
            .collect();
        assert_eq!(shown, ["Casa", "Cocina", "Baño", "Trabajo"]);
    }

    #[test]
    fn entering_shows_the_item_and_the_trail_leads_back() {
        let blocks = parse(TEXT, false);
        let cocina = find(TEXT, &blocks, "Cocina");
        let range = zoomed(&blocks, blocks[cocina].range.start).unwrap();
        assert_eq!(range, cocina..cocina + 2);
        let noquis = find(TEXT, &blocks, "Ñoquis");
        let names: Vec<_> = trail(&blocks, noquis)
            .into_iter()
            .filter_map(|j| key(TEXT, &blocks[j]))
            .collect();
        assert_eq!(names, ["Casa", "Cocina"]);
        assert!(zoomed(&blocks, 9999).is_none());
    }
}

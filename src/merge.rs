//! Reúne dos ediciones de una misma nota, párrafo a párrafo.
use std::ops::Range;

/// Trozo de `old` que pasó a ser otro trozo de `new`, en bytes y por líneas enteras.
type Hunk = (Range<usize>, Range<usize>);

/// Por encima de esto la comparación fina costaría demasiado: cuenta como un solo cambio.
const MAX_CELLS: usize = 2_000_000;

fn hunks(old: &str, new: &str) -> Vec<Hunk> {
    let a: Vec<&str> = old.split_inclusive('\n').collect();
    let b: Vec<&str> = new.split_inclusive('\n').collect();
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let start: usize = a[..head].iter().map(|line| line.len()).sum();
    let (a, b) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let size = |lines: &[&str]| lines.iter().map(|line| line.len()).sum::<usize>();
    if a.is_empty() && b.is_empty() {
        return vec![];
    }
    let whole = (start..start + size(a), start..start + size(b));
    if a.is_empty() || b.is_empty() || a.len().saturating_mul(b.len()) > MAX_CELLS {
        return vec![whole];
    }
    // Líneas comunes más largas entre los dos restos.
    let wide = b.len() + 1;
    let mut common = vec![0u32; (a.len() + 1) * wide];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            common[i * wide + j] = if a[i] == b[j] {
                common[(i + 1) * wide + j + 1] + 1
            } else {
                common[(i + 1) * wide + j].max(common[i * wide + j + 1])
            };
        }
    }
    let (mut found, mut i, mut j) = (Vec::new(), 0, 0);
    let (mut x, mut y) = (start, start);
    while i < a.len() || j < b.len() {
        let (from, to) = (x, y);
        while (i < a.len() || j < b.len()) && !(i < a.len() && j < b.len() && a[i] == b[j]) {
            if j == b.len() || i < a.len() && common[(i + 1) * wide + j] >= common[i * wide + j + 1]
            {
                x += a[i].len();
                i += 1;
            } else {
                y += b[j].len();
                j += 1;
            }
        }
        if (from, to) != (x, y) {
            found.push((from..x, to..y));
        }
        while i < a.len() && j < b.len() && a[i] == b[j] {
            x += a[i].len();
            y += b[j].len();
            i += 1;
            j += 1;
        }
    }
    found
}

/// Aplica a `base` los cambios de los dos. `None` si tocaron el mismo sitio o sitios contiguos:
/// ahí no se puede saber qué quería cada uno.
pub fn merge(base: &str, mine: &str, theirs: &str) -> Option<String> {
    if mine == theirs || theirs == base {
        return Some(mine.into());
    }
    if mine == base {
        return Some(theirs.into());
    }
    let (ours, others) = (hunks(base, mine), hunks(base, theirs));
    let (mut i, mut j, mut at) = (0, 0, 0);
    let mut out = String::with_capacity(mine.len().max(theirs.len()));
    loop {
        let (range, text) = match (ours.get(i), others.get(j)) {
            (None, None) => break,
            (Some((a, x)), Some((b, y))) if a.start <= b.end && b.start <= a.end => {
                if a != b || mine[x.clone()] != theirs[y.clone()] {
                    return None;
                }
                (i, j) = (i + 1, j + 1);
                (a, &mine[x.clone()])
            }
            (Some((a, x)), other) if other.is_none_or(|(b, _)| a.start < b.start) => {
                i += 1;
                (a, &mine[x.clone()])
            }
            (_, Some((b, y))) => {
                j += 1;
                (b, &theirs[y.clone()])
            }
            (Some(_), None) => unreachable!(),
        };
        out.push_str(&base[at..range.start]);
        out.push_str(text);
        at = range.end;
    }
    out.push_str(&base[at..]);
    Some(out)
}

/// Una línea de la comparación entre dos textos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Same(String),
    /// Estaba en el primero y ya no.
    Gone(String),
    /// Solo está en el segundo.
    New(String),
    /// Líneas iguales que no se enseñan.
    Skip(usize),
}

/// Qué cambió de `old` a `new`, línea a línea, con `around` líneas iguales a cada lado.
pub fn diff(old: &str, new: &str, around: usize) -> Vec<Line> {
    let mut out = Vec::new();
    let same = |text: &str, head: usize, tail: usize, out: &mut Vec<Line>| {
        let lines: Vec<&str> = text.lines().collect();
        let keep = |line: &&str| Line::Same((*line).to_owned());
        if lines.len() <= head + tail {
            out.extend(lines.iter().map(keep));
            return;
        }
        out.extend(lines[..head].iter().map(keep));
        out.push(Line::Skip(lines.len() - head - tail));
        out.extend(lines[lines.len() - tail..].iter().map(keep));
    };
    let mut at = 0;
    for (a, b) in hunks(old, new) {
        same(
            &old[at..a.start],
            if at == 0 { 0 } else { around },
            around,
            &mut out,
        );
        out.extend(old[a.clone()].lines().map(|l| Line::Gone(l.into())));
        out.extend(new[b].lines().map(|l| Line::New(l.into())));
        at = a.end;
    }
    if !out.is_empty() {
        same(&old[at..], around, 0, &mut out);
    }
    out
}

/// Dónde queda en `new` una posición de `old`.
pub fn shift(old: &str, new: &str, at: usize) -> usize {
    let at = at.min(old.len());
    let mut moved = at;
    for (a, b) in hunks(old, new) {
        if at < a.start {
            break;
        }
        let before = a.is_empty() && at == a.start && at < old.len();
        if before || at > a.end {
            moved = b.end + (at - a.end);
            continue;
        }
        let (was, now) = (&old[a.clone()], &new[b.clone()]);
        let head: usize = was
            .chars()
            .zip(now.chars())
            .take_while(|(x, y)| x == y)
            .map(|(c, _)| c.len_utf8())
            .sum();
        let tail: usize = was[head..]
            .chars()
            .rev()
            .zip(now[head..].chars().rev())
            .take_while(|(x, y)| x == y)
            .map(|(c, _)| c.len_utf8())
            .sum();
        let offset = at - a.start;
        moved = b.start
            + if offset <= head {
                offset
            } else {
                now.len() - tail.min(was.len() - offset)
            };
        break;
    }
    new.floor_char_boundary(moved)
}

#[cfg(test)]
mod tests {
    use super::{Line, diff, hunks, merge, shift};

    const BASE: &str = "# Plan\n\nuno\n\ndos\n\ntres\n";

    #[test]
    fn joins_changes_in_different_places() {
        let mine = "# Plan\n\nuno mío\n\ndos\n\ntres\n";
        let theirs = "# Plan\n\nuno\n\ndos\n\ntres\n\ncuatro\n";
        let both = "# Plan\n\nuno mío\n\ndos\n\ntres\n\ncuatro\n";
        assert_eq!(merge(BASE, mine, theirs).as_deref(), Some(both));
        assert_eq!(merge(BASE, theirs, mine).as_deref(), Some(both));
    }

    #[test]
    fn a_diff_shows_the_changes_and_a_little_around() {
        let new = "# Plan\n\nuno\n\ndos mío\n\ntres\n";
        assert_eq!(
            diff(BASE, new, 1),
            [
                Line::Skip(3),
                Line::Same("".into()),
                Line::Gone("dos".into()),
                Line::New("dos mío".into()),
                Line::Same("".into()),
                Line::Skip(1),
            ]
        );
        assert!(diff(BASE, BASE, 1).is_empty());
        assert_eq!(diff("", "ñ", 1), [Line::New("ñ".into())]);
    }

    #[test]
    fn refuses_to_guess() {
        let mine = BASE.replace("dos", "dos mío");
        assert!(merge(BASE, &mine, &BASE.replace("dos", "dos ajeno")).is_none());
        // Uno borra lo que el otro estaba escribiendo.
        assert!(merge(BASE, &mine, "# Plan\n\nuno\n\ntres\n").is_none());
        assert!(merge(BASE, "", &mine).is_none());
        assert!(merge("", "a\n", "b\n").is_none());
    }

    #[test]
    fn equal_changes_count_once() {
        let same = BASE.replace("dos", "2");
        assert_eq!(merge(BASE, &same, &same), Some(same.clone()));
        let more = same.replace("# Plan", "# Plan B");
        assert_eq!(merge(BASE, &same, &more), Some(more));
        assert_eq!(merge(BASE, BASE, ""), Some(String::new()));
    }

    /// Nada de lo escrito por ninguno puede perderse, sea cual sea la mezcla de cambios.
    #[test]
    fn random_edits_never_lose_text() {
        let mut seed = 7u32;
        let mut next = move |n: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as usize % n
        };
        let mut merged = 0;
        for round in 0..3000 {
            let end = if round % 2 == 0 { "\n" } else { "\r\n" };
            let base: Vec<String> = (0..next(9))
                .map(|_| ["a", "b", "", "ñ"][next(4)].to_string())
                .collect();
            let mut edit = |who: &str| {
                let (mut lines, mut added) = (base.clone(), Vec::new());
                for n in 0..1 + next(2) {
                    let word = format!("{who}{n}");
                    let at = next(lines.len() + 1);
                    if next(2) == 0 && at < lines.len() {
                        lines[at] = word;
                    } else {
                        lines.insert(at, word);
                    }
                    added = lines
                        .iter()
                        .filter(|line| line.starts_with(who))
                        .cloned()
                        .collect();
                }
                (lines.join(end), added)
            };
            let (mine, mut wrote) = edit("mío");
            let (theirs, others) = edit("suyo");
            let base = base.join(end);
            for (old, new) in [(&base, &mine), (&base, &theirs), (&mine, &theirs)] {
                let (mut rebuilt, mut at) = (String::new(), 0);
                for (a, b) in hunks(old, new) {
                    rebuilt += &old[at..a.start];
                    rebuilt += &new[b];
                    at = a.end;
                }
                assert_eq!(rebuilt + &old[at..], **new);
                for at in 0..=old.len() {
                    assert!(new.is_char_boundary(shift(old, new, at)));
                }
            }
            if let Some(text) = merge(&base, &mine, &theirs) {
                merged += 1;
                wrote.extend(others);
                for word in wrote {
                    assert!(text.lines().any(|line| line == word), "{word} en {text:?}");
                }
            }
        }
        assert!(merged > 300);
    }

    #[test]
    fn cursor_follows_its_text() {
        let at = BASE.find("os\n").unwrap();
        let new = format!("nuevo\n\n{}", BASE.replace("dos", "dos más"));
        assert_eq!(shift(BASE, &new, at), new.find("os más").unwrap());
        let start = BASE.find("dos").unwrap();
        let new = BASE.replace("dos", "antes\n\ndos");
        assert_eq!(shift(BASE, &new, start), new.find("dos").unwrap());
        assert_eq!(shift(BASE, "", BASE.len()), 0);
        assert_eq!(shift(BASE, BASE, 5), 5);
    }
}

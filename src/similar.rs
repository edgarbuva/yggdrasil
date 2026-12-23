//! Notas parecidas: compara las palabras de cada nota (TF-IDF sobre las más frecuentes) y las
//! etiquetas en común. Todo local, sin enviar nada fuera. De cada nota solo se guardan sus
//! palabras principales mientras dura el cálculo.
use crate::workspace::palette::fold;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

/// Palabras que se guardan de cada nota.
const TOP: usize = 40;
/// Lo que suma cada etiqueta en común, sobre un parecido de 0 a 1.
const TAG: f32 = 0.15;
/// Por debajo de esto no se parecen lo bastante.
const MIN_SCORE: f32 = 0.08;
/// Notas más largas que esto se cortan: el principio dice de qué tratan.
const MAX_BYTES: usize = 256 * 1024;

const STOP: &[&str] = &[
    "para", "como", "pero", "este", "esta", "esto", "estos", "estas", "porque", "cuando", "donde",
    "sobre", "entre", "tambien", "tiene", "tienen", "hacer", "puede", "pueden", "todo", "todos",
    "toda", "todas", "otro", "otra", "otros", "otras", "cada", "mismo", "misma", "solo", "desde",
    "hasta", "nada", "algo", "bien", "ahora", "antes", "despues", "luego", "siempre", "nunca",
    "aqui", "alli", "ellos", "ellas", "nosotros", "usted", "ustedes", "esos", "esas", "aquel",
    "aquella", "segun", "mientras", "aunque", "sino", "pues", "tanto", "muchos", "muchas", "mucho",
    "mucha", "poco", "pocos", "hace", "hacia", "estar", "estan", "esta", "fueron", "sido", "seria",
    "tener", "decir", "dice", "cosa", "cosas", "that", "this", "with", "from", "have", "what",
    "when", "where", "which", "there", "their", "they", "them", "then", "than", "been", "were",
    "will", "would", "could", "should", "about", "into", "your", "just", "also", "some", "more",
    "most", "only", "very", "such", "each", "other", "over", "after", "before", "like", "https",
    "http", "html",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Similar {
    pub path: PathBuf,
    pub score: f32,
    /// Palabras en común que más pesan, como se escriben en la nota de partida.
    pub words: Vec<String>,
    pub tags: Vec<String>,
}

/// Una palabra tan corriente que no dice de qué trata una hoja.
pub(crate) fn common(word: &str) -> bool {
    STOP.contains(&word)
        || matches!(
            word,
            "que"
                | "los"
                | "las"
                | "del"
                | "una"
                | "uno"
                | "con"
                | "por"
                | "son"
                | "mis"
                | "sus"
                | "hay"
                | "cual"
                | "cuales"
                | "quien"
                | "dime"
                | "cuanto"
                | "cuantos"
                | "fue"
                | "era"
                | "the"
                | "and"
                | "are"
                | "was"
                | "how"
                | "who"
                | "why"
                | "for"
                | "you"
                | "does"
        )
}

/// Las palabras de una nota, plegadas, con cuántas veces salen, y cómo se escribió cada una.
fn terms(text: &str) -> (HashMap<String, u32>, HashMap<String, String>) {
    let stop: HashSet<&str> = STOP.iter().copied().collect();
    let mut body = &text[crate::input::visual::front(text)..];
    if body.len() > MAX_BYTES {
        let mut end = MAX_BYTES;
        while !body.is_char_boundary(end) {
            end -= 1;
        }
        body = &body[..end];
    }
    let mut counts: HashMap<String, u32> = HashMap::new();
    let mut spelled: HashMap<String, String> = HashMap::new();
    let mut fenced = false;
    for line in body.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        for word in line.split(|c: char| !c.is_alphanumeric()) {
            if word.chars().count() < 4 || word.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let folded: String = word.chars().map(fold).collect();
            if stop.contains(folded.as_str()) {
                continue;
            }
            spelled
                .entry(folded.clone())
                .or_insert_with(|| word.to_lowercase());
            *counts.entry(folded).or_default() += 1;
        }
    }
    (counts, spelled)
}

fn top(counts: HashMap<String, u32>) -> Vec<(String, u32)> {
    let mut list: Vec<_> = counts.into_iter().collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    list.truncate(TOP);
    list
}

struct Doc {
    path: PathBuf,
    terms: Vec<(String, u32)>,
    tags: Vec<String>,
}

fn weights(terms: &[(String, u32)], df: &HashMap<String, u32>, n: f32) -> HashMap<String, f32> {
    let mut out: HashMap<String, f32> = terms
        .iter()
        .map(|(t, tf)| {
            let idf = (n / (1. + *df.get(t).unwrap_or(&0) as f32)).ln().max(0.);
            (t.clone(), (1. + (*tf as f32).ln()) * idf)
        })
        .collect();
    let norm = out.values().map(|w| w * w).sum::<f32>().sqrt();
    if norm > 0. {
        out.values_mut().for_each(|w| *w /= norm);
    }
    out
}

/// Las notas de `root` que más se parecen a `path`, sin las que `skip` descarta. Como mucho
/// `limit`.
pub fn find(root: &Path, path: &Path, skip: &dyn Fn(&Path) -> bool, limit: usize) -> Vec<Similar> {
    let Ok(own) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let (counts, spelled) = terms(&own);
    let own_terms = top(counts);
    let own_tags: Vec<String> = crate::tags::all(&own)
        .into_iter()
        .map(|t| t.to_lowercase())
        .collect();
    drop(own);
    let mut docs = Vec::new();
    let mut df: HashMap<String, u32> = HashMap::new();
    let mut total = 0;
    for other in crate::properties::notes(root) {
        let Ok(text) = std::fs::read_to_string(&other) else {
            continue;
        };
        let terms = top(terms(&text).0);
        total += 1;
        for (t, _) in &terms {
            *df.entry(t.clone()).or_default() += 1;
        }
        if other == path || skip(&other) {
            continue;
        }
        let tags = crate::tags::all(&text)
            .into_iter()
            .map(|t| t.to_lowercase())
            .collect();
        docs.push(Doc {
            path: other,
            terms,
            tags,
        });
    }
    let n = total.max(1) as f32;
    let mine = weights(&own_terms, &df, n);
    let mut out: Vec<Similar> = docs
        .into_iter()
        .filter_map(|doc| {
            let theirs = weights(&doc.terms, &df, n);
            let mut shared: Vec<(&String, f32)> = mine
                .iter()
                .filter_map(|(t, w)| theirs.get(t).map(|v| (t, w * v)))
                .collect();
            let cosine: f32 = shared.iter().map(|(_, w)| w).sum();
            let tags: Vec<String> = doc
                .tags
                .iter()
                .filter(|t| own_tags.contains(t))
                .cloned()
                .collect();
            let score = cosine + TAG * tags.len() as f32;
            if score < MIN_SCORE {
                return None;
            }
            shared.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
            let words = shared
                .iter()
                .take(3)
                .map(|(t, _)| spelled.get(*t).cloned().unwrap_or_else(|| (*t).clone()))
                .collect();
            Some(Similar {
                path: doc.path,
                score,
                words,
                tags,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.path.cmp(&b.path))
    });
    out.truncate(limit);
    out
}

/// «Por: ñandú, plumas · #aves»
pub fn reason(similar: &Similar) -> String {
    let mut parts = Vec::new();
    if !similar.words.is_empty() {
        parts.push(similar.words.join(", "));
    }
    if !similar.tags.is_empty() {
        parts.push(
            similar
                .tags
                .iter()
                .map(|t| format!("#{t}"))
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn notes_on_the_same_subject_come_first_with_their_reason() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let write = |name: &str, text: &str| fs::write(root.join(name), text);
        write(
            "Ñandú.md",
            "El ñandú tiene plumas grises. El ñandú corre por la pampa. #aves\n",
        )?;
        write(
            "Avestruz.md",
            "El avestruz tiene plumas y corre. Pariente del ñandú en la pampa? No, África. #aves\n",
        )?;
        write(
            "Recetas.md",
            "Pan con levadura, harina y agua. Hornear pan.\n",
        )?;
        write("Otra.md", "Sobre la levadura del pan casero.\n")?;
        write("Enlazada.md", "Plumas del ñandú, ya enlazada.\n")?;
        let skip = |p: &Path| p.ends_with("Enlazada.md");
        let found = find(root, &root.join("Ñandú.md"), &skip, 5);
        assert_eq!(found[0].path, root.join("Avestruz.md"));
        assert!(
            found[0].words.contains(&"pampa".to_owned()),
            "{:?}",
            found[0]
        );
        assert_eq!(found[0].tags, ["aves"]);
        assert!(!found.iter().any(|s| s.path.ends_with("Enlazada.md")));
        assert!(!found.iter().any(|s| s.path.ends_with("Recetas.md")));
        assert!(reason(&found[0]).ends_with("#aves"));
        Ok(())
    }
}

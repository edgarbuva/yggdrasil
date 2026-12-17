//! Dónde va cada tabla del diagrama. Se guarda en el propio archivo SQL, como un
//! comentario final: `-- yggdrasil:layout {"tables":{"clientes":[120,80]}}`.

use super::Schema;
use std::collections::{BTreeMap, HashMap};

/// Posición `(x, y)` de cada tabla, por nombre.
pub type Positions = BTreeMap<String, (f32, f32)>;

/// Inicio del comentario donde se guardan las posiciones.
pub const MARK: &str = "-- yggdrasil:layout ";

/// Separación horizontal entre columnas de tablas.
const COLUMN_WIDTH: f32 = 340.0;

/// Rango en bytes de la línea (sin su salto) que empieza por `MARK`, si hay.
pub(super) fn find_line(text: &str) -> Option<std::ops::Range<usize>> {
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\n', '\r']);
        if content.starts_with(MARK) {
            return Some(start..start + content.len());
        }
        start += line.len();
    }
    None
}

/// Lee las posiciones guardadas. Vacío si no hay comentario o está roto.
pub fn read(text: &str) -> Positions {
    let Some(range) = find_line(text) else {
        return Positions::new();
    };
    let json = &text[range][MARK.len()..];
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Positions::new();
    };
    let mut out = Positions::new();
    let Some(tables) = value.get("tables").and_then(|t| t.as_object()) else {
        return out;
    };
    for (name, pos) in tables {
        if let Some([x, y]) = pos.as_array().map(Vec::as_slice)
            && let (Some(x), Some(y)) = (x.as_f64(), y.as_f64())
        {
            out.insert(name.clone(), (x as f32, y as f32));
        }
    }
    out
}

/// Devuelve el texto con el comentario de posiciones sustituido, o añadido al
/// final si no había, con el salto de línea que use el archivo.
pub fn write(text: &str, positions: &Positions) -> String {
    let tables: serde_json::Map<String, serde_json::Value> = positions
        .iter()
        .map(|(name, (x, y))| (name.clone(), serde_json::json!([x, y])))
        .collect();
    let line = format!("{MARK}{}", serde_json::json!({ "tables": tables }));
    if let Some(range) = find_line(text) {
        let mut out = String::with_capacity(text.len() + line.len());
        out.push_str(&text[..range.start]);
        out.push_str(&line);
        out.push_str(&text[range.end..]);
        return out;
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = text.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(eol);
    }
    out.push_str(&line);
    out.push_str(eol);
    out
}

/// Completa las posiciones que faltan: las tablas sin posición van en columnas
/// según su profundidad de relaciones (primero las que no apuntan a nadie).
/// Las de `known` se conservan tal cual.
pub fn auto(schema: &Schema, known: &Positions) -> Positions {
    let mut out = known.clone();
    let index: HashMap<&str, usize> = schema
        .tables
        .iter()
        .enumerate()
        .map(|(i, t)| (t.name.as_str(), i))
        .collect();
    // Tablas a las que apunta cada una, sin autorreferencias.
    let mut refs: Vec<Vec<usize>> = vec![Vec::new(); schema.tables.len()];
    for r in &schema.relations {
        if let (Some(&from), Some(&to)) = (index.get(r.from.0.as_str()), index.get(r.to.0.as_str()))
            && from != to
            && !refs[from].contains(&to)
        {
            refs[from].push(to);
        }
    }
    let mut memo: Vec<Option<usize>> = vec![None; schema.tables.len()];
    let mut next_y: HashMap<usize, f32> = HashMap::new();
    for (i, table) in schema.tables.iter().enumerate() {
        if out.contains_key(&table.name) {
            continue;
        }
        let (depth, _) = depth_of(i, &refs, &mut memo, &mut Vec::new());
        // Una columna con tablas ya colocadas sigue debajo de ellas.
        let y = next_y
            .entry(depth)
            .or_insert_with(|| below(schema, known, depth));
        out.insert(table.name.clone(), (depth as f32 * COLUMN_WIDTH, *y));
        *y += height(table.columns.len());
    }
    out
}

/// Alto que ocupa una tabla de `columns` columnas, con su hueco de debajo.
fn height(columns: usize) -> f32 {
    28.0 * (columns as f32 + 2.0) + 60.0
}

/// Primera `y` libre en la columna `depth`: debajo de las tablas conocidas que la tocan.
fn below(schema: &Schema, known: &Positions, depth: usize) -> f32 {
    const CARD: f32 = 260.0;
    let x = depth as f32 * COLUMN_WIDTH;
    schema
        .tables
        .iter()
        .filter_map(|t| Some((known.get(&t.name)?, t.columns.len())))
        .filter(|((kx, _), _)| *kx < x + CARD && *kx + CARD > x)
        .map(|((_, ky), columns)| ky + height(columns))
        .fold(0.0, f32::max)
}

/// Profundidad de una tabla: 0 si no apunta a nadie; si no, 1 + la mayor de las
/// que referencia. `path` corta los ciclos. Devuelve también la posición más
/// alta de `path` a la que cerró un ciclo (si salió de este subárbol): mientras
/// no haya tocado el camino de arriba, el resultado es seguro de memorizar.
fn depth_of(
    i: usize,
    refs: &[Vec<usize>],
    memo: &mut [Option<usize>],
    path: &mut Vec<usize>,
) -> (usize, Option<usize>) {
    if let Some(d) = memo[i] {
        return (d, None);
    }
    if let Some(pos) = path.iter().position(|&n| n == i) {
        return (0, Some(pos));
    }
    let here = path.len();
    path.push(i);
    let mut depth = 0;
    let mut low: Option<usize> = None;
    for &j in &refs[i] {
        let (d, hit) = depth_of(j, refs, memo, path);
        depth = depth.max(d + 1);
        low = match (low, hit) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
    }
    path.pop();
    match low {
        // Todos los ciclos se cierran dentro de este subárbol: no depende de la entrada.
        Some(pos) if pos < here => (depth, Some(pos)),
        _ => {
            memo[i] = Some(depth);
            (depth, None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::parse::{parse, tests::SHOP};

    fn sample() -> Positions {
        Positions::from([
            ("clientes".to_string(), (120.0, 80.0)),
            ("Order Items".to_string(), (-40.5, 300.0)),
        ])
    }

    #[test]
    fn reads_and_writes_the_layout_comment() {
        let text = "CREATE TABLE a (id int);\r\nCREATE TABLE b (id int);\r\n";
        let written = write(text, &sample());
        assert!(written.starts_with(text));
        assert!(written.ends_with("\r\n"));
        assert!(!written.replace("\r\n", "").contains('\n'));
        assert_eq!(read(&written), sample());

        // Escribir otra vez sustituye el comentario en vez de añadir otro.
        let mut other = sample();
        other.insert("b".into(), (1.0, 2.0));
        let twice = write(&written, &other);
        assert_eq!(twice.matches(MARK).count(), 1);
        assert_eq!(read(&twice), other);
        assert!(twice.starts_with(text));

        // Sin salto final se añade uno, y con `\n` se usa `\n`.
        let lf = write("SELECT 1;", &sample());
        assert!(lf.starts_with("SELECT 1;\n-- yggdrasil:layout "));
        assert!(!lf.contains('\r'));
        assert_eq!(read(&lf), sample());
    }

    #[test]
    fn a_broken_comment_reads_as_empty() {
        assert!(read("CREATE TABLE a (id int);").is_empty());
        assert!(read("-- yggdrasil:layout {no es json").is_empty());
        assert!(read("-- yggdrasil:layout {\"tables\":[1,2]}").is_empty());
        assert!(read("-- yggdrasil:layout {\"tables\":{\"a\":[1]}}").is_empty());
        assert!(read("-- yggdrasil:layout {\"tables\":{\"a\":\"x\"}}").is_empty());
    }

    #[test]
    fn auto_places_referenced_tables_first() {
        let schema = parse(SHOP);
        let all = auto(&schema, &Positions::new());
        assert_eq!(all.len(), schema.tables.len());
        assert_eq!(all["clientes"].0, 0.0);
        assert_eq!(all["categorias"].0, 0.0);
        assert!(all["detalle_pedido"].0 > all["pedidos"].0);
        assert!(all["pedidos"].0 > all["clientes"].0);
        // Dos tablas en la misma columna no se pisan.
        assert_ne!(all["clientes"], all["categorias"]);
        assert_eq!(all["clientes"].1, 0.0);
        assert!(all["categorias"].1 >= 28.0 * 3.0 + 60.0);

        // Las ya conocidas no se mueven.
        let known = Positions::from([("pedidos".to_string(), (7.0, 9.0))]);
        let some = auto(&schema, &known);
        assert_eq!(some["pedidos"], (7.0, 9.0));
        assert_eq!(some.len(), schema.tables.len());
    }

    #[test]
    fn new_tables_do_not_cover_known_ones() {
        let schema =
            parse("CREATE TABLE vieja (id int, a int, b int);\nCREATE TABLE nueva (id int);");
        let known = Positions::from([("vieja".to_string(), (0.0, 0.0))]);
        let placed = auto(&schema, &known);
        assert!(
            placed["nueva"].1 >= 28.0 * 5.0 + 60.0,
            "«nueva» empieza debajo de «vieja»: {:?}",
            placed["nueva"]
        );
    }

    #[test]
    fn auto_survives_cycles_and_self_references() {
        let schema = parse(
            "CREATE TABLE a (id int, b_id int REFERENCES b(id), a_id int REFERENCES a(id));\n\
             CREATE TABLE b (id int, a_id int REFERENCES a(id));",
        );
        assert_eq!(auto(&schema, &Positions::new()).len(), 2);
    }

    #[test]
    fn auto_is_fast_on_a_reversed_ladder() {
        // Cada tabla apunta a las dos anteriores y van listadas al revés.
        let mut sql = String::new();
        for i in (0..40).rev() {
            let mut cols = String::from("id int");
            for back in [1, 2] {
                if i >= back {
                    cols.push_str(&format!(", r{back} int REFERENCES t{}(id)", i - back));
                }
            }
            sql.push_str(&format!("CREATE TABLE t{i} ({cols});\n"));
        }
        let schema = parse(&sql);
        let start = std::time::Instant::now();
        let all = auto(&schema, &Positions::new());
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
        assert_eq!(all.len(), 40);
        assert_eq!(all["t39"].0, 39.0 * 340.0);
    }
}

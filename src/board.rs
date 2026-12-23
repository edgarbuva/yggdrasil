//! Un kanban dentro de una hoja: una tabla con `<!-- kanban -->` justo encima. Cada columna de
//! la tabla es una columna del tablero y cada celda, una tarjeta. En otros editores sigue
//! siendo una tabla. Funciones puras; se pinta en `input/boards.rs`.

/// Las columnas con las que empieza un kanban nuevo.
pub const START: [&str; 3] = ["Por hacer", "En curso", "Hecho"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Column {
    pub name: String,
    pub cards: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Board {
    pub columns: Vec<Column>,
}

impl Board {
    /// El tablero de una tabla: la primera fila son los nombres y los huecos no cuentan.
    pub fn read(rows: &[Vec<String>]) -> Self {
        let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
        let cell = |row: &Vec<String>, c: usize| row.get(c).map_or("", |s| s.trim()).to_owned();
        let columns = (0..wide)
            .map(|c| Column {
                name: rows.first().map(|row| cell(row, c)).unwrap_or_default(),
                cards: (rows.iter().skip(1))
                    .map(|row| cell(row, c))
                    .filter(|card| !card.is_empty())
                    .collect(),
            })
            .collect();
        Self { columns }
    }

    /// La tabla del tablero, sin filas de más. Siempre queda una, para poder escribir en ella.
    pub fn grid(&self) -> Vec<Vec<String>> {
        let tall = self.columns.iter().map(|c| c.cards.len()).max();
        let mut grid = vec![self.columns.iter().map(|c| c.name.clone()).collect()];
        grid.extend((0..tall.unwrap_or(0).max(1)).map(|row| {
            (self.columns.iter())
                .map(|c| c.cards.get(row).cloned().unwrap_or_default())
                .collect()
        }));
        grid
    }

    /// Lleva la tarjeta `from` (columna y puesto) a la columna `to`, delante de `before` o al
    /// final.
    pub fn carry(&mut self, from: (usize, usize), to: usize, before: Option<usize>) {
        let exists = |c: usize| self.columns.get(c).map_or(0, |c| c.cards.len());
        if from.1 >= exists(from.0) || to >= self.columns.len() {
            return;
        }
        let card = self.columns[from.0].cards.remove(from.1);
        let cards = &mut self.columns[to].cards;
        let at = match before {
            // Al sacarla de más arriba en la misma columna, las de debajo suben un puesto.
            Some(at) if from.0 == to && from.1 < at => at - 1,
            Some(at) => at,
            None => cards.len(),
        };
        cards.insert(at.min(cards.len()), card);
    }

    /// Mueve una columna `by` puestos.
    pub fn slide(&mut self, column: usize, by: isize) {
        let to = column.saturating_add_signed(by);
        if column < self.columns.len() && to < self.columns.len() {
            let moved = self.columns.remove(column);
            self.columns.insert(to, moved);
        }
    }
}

/// Lo que se lee de una tarjeta, sin las marcas de Markdown.
pub fn plain(card: &str) -> String {
    let mut out = String::with_capacity(card.len());
    let mut rest = card;
    while let Some(start) = rest.find('[') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        if let Some((inside, after)) = rest.strip_prefix("[[").and_then(|r| r.split_once("]]")) {
            let shown = inside.rsplit_once('|').map_or(inside, |(_, alias)| alias);
            let shown = shown.trim_end_matches('\\');
            out.push_str(shown.rsplit('/').next().unwrap_or(shown));
            rest = after;
        } else if let Some((text, after)) = rest[1..]
            .split_once("](")
            .and_then(|(text, to)| Some((text, to.split_once(')')?.1)))
        {
            out.push_str(text);
            rest = after;
        } else {
            out.push('[');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    let out = out.replace("**", "").replace("~~", "").replace('`', "");
    out.replace("\\|", "|").replace("<br>", " ")
}

/// La hoja a la que enlaza una tarjeta, si enlaza a alguna.
pub fn link(card: &str) -> Option<String> {
    let inside = card.split_once("[[")?.1.split_once("]]")?.0;
    let target = inside.split('|').next()?.trim_end_matches('\\').trim();
    (!target.is_empty()).then(|| target.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{Board, link, plain};

    fn board(rows: &[&[&str]]) -> Board {
        let rows: Vec<Vec<String>> = rows
            .iter()
            .map(|row| row.iter().map(|s| (*s).to_owned()).collect())
            .collect();
        Board::read(&rows)
    }

    #[test]
    fn a_table_is_a_board_and_back() {
        let mut b = board(&[&["A", "B"], &["uno", ""], &["", "tres"], &["dos"]]);
        assert_eq!(b.columns[0].cards, ["uno", "dos"]);
        assert_eq!(
            b.grid(),
            [vec!["A", "B"], vec!["uno", "tres"], vec!["dos", ""]]
        );
        b.columns.iter_mut().for_each(|c| c.cards.clear());
        assert_eq!(b.grid(), [vec!["A", "B"], vec!["", ""]]);
    }

    #[test]
    fn cards_land_where_they_are_dropped() {
        let start = board(&[&["A", "B"], &["1", "x"], &["2", ""], &["3", ""]]);
        let after = |from, to, before| {
            let mut b = start.clone();
            b.carry(from, to, before);
            (b.columns[0].cards.join(""), b.columns[1].cards.join(""))
        };
        let is = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(after((0, 0), 1, None), is("23", "x1"));
        assert_eq!(after((0, 1), 1, Some(0)), is("13", "2x"));
        assert_eq!(after((0, 0), 0, Some(2)), is("213", "x"));
        assert_eq!(after((0, 2), 0, Some(0)), is("312", "x"));
        assert_eq!(after((0, 0), 0, None), is("231", "x"));
        // Una tarjeta o una columna que ya no están no cambian nada.
        assert_eq!(after((0, 9), 1, None), is("123", "x"));
        assert_eq!(after((0, 0), 7, None), is("123", "x"));
        let mut b = start.clone();
        b.slide(0, 1);
        assert_eq!(b.columns[1].name, "A");
        b.slide(1, 1);
        assert_eq!(b.columns[1].name, "A");
    }

    #[test]
    fn cards_read_without_marks() {
        assert_eq!(plain("**Ver** [[Viajes/Japón]]"), "Ver Japón");
        assert_eq!(plain("[[A\\|b]] y [c](http://x.es)"), "b y c");
        assert_eq!(plain("a \\| b [x"), "a | b [x");
        assert_eq!(link("ir a [[A/B\\|c]]").as_deref(), Some("A/B"));
        assert_eq!(link("sin enlace"), None);
    }
}

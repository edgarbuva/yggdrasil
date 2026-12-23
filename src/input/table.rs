//! Tablas: cada celda se edita como un párrafo corto y la tabla crece por filas y
//! columnas. Funciones puras sobre el Markdown.
use super::{
    markdown::{Block, line_end},
    typing,
    visual::{self, Edit},
};
use std::ops::Range;

/// Contenido de cada celda, sin las barras pero con sus espacios. La línea de guiones
/// no cuenta como fila. Vacío si `range` no es una tabla bien formada.
pub fn rows(text: &str, range: Range<usize>) -> Vec<Vec<Range<usize>>> {
    let mut out = Vec::new();
    for (i, line) in lines(text, range).into_iter().enumerate() {
        let cells = cells(text, line);
        if i == 1 {
            if cells
                .iter()
                .any(|cell| alignment(&text[cell.clone()]).is_none())
            {
                return Vec::new();
            }
            continue;
        }
        out.push(cells);
    }
    if out.iter().any(Vec::is_empty) {
        return Vec::new();
    }
    out
}

fn lines(text: &str, range: Range<usize>) -> Vec<Range<usize>> {
    let mut at = range.start;
    text[range]
        .split_inclusive('\n')
        .map(|line| {
            let start = at;
            at += line.len();
            start..start + line.trim_end_matches(['\r', '\n']).len()
        })
        .collect()
}

fn cells(text: &str, line: Range<usize>) -> Vec<Range<usize>> {
    let raw = &text[line.clone()];
    let mut start = line.start + (raw.len() - raw.trim_start().len());
    let end = line.start + raw.trim_end().len();
    if start >= end {
        return Vec::new();
    }
    if text[start..].starts_with('|') {
        start += 1;
    }
    let bytes = text.as_bytes();
    let (mut out, mut at) = (Vec::new(), start);
    while at < end {
        match bytes[at] {
            b'\\' if bytes.get(at + 1) == Some(&b'|') => at += 1,
            b'|' => {
                out.push(start..at);
                start = at + 1;
            }
            _ => {}
        }
        at += 1;
    }
    if start < end || out.is_empty() {
        out.push(start..line.end.max(start));
    }
    out
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// `None` si no es una celda de la línea de guiones.
fn alignment(cell: &str) -> Option<Align> {
    let cell = cell.trim();
    let body = cell.strip_prefix(':').unwrap_or(cell);
    let left = body.len() < cell.len();
    let dashes = body.strip_suffix(':').unwrap_or(body);
    if dashes.is_empty() || dashes.bytes().any(|b| b != b'-') {
        return None;
    }
    Some(match (left, dashes.len() < body.len()) {
        (true, true) => Align::Center,
        (false, true) => Align::Right,
        _ => Align::Left,
    })
}

pub fn aligns(text: &str, block: &Block) -> Vec<Align> {
    lines(text, block.range.clone())
        .get(1)
        .map(|line| {
            cells(text, line.clone())
                .into_iter()
                .filter_map(|cell| alignment(&text[cell]))
                .collect()
        })
        .unwrap_or_default()
}

/// Lo que se ve de una celda. Los espacios del final solo cuentan mientras el cursor
/// está en ellos: se acaba de escribir uno.
pub fn shown(text: &str, cell: &Range<usize>, caret: usize) -> Range<usize> {
    let raw = &text[cell.clone()];
    let body = raw.trim_end();
    if body.trim_start().is_empty() {
        let start = cell.start + usize::from(raw.starts_with(' '));
        return start..caret.clamp(start, cell.end.max(start));
    }
    let end = cell.start + body.len();
    let end = if cell.contains(&caret) || caret == cell.end {
        caret.max(end)
    } else {
        end
    };
    cell.start + (raw.len() - raw.trim_start().len())..end
}

pub fn is(block: &Block) -> bool {
    !block.rows.is_empty()
}

/// La misma lista con cada celda de las tablas como un bloque de texto.
pub fn open(text: &str, list: &[Block], caret: usize) -> Vec<Block> {
    let mut out = Vec::with_capacity(list.len() + 8);
    for block in list {
        if !is(block) {
            out.push(block.clone());
            continue;
        }
        out.extend(block.rows.iter().flatten().map(|cell| Block {
            range: shown(text, cell, caret),
            ..Default::default()
        }));
    }
    out
}

/// Fila y columna en las que cae `at`.
pub fn place(text: &str, block: &Block, at: usize) -> (usize, usize) {
    let mut last = (0, 0);
    for (r, cells) in block.rows.iter().enumerate() {
        for (c, cell) in cells.iter().enumerate() {
            last = (r, c);
            if at <= cell.end {
                return last;
            }
        }
        let line = line_end(text, cells[0].start);
        if at <= line {
            return last;
        }
    }
    last
}

/// Final del texto de una celda, donde sigue la escritura. En una vacía, su principio.
pub fn caret(text: &str, block: &Block, row: usize, col: usize) -> usize {
    let row = &block.rows[row.min(block.rows.len() - 1)];
    end(text, &row[col.min(row.len() - 1)])
}

/// Final de lo escrito en una celda, sin contar los espacios de relleno.
pub fn end(text: &str, cell: &Range<usize>) -> usize {
    shown(text, cell, 0).end
}

pub fn width(block: &Block) -> usize {
    block.rows.iter().map(Vec::len).max().unwrap_or(0)
}

fn blank(text: &str, cells: &[Range<usize>]) -> bool {
    cells
        .iter()
        .all(|cell| text[cell.clone()].trim().is_empty())
}

/// Texto que cabe en una celda: en una sola línea y con las barras escapadas.
pub fn fit(new: &str) -> String {
    let mut out = String::with_capacity(new.len());
    let mut slash = false;
    for c in new.replace("\r\n", "\n").chars() {
        match c {
            '\n' | '\r' => out.push(' '),
            '|' if !slash => out.push_str("\\|"),
            c => out.push(c),
        }
        slash = c == '\\' && !slash;
    }
    out
}

/// Escribe dentro de una tabla, o borra lo que abarque `range` en ella.
pub fn insert(text: &str, block: &Block, range: &Range<usize>, new: &str) -> Edit {
    let mut edit = Edit::new(text.to_owned(), range.start);
    let cells: Vec<_> = block
        .rows
        .iter()
        .flatten()
        .map(|cell| {
            let mut seen = shown(text, cell, range.end);
            seen.end = seen.end.max(shown(text, cell, range.start).end);
            seen
        })
        .collect();
    let first = cells
        .iter()
        .position(|cell| range.start <= cell.end)
        .unwrap_or(cells.len() - 1);
    for (i, cell) in cells.iter().enumerate().skip(first).rev() {
        let part = range.start.clamp(cell.start, cell.end)..range.end.clamp(cell.start, cell.end);
        let new = if i == first { fit(new) } else { String::new() };
        if part.is_empty() && new.is_empty() {
            if i == first {
                edit.caret = part.start;
            }
            continue;
        }
        let spans = visual::spans(&edit.text, cell.clone());
        edit = visual::replace(&edit.text, &spans, &part, &new, false);
        // Una barra invertida pegada al borde escaparía la separación.
        if new.ends_with('\\') && edit.text[edit.caret..].starts_with('|') {
            edit.text.insert(edit.caret, ' ');
        }
    }
    edit
}

/// Retroceso al principio de una celda.
pub fn back(text: &str, i: usize, block: &Block, at: usize) -> Option<Edit> {
    let (row, col) = place(text, block, at);
    if block.rows.iter().all(|cells| blank(text, cells)) {
        // Como un párrafo vacío: el cursor vuelve al final del bloque de arriba.
        let list = super::markdown::blocks(text);
        let mut edit = visual::remove(text, i);
        if let Some(p) = typing::previous(&list, i) {
            edit.caret = typing::edges(text, &list, p).end;
        }
        return Some(edit);
    }
    if col == 0 && row > 0 && blank(text, &block.rows[row]) {
        return act(text, block, at, Act::DropRow);
    }
    let (row, col) = match (row, col) {
        (0, 0) => return None,
        (row, 0) => (row - 1, usize::MAX),
        (row, col) => (row, col - 1),
    };
    Some(Edit::new(text.to_owned(), caret(text, block, row, col)))
}

/// Intro baja por la columna. En la última fila añade otra, y si estaba vacía, sale.
pub fn enter(text: &str, i: usize, block: &Block, at: usize) -> Edit {
    let (row, col) = place(text, block, at);
    let last = block.rows.len() - 1;
    if row < last {
        return Edit::new(text.to_owned(), caret(text, block, row + 1, col));
    }
    if row > 1 && blank(text, &block.rows[row]) {
        let line = line_of(text, block, row);
        let start = text[..line.start].trim_end_matches(['\r', '\n']).len();
        let out = format!("{}{}", &text[..start], &text[line.end..]);
        return visual::place_after(&out, i);
    }
    let edit = grow(text, block, row);
    let list = super::markdown::blocks(&edit.text);
    Edit::new(edit.text.clone(), caret(&edit.text, &list[i], row + 1, col))
}

/// Tabulador: a la celda siguiente, creando una fila al final.
pub fn tab(text: &str, i: usize, block: &Block, at: usize, forward: bool) -> Option<Edit> {
    let (row, col) = place(text, block, at);
    let (row, col) = if !forward {
        match (row, col) {
            (0, 0) => return None,
            (row, 0) => (row - 1, usize::MAX),
            (row, col) => (row, col - 1),
        }
    } else if col + 1 < block.rows[row].len() {
        (row, col + 1)
    } else if row + 1 < block.rows.len() {
        (row + 1, 0)
    } else {
        let edit = grow(text, block, row);
        let list = super::markdown::blocks(&edit.text);
        return Some(Edit::new(
            edit.text.clone(),
            caret(&edit.text, &list[i], row + 1, 0),
        ));
    };
    Some(Edit::new(text.to_owned(), caret(text, block, row, col)))
}

fn line_of(text: &str, block: &Block, row: usize) -> Range<usize> {
    lines(text, block.range.clone()).swap_remove(if row == 0 { 0 } else { row + 1 })
}

/// Añade una fila vacía tras `row`, sin tocar las demás. El cursor queda en ella.
fn grow(text: &str, block: &Block, row: usize) -> Edit {
    let mut at = line_of(text, block, row).end;
    if row == 0 {
        at = lines(text, block.range.clone())[1].end;
    }
    let eol = visual::eol(text);
    let new = format!("{eol}|{}", "  |".repeat(width(block)));
    Edit::new(
        format!("{}{new}{}", &text[..at], &text[at..]),
        at + eol.len() + 2,
    )
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    RowAbove,
    RowBelow,
    RowUp,
    RowDown,
    DropRow,
    ColumnLeft,
    ColumnRight,
    ToLeft,
    ToRight,
    DropColumn,
    Align(Align),
    /// Pone, cambia o quita el gráfico de la tabla.
    Chart(Option<crate::chart::Kind>),
}

impl Act {
    /// Tiene sentido en la celda `(row, col)` de una tabla de ese tamaño.
    pub fn fits(self, (row, col): (usize, usize), (rows, cols): (usize, usize)) -> bool {
        match self {
            Self::RowAbove => row > 0,
            Self::RowUp => row > 1,
            Self::RowDown => row > 0 && row + 1 < rows,
            Self::DropRow => row > 0,
            Self::ToLeft => col > 0,
            Self::ToRight => col + 1 < cols,
            Self::DropColumn => cols > 1,
            _ => true,
        }
    }
}

/// Cambia la forma de la tabla alrededor del cursor.
pub fn act(text: &str, block: &Block, at: usize, act: Act) -> Option<Edit> {
    let (row, col) = place(text, block, at);
    let (count, wide) = (block.rows.len(), width(block));
    if !act.fits((row, col), (count, wide)) {
        return None;
    }
    let line = |row| line_of(text, block, row);
    let (row, col, out) = match act {
        Act::RowAbove => (row, 0, grow(text, block, row - 1).text),
        Act::RowBelow => (row + 1, 0, grow(text, block, row).text),
        Act::DropRow => {
            let gone = line(row);
            let start = text[..gone.start].trim_end_matches(['\r', '\n']).len();
            let out = format!("{}{}", &text[..start], &text[gone.end..]);
            (if row + 1 < count { row } else { row - 1 }, col, out)
        }
        Act::RowUp | Act::RowDown => {
            let to = if act == Act::RowUp { row - 1 } else { row + 1 };
            let (a, b) = (line(row.min(to)), line(row.max(to)));
            let out = format!(
                "{}{}{}{}{}",
                &text[..a.start],
                &text[b.clone()],
                &text[a.end..b.start],
                &text[a.clone()],
                &text[b.end..]
            );
            (to, col, out)
        }
        _ => {
            let mut grid: Vec<Vec<String>> = block
                .rows
                .iter()
                .map(|cells| {
                    let mut row: Vec<_> = cells
                        .iter()
                        .map(|cell| text[cell.clone()].trim().to_owned())
                        .collect();
                    row.resize(wide, String::new());
                    row
                })
                .collect();
            let mut sides = aligns(text, block);
            sides.resize(wide, Align::Left);
            let mut to = col;
            match act {
                Act::ColumnLeft | Act::ColumnRight => {
                    to += usize::from(act == Act::ColumnRight);
                    grid.iter_mut()
                        .for_each(|row| row.insert(to, String::new()));
                    sides.insert(to, Align::Left);
                }
                Act::DropColumn => {
                    grid.iter_mut().for_each(|row| drop(row.remove(col)));
                    sides.remove(col);
                    to = col.min(wide - 2);
                }
                Act::ToLeft | Act::ToRight => {
                    to = if act == Act::ToLeft { col - 1 } else { col + 1 };
                    grid.iter_mut().for_each(|row| row.swap(col, to));
                    sides.swap(col, to);
                }
                Act::Align(side) => sides[col] = side,
                _ => return None,
            }
            let new = write(&grid, &sides, visual::eol(text));
            let range = block.range.clone();
            (
                row,
                to,
                format!("{}{new}{}", &text[..range.start], &text[range.end..]),
            )
        }
    };
    // Lo que sigue a la tabla no cambia: de ahí sale su nuevo final.
    let end = out.len() - (text.len() - block.range.end);
    let new = Block {
        rows: rows(&out, block.range.start..end),
        ..Default::default()
    };
    let caret = if is(&new) {
        caret(&out, &new, row, col)
    } else {
        block.range.start
    };
    Some(Edit::new(out, caret))
}

/// Markdown de una tabla; la primera fila es la cabecera.
pub fn write(grid: &[Vec<String>], aligns: &[Align], eol: &str) -> String {
    let line = |cells: &[String]| {
        cells.iter().fold("|".to_owned(), |line, cell| {
            if cell.is_empty() {
                line + "  |"
            } else {
                format!("{line} {cell} |")
            }
        })
    };
    let dashes = (0..grid[0].len()).fold("|".to_owned(), |line, i| {
        line + match aligns.get(i).copied().unwrap_or_default() {
            Align::Left => " --- |",
            Align::Center => " :---: |",
            Align::Right => " ---: |",
        }
    });
    let mut out = vec![line(&grid[0]), dashes];
    out.extend(grid[1..].iter().map(|row| line(row)));
    out.join(eol)
}

/// Celdas copiadas de una hoja de cálculo: líneas separadas por tabuladores.
pub fn sheet(pasted: &str) -> Option<Vec<Vec<String>>> {
    let pasted = pasted.trim_end_matches(['\r', '\n']);
    let grid: Vec<Vec<String>> = pasted
        .lines()
        .map(|line| line.split('\t').map(|cell| fit(cell.trim())).collect())
        .collect();
    let wide = grid.first()?.len();
    (wide > 1 && grid.iter().all(|row| row.len() == wide)).then_some(grid)
}

/// Pega `grid` desde la celda del cursor hacia abajo y a la derecha, creciendo si hace
/// falta.
pub fn fill(text: &str, block: &Block, at: usize, grid: &[Vec<String>]) -> Edit {
    let (row, col) = place(text, block, at);
    let wide = width(block).max(col + grid[0].len());
    let mut all: Vec<Vec<String>> = block
        .rows
        .iter()
        .map(|cells| {
            cells
                .iter()
                .map(|cell| text[cell.clone()].trim().to_owned())
                .collect()
        })
        .collect();
    all.resize(all.len().max(row + grid.len()), Vec::new());
    all.iter_mut()
        .for_each(|row| row.resize(wide, String::new()));
    for (r, cells) in grid.iter().enumerate() {
        for (c, cell) in cells.iter().enumerate() {
            all[row + r][col + c].clone_from(cell);
        }
    }
    let new = write(&all, &aligns(text, block), visual::eol(text));
    let range = block.range.clone();
    let out = format!("{}{new}{}", &text[..range.start], &text[range.end..]);
    let table = Block {
        rows: rows(&out, range.start..range.start + new.len()),
        ..Default::default()
    };
    let at = caret(&out, &table, row + grid.len() - 1, col + grid[0].len() - 1);
    Edit::new(out, at)
}

/// Lo que hay seleccionado dentro de una tabla, para pegarlo en una hoja de cálculo.
pub fn copy(text: &str, block: &Block, range: &Range<usize>) -> String {
    let mut out = Vec::new();
    for cells in &block.rows {
        let row: Vec<_> = cells
            .iter()
            .map(|cell| shown(text, cell, 0))
            .filter(|cell| cell.end >= range.start && cell.start <= range.end)
            .map(|cell| {
                let part = cell.start.max(range.start)..cell.end.min(range.end);
                let spans = typing::cell_spans(text, &cell);
                visual::excerpt(text, &spans, &part).replace("\\|", "|")
            })
            .collect();
        if !row.is_empty() {
            out.push(row.join("\t"));
        }
    }
    out.join(visual::eol(text))
}

/// Parte del ancho que toca a cada columna, según lo que contiene.
pub fn shares(text: &str, block: &Block) -> Vec<f32> {
    let mut out = vec![0_f32; width(block)];
    for cells in &block.rows {
        for (share, cell) in out.iter_mut().zip(cells) {
            *share = share.max(text[cell.clone()].trim().chars().count() as f32);
        }
    }
    let out: Vec<_> = out.into_iter().map(|n| n.clamp(7., 42.) + 4.).collect();
    let sum: f32 = out.iter().sum();
    out.into_iter().map(|n| n / sum).collect()
}

#[cfg(test)]
mod tests {
    use super::{super::markdown::blocks, *};

    const TABLE: &str = "antes\n\n| A | B |\n| --- | ---: |\n| x | y\\|z |\n\ndespués";

    /// `^` marca el cursor.
    fn run(source: &str, act: impl Fn(&str, &[Block], usize) -> Option<Edit>) -> String {
        let at = source.find('^').unwrap();
        let text = source.replacen('^', "", 1);
        let list = blocks(&text);
        let Some(mut edit) = act(&text, &list, typing::settle(&text, &list, at)) else {
            return "nada".into();
        };
        let list = blocks(&edit.text);
        let caret = typing::settle(&edit.text, &list, edit.caret);
        edit.text.insert(caret, '^');
        edit.text
    }

    fn change(source: &str, what: Act) -> String {
        run(source, |text, list, at| {
            act(text, &list[typing::home(list, at)], at, what)
        })
    }

    #[test]
    fn the_caret_walks_the_cells_and_leaves_the_table() {
        let list = blocks(TABLE);
        let mut at = TABLE.find('s').unwrap() + 1;
        let mut seen = Vec::new();
        for _ in 0..10 {
            at = typing::step(TABLE, &list, at, true);
            seen.push(TABLE[at..].chars().next().unwrap());
        }
        assert_eq!(seen, ['A', ' ', 'B', ' ', 'x', ' ', 'y', '\\', 'z', ' ']);
        at = typing::step(TABLE, &list, at, true);
        assert!(TABLE[at..].starts_with("después"));
        at = typing::step(TABLE, &list, at, false);
        assert!(TABLE[..at].ends_with("z"));
    }

    #[test]
    fn typing_stays_in_the_cell() {
        let write = |source: &str, new: &str| {
            run(source, |text, list, at| {
                Some(typing::insert(text, list, &(at..at), new))
            })
        };
        assert_eq!(
            write("| a^ | b |\n|---|---|\n", "|"),
            "| a\\|^ | b |\n|---|---|\n"
        );
        assert_eq!(
            write("| a^ | b |\n|---|---|\n", " "),
            "| a ^ | b |\n|---|---|\n"
        );
        assert_eq!(
            write("| a ^ | b |\n|---|---|\n", "c\nd"),
            "| a c d^ | b |\n|---|---|\n"
        );
        assert_eq!(write("|^|b|\n|---|---|\n", "\\"), "|\\^ |b|\n|---|---|\n");
        assert_eq!(
            write("|  ^  | b |\n|---|---|\n", "x"),
            "|  x^  | b |\n|---|---|\n"
        );
    }

    #[test]
    fn deleting_never_breaks_the_table() {
        let back = |source: &str| run(source, typing::back);
        assert_eq!(back("| ab^ | b |\n|---|---|\n"), "| a^ | b |\n|---|---|\n");
        assert_eq!(back("| a | ^b |\n|---|---|\n"), "| a^ | b |\n|---|---|\n");
        assert_eq!(
            back("| a | b |\n|---|---|\n| ^ |  |\n"),
            "| a | b^ |\n|---|---|\n"
                .replace("b^", "b")
                .replace("| a ", "| a^ ")
        );
        assert_eq!(back("uno\n\n| ^ |  |\n|---|---|\n\ndos"), "uno^\n\ndos");
        // De una celda a otra, se vacía lo seleccionado.
        let start = TABLE.find("B ").unwrap();
        let end = TABLE.find('|').unwrap() + TABLE[TABLE.find('|').unwrap()..].find("x ").unwrap();
        let edit = typing::insert(TABLE, &blocks(TABLE), &(start..end + 1), "Q");
        assert_eq!(
            edit.text,
            "antes\n\n| A | Q |\n| --- | ---: |\n|  | y\\|z |\n\ndespués"
        );
        // Desde fuera hasta dentro, la tabla sigue siendo una tabla.
        let edit = typing::insert(TABLE, &blocks(TABLE), &(2..end + 1), "");
        assert_eq!(
            edit.text,
            "an\n\n|  |  |\n| --- | ---: |\n|  | y\\|z |\n\ndespués"
        );
        let edit = typing::insert(TABLE, &blocks(TABLE), &(end..TABLE.len() - 3), "");
        assert_eq!(
            edit.text,
            "antes\n\n| A | B |\n| --- | ---: |\n|  |  |\n\nés"
        );
        let edit = typing::insert(TABLE, &blocks(TABLE), &(0..TABLE.len()), "");
        assert_eq!(edit.text.trim(), "");
    }

    #[test]
    fn enter_and_tab_move_and_grow() {
        let enter =
            |source: &str| run(source, |text, list, at| Some(typing::enter(text, list, at)));
        assert_eq!(
            enter("| a | b^ |\n|---|---|\n| c | d |"),
            "| a | b |\n|---|---|\n| c | d^ |"
        );
        assert_eq!(
            enter("| a | b |\n|---|---|\n| c | d^ |"),
            "| a | b |\n|---|---|\n| c | d |\n|  | ^ |"
        );
        assert_eq!(
            enter("| a | b |\n|---|---|\n| c | d |\n|  | ^ |\n\nfin"),
            "| a | b |\n|---|---|\n| c | d |\n\n^\n\nfin"
        );
        let next = |source: &str, forward| {
            run(source, move |text, list, at| {
                let i = typing::home(list, at);
                tab(text, i, &list[i], at, forward)
            })
        };
        assert_eq!(
            next("| a | b^ |\n|---|---|", true),
            "| a | b |\n|---|---|\n| ^ |  |"
        );
        assert_eq!(
            next("| a | b |\n|---|---|\n| ^c | d |", false),
            "| a | b^ |\n|---|---|\n| c | d |"
        );
    }

    #[test]
    fn rows_and_columns_change_around_the_caret() {
        let table = "| a | b^ |\r\n|---|:-:|\r\n| c | d |\r\n\r\nfin";
        assert_eq!(
            change(table, Act::ColumnLeft),
            "| a | ^ | b |\r\n| --- | --- | :---: |\r\n| c |  | d |\r\n\r\nfin"
        );
        assert_eq!(
            change(table, Act::ToLeft),
            "| b^ | a |\r\n| :---: | --- |\r\n| d | c |\r\n\r\nfin"
        );
        assert_eq!(
            change(table, Act::DropColumn),
            "| a^ |\r\n| --- |\r\n| c |\r\n\r\nfin"
        );
        assert_eq!(
            change(table, Act::RowBelow),
            "| a | b |\r\n|---|:-:|\r\n| ^ |  |\r\n| c | d |\r\n\r\nfin"
        );
        assert_eq!(change(table, Act::DropRow), "nada");
        assert_eq!(
            change("| a |\n|---|\n| b |\n| c^ |", Act::RowUp),
            "| a |\n|---|\n| c^ |\n| b |"
        );
        assert_eq!(
            change("a | b^\n-|-\nc | d", Act::Align(Align::Right)),
            "| a | b^ |\n| --- | ---: |\n| c | d |"
        );
    }

    #[test]
    fn sheets_are_pasted_and_copied() {
        let grid = sheet("1\t2\r\n3\ta|b\r\n").unwrap();
        assert!(sheet("una frase\tcon tabulador\notra").is_none());
        let out = run("| a | b^ |\n|---|---|", |text, list, at| {
            Some(fill(text, &list[0], at, &grid))
        });
        assert_eq!(out, "| a | 1 | 2 |\n| --- | --- | --- |\n|  | 3 | a\\|b^ |");
        let list = blocks(TABLE);
        let table = list.iter().find(|b| is(b)).unwrap();
        assert_eq!(copy(TABLE, table, &table.range), "A\tB\nx\ty|z");
    }
}

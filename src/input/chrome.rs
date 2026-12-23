//! Lo que rodea al texto: asa de cada bloque, menús, barra de formato y arrastre.
use super::{
    AddLink, Duplicate, Edited, InlineCode, MoveDown, MoveUp, NoteLink, PickImage, RecordHere,
    Strike, TextInput, fold as folding,
    markdown::{Block, GUTTER, blocks},
    table::{self, Act, Align},
    typing,
    visual::{self, Edit, Effect, Kind, Mark},
};
use crate::{
    chart::Kind as Chart,
    links, motion, theme,
    theme::Theme,
    ui::{self, keys},
    workspace::{controls::note_name, header},
};
use gpui::{prelude::*, *};
use std::{
    cell::Cell,
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    /// Acciones del bloque que empieza en este índice.
    Block(usize),
    /// Insertar: el texto desde `start` hasta el cursor es la búsqueda.
    Insert { start: usize, selected: usize },
    /// Enlazar una nota: lo mismo, con `[[` en `start`.
    Note { start: usize, selected: usize },
    /// Filas y columnas de la tabla de este índice, alrededor del cursor.
    Table(usize),
}

/// Buscador de la barra de formato que enlaza la selección a una nota.
pub(super) struct Find {
    pub field: Entity<TextInput>,
    pub selected: usize,
    _edits: Subscription,
}

/// Lo que ofrece el buscador de notas.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Pick {
    Note(links::Id),
    Create(String),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Insert {
    Block(Kind),
    Table,
    Image,
    Audio,
    Sketch,
    Footnote,
    Formula,
    InlineFormula,
    Query,
    Board,
}

const CATALOG: &[(Insert, &str, &str, &str)] = &[
    (Insert::Block(Kind::Text), "text", "Texto", "parrafo normal"),
    (
        Insert::Block(Kind::Heading(1)),
        "heading",
        "Título 1",
        "encabezado h1 grande",
    ),
    (
        Insert::Block(Kind::Heading(2)),
        "heading",
        "Título 2",
        "encabezado h2 mediano",
    ),
    (
        Insert::Block(Kind::Heading(3)),
        "heading",
        "Título 3",
        "encabezado h3 pequeno",
    ),
    (
        Insert::Block(Kind::Bullet),
        "list",
        "Lista",
        "puntos vinetas",
    ),
    (
        Insert::Block(Kind::Number),
        "list-number",
        "Lista numerada",
        "numeros orden",
    ),
    (
        Insert::Block(Kind::Task),
        "task",
        "Tareas",
        "pendientes casilla todo",
    ),
    (Insert::Block(Kind::Quote), "quote", "Cita", "quote"),
    (Insert::Block(Kind::Code), "code", "Código", "code programa"),
    (
        Insert::Block(Kind::Other),
        "divider",
        "Separador",
        "linea raya division",
    ),
    (
        Insert::Table,
        "table",
        "Tabla",
        "filas columnas cuadricula hoja",
    ),
    (
        Insert::Board,
        "kanban",
        "Kanban",
        "tablero columnas tarjetas tareas estado arrastrar trello board",
    ),
    (Insert::Image, "image", "Imagen", "foto picture"),
    (
        Insert::Audio,
        "mic",
        "Grabación",
        "audio grabar microfono voz sonido",
    ),
    (
        Insert::Sketch,
        "pencil",
        "Dibujo",
        "dibujar mano alzada boceto lapiz",
    ),
    (
        Insert::Footnote,
        "footnote",
        "Nota al pie",
        "referencia cita aclaracion",
    ),
    (
        Insert::Formula,
        "sigma",
        "Fórmula",
        "ecuacion matematicas latex math",
    ),
    (
        Insert::InlineFormula,
        "sigma",
        "Fórmula en línea",
        "ecuacion matematicas latex math dolar",
    ),
    (
        Insert::Query,
        "search",
        "Consulta",
        "lista hojas filtro base buscar etiqueta",
    ),
];

/// Acciones del menú de una tabla, en grupos separados por una raya.
const TABLE: &[&[(Act, &str, &str)]] = &[
    &[
        (Act::RowAbove, "plus", "Fila encima"),
        (Act::RowBelow, "plus", "Fila debajo"),
        (Act::ColumnLeft, "plus", "Columna a la izquierda"),
        (Act::ColumnRight, "plus", "Columna a la derecha"),
    ],
    &[
        (Act::RowUp, "up", "Subir fila"),
        (Act::RowDown, "down", "Bajar fila"),
        (Act::ToLeft, "left", "Mover columna a la izquierda"),
        (Act::ToRight, "right", "Mover columna a la derecha"),
    ],
    &[
        (
            Act::Align(Align::Left),
            "align-left",
            "Alinear a la izquierda",
        ),
        (Act::Align(Align::Center), "align-center", "Centrar"),
        (
            Act::Align(Align::Right),
            "align-right",
            "Alinear a la derecha",
        ),
    ],
    &[
        (Act::Chart(Some(Chart::Bars)), "chart", "Gráfico de barras"),
        (Act::Chart(Some(Chart::Lines)), "chart", "Gráfico de líneas"),
        (Act::Chart(Some(Chart::Areas)), "chart", "Gráfico de áreas"),
        (Act::Chart(Some(Chart::Pie)), "chart", "Gráfico circular"),
        (Act::Chart(Some(Chart::Board)), "kanban", "Ver como kanban"),
        (Act::Chart(None), "close", "Dejar solo la tabla"),
    ],
    &[
        (Act::DropRow, "trash", "Eliminar fila"),
        (Act::DropColumn, "trash", "Eliminar columna"),
    ],
];

/// Minúsculas y sin tildes, para buscar sin pensar en ellas.
pub fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// Opciones del catálogo para lo escrito tras «/», de la que más se parece a la que menos.
/// Vale el principio del nombre o de una de sus palabras («cod», «titu»), un sinónimo
/// («foto») o una abreviatura con las letras en orden desde la primera («t1», «lnum»).
fn hits(query: &str) -> Vec<usize> {
    let query = fold(query.trim());
    let mut found: Vec<(u8, usize)> = (0..CATALOG.len())
        .filter_map(|i| {
            let (_, _, label, words) = CATALOG[i];
            let label = fold(label);
            let rank = if label.starts_with(&query) {
                0
            } else if label.split(' ').any(|w| w.starts_with(&query)) {
                1
            } else if words.split(' ').any(|w| w.starts_with(&query)) {
                2
            } else if abbreviates(&query, &label)
                || words.split(' ').any(|w| abbreviates(&query, w))
            {
                3
            } else {
                return None;
            };
            Some((rank, i))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, i)| i).collect()
}

/// Si las letras de `query` salen en orden en `name`, empezando por la primera.
fn abbreviates(query: &str, name: &str) -> bool {
    let mut letters = name.chars().filter(|c| !c.is_whitespace());
    let mut wanted = query.chars().filter(|c| !c.is_whitespace());
    match (wanted.next(), letters.next()) {
        (Some(a), Some(b)) if a == b => {}
        _ => return false,
    }
    wanted.all(|c| letters.any(|l| l == c))
}

pub struct BlockDrag {
    index: usize,
    content: SharedString,
    start: Cell<Option<Instant>>,
}

/// Soltar enseguida en el mismo sitio es un clic con mal pulso.
const SLIP: Duration = Duration::from_millis(450);

struct Ghost {
    text: SharedString,
    offset: Point<Pixels>,
}

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::of(cx);
        div()
            .relative()
            .left(self.offset.x + px(10.))
            .top(self.offset.y + px(8.))
            .child(
                ui::surface(t)
                    .max_w(px(340.))
                    .rounded(t.round(8.))
                    .px(px(12.))
                    .py(px(7.))
                    .text_size(px(13.5))
                    .text_color(t.text)
                    .truncate()
                    .child(self.text.clone()),
            )
    }
}

impl TextInput {
    pub(super) fn list(&self) -> Rc<Vec<Block>> {
        match self.body.as_ref().and_then(|body| body.parsed.as_ref()) {
            Some((text, list)) if *text == self.content => list.clone(),
            _ => Rc::new(super::markdown::parse(
                &self.content,
                self.body.as_ref().is_some_and(|body| body.raw),
            )),
        }
    }

    pub(super) fn close_menus(&mut self, cx: &mut Context<Self>) {
        if let Some(body) = &mut self.body
            && (body.menu.take().is_some()
                | body.link.take().is_some()
                | body.find.take().is_some()
                | body.comment.take().is_some()
                | body.reply.take().is_some())
        {
            cx.notify();
        }
    }

    /// Si hay un menú abierto que se recorre con las flechas: el del bloque o el de la tabla.
    pub(super) fn walkable(&self) -> bool {
        self.body
            .as_ref()
            .is_some_and(|b| matches!(b.menu, Some(Menu::Block(_) | Menu::Table(_))))
    }

    /// Mayús+F10: el comentario donde está el cursor o, si no hay, el menú de su tabla o de su
    /// bloque. Las flechas pasan por las opciones, Intro pulsa la elegida y Escape vuelve.
    pub(super) fn open_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.comment_here().is_some() {
            let walk = self.body.as_ref().unwrap().walk.clone();
            ui::walk(&walk, true, window, cx);
            cx.notify();
            return;
        }
        let list = self.list();
        let at = typing::home(&list, self.cursor_offset());
        let Some(block) = list.get(at) else { return };
        if block.meta {
            return;
        }
        let menu = if table::is(block) {
            Menu::Table(at)
        } else {
            Menu::Block(at)
        };
        self.body.as_mut().unwrap().menu = Some(menu);
        cx.notify();
    }

    /// Escape dentro de un menú recorrido con las flechas: se cierra y se sigue escribiendo.
    pub(super) fn menu_escape(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "escape" {
            self.close_menus(cx);
            window.focus(&self.focus_handle, cx);
            cx.stop_propagation();
            window.prevent_default();
        }
    }

    /// Aplica una edición como un solo paso que se puede deshacer.
    pub(super) fn commit(&mut self, edit: Edit, window: &mut Window, cx: &mut Context<Self>) {
        if self.content.as_ref() != edit.text {
            self.snapshot(false);
            self.content = edit.text.into();
            cx.emit(Edited);
            window.notify_text_input_changed(&self.focus_handle);
        }
        self.marked_range = None;
        let at = typing::settle(&self.content, &self.list(), edit.caret);
        self.move_to(at, window, cx);
    }

    /// Cambia el contenido desde fuera del editor (icono, cabecera…), con deshacer.
    pub fn rewrite(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.content.as_ref() == text {
            return;
        }
        // Solo cambian las propiedades: el cursor conserva su distancia al final.
        let from_end = self.content.len() - self.cursor_offset();
        let caret = text.floor_char_boundary(text.len().saturating_sub(from_end));
        self.commit(Edit::new(text, caret), window, cx);
        self.body.as_mut().unwrap().reveal = false;
    }

    /// El texto sin las propiedades.
    pub fn words(&self) -> &str {
        &self.content[visual::front(&self.content)..]
    }

    pub(super) fn current(&self) -> usize {
        let list = self.list();
        visual::head_of(&list, typing::home(&list, self.cursor_offset()))
    }

    fn movable(&self, i: usize) -> bool {
        let list = self.list();
        list.get(i).is_some_and(|block| !block.blank && !block.meta)
    }

    pub(super) fn shift_block(&mut self, up: bool, window: &mut Window, cx: &mut Context<Self>) {
        let i = self.current();
        if !self.movable(i) {
            return;
        }
        let from = self.cursor_offset() - self.list()[i].range.start;
        if let Some(mut edit) = visual::step(&self.content, i, up) {
            edit.caret = edit
                .text
                .floor_char_boundary((edit.caret + from).min(edit.text.len()));
            self.commit(edit, window, cx);
        }
    }

    pub(super) fn duplicate_block(
        &mut self,
        i: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.movable(i) {
            let edit = visual::duplicate(&self.content, i);
            self.commit(edit, window, cx);
        }
    }

    pub(super) fn on_move_up(&mut self, _: &MoveUp, window: &mut Window, cx: &mut Context<Self>) {
        self.shift_block(true, window, cx)
    }

    pub(super) fn on_move_down(
        &mut self,
        _: &MoveDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.shift_block(false, window, cx)
    }

    pub(super) fn on_duplicate(
        &mut self,
        _: &Duplicate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.body.is_some() {
            self.duplicate_block(self.current(), window, cx)
        }
    }

    // ------------------------------------------------------------------ Formato

    /// Bloques tal como se les da formato: cada celda de una tabla es uno.
    pub(super) fn cells(&self) -> Vec<Block> {
        table::open(&self.content, &self.list(), self.cursor_offset())
    }

    /// Trozos de la selección que admiten formato, uno por bloque o celda de `cells`.
    pub(super) fn parts(&self) -> Vec<(usize, Range<usize>)> {
        let list = self.cells();
        let range = &self.selected_range;
        list.iter()
            .enumerate()
            .filter(|(_, block)| block.visual() && block.inside.is_none())
            .filter_map(|(i, block)| {
                let content = block.content(&self.content);
                let part = content.start.max(range.start)..content.end.min(range.end);
                (part.start < part.end).then_some((i, part))
            })
            .collect()
    }

    fn has_mark(&self, mark: Mark) -> bool {
        let list = self.cells();
        let parts = self.parts();
        !parts.is_empty()
            && parts.iter().all(|(i, part)| {
                let spans = typing::spans(&self.content, &list[*i]);
                visual::visible(&self.content, &spans, part).is_empty()
                    || visual::marked(&self.content, &spans, part, mark)
            })
    }

    pub(super) fn format(&mut self, mark: Mark, window: &mut Window, cx: &mut Context<Self>) {
        if self.body.is_none() {
            return;
        }
        if self.selected_range.is_empty() {
            self.format_next(mark, window, cx);
            return;
        }
        let on = !self.has_mark(mark);
        let mut saved = false;
        if on && let Mark::Effect(chosen) = mark {
            // Un tramo lleva un solo efecto: el nuevo reemplaza al que hubiera.
            for other in visual::Effect::ALL.into_iter().filter(|e| *e != chosen) {
                saved |= self.apply(Mark::Effect(other), false, !saved, window, cx);
            }
        }
        self.apply(mark, on, !saved, window, cx);
    }

    /// Si la selección es justo lo que hay dentro de una fórmula `$…$`, dónde están los `$`.
    fn formula_around(&self) -> Option<Range<usize>> {
        let range = &self.selected_range;
        let text = self.content.as_ref();
        let before = text[..range.start].strip_suffix('$')?;
        text[range.end..].strip_prefix('$')?;
        crate::math::inline(text)
            .into_iter()
            .find(|f| f.start == before.len() && f.end == range.end + 1)
    }

    /// Envuelve la selección en `$…$`, o la saca de su fórmula si ya lo está. Sin selección,
    /// deja `$$` con el cursor en medio.
    pub(super) fn wrap_formula(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.body.is_none() {
            return;
        }
        let range = self.selected_range.clone();
        let mut text = self.content.to_string();
        if let Some(around) = self.formula_around() {
            text.replace_range(range.end..around.end, "");
            text.replace_range(around.start..range.start, "");
            let edit = Edit::new(text, range.end - 1);
            self.commit(edit, window, cx);
            self.selected_range = range.start - 1..range.end - 1;
            cx.notify();
            return;
        }
        let inner = text[range.clone()].trim().to_owned();
        if inner.contains('\n') {
            return;
        }
        let wrapped = format!("${inner}$");
        text.replace_range(range.clone(), &wrapped);
        let caret = if inner.is_empty() {
            range.start + 1
        } else {
            range.start + wrapped.len()
        };
        self.commit(Edit::new(text, caret), window, cx);
    }

    /// Pone o quita `mark` en la selección. Devuelve si cambió algo.
    fn apply(
        &mut self,
        mark: Mark,
        on: bool,
        save: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let list = self.cells();
        let mut text = self.content.to_string();
        let (mut start, mut end) = (None, None);
        for (i, part) in self.parts().into_iter().rev() {
            let spans = typing::spans(&self.content, &list[i]);
            let skip = if on {
                visual::marked(&self.content, &spans, &part, mark)
            } else {
                // Quitar también donde solo cubre una parte de la selección.
                !spans.iter().any(|span| {
                    span.mark == mark && span.inner.start < part.end && part.start < span.inner.end
                })
            };
            if skip {
                continue;
            }
            let before = text.len();
            if let Some((next, range)) = visual::toggle(&text, &spans, &part, mark, on) {
                let grown = next.len() as isize - before as isize;
                end = Some(end.map_or(range.end, |end: usize| end.saturating_add_signed(grown)));
                start = Some(range.start);
                text = next;
            }
        }
        let (Some(start), Some(end)) = (start, end) else {
            return false;
        };
        if save {
            self.snapshot(false);
        }
        self.content = text.into();
        self.selected_range = self.content.floor_char_boundary(start)
            ..self
                .content
                .floor_char_boundary(end.min(self.content.len()));
        self.selection_reversed = false;
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(Edited);
        cx.notify();
        true
    }

    /// Sin selección, el formato se aplica a lo siguiente que se escriba.
    fn format_next(&mut self, mark: Mark, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.cells();
        let at = self.cursor_offset();
        let spans = typing::spans(&self.content, &list[typing::home(&list, at)]);
        let other_effect = spans.iter().any(|s| {
            matches!(s.mark, Mark::Effect(_))
                && s.mark != mark
                && s.inner.start <= at
                && at <= s.inner.end
        });
        if matches!(mark, Mark::Effect(_)) && other_effect {
            // Dentro de otro efecto no se abre un segundo.
            return;
        }
        if let Some(span) = spans.iter().find(|s| s.mark == mark && s.inner.end == at) {
            // Ya dentro: salir por el final.
            let end = span.outer.end;
            self.move_to(end, window, cx);
            return;
        }
        let pending = &mut self.body.as_mut().unwrap().pending;
        if pending.contains(&mark) {
            pending.retain(|m| *m != mark);
        } else {
            pending.push(mark);
        }
    }

    pub(super) fn on_strike(&mut self, _: &Strike, window: &mut Window, cx: &mut Context<Self>) {
        self.format(Mark::Strike, window, cx)
    }

    pub(super) fn on_code(&mut self, _: &InlineCode, window: &mut Window, cx: &mut Context<Self>) {
        self.format(Mark::Code, window, cx)
    }

    pub(super) fn on_link(&mut self, _: &AddLink, window: &mut Window, cx: &mut Context<Self>) {
        self.open_link(window, cx)
    }

    fn open_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let [(_, part)] = &self.parts()[..] else {
            return;
        };
        let current = self.link_at(part.start + 1).unwrap_or_default();
        let field = cx.new(|cx| {
            let mut field = super::with_name(cx, current);
            field.placeholder = "Pega o escribe un enlace".into();
            field.bare = true;
            field
        });
        let focus = field.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
        self.body.as_mut().unwrap().link = Some(field);
        cx.notify();
    }

    fn save_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.body.as_mut().unwrap().link.take() else {
            return;
        };
        window.focus(&self.focus_handle, cx);
        let url = field.read(cx).content.trim().to_owned();
        self.set_link(&url, window, cx);
        cx.notify();
    }

    pub(super) fn set_link(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        let [(i, part)] = &self.parts()[..] else {
            return;
        };
        let spans = typing::spans(&self.content, &self.cells()[*i]);
        let Some((text, range)) = visual::link(&self.content, &spans, part, url) else {
            return;
        };
        self.commit(Edit::new(text, range.start), window, cx);
        self.selected_range = range;
    }

    // ------------------------------------------------------------------ Insertar

    /// Índices del catálogo que coinciden con lo escrito, o `None` si el menú sobra.
    pub(super) fn insert_hits(&self) -> Option<Vec<usize>> {
        let Menu::Insert { start, .. } = self.body.as_ref()?.menu.as_ref()? else {
            return None;
        };
        let query = self.content.get(*start..self.cursor_offset())?;
        let query = query.strip_prefix('/').unwrap_or(query);
        if !self.selected_range.is_empty() || query.contains(['\n', '/']) || query.len() > 24 {
            return None;
        }
        let hits = hits(query);
        (!hits.is_empty()).then_some(hits)
    }

    pub(super) fn insert_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(hits) = self.insert_hits() else {
            return false;
        };
        let Some(Menu::Insert { selected, .. }) = &mut self.body.as_mut().unwrap().menu else {
            return false;
        };
        let at = (*selected).min(hits.len() - 1);
        match key {
            "up" => *selected = (at + hits.len() - 1) % hits.len(),
            "down" => *selected = (at + 1) % hits.len(),
            "enter" | "tab" => self.choose(hits[at], window, cx),
            _ => return false,
        }
        cx.notify();
        true
    }

    fn choose(&mut self, hit: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Menu::Insert { start, .. }) = self.body.as_mut().unwrap().menu.take() else {
            return;
        };
        window.focus(&self.focus_handle, cx);
        let query = start..self.cursor_offset();
        let mut text = self.content.to_string();
        let mut at = start;
        if !query.is_empty() {
            let edit = typing::insert(&text, &self.list(), &query, "");
            (text, at) = (edit.text, edit.caret);
        }
        let kind = match CATALOG[hit].0 {
            Insert::Block(kind) => kind,
            Insert::Table => {
                // Cabecera y dos filas de tres columnas: lo justo para empezar.
                let grid = vec![vec![String::new(); 3]; 3];
                let raw = table::write(&grid, &[], visual::eol(&text));
                let edit = typing::place(&text, &blocks(&text), at, Kind::Other, Some(&raw));
                self.commit(edit, window, cx);
                return;
            }
            Insert::Board => {
                // Tres columnas vacías; se sigue escribiendo debajo.
                let raw = super::boards::fresh(visual::eol(&text));
                let edit = typing::place(&text, &blocks(&text), at, Kind::Other, Some(&raw));
                let edit = self.below(edit);
                self.commit(edit, window, cx);
                return;
            }
            Insert::Image => {
                self.commit(Edit::new(text, at), window, cx);
                cx.emit(PickImage);
                return;
            }
            Insert::Audio => {
                self.commit(Edit::new(text, at), window, cx);
                cx.emit(RecordHere);
                return;
            }
            Insert::Sketch => {
                self.insert_sketch(text, at, window, cx);
                return;
            }
            Insert::Formula => {
                // `$$$$` en su propio párrafo, con el cursor entre las dos parejas.
                let edit = typing::place(&text, &blocks(&text), at, Kind::Other, Some("$$$$"));
                self.commit(Edit::new(edit.text, edit.caret + 2), window, cx);
                return;
            }
            Insert::Query => {
                // Un bloque ```consulta con el cursor entre las comillas de la etiqueta.
                let eol = visual::eol(&text);
                let raw = format!("```consulta{eol}file.hasTag(\"\"){eol}```");
                let inside = raw.find("(\"").map_or(0, |i| i + 2);
                let edit = typing::place(&text, &blocks(&text), at, Kind::Other, Some(&raw));
                self.commit(Edit::new(edit.text, edit.caret + inside), window, cx);
                return;
            }
            Insert::InlineFormula => {
                // `$$` en el texto, con el cursor en medio: lo que se escriba es la fórmula.
                text.insert_str(at, "$$");
                self.commit(Edit::new(text, at + 1), window, cx);
                return;
            }
            Insert::Footnote => {
                // La marca queda donde estaba «/» y el cursor, en su definición, al final.
                let (text, caret) = crate::footnotes::insert_at(&text, at);
                self.commit(Edit::new(text, caret), window, cx);
                return;
            }
        };
        let mut edit = typing::place(&text, &blocks(&text), at, kind, None);
        if kind == Kind::Other {
            edit = self.below(edit);
        }
        self.commit(edit, window, cx);
    }

    /// Notas que coinciden con lo escrito tras `[[`, o `None` si el buscador sobra.
    pub(super) fn note_picks(&self) -> Option<Vec<Pick>> {
        let body = self.body.as_ref()?;
        let Menu::Note { start, .. } = body.menu.as_ref()? else {
            return None;
        };
        let query = self.content.get(*start..self.cursor_offset())?;
        let query = query.strip_prefix("[[")?;
        if !self.selected_range.is_empty()
            || query.contains(['\n', '[', ']', '|', '#'])
            || query.len() > 120
        {
            return None;
        }
        let picks = self.picks(query);
        (!picks.is_empty()).then_some(picks)
    }

    /// Notas que coinciden con `query` y, si no existe, la opción de crearla.
    fn picks(&self, query: &str) -> Vec<Pick> {
        const SHOWN: usize = 8;
        let Some(body) = self.body.as_ref() else {
            return vec![];
        };
        let Some(names) = body.around.names.as_ref() else {
            return vec![];
        };
        let mut picks: Vec<_> = names
            .search(query, &body.around.from, SHOWN)
            .into_iter()
            .filter(|id| names.shortest(id, &body.around.from).is_some())
            .map(Pick::Note)
            .collect();
        let new = query.trim();
        if note_name(new).is_ok() && names.resolve(new, &body.around.from).is_none() {
            picks.push(Pick::Create(new.to_owned()));
        }
        picks
    }

    /// Destino del enlace a `pick`, con el nombre más corto que lo resuelve.
    fn target(&self, pick: &Pick) -> Option<String> {
        let body = self.body.as_ref()?;
        match pick {
            Pick::Note(id) => body
                .around
                .names
                .as_ref()
                .and_then(|names| names.shortest(id, &body.around.from)),
            Pick::Create(name) => Some(name.trim_end_matches(".md").to_owned()),
        }
    }

    pub(super) fn note_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(picks) = self.note_picks() else {
            return false;
        };
        let Some(Menu::Note { selected, .. }) = &mut self.body.as_mut().unwrap().menu else {
            return false;
        };
        let at = (*selected).min(picks.len() - 1);
        match key {
            "up" => *selected = (at + picks.len() - 1) % picks.len(),
            "down" => *selected = (at + 1) % picks.len(),
            "enter" | "tab" => self.link_note(picks[at].clone(), window, cx),
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Cambia lo escrito desde `[[` por el enlace y deja el cursor detrás.
    fn link_note(&mut self, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.target(&pick) else {
            return;
        };
        let body = self.body.as_mut().unwrap();
        let Some(Menu::Note { start, .. }) = body.menu.take() else {
            return;
        };
        let target = match &pick {
            // La barra del principio es para la aplicación, no para quien lee.
            Pick::Note(id) if target.starts_with('/') => format!("{target}|{}", links::name(id)),
            _ => target,
        };
        window.focus(&self.focus_handle, cx);
        let query = start..self.cursor_offset();
        let link = format!("[[{target}]]");
        let edit = typing::insert(&self.content, &self.list(), &query, &link);
        self.commit(edit, window, cx);
        if matches!(pick, Pick::Create(_)) {
            cx.emit(NoteLink {
                target,
                open: false,
            });
        }
    }

    /// Abre en la barra el buscador para enlazar la selección a una nota.
    pub(super) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let [(_, part)] = &self.parts()[..] else {
            return;
        };
        let query = shown(&self.content[part.clone()]);
        let field = cx.new(|cx| {
            let mut field = super::with_name(cx, query);
            field.placeholder = "Busca una hoja".into();
            field.bare = true;
            field
        });
        let edits = cx.subscribe(&field, |input, _, _: &Edited, cx| {
            if let Some(find) = input.body.as_mut().and_then(|b| b.find.as_mut()) {
                find.selected = 0;
            }
            cx.notify();
        });
        let focus = field.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
        let body = self.body.as_mut().unwrap();
        body.link = None;
        body.find = Some(Find {
            field,
            selected: 0,
            _edits: edits,
        });
        cx.notify();
    }

    /// Lo que ofrece el buscador de la barra para lo que lleva escrito.
    pub(super) fn find_picks(&self, cx: &App) -> Vec<Pick> {
        let Some(find) = self.body.as_ref().and_then(|b| b.find.as_ref()) else {
            return vec![];
        };
        let query = find.field.read(cx).content.to_string();
        self.picks(&query)
    }

    fn find_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let picks = self.find_picks(cx);
        let Some(find) = self.body.as_mut().and_then(|b| b.find.as_mut()) else {
            return false;
        };
        let count = picks.len().max(1);
        let at = find.selected.min(count - 1);
        match key {
            "up" => find.selected = (at + count - 1) % count,
            "down" => find.selected = (at + 1) % count,
            "enter" | "tab" => {
                if let Some(pick) = picks.get(at) {
                    self.link_selection(pick.clone(), window, cx);
                }
            }
            "escape" => {
                // La selección se queda como estaba.
                self.body.as_mut().unwrap().find = None;
                window.focus(&self.focus_handle, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Convierte la selección en un enlace a `pick` que muestra el texto seleccionado.
    fn link_selection(&mut self, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        let [(_, part)] = &self.parts()[..] else {
            return;
        };
        let part = part.clone();
        let Some(target) = self.target(&pick) else {
            return;
        };
        self.body.as_mut().unwrap().find = None;
        window.focus(&self.focus_handle, cx);
        let link = selection_link(&target, &self.content[part.clone()]);
        let edit = typing::insert(&self.content, &self.list(), &part, &link);
        self.commit(edit, window, cx);
        if matches!(pick, Pick::Create(_)) {
            cx.emit(NoteLink {
                target,
                open: false,
            });
        }
    }

    /// Tras un separador o una imagen se sigue escribiendo debajo.
    fn below(&self, edit: Edit) -> Edit {
        let list = blocks(&edit.text);
        let i = typing::home(&list, edit.caret);
        match typing::next(&list, i) {
            Some(j) => {
                let caret = typing::edges(&edit.text, &list, j).start;
                Edit::new(edit.text, caret)
            }
            None => typing::append(&edit.text),
        }
    }

    /// Pone una imagen en el cursor. `path` es relativa a la carpeta de la nota.
    pub fn insert_image(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.insert_path(path, "!", window, cx);
    }

    /// Pone en el cursor un enlace a un archivo, contado desde la carpeta de la nota.
    pub fn insert_file(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.insert_path(path, "", window, cx);
    }

    fn insert_path(&mut self, path: &str, mark: &str, window: &mut Window, cx: &mut Context<Self>) {
        let alt = std::path::Path::new(path)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .replace(['[', ']', '\\'], "");
        let target = if path.contains([' ', '(', ')']) {
            format!("<{path}>")
        } else {
            path.to_owned()
        };
        let raw = format!("{mark}[{alt}]({target})");
        let list = self.list();
        let at = self.cursor_offset();
        let edit = typing::place(&self.content, &list, at, Kind::Other, Some(&raw));
        let edit = self.below(edit);
        self.commit(edit, window, cx);
    }

    /// «+»: abre el menú en una línea vacía debajo del bloque, o en él si ya lo está.
    fn add_below(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.list();
        let Some(block) = list.get(i) else { return };
        window.focus(&self.focus_handle, cx);
        if block.blank {
            self.move_to(block.range.start, window, cx);
        } else {
            let edit = visual::place_after(&self.content, i);
            self.commit(edit, window, cx);
        }
        let start = self.cursor_offset();
        self.body.as_mut().unwrap().menu = Some(Menu::Insert { start, selected: 0 });
        cx.notify();
    }

    // -------------------------------------------------------------------- Tablas

    /// Cambia la forma de la tabla `i` alrededor de `at`.
    pub(super) fn reshape(
        &mut self,
        i: usize,
        at: usize,
        act: Act,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let list = self.list();
        let Some(block) = list.get(i).filter(|block| table::is(block)) else {
            return;
        };
        window.focus(&self.focus_handle, cx);
        if let Act::Chart(kind) = act {
            // El gráfico es la línea de encima: la tabla solo se desplaza.
            if let Some((text, shift)) = crate::chart::set(&self.content, block.range.start, kind) {
                let caret = at.saturating_add_signed(shift);
                self.commit(Edit::new(text, caret), window, cx);
            }
            return;
        }
        if let Some(edit) = table::act(&self.content, block, at, act) {
            self.commit(edit, window, cx);
        }
    }

    /// «+» de los bordes: una columna al final o una fila al final.
    pub(super) fn grow(
        &mut self,
        i: usize,
        column: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let list = self.list();
        let Some(block) = list.get(i).filter(|block| table::is(block)) else {
            return;
        };
        let (cell, act) = if column {
            (block.rows[0].last(), Act::ColumnRight)
        } else {
            (block.rows.last().and_then(|row| row.first()), Act::RowBelow)
        };
        let Some(cell) = cell else { return };
        let at = table::end(&self.content, cell);
        self.reshape(i, at, act, window, cx);
    }

    pub(super) fn table_menu(
        &self,
        i: usize,
        block: &Block,
        t: &'static Theme,
        cx: &mut Context<Self>,
    ) -> Deferred {
        let at = self.cursor_offset();
        let place = table::place(&self.content, block, at);
        let size = (block.rows.len(), table::width(block));
        let side = table::aligns(&self.content, block)
            .get(place.1)
            .copied()
            .unwrap_or_default();
        let chart = crate::chart::above(&self.content, block.range.start).map(|(_, kind)| kind);
        let mut menu = ui::arrows(
            ui::menu(t).id("table-menu"),
            &self.body.as_ref().unwrap().walk,
        )
        .on_key_down(cx.listener(Self::menu_escape))
        .role(Role::Menu)
        .w(px(250.))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_mouse_down_out(cx.listener(|input, _, _, cx| input.close_menus(cx)));
        let mut first = true;
        for group in TABLE {
            let shown: Vec<_> = group
                .iter()
                .filter(|(act, ..)| act.fits(place, size))
                // «Quitar» solo si hay gráfico.
                .filter(|(act, ..)| *act != Act::Chart(None) || chart.is_some())
                .collect();
            if shown.is_empty() {
                continue;
            }
            if !first {
                menu = menu.child(ui::separator(t));
            }
            first = false;
            for (n, &(act, icon, label)) in shown.into_iter().enumerate() {
                menu = menu.child(
                    ui::menu_item((label, n), icon, label, t)
                        .h(px(28.))
                        .when(
                            act == Act::Align(side) || chart.is_some() && act == Act::Chart(chart),
                            |d| d.child(ui::icon("check", 14., t.accent_text)),
                        )
                        .on_click(cx.listener(move |input, _, window, cx| {
                            input.body.as_mut().unwrap().menu = None;
                            let at = input.cursor_offset();
                            input.reshape(i, at, act, window, cx);
                            cx.notify();
                        })),
                );
            }
        }
        self.floating(motion::enter("table-menu-in", menu))
    }

    // ------------------------------------------------------------------ Arrastre

    /// Mientras se arrastra: calcula entre qué bloques caería.
    pub(super) fn drag_over(
        &mut self,
        row: usize,
        event: &DragMoveEvent<BlockDrag>,
        cx: &mut Context<Self>,
    ) {
        let pos = event.event.position;
        let bounds = event.bounds;
        if pos.y < bounds.top() || pos.y >= bounds.bottom() {
            return;
        }
        let drag = event.drag(cx);
        let from = drag.index;
        if drag.content != self.content {
            return;
        }
        let list = self.list();
        let lower = pos.y > bounds.center().y;
        let head = visual::head_of(&list, row);
        let target = if lower {
            let end = if list[head].line {
                visual::last(&list, head)
            } else {
                head
            };
            (end + 1..list.len()).find(|j| visual::head(&list, *j))
        } else if list[head].blank {
            (head..list.len()).find(|j| visual::head(&list, *j))
        } else {
            Some(head)
        };
        let drop = visual::fits(&list, from, target).then_some(target);
        let body = self.body.as_mut().unwrap();
        // Cerca de los bordes, la nota avanza sola.
        let view = body.scroll.bounds();
        let near = (pos.y - view.top() - px(48.)).min(px(0.))
            + (pos.y - view.bottom() + px(48.)).max(px(0.));
        if near != px(0.) {
            let mut offset = body.scroll.offset();
            offset.y = (offset.y - near / 3.).clamp(-body.scroll.max_offset().y, px(0.));
            body.scroll.set_offset(offset);
            cx.notify();
        }
        if body.drop != drop {
            body.drop = drop;
            cx.notify();
        }
    }

    pub(super) fn drop_block(
        &mut self,
        drag: &BlockDrag,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = self.body.as_mut().unwrap().drop.take();
        cx.notify();
        if drag.content != self.content {
            return;
        }
        let edit = target.and_then(|to| visual::relocate(&self.content, drag.index, to));
        match edit {
            Some(edit) => {
                window.focus(&self.focus_handle, cx);
                self.commit(edit, window, cx);
            }
            None if drag.start.get().is_some_and(|at| at.elapsed() < SLIP) => {
                self.body.as_mut().unwrap().menu = Some(Menu::Block(drag.index));
            }
            None => {}
        }
    }

    // -------------------------------------------------------------------- Vista

    /// «+» y «⠿» a la izquierda del bloque. Solo se ven con el puntero encima.
    pub(super) fn handle(
        &self,
        i: usize,
        block: &Block,
        height: f32,
        group: SharedString,
        t: &'static Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let body = self.body.as_ref().unwrap();
        let open = body.menu == Some(Menu::Block(i));
        let depth = block.item.as_ref().map_or(0, |item| item.depth);
        // Con hijas, el triángulo de plegar ocupa el sitio del «+».
        let branchy = block.item.is_some() && !folding::branch(&self.list(), i).is_empty();
        let small = |button: Stateful<Div>| button.w(px(22.)).h(px(24.));
        let entity = cx.entity().downgrade();
        let preview: SharedString = {
            let raw = self.content[block.content(&self.content)].trim();
            let line = raw.lines().next().unwrap_or_default();
            let line: String = line
                .chars()
                .filter(|c| !"*`~#".contains(*c))
                .take(60)
                .collect();
            if line.is_empty() {
                "Bloque".into()
            } else {
                line.into()
            }
        };
        div()
            .absolute()
            .left(px(GUTTER - 50. + 24. * depth as f32))
            .top(px((height - 24.) / 2.))
            .flex()
            .when(!open, |d| d.invisible().group_hover(group, |s| s.visible()))
            .when(!branchy, |d| {
                d.child(
                    small(ui::icon_button(
                        ("add", i),
                        "plus",
                        "Añadir debajo",
                        None,
                        t,
                    ))
                    .on_click(
                        cx.listener(move |input, _, window, cx| input.add_below(i, window, cx)),
                    ),
                )
            })
            .when(!block.blank, |d| {
                d.child(
                    small(ui::icon_button(
                        ("grip", i),
                        "grip",
                        "Arrastra para mover, pulsa para ver acciones",
                        None,
                        t,
                    ))
                    .cursor_grab()
                    .on_click(cx.listener(move |input, _, _, cx| {
                        input.body.as_mut().unwrap().menu = Some(Menu::Block(i));
                        cx.notify();
                    }))
                    .on_drag(
                        BlockDrag {
                            index: i,
                            content: self.content.clone(),
                            start: Cell::new(None),
                        },
                        move |drag, offset, _, cx| {
                            drag.start.set(Some(Instant::now()));
                            entity
                                .update(cx, |input, cx| {
                                    let body = input.body.as_mut().unwrap();
                                    body.drop = None;
                                    body.menu = None;
                                    cx.notify();
                                })
                                .ok();
                            let text = preview.clone();
                            cx.new(|_| Ghost { text, offset })
                        },
                    ),
                )
            })
    }

    pub(super) fn floating(&self, menu: impl IntoElement) -> Deferred {
        deferred(
            anchored()
                .snap_to_window_with_margin(px(8.))
                .child(div().child(menu)),
        )
        .with_priority(1)
    }

    pub(super) fn block_menu(
        &self,
        i: usize,
        block: &Block,
        t: &'static Theme,
        cx: &mut Context<Self>,
    ) -> Deferred {
        let current = visual::kind(block);
        let mut menu = ui::arrows(
            ui::menu(t).id("block-menu"),
            &self.body.as_ref().unwrap().walk,
        )
        .on_key_down(cx.listener(Self::menu_escape))
        .role(Role::Menu)
        .w(px(236.))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_mouse_down_out(cx.listener(|input, _, _, cx| input.close_menus(cx)));
        let hint = |text: String| div().flex_none().text_xs().text_color(t.faint).child(text);
        if current != Kind::Other {
            menu = menu.child(ui::menu_label("Convertir en", t));
            for (n, (what, icon, label, _)) in CATALOG.iter().enumerate() {
                let Insert::Block(kind) = *what else { continue };
                if kind == Kind::Other {
                    continue;
                }
                menu = menu.child(
                    ui::menu_item(("turn", n), icon, *label, t)
                        .h(px(28.))
                        .when(
                            kind == current && !(kind == Kind::Code && self.is_sketch(block)),
                            |d| d.child(ui::icon("check", 14., t.accent_text)),
                        )
                        .on_click(cx.listener(move |input, _, window, cx| {
                            input.body.as_mut().unwrap().menu = None;
                            window.focus(&input.focus_handle, cx);
                            let block = input.list().get(i).cloned();
                            let plain = block
                                .filter(|b| kind == Kind::Code && input.is_sketch(b))
                                .and_then(|b| input.fence_language(&b, None));
                            if let Some(edit) = plain {
                                input.commit(edit, window, cx);
                            } else if kind != current {
                                let edit = visual::convert(&input.content, i, kind);
                                input.commit(edit, window, cx);
                            }
                            cx.notify();
                        })),
                );
            }
            let drawing = self.is_sketch(block);
            let drawable = current == Kind::Code
                || crate::sketch::parse(&self.content[block.content(&self.content)]).is_ok();
            if drawable {
                menu = menu.child(
                    ui::menu_item("turn-sketch", "pencil", "Dibujo", t)
                        .h(px(28.))
                        .when(drawing, |d| d.child(ui::icon("check", 14., t.accent_text)))
                        .on_click(cx.listener(move |input, _, window, cx| {
                            input.body.as_mut().unwrap().menu = None;
                            window.focus(&input.focus_handle, cx);
                            let block = input.list().get(i).cloned();
                            let edit = block.and_then(|b| {
                                if input.is_sketch(&b) {
                                    None
                                } else if visual::kind(&b) == Kind::Code {
                                    input.fence_language(&b, Some(crate::sketch::LANGUAGE))
                                } else {
                                    Some(visual::convert_as(
                                        &input.content,
                                        i,
                                        Kind::Code,
                                        crate::sketch::LANGUAGE,
                                    ))
                                }
                            });
                            if let Some(edit) = edit {
                                input.commit(edit, window, cx);
                            }
                            cx.notify();
                        })),
                );
            }
            menu = menu.child(ui::separator(t));
        }
        if block.item.is_some() {
            if !folding::branch(&self.list(), i).is_empty() {
                let folded = folding::key(&self.content, block)
                    .is_some_and(|k| self.body.as_ref().unwrap().folded.contains(&k));
                let (icon, label) = if folded {
                    ("chevron-right", "Desplegar")
                } else {
                    ("chevron-down", "Plegar")
                };
                menu = menu.child(ui::menu_item("fold", icon, label, t).h(px(28.)).on_click(
                    cx.listener(move |input, _, window, cx| {
                        input.body.as_mut().unwrap().menu = None;
                        input.toggle_fold(i, window, cx);
                    }),
                ));
            }
            menu = menu
                .child(
                    ui::menu_item("zoom", "maximize", "Entrar en la viñeta", t)
                        .h(px(28.))
                        .child(hint("Esc sale".into()))
                        .on_click(cx.listener(move |input, _, window, cx| {
                            input.body.as_mut().unwrap().menu = None;
                            window.focus(&input.focus_handle, cx);
                            input.enter_item(i, window, cx);
                        })),
                )
                .child(ui::separator(t));
        }
        let start = block.range.start;
        if block.heading > 0 || crate::blocks::at(&self.content, start).is_some() {
            menu = menu.child(
                ui::menu_item("block-ref", "link", "Copiar referencia", t)
                    .h(px(28.))
                    .on_click(cx.listener(move |input, _, window, cx| {
                        input.body.as_mut().unwrap().menu = None;
                        window.focus(&input.focus_handle, cx);
                        input.copy_block_ref(start, window, cx).ok();
                        cx.notify();
                    })),
            );
        }
        type Act = fn(&mut TextInput, usize, &mut Window, &mut Context<TextInput>);
        let arrow = |key: &str| {
            if cfg!(target_os = "macos") {
                format!("⌥⇧{key}")
            } else {
                format!("Alt+Mayús+{key}")
            }
        };
        let actions: [(&'static str, &'static str, String, Act); 4] = [
            ("copy", "Duplicar", keys("D"), |input, i, w, cx| {
                input.duplicate_block(i, w, cx)
            }),
            ("up", "Subir", arrow("↑"), |input, i, w, cx| {
                if let Some(edit) = visual::step(&input.content, i, true) {
                    input.commit(edit, w, cx)
                }
            }),
            ("down", "Bajar", arrow("↓"), |input, i, w, cx| {
                if let Some(edit) = visual::step(&input.content, i, false) {
                    input.commit(edit, w, cx)
                }
            }),
            ("trash", "Eliminar", String::new(), |input, i, w, cx| {
                let edit = visual::remove(&input.content, i);
                input.commit(edit, w, cx)
            }),
        ];
        for (icon, label, key, act) in actions {
            menu = menu.child(
                ui::menu_item(label, icon, label, t)
                    .h(px(28.))
                    .child(hint(key))
                    .on_click(cx.listener(move |input, _, window, cx| {
                        input.body.as_mut().unwrap().menu = None;
                        window.focus(&input.focus_handle, cx);
                        act(input, i, window, cx);
                        cx.notify();
                    })),
            );
        }
        self.floating(motion::enter("block-menu-in", menu))
    }

    pub(super) fn insert_menu(
        &self,
        hits: &[usize],
        selected: usize,
        t: &'static Theme,
        cx: &mut Context<Self>,
    ) -> Deferred {
        let selected = selected.min(hits.len() - 1);
        let mut menu = ui::menu(t)
            .id("insert-menu")
            .role(Role::Menu)
            .w(px(236.))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_mouse_down_out(cx.listener(|input, _, _, cx| input.close_menus(cx)));
        for (n, hit) in hits.iter().enumerate() {
            let (hit, (_, icon, label, _)) = (*hit, CATALOG[*hit]);
            let mark = match CATALOG[hit].0 {
                Insert::Block(Kind::Heading(n)) => "#".repeat(n),
                Insert::Block(Kind::Bullet) => "-".into(),
                Insert::Block(Kind::Number) => "1.".into(),
                Insert::Block(Kind::Task) => "[]".into(),
                Insert::Block(Kind::Quote) => ">".into(),
                Insert::Block(Kind::Code) => "```".into(),
                Insert::Block(Kind::Other) => "---".into(),
                Insert::Table => "|".into(),
                Insert::Footnote => "[^1]".into(),
                Insert::Formula => "$$".into(),
                Insert::InlineFormula => "$".into(),
                _ => String::new(),
            };
            menu = menu.child(
                ui::menu_item(("insert", hit), icon, label, t)
                    .h(px(30.))
                    .when(n == selected, |d| d.bg(t.active))
                    .child(div().flex_none().text_xs().text_color(t.faint).child(mark))
                    .on_click(cx.listener(move |input, _, window, cx| {
                        input.choose(hit, window, cx);
                    })),
            );
        }
        self.floating(motion::enter("insert-menu-in", menu))
    }

    pub(super) fn note_menu(
        &self,
        picks: &[Pick],
        selected: usize,
        t: &'static Theme,
        cx: &mut Context<Self>,
    ) -> Deferred {
        let selected = selected.min(picks.len() - 1);
        let names = self.body.as_ref().unwrap().around.names.as_ref();
        let mut menu = ui::menu(t)
            .id("note-menu")
            .role(Role::Menu)
            .w(px(320.))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_mouse_down_out(cx.listener(|input, _, _, cx| input.close_menus(cx)));
        for (n, pick) in picks.iter().enumerate() {
            let (icon, label, folder) = match pick {
                Pick::Note(id) => (
                    header::badge(names.and_then(|names| names.icon(id)), 16., t.muted),
                    links::name(id).to_owned(),
                    links::folder(id).replace('/', " / "),
                ),
                Pick::Create(name) => (
                    ui::icon("note-plus", 16., t.muted).into_any_element(),
                    format!("Crear «{name}»"),
                    String::new(),
                ),
            };
            let hover = t.hover;
            let pick = pick.clone();
            menu = menu.child(
                div()
                    .id(("note", n))
                    .role(Role::MenuItem)
                    .aria_label(label.clone())
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .h(px(30.))
                    .px(px(9.))
                    .rounded(t.round(6.))
                    .text_color(t.text)
                    .cursor_pointer()
                    .when(n == selected, |d| d.bg(t.active))
                    .child(motion::hover(hover, 6.))
                    .child(icon)
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(
                        div()
                            .max_w(px(130.))
                            .truncate()
                            .text_xs()
                            .text_color(t.faint)
                            .child(folder),
                    )
                    .on_click(cx.listener(move |input, _, window, cx| {
                        input.link_note(pick.clone(), window, cx);
                    })),
            );
        }
        self.floating(motion::enter("note-menu-in", menu))
    }

    /// Barra de formato sobre la selección.
    pub(super) fn format_bar(&self, t: &'static Theme, cx: &mut Context<Self>) -> Option<Deferred> {
        let parts = self.parts();
        let body = self.body.as_ref().unwrap();
        if parts.is_empty() {
            return None;
        }
        let stop = |_: &MouseDownEvent, window: &mut Window, cx: &mut App| {
            window.prevent_default();
            cx.stop_propagation();
        };
        let bar = ui::menu(t)
            .id("format-bar")
            .role(Role::Toolbar)
            .p(px(4.))
            .flex()
            .items_center()
            .gap(px(2.));
        let bar = if let Some(field) = &body.link {
            bar.w(px(330.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(cx.listener(|input, _, _, cx| input.close_menus(cx)))
                .on_key_down(cx.listener(|input, event: &KeyDownEvent, window, cx| {
                    match event.keystroke.key.as_str() {
                        "enter" => input.save_link(window, cx),
                        "escape" => {
                            input.close_menus(cx);
                            window.focus(&input.focus_handle, cx);
                        }
                        _ => {
                            return;
                        }
                    }
                    cx.stop_propagation();
                    window.prevent_default();
                }))
                .child(ui::icon("link", 16., t.muted).ml(px(6.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(6.))
                        .overflow_hidden()
                        .child(field.clone()),
                )
                .child(
                    ui::icon_button("link-save", "check", "Guardar enlace", Some("↩".into()), t)
                        .on_click(cx.listener(|input, _, window, cx| input.save_link(window, cx))),
                )
        } else if let Some(field) = &body.comment {
            bar.w(px(330.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(cx.listener(|input, _, _, cx| input.close_menus(cx)))
                .on_key_down(cx.listener(|input, event: &KeyDownEvent, window, cx| {
                    match event.keystroke.key.as_str() {
                        "enter" => input.save_comment(window, cx),
                        "escape" => {
                            input.close_menus(cx);
                            window.focus(&input.focus_handle, cx);
                        }
                        _ => {
                            return;
                        }
                    }
                    cx.stop_propagation();
                    window.prevent_default();
                }))
                .child(ui::icon("comment", 16., t.muted).ml(px(6.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(6.))
                        .overflow_hidden()
                        .child(field.clone()),
                )
                .child(
                    ui::icon_button("comment-save", "check", "Comentar", Some("↩".into()), t)
                        .on_click(
                            cx.listener(|input, _, window, cx| input.save_comment(window, cx)),
                        ),
                )
        } else if let Some(find) = &body.find {
            let picks = self.find_picks(cx);
            let selected = find.selected.min(picks.len().saturating_sub(1));
            let names = body.around.names.as_ref();
            let mut list = div().flex().flex_col().gap(px(1.)).pt(px(4.));
            for (n, pick) in picks.iter().enumerate() {
                let (icon, label, folder) = match pick {
                    Pick::Note(id) => (
                        header::badge(names.and_then(|names| names.icon(id)), 16., t.muted),
                        links::name(id).to_owned(),
                        links::folder(id).replace('/', " / "),
                    ),
                    Pick::Create(name) => (
                        ui::icon("note-plus", 16., t.muted).into_any_element(),
                        format!("Crear «{name}»"),
                        String::new(),
                    ),
                };
                let pick = pick.clone();
                list = list.child(
                    div()
                        .id(("find-note", n))
                        .role(Role::MenuItem)
                        .aria_label(label.clone())
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .h(px(30.))
                        .px(px(9.))
                        .rounded(t.round(6.))
                        .text_color(t.text)
                        .cursor_pointer()
                        .when(n == selected, |d| d.bg(t.active))
                        .child(motion::hover(t.hover, 6.))
                        .child(icon)
                        .child(div().flex_1().min_w_0().truncate().child(label))
                        .child(
                            div()
                                .max_w(px(130.))
                                .truncate()
                                .text_xs()
                                .text_color(t.faint)
                                .child(folder),
                        )
                        .on_click(cx.listener(move |input, _, window, cx| {
                            input.link_selection(pick.clone(), window, cx);
                        })),
                );
            }
            bar.w(px(330.))
                .flex_col()
                .items_stretch()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(cx.listener(|input, _, _, cx| input.close_menus(cx)))
                .on_key_down(cx.listener(|input, event: &KeyDownEvent, window, cx| {
                    if input.find_key(event.keystroke.key.as_str(), window, cx) {
                        cx.stop_propagation();
                        window.prevent_default();
                    }
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(ui::icon("note", 16., t.muted).ml(px(6.)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .px(px(6.))
                                .py(px(5.))
                                .overflow_hidden()
                                .child(find.field.clone()),
                        ),
                )
                .when(!picks.is_empty(), |bar| {
                    bar.child(div().h(px(1.)).bg(t.line)).child(list)
                })
        } else {
            let marks = [
                (Mark::Bold, "bold", "Negrita", keys("B")),
                (Mark::Italic, "italic", "Cursiva", keys("I")),
                (Mark::Strike, "strike", "Tachado", keys("Mayús+S")),
                (Mark::Code, "code", "Código", keys("E")),
            ];
            let mut bar = bar.on_mouse_down(MouseButton::Left, stop);
            for (mark, icon, label, key) in marks {
                let on = self.has_mark(mark);
                bar = bar.child(
                    ui::icon_button(label, icon, label, Some(key), t)
                        .aria_selected(on)
                        .when(on, |d| d.bg(t.active))
                        .on_click(
                            cx.listener(move |input, _, window, cx| input.format(mark, window, cx)),
                        ),
                );
            }
            let wrapped = self.formula_around().is_some();
            bar = bar.child(
                ui::icon_button("formula", "sigma", "Fórmula en línea", None, t)
                    .aria_selected(wrapped)
                    .when(wrapped, |d| d.bg(t.active))
                    .on_click(cx.listener(|input, _, window, cx| input.wrap_formula(window, cx))),
            );
            // Efectos: el texto se mueve al abrir la nota y al pasar el puntero.
            bar = bar.child(div().w(px(1.)).h(px(18.)).mx(px(3.)).bg(t.line));
            for effect in Effect::ALL {
                let (icon, label) = (effect.class(), effect.label());
                let mark = Mark::Effect(effect);
                let on = self.has_mark(mark);
                bar = bar.child(
                    ui::icon_button(label, icon, label, None, t)
                        .aria_selected(on)
                        .when(on, |d| d.bg(t.active))
                        .on_click(
                            cx.listener(move |input, _, window, cx| input.format(mark, window, cx)),
                        ),
                );
            }
            let linked = self.has_mark(Mark::Link);
            let comment = self.can_comment();
            bar.when(parts.len() == 1, |bar| {
                bar.child(
                    ui::icon_button("Enlace", "link", "Enlace", Some(keys("Mayús+K")), t)
                        .when(linked, |d| d.bg(t.active))
                        .on_click(cx.listener(|input, _, window, cx| input.open_link(window, cx))),
                )
                .child(
                    ui::icon_button("Enlazar hoja", "note", "Enlazar hoja", None, t)
                        .on_click(cx.listener(|input, _, window, cx| input.open_find(window, cx))),
                )
            })
            .when(comment, |bar| {
                bar.child(div().w(px(1.)).h(px(18.)).mx(px(3.)).bg(t.line))
                    .child(
                        ui::icon_button("Comentar", "comment", "Comentar", None, t).on_click(
                            cx.listener(|input, _, window, cx| input.open_comment(window, cx)),
                        ),
                    )
            })
        };
        Some(self.floating(motion::enter("format-bar-in", bar)))
    }
}

/// El texto seleccionado tal como puede ir dentro de un enlace `[[…|texto]]`.
fn shown(text: &str) -> String {
    let text: String = text
        .chars()
        .map(|c| if c == '\n' { ' ' } else { c })
        .filter(|c| !matches!(c, '[' | ']' | '|'))
        .collect();
    text.trim().to_owned()
}

/// Enlace a `target` que muestra `selected`. Si el texto es justo el nombre de la nota,
/// sobra repetirlo.
fn selection_link(target: &str, selected: &str) -> String {
    let text = shown(selected);
    let name = links::name(target);
    if text.is_empty() || !target.starts_with('/') && text == name {
        format!("[[{target}]]")
    } else {
        format!("[[{target}|{text}]]")
    }
}

#[cfg(test)]
mod tests {
    use super::{CATALOG, hits, selection_link};

    #[test]
    fn linking_a_selection_keeps_its_text() {
        assert_eq!(selection_link("Ana", "mi amiga"), "[[Ana|mi amiga]]");
        assert_eq!(selection_link("Ana", "Ana"), "[[Ana]]");
        assert_eq!(selection_link("Ana", "ana"), "[[Ana|ana]]");
        assert_eq!(selection_link("gente/Ana", "Ana"), "[[gente/Ana]]");
        assert_eq!(selection_link("/Ana", "Ana"), "[[/Ana|Ana]]");
        assert_eq!(selection_link("Ana", "la [nota] | x"), "[[Ana|la nota  x]]");
    }

    #[test]
    fn insert_search_ignores_accents_and_finds_synonyms() {
        assert_eq!(hits("").len(), CATALOG.len());
        let labels = |query| {
            hits(query)
                .iter()
                .map(|i| CATALOG[*i].2)
                .collect::<Vec<_>>()
        };
        assert_eq!(labels("titulo 2"), ["Título 2"]);
        assert_eq!(labels("foto"), ["Imagen"]);
        assert_eq!(labels("cod"), ["Código"]);
        assert_eq!(labels("codi"), ["Código"]);
        assert_eq!(labels("formula"), ["Fórmula", "Fórmula en línea"]);
        assert_eq!(labels("latex"), ["Fórmula", "Fórmula en línea"]);
        assert!(labels("zzz").is_empty());
        // Abreviaturas: la primera letra y las demás en orden.
        assert_eq!(labels("t1"), ["Título 1"]);
        assert_eq!(labels("t3"), ["Título 3"]);
        assert_eq!(labels("lnum")[0], "Lista numerada");
        // Lo que empieza igual va antes que lo que solo se parece.
        assert_eq!(labels("ta")[0], "Tareas");
        assert_eq!(labels("titu")[0], "Título 1");
    }
}

use super::{
    chrome::{BlockDrag, Find, Menu},
    effects, fold,
    table::{self, Align},
    typing,
    visual::{self, Edit, Effect, Mark, Span},
    *,
};
use crate::{
    links::{self, Names},
    merge, motion,
    pictures::{Look as Seen, Pictures, Want},
    theme::Theme,
    ui,
};
use gpui::{
    Corners, DispatchPhase, DragMoveEvent, FontStyle, FontWeight, HighlightStyle, Hsla,
    ScrollHandle, StyledText, TextLayout, canvas,
};
use gpui::{StrikethroughStyle, transparent_black};
use pulldown_cmark::{CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

const LINE: f32 = 27.;
const CODE: f32 = 21.;
/// Tamaño de la letra del texto corrido.
const BODY: f32 = 16.;
/// Alto de un gráfico.
const CHART: f32 = 260.;
/// Ancho del texto de una nota en la columna más ancha.
pub(super) const COLUMN: f32 = 760. - GUTTER - MARGIN;
/// Separación entre dos bloques.
const GAP: f32 = 12.;
/// Margen izquierdo, donde viven las asas.
pub const GUTTER: f32 = 56.;
const MARGIN: f32 = 40.;
/// Lo más ancha y alta que se ve una imagen. El ancho es el de la columna de texto.
const PICTURE: (f32, f32) = (760. - GUTTER - MARGIN - 4., 520.);
const CARET: f32 = 20.;
/// Tamaño e interlineado de cada nivel de encabezado.
const HEADINGS: [(f32, f32); 6] = [
    (28., 38.),
    (22., 31.),
    (18.5, 28.),
    (16.5, 27.),
    (15.5, 27.),
    (15., 27.),
];

pub(super) struct Body {
    pieces: Vec<Piece>,
    /// Ancho de un espacio duro en el texto corrido: el hueco de una fórmula en línea se
    /// hace con ellos. Se mide al pintar y se corrige si la letra cambia.
    space: Cell<f32>,
    /// Macros y numeración de las fórmulas de la nota, con la versión del texto y de las
    /// macros de la bóveda para las que se calcularon.
    notation: RefCell<Option<(NotationKey, Rc<crate::math::Notation>)>>,
    /// Si el editor tiene el foco en este cuadro: solo entonces se edita una fórmula.
    focused: bool,
    /// Cuándo empezó a moverse cada tramo con efecto, por lo que dice. Al abrir la nota se
    /// mueven todos una vez; luego, al pasar el puntero.
    played: Rc<RefCell<HashMap<String, Instant>>>,
    opened: Instant,
    pub(super) parsed: Option<(SharedString, Rc<Vec<Block>>)>,
    previews: HashMap<String, Preview>,
    // Los estilos en caché llevan colores: se descartan al cambiar de tema.
    theme: &'static Theme,
    caret: Cell<Option<Glide>>,
    pub(super) scroll: ScrollHandle,
    highlight: Option<(Range<usize>, Instant, SharedString)>,
    pub(super) reveal: bool,
    /// Carpeta de la nota: de ella parten las rutas de las imágenes.
    pub(super) base: PathBuf,
    pub(super) root: PathBuf,
    pub(super) pictures: Pictures,
    pub(super) sounds: super::sounds::Sounds,
    /// Notas, apartados y bloques incrustados con `![[…]]`.
    pub(super) embeds: super::embeds::Embeds,
    /// Consultas vivas, bloques ```consulta.
    pub(super) queries: super::queries::Queries,
    origin: Cell<Point<Pixels>>,
    /// Desplazamiento que había cuando se apuntó `origin`.
    scrolled: Cell<Pixels>,
    /// Huella de cada bloque de `parsed`, para saber si su alto sigue valiendo.
    keys: Rc<Vec<u64>>,
    heights: Rc<RefCell<Heights>>,
    pub(super) menu: Option<Menu>,
    /// Punto de entrada del menú abierto (bloque, tabla o comentario) para las flechas.
    pub(super) walk: gpui::FocusHandle,
    /// Destino de un arrastre: delante de ese bloque o, si es `None`, al final.
    pub(super) drop: Option<Option<usize>>,
    /// Formatos para lo siguiente que se escriba.
    pub(super) pending: Vec<Mark>,
    /// Símbolos de cierre que esperan a la palabra siguiente, y dónde está el cursor.
    pub(super) carry: Option<(usize, String)>,
    /// Salto de línea recién escrito dentro de un párrafo.
    pub(super) soft: Option<usize>,
    pub(super) link: Option<Entity<TextInput>>,
    /// Buscador para enlazar la selección a una nota.
    pub(super) find: Option<Find>,
    /// Campo para comentar la selección.
    pub(super) comment: Option<Entity<TextInput>>,
    /// Respuesta que se está escribiendo, y a qué comentario.
    pub(super) reply: Option<(String, Entity<TextInput>)>,
    /// La tarjeta o la columna de un kanban que se está escribiendo.
    pub(super) board: Option<super::boards::Writing>,
    /// Markdown puro: el archivo tal cual, como un solo texto, con colores de sintaxis.
    pub(super) raw: bool,
    /// Código (un archivo SQL): siempre puro, sin colores de Markdown y en fuente mono.
    pub(super) code: bool,
    /// Dibujo a mano alzada que se está editando.
    pub(super) sketch: Option<super::sketching::Sketching>,
    pub(super) around: Around,
    /// Dónde se dibujó cada celda de tabla en este cuadro y qué texto muestra: un clic
    /// en cualquier punto de la celda entra en ella.
    cells: Rc<RefCell<Vec<Drawn>>>,
    /// Desplazamiento a lo ancho de cada tabla, por su número de bloque.
    table_scrolls: RefCell<HashMap<usize, ScrollHandle>>,
    /// Bloque de código recién copiado, por dónde empieza: su botón muestra una marca.
    pub(super) copied: Option<usize>,
    /// Alto de la cabecera de cada tabla en el último cuadro, por su número de bloque.
    table_heads: Rc<RefCell<HashMap<usize, Pixels>>>,
    /// Marca de nota al pie bajo el puntero, por dónde empieza: se ve su texto encima.
    pub(super) hovered_note: Option<usize>,
    /// Hay una etiqueta bajo el puntero: el cursor es la mano.
    pub(super) hovered_tag: bool,
    /// Viñetas plegadas, por su primera línea (`fold::key`).
    pub(super) folded: HashSet<String>,
    /// Sube con cada cambio de `folded`, para saber cuándo rehacer `fold_hidden`.
    fold_rev: u64,
    /// Qué bloques oculta el plegado, para el texto y el plegado con los que se calculó.
    fold_hidden: Option<(u64, Rc<Vec<bool>>)>,
    /// Viñeta en la que se entró, por dónde empieza: solo se ve ella con su rama.
    pub(super) zoom: Option<usize>,
    /// El `[[enlace]]` bajo el puntero y el principio de su nota. Solo hay una y se suelta
    /// al irse el puntero, con su lectura si aún no acabó.
    pub(super) peek: Option<Peek>,
}

impl Peek {
    pub(super) fn start(&self) -> usize {
        self.start
    }
    pub(super) fn target(&self) -> &str {
        &self.target
    }
}

pub(super) struct Peek {
    /// Dónde empieza el enlace y lo que nombra, tal como está escrito.
    start: usize,
    target: String,
    title: SharedString,
    /// El principio de la nota, cuando ya se leyó.
    text: Option<Rc<str>>,
    task: Option<gpui::Task<()>>,
}

/// Dónde cae una tabla respecto a la parte visible de la nota, para que su cabecera y su
/// barra a lo ancho se queden a la vista mientras se recorre una tabla larga.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    /// Borde de arriba del bloque, en la ventana.
    pub top: Pixels,
    /// Alto medido del bloque; `None` si aún no se midió.
    pub height: Option<Pixels>,
    /// La parte visible de la nota.
    pub view: Bounds<Pixels>,
}

/// Lo que hay debajo de la tabla: el margen de los «+» y, si la hay, la barra a lo ancho.
const TABLE_FOOT: f32 = 16.;
/// Grosor de la barra a lo ancho; con el hueco de encima ocupa `TABLE_BAR`.
const TABLE_THUMB: f32 = 10.;
const TABLE_BAR: f32 = 4. + TABLE_THUMB;
/// Hueco entre la barra flotante y el borde de abajo de la vista.
const TABLE_BAR_GAP: f32 = 10.;

impl Spot {
    /// Cuánto bajar la cabecera para que quede pegada arriba de la vista, sin salirse de
    /// la tabla.
    pub fn head_shift(&self, head: Pixels, bar: bool) -> Pixels {
        let Some(height) = self.height else {
            return px(0.);
        };
        let grid = height - px(TABLE_FOOT) - if bar { px(TABLE_BAR) } else { px(0.) };
        let most = (grid - head * 2.).max(px(0.));
        (self.view.top() - self.top).max(px(0.)).min(most)
    }

    /// Dónde poner la barra a lo ancho, contando desde arriba de la tabla, cuando la suya
    /// queda por debajo de la vista: así se desplaza sin bajar hasta el final.
    pub fn floating_bar(&self, head: Pixels) -> Option<Pixels> {
        let height = self.height?;
        let below = self.top + height - px(TABLE_FOOT);
        let at = self.view.bottom() - px(TABLE_BAR_GAP) - px(TABLE_THUMB);
        // Solo con la tabla a la vista y su propia barra fuera de ella.
        (below > self.view.bottom() && at > self.top + head * 2. && self.top < self.view.bottom())
            .then(|| at - self.top)
    }
}

/// Lo que se copia de un bloque de código: sus líneas, sin la valla ni el salto final.
pub(super) fn code_text(inside: &str) -> String {
    inside.trim_end_matches(['\n', '\r']).to_owned()
}

/// Celda de tabla dibujada: su recuadro y el texto que muestra.
type Drawn = (Bounds<Pixels>, Range<usize>);

/// La bóveda vista desde la nota: a qué notas pueden llevar sus enlaces.
#[derive(Default, Clone)]
pub(super) struct Around {
    /// `None` hasta que se termina de leer la bóveda.
    pub names: Option<Arc<Names>>,
    pub from: Arc<str>,
}

impl Around {
    /// Color de un enlace: los que llevan a una nota que no existe se ven apagados.
    fn color(&self, raw: &str, t: &Theme) -> Hsla {
        let lost = self.names.as_ref().is_some_and(|names| {
            links::parts(raw)
                .is_some_and(|(target, _)| names.resolve(&raw[target], &self.from).is_none())
        });
        if lost { t.muted } else { t.accent_text }
    }
}

fn linked(style: &mut HighlightStyle, color: Hsla) {
    style.color = Some(color);
    style.underline = Some(UnderlineStyle {
        thickness: px(1.),
        color: Some(color.opacity(0.5)),
        wavy: false,
    });
}

/// Altos ya medidos. Los bloques lejos de la pantalla se sustituyen por un hueco igual.
#[derive(Default)]
struct Heights {
    width: Pixels,
    known: HashMap<u64, Pixels>,
}

struct Piece {
    layout: TextLayout,
    height: Pixels,
    range: Range<usize>,
    // Byte offsets in rendered text map back to the unmodified Markdown.
    source: Rc<Vec<usize>>,
    effects: Vec<effects::Run>,
    /// Fórmulas en línea: el hueco que ocupan en el texto y lo que se pinta encima.
    formulas: Vec<Inline>,
}

/// Fórmula `$…$` dentro de un texto, pintada sobre su hueco de espacios duros.
/// Texto de la nota (dirección y largo) y fecha del archivo de macros de la bóveda.
type NotationKey = (usize, usize, Option<std::time::SystemTime>);

struct Inline {
    range: Range<usize>,
    latex: String,
    display: bool,
}

/// Viaje del cursor entre dos posiciones del texto.
#[derive(Clone, Copy)]
struct Glide {
    from: Point<Pixels>,
    to: Point<Pixels>,
    start: Instant,
}

impl Glide {
    const TIME: Duration = Duration::from_millis(85);

    fn now(&self) -> Point<Pixels> {
        let p = motion::ease(self.start.elapsed().as_secs_f32() / Self::TIME.as_secs_f32());
        self.from + (self.to - self.from) * p
    }
}

impl Body {
    /// Dónde pintar el cursor en este cuadro. Se mide respecto al texto, así que
    /// desplazar el documento no lo hace viajar.
    fn glide(&self, to: Point<Pixels>, window: &mut Window, cx: &App) -> Point<Pixels> {
        let glide = match self.caret.get() {
            Some(glide) if glide.to == to => glide,
            Some(glide) if !cx.reduce_motion() => Glide {
                from: glide.now(),
                to,
                start: Instant::now(),
            },
            _ => Glide {
                from: to,
                to,
                start: Instant::now(),
            },
        };
        self.caret.set(Some(glide));
        if glide.from != glide.to && glide.start.elapsed() < Glide::TIME {
            window.request_animation_frame();
        }
        glide.now()
    }

    pub(super) fn index(&self, pos: Point<Pixels>) -> usize {
        let cell = self
            .cells
            .borrow()
            .iter()
            // La última que se dibujó gana: la cabecera fija tapa a las filas de debajo.
            .rfind(|(bounds, _)| bounds.contains(&pos))
            .map(|(_, range)| range.clone());
        let pieces = self
            .pieces
            .iter()
            .filter(|piece| cell.as_ref().is_none_or(|range| piece.range == *range));
        let Some(piece) = pieces.min_by_key(|piece| {
            let b = piece.layout.bounds();
            let dx = (b.left() - pos.x).max(pos.x - b.right()).max(px(0.));
            let dy = (b.top() - pos.y).max(pos.y - b.bottom()).max(px(0.));
            // La fila manda: un margen lateral nunca debe ganar a la línea vecina.
            dy * 16. + dx
        }) else {
            return 0;
        };
        let index = piece.layout.index_for_position(pos).unwrap_or_else(|i| i);
        if piece.source.is_empty() {
            return (piece.range.start + index).min(piece.range.end);
        }
        piece
            .source
            .get(index)
            .map_or(piece.range.end, |offset| piece.range.start + offset)
    }

    fn piece_at(&self, index: usize) -> Option<&Piece> {
        self.pieces
            .iter()
            .find(|p| index >= p.range.start && index <= p.range.end)
    }

    /// Pinta cada fórmula en línea sobre su hueco, sentada en la línea base del texto.
    /// De paso mide el espacio duro: si la letra lo hace más ancho o más estrecho de lo
    /// previsto, los huecos se rehacen en el cuadro siguiente.
    fn paint_formulas(&self, window: &mut Window, cx: &App) {
        let mut measured = None;
        for piece in &self.pieces {
            for formula in &piece.formulas {
                let (Some(start), Some(end)) = (
                    piece.layout.position_for_index(formula.range.start),
                    piece.layout.position_for_index(formula.range.end),
                ) else {
                    continue;
                };
                let count = formula.range.len() / '\u{a0}'.len_utf8();
                // Si el hueco pasa entero al renglón siguiente, su principio se lee al final
                // del anterior: el hueco empieza donde acaba, menos su ancho.
                let start = if start.y == end.y {
                    measured.get_or_insert(f32::from(end.x - start.x) / count.max(1) as f32);
                    start
                } else {
                    point(end.x - px(self.space.get() * count as f32), end.y)
                };
                let Some(line) = piece.layout.line_layout_for_index(formula.range.end) else {
                    continue;
                };
                let layout = &line.unwrapped_layout;
                let line_height = piece.layout.line_height();
                let base =
                    start.y + (line_height - layout.ascent - layout.descent) / 2. + layout.ascent;
                crate::formula::paint_inline(
                    &formula.latex,
                    formula.display,
                    BODY,
                    (start.x, end.x),
                    base,
                    window,
                    cx,
                );
            }
        }
        if let Some(space) = measured
            && space > 0.
            && (space - self.space.get()).abs() > 0.05
        {
            self.space.set(space);
            window.refresh();
        }
    }

    /// Pinta encima los tramos con efecto, movidos según el tiempo que llevan.
    fn paint_effects(&self, caret: Option<usize>, window: &mut Window, cx: &App) {
        let now = Instant::now();
        let still = cx.reduce_motion();
        let ink = window.text_style().color;
        let mut moving = false;
        let mut zones: Vec<(Bounds<Pixels>, String)> = Vec::new();
        for piece in &self.pieces {
            let line_height = piece.layout.line_height();
            for run in &piece.effects {
                let Some(line) = piece.layout.line_layout_for_index(run.range.start) else {
                    continue;
                };
                let source =
                    |at: usize| piece.range.start + piece.source.get(at).copied().unwrap_or(at);
                // Mientras se escribe dentro, el texto se queda quieto.
                let editing = caret.is_some_and(|caret| {
                    (source(run.range.start)..=source(run.range.end - 1) + 1).contains(&caret)
                });
                // Al abrir la nota se mueven todos juntos; uno nuevo, en cuanto aparece.
                let fresh = if now.saturating_duration_since(self.opened) < effects::PLAY {
                    self.opened
                } else {
                    now
                };
                let began = *self
                    .played
                    .borrow_mut()
                    .entry(run.key.clone())
                    .or_insert(fresh);
                let t = now.saturating_duration_since(began).as_secs_f32();
                let playing = !still && !editing && t < effects::PLAY.as_secs_f32();
                moving |= playing;
                let layout = &line.unwrapped_layout;
                let lift = (line_height - layout.ascent - layout.descent) / 2. + layout.ascent;
                let color = run.color.unwrap_or(ink);
                // Letras del tramo, con lo que avanza cada una hasta la siguiente.
                let glyphs: Vec<_> = layout
                    .runs
                    .iter()
                    .flat_map(|shaped| shaped.glyphs.iter().map(move |g| (shaped.font_id, g)))
                    .collect();
                let mine: Vec<_> = glyphs
                    .iter()
                    .enumerate()
                    .filter(|(_, (_, g))| run.range.contains(&(run.line + g.index)))
                    .map(|(i, (font, g))| {
                        let advance = glyphs
                            .get(i + 1)
                            .map_or(layout.width, |(_, next)| next.position.x)
                            - g.position.x;
                        (*font, *g, advance)
                    })
                    .collect();
                let count = mine.len();
                for (n, (font, glyph, advance)) in mine.into_iter().enumerate() {
                    let at = run.line + glyph.index;
                    let Some(pos) = piece.layout.position_for_index(at) else {
                        continue;
                    };
                    let look = if playing {
                        effects::pose(run.effect, t, n, count)
                    } else {
                        effects::Pose::REST
                    };
                    // Al crecer, la letra se abre hacia los lados desde su centro.
                    let grow = advance * (look.scale - 1.) / 2.;
                    let origin = pos + look.shift + point(-grow, lift);
                    let font_size = layout.font_size * look.scale;
                    let _ = if glyph.is_emoji {
                        window.paint_emoji(origin, font, glyph.id, font_size)
                    } else {
                        window.paint_glyph(origin, font, glyph.id, font_size, color)
                    };
                    zones.push((
                        Bounds::new(pos, size(advance.max(px(1.)), line_height)),
                        run.key.clone(),
                    ));
                }
            }
        }
        if moving {
            window.request_animation_frame();
        }
        if zones.is_empty() || still {
            return;
        }
        // Al pasar el puntero por encima, el tramo vuelve a moverse.
        let played = self.played.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, _| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            let Some((_, key)) = zones.iter().find(|(b, _)| b.contains(&event.position)) else {
                return;
            };
            let mut played = played.borrow_mut();
            let now = Instant::now();
            let ready = played
                .get(key)
                .is_none_or(|t| now.saturating_duration_since(*t) > effects::PLAY + effects::REST);
            if ready {
                played.insert(key.clone(), now);
                window.refresh();
            }
        });
    }

    pub(super) fn position(&self, index: usize) -> Option<Point<Pixels>> {
        let piece = self.piece_at(index)?;
        let offset = if piece.source.is_empty() {
            index - piece.range.start
        } else {
            piece
                .source
                .partition_point(|i| *i < index - piece.range.start)
        };
        piece.layout.position_for_index(offset)
    }
}

#[derive(Default, Clone)]
struct Preview {
    text: String,
    source: Rc<Vec<usize>>,
    styles: Vec<(Range<usize>, HighlightStyle)>,
    mono: Vec<Range<usize>>,
    effects: Vec<(Range<usize>, Effect)>,
}

impl Preview {
    /// Cambia el tramo `cut` del texto por `text`, que viene entero de la posición `from`
    /// del Markdown, y mueve detrás los estilos.
    fn splice(&mut self, cut: Range<usize>, text: &str, from: usize) {
        let grow = text.len() as isize - cut.len() as isize;
        let moved = |i: usize, end: bool| {
            if i <= cut.start {
                i
            } else if i >= cut.end {
                (i as isize + grow) as usize
            } else if end {
                cut.start + text.len()
            } else {
                cut.start
            }
        };
        let fix = |r: &mut Range<usize>| *r = moved(r.start, false)..moved(r.end, true);
        self.text.replace_range(cut.clone(), text);
        Rc::make_mut(&mut self.source).splice(cut.clone(), std::iter::repeat_n(from, text.len()));
        self.styles.iter_mut().for_each(|(r, _)| fix(r));
        self.styles.retain(|(r, _)| r.start < r.end);
        self.mono.iter_mut().for_each(fix);
        self.mono.retain(|r| r.start < r.end);
        self.effects.iter_mut().for_each(|(r, _)| fix(r));
        self.effects.retain(|(r, _)| r.start < r.end);
    }

    fn push(&mut self, text: &str, start: usize, style: HighlightStyle) {
        let from = self.text.len();
        self.text.push_str(text);
        Rc::make_mut(&mut self.source).extend(start..start + text.len());
        self.styles.push((from..self.text.len(), style));
    }

    fn break_line(&mut self, start: usize, style: HighlightStyle) {
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.push("\n", start, style);
        }
    }

    fn trim_end(&mut self) {
        while self.text.ends_with('\n') {
            self.text.pop();
            Rc::make_mut(&mut self.source).pop();
        }
        let len = self.text.len();
        self.styles.retain_mut(|(range, _)| {
            range.end = range.end.min(len);
            range.start < range.end
        });
    }
}

/// Superpone un estilo a los que ya había, partiéndolos donde haga falta.
fn layer(
    styles: &mut Vec<(Range<usize>, HighlightStyle)>,
    range: Range<usize>,
    style: HighlightStyle,
) {
    if range.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(styles.len() + 2);
    let mut at = range.start;
    for (old, look) in styles.drain(..) {
        if old.end <= range.start || old.start >= range.end {
            if old.start >= range.end && at < range.end {
                out.push((at..range.end, style));
                at = range.end;
            }
            out.push((old, look));
            continue;
        }
        if old.start < range.start {
            out.push((old.start..range.start, look));
        }
        let (from, to) = (old.start.max(range.start), old.end.min(range.end));
        if at < from {
            out.push((at..from, style));
        }
        out.push((from..to, look.highlight(style)));
        at = to;
        if old.end > range.end {
            out.push((range.end..old.end, look));
        }
    }
    if at < range.end {
        out.push((at..range.end, style));
    }
    *styles = out;
}

/// Texto tal como se edita: todo el contenido menos los símbolos de Markdown.
/// Markdown dibujado sin editor: títulos, párrafos, viñetas, código y citas, con `size` como
/// tamaño del texto. Lo usan la vista previa de enlaces y las diapositivas.
pub fn render_static(text: &str, size: f32, most: usize, t: &'static Theme) -> Vec<gpui::Div> {
    let blocks = parse(text, false);
    let mut out = Vec::new();
    for block in blocks
        .iter()
        .filter(|b| !b.gap && !b.meta && !b.blank)
        .take(most)
    {
        let range = block.content(text);
        let shown = rich(&text[range], &Around::default(), t);
        let styled = StyledText::new(shown.text).with_highlights(shown.styles);
        let mut line = div().min_w_0().text_size(px(size));
        if block.heading > 0 {
            let grow = [1.6, 1.3, 1.15, 1.05, 1., 1.][block.heading - 1];
            line = line
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(size * grow))
                .mt(px(size * 0.2));
        } else if let Some(item) = &block.item {
            line = line
                .pl(px(size * item.depth as f32))
                .flex()
                .gap(px(size * 0.45))
                .child(div().flex_none().text_color(t.faint).child("•"));
        } else if block.code {
            line = line
                .font_family("monospace")
                .text_size(px(size * 0.9))
                .text_color(t.muted);
        } else if block.quote {
            line = line
                .pl(px(size * 0.6))
                .border_l_2()
                .border_color(t.line)
                .text_color(t.muted);
        }
        out.push(line.child(styled));
    }
    out
}

/// Una diapositiva dibujada sin editor: lo mismo que `render_static` y, además, tablas,
/// imágenes, casillas, separadores, fórmulas y bloques de código enteros. `base` es la carpeta
/// de la hoja y `root` la de la rama, para encontrar las imágenes.
pub fn render_slide(
    text: &str,
    size: f32,
    base: &Path,
    root: &Path,
    cx: &mut gpui::App,
) -> Vec<gpui::AnyElement> {
    let t = crate::theme::of(cx);
    let picture = |dest: &str, alt: &str, _: &mut gpui::App| {
        let found = local(base, dest)
            .filter(|p| p.is_file())
            .or_else(|| local(root, dest.trim_start_matches("../")).filter(|p| p.is_file()));
        match found {
            Some(path) => div()
                .w_full()
                .flex()
                .justify_center()
                .child(
                    gpui::img(path)
                        .max_w_full()
                        .max_h(px(size * 16.))
                        .object_fit(gpui::ObjectFit::Contain)
                        .rounded(t.round(10.)),
                )
                .into_any_element(),
            None => div()
                .text_size(px(size * 0.7))
                .text_color(t.faint)
                .child(format!("Imagen no encontrada: {alt}"))
                .into_any_element(),
        }
    };
    render_full(text, size, usize::MAX, picture, cx)
}

/// Los `most` primeros bloques de `text`, enteros. Quien llama decide cómo se cargan las
/// imágenes, que es lo que ocupa memoria: recibe su destino y su texto alternativo.
pub(super) fn render_full(
    text: &str,
    size: f32,
    most: usize,
    mut picture: impl FnMut(&str, &str, &mut gpui::App) -> gpui::AnyElement,
    cx: &mut gpui::App,
) -> Vec<gpui::AnyElement> {
    let t = crate::theme::of(cx);
    let styled = |raw: &str| {
        let shown = rich(raw, &Around::default(), t);
        StyledText::new(shown.text).with_highlights(shown.styles)
    };
    let mut out = Vec::new();
    for block in parse(text, false)
        .iter()
        .filter(|b| !b.gap && !b.meta && !b.blank)
        .take(most)
    {
        let element = if !block.rows.is_empty() {
            let aligns = table::aligns(text, block);
            // Cada columna, tan ancha como su celda más larga pide: el número no ocupa lo mismo
            // que una descripción. Con tope, para que una celda muy larga no deje a las demás
            // en una letra por línea.
            let columns = block.rows.iter().map(Vec::len).max().unwrap_or(0);
            let mut weights = vec![3_f32; columns];
            for row in &block.rows {
                for (c, cell) in row.iter().enumerate() {
                    let chars = text[cell.clone()].trim().chars().count() as f32;
                    weights[c] = weights[c].max(chars.min(36.));
                }
            }
            let total: f32 = weights.iter().sum();
            // Sin encoger: con el borde recortado, la columna de la diapositiva la aplastaría y
            // se comería las últimas filas.
            let mut grid = div()
                .flex()
                .flex_col()
                .flex_none()
                .w_full()
                .rounded(t.round(10.))
                .border_1()
                .border_color(t.line_strong)
                .overflow_hidden()
                .text_size(px(size * 0.8));
            for (r, row) in block.rows.iter().enumerate() {
                let mut line = div()
                    .flex()
                    .w_full()
                    .when(r > 0, |d| d.border_t_1().border_color(t.line))
                    .when(r == 0, |d| d.bg(t.hover).font_weight(FontWeight::SEMIBOLD))
                    .when(r > 0 && r % 2 == 0, |d| d.bg(t.hover.opacity(0.5)));
                for (c, cell) in row.iter().enumerate() {
                    let share = weights.get(c).copied().unwrap_or(3.) / total.max(1.);
                    let cell = div()
                        .w(gpui::relative(share))
                        .flex_none()
                        .min_w_0()
                        .px(px(size * 0.55))
                        .py(px(size * 0.35))
                        .when(c > 0, |d| d.border_l_1().border_color(t.line))
                        .map(|d| match aligns.get(c) {
                            Some(Align::Center) => d.text_center(),
                            Some(Align::Right) => d.text_right(),
                            _ => d,
                        })
                        .child(styled(text[cell.clone()].trim()));
                    line = line.child(cell);
                }
                grid = grid.child(line);
            }
            grid.into_any_element()
        } else if block.rule {
            div()
                .w_full()
                .h(px(1.))
                .my(px(size * 0.4))
                .bg(t.line_strong)
                .into_any_element()
        } else if let Some((dest, alt)) = &block.image {
            picture(dest, alt, cx)
        } else if let Some(math) = &block.math {
            match crate::formula::view(&text[math.clone()], true, size, cx) {
                Ok(formula) => div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(formula)
                    .into_any_element(),
                Err(_) => div()
                    .font_family("monospace")
                    .text_color(t.muted)
                    .child(text[math.clone()].to_owned())
                    .into_any_element(),
            }
        } else if block.code {
            let inside = block.inside.clone().unwrap_or_else(|| block.content(text));
            div()
                .w_full()
                .px(px(size * 0.7))
                .py(px(size * 0.5))
                .rounded(t.round(10.))
                .bg(t.code)
                .font_family("monospace")
                .text_size(px(size * 0.72))
                .text_color(t.text)
                .whitespace_normal()
                .children(
                    text[inside]
                        .lines()
                        .map(|line| div().min_h(px(size)).child(line.to_owned())),
                )
                .into_any_element()
        } else {
            let range = block.content(text);
            let mut line = div().min_w_0().text_size(px(size));
            if block.heading > 0 {
                let grow = [1.7, 1.35, 1.15, 1.05, 1., 1.][block.heading - 1];
                line = line
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(size * grow))
                    .mt(px(size * 0.2));
            } else if let Some(item) = &block.item {
                let mark = match &item.marker {
                    Marker::Bullet => div()
                        .flex_none()
                        .text_color(t.accent_text)
                        .child("•")
                        .into_any_element(),
                    Marker::Number(n) => div()
                        .flex_none()
                        .text_color(t.accent_text)
                        .child(n.clone())
                        .into_any_element(),
                    Marker::Task(done, _) => div()
                        .flex_none()
                        .mt(px(size * 0.25))
                        .size(px(size * 0.85))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(t.round(5.))
                        .border_2()
                        .border_color(if *done { t.accent } else { t.line_strong })
                        .when(*done, |d| {
                            d.bg(t.accent)
                                .child(crate::ui::icon("check", size * 0.6, t.on_accent))
                        })
                        .into_any_element(),
                };
                line = line
                    .pl(px(size * item.depth as f32))
                    .flex()
                    .gap(px(size * 0.45))
                    .child(mark)
                    .when(matches!(item.marker, Marker::Task(true, _)), |d| {
                        d.text_color(t.muted).line_through()
                    });
            } else if block.quote {
                line = line
                    .pl(px(size * 0.7))
                    .border_l_4()
                    .border_color(t.accent)
                    .text_color(t.muted);
            }
            line.child(styled(&text[range])).into_any_element()
        };
        out.push(element);
    }
    out
}

fn rich(raw: &str, around: &Around, t: &Theme) -> Preview {
    let spans = visual::spans(raw, 0..raw.len());
    let mut out = Preview::default();
    let mut source = Vec::with_capacity(raw.len());
    // Números de nota que se ven volados: cada cifra cambia por la suya, con el mismo origen.
    let raised: Vec<Range<usize>> = spans
        .iter()
        .filter(|span| {
            matches!(span.mark, Mark::Footnote | Mark::Note)
                && crate::footnotes::superscript(&raw[span.inner.clone()]).is_some()
        })
        .map(|span| span.inner.clone())
        .collect();
    let mut at = 0;
    for veil in typing::hidden(raw, &spans)
        .into_iter()
        .chain(std::iter::once(raw.len()..raw.len()))
    {
        let piece = at..veil.start.max(at);
        if raised
            .iter()
            .any(|r| r.start < piece.end && piece.start < r.end)
        {
            for (i, c) in raw[piece].char_indices() {
                let i = at + i;
                let up = raised.iter().any(|r| r.contains(&i));
                let shown = match up.then(|| crate::footnotes::superscript(&c.to_string())) {
                    Some(Some(sup)) => sup,
                    _ => c.to_string(),
                };
                out.text.push_str(&shown);
                source.extend(std::iter::repeat_n(i, shown.len()));
            }
        } else {
            out.text.push_str(&raw[piece.clone()]);
            source.extend(piece);
        }
        at = veil.end.max(at);
    }
    let shown = |range: &Range<usize>| {
        source.partition_point(|i| *i < range.start)..source.partition_point(|i| *i < range.end)
    };
    for Span { outer, inner, mark } in &spans {
        let range = shown(inner);
        let mut style = HighlightStyle::default();
        match mark {
            Mark::Bold => style.font_weight = Some(FontWeight::BOLD),
            Mark::Italic => style.font_style = Some(FontStyle::Italic),
            Mark::Strike => {
                style.strikethrough = Some(StrikethroughStyle {
                    thickness: px(1.),
                    color: None,
                });
                style.color = Some(t.muted);
            }
            Mark::Code => {
                style.background_color = Some(t.active);
                out.mono.push(range.clone());
            }
            Mark::Link => linked(&mut style, around.color(&raw[outer.clone()], t)),
            Mark::Effect(effect) => out.effects.push((range.clone(), *effect)),
            Mark::Comment => style.background_color = Some(commented(t)),
            Mark::Footnote => style.color = Some(t.accent_text),
            Mark::Note => {
                style.color = Some(t.accent_text);
                style.font_weight = Some(FontWeight::SEMIBOLD);
            }
            Mark::Tag => {
                style.color = Some(t.accent_text);
                style.background_color = Some(t.accent.opacity(0.14));
            }
        }
        layer(&mut out.styles, range, style);
    }
    out.source = Rc::new(source);
    out
}

/// Fondo de un trozo comentado.
pub(super) fn commented(t: &Theme) -> Hsla {
    t.accent.opacity(0.28)
}

fn inline(raw: &str, offset: usize, around: &Around, t: &Theme) -> Preview {
    let mut out = Preview::default();
    let mut style = HighlightStyle::default();
    let mut stack = Vec::new();
    let mut opened: Vec<(usize, Effect)> = Vec::new();
    let mut marks: Vec<HighlightStyle> = Vec::new();
    for (event, span) in Parser::new_ext(raw, visual::INLINE).into_offset_iter() {
        let start = offset + span.start;
        match event {
            Event::Start(tag) => {
                stack.push(style);
                match tag {
                    Tag::Strong => style.font_weight = Some(FontWeight::BOLD),
                    Tag::Emphasis => style.font_style = Some(FontStyle::Italic),
                    Tag::Strikethrough => {
                        style.strikethrough = Some(StrikethroughStyle {
                            thickness: px(1.),
                            color: None,
                        });
                        style.color = Some(t.muted);
                    }
                    Tag::Link { link_type, .. } if link_type != LinkType::Email => {
                        linked(&mut style, around.color(&raw[span.clone()], t));
                    }
                    Tag::Item => {
                        out.break_line(start, style);
                        let marker = raw[span.clone()].split_whitespace().next().unwrap_or("-");
                        if marker.ends_with('.') || marker.ends_with(')') {
                            out.push(marker, start, style);
                        } else {
                            out.push("•", start, style);
                        }
                        out.push(" ", start, style);
                    }
                    Tag::Paragraph => {
                        if !matches!(out.text.chars().last(), Some(' ')) {
                            out.break_line(start, style);
                        }
                    }
                    Tag::Heading { .. } | Tag::List(_) | Tag::CodeBlock(_) | Tag::BlockQuote(_) => {
                    }
                    _ => return Preview::default(),
                }
            }
            Event::End(_) => style = stack.pop().unwrap_or_default(),
            Event::Text(_) => out.push(&raw[span], start, style),
            Event::Code(_) => {
                let token = &raw[span];
                let count = token.bytes().take_while(|c| *c == b'`').count();
                if count * 2 > token.len() {
                    return Preview::default();
                }
                let mut code = style;
                code.background_color = Some(t.active);
                let from = out.text.len();
                out.push(&token[count..token.len() - count], start + count, code);
                out.mono.push(from..out.text.len());
            }
            Event::SoftBreak | Event::HardBreak => out.push("\n", start, style),
            Event::InlineHtml(html) => {
                if let Some(effect) = Effect::opened_by(&html) {
                    opened.push((out.text.len(), effect));
                } else if visual::closes_effect(&html)
                    && let Some((from, effect)) = opened.pop()
                {
                    out.effects.push((from..out.text.len(), effect));
                } else if crate::comments::opened_by(&html).is_some() {
                    marks.push(style);
                    style.background_color = Some(commented(t));
                } else if crate::comments::closes(&html)
                    && let Some(before) = marks.pop()
                {
                    style = before;
                } else {
                    return Preview::default();
                }
            }
            _ => return Preview::default(),
        }
    }
    if !opened.is_empty() || !marks.is_empty() {
        return Preview::default();
    }
    out.trim_end();
    out
}

/// Separa los tramos con efecto por líneas y los deja invisibles en el texto: se pintan
/// después, movidos, en el mismo sitio.
fn veil_effects(preview: &mut Preview) -> Vec<effects::Run> {
    let mut runs = Vec::new();
    for (range, effect) in std::mem::take(&mut preview.effects) {
        let range = range.start.min(preview.text.len())..range.end.min(preview.text.len());
        let mut start = range.start;
        while start < range.end {
            let end = preview.text[start..range.end]
                .find('\n')
                .map_or(range.end, |i| start + i);
            if start < end {
                let color = preview
                    .styles
                    .iter()
                    .rev()
                    .find(|(r, _)| r.contains(&start))
                    .and_then(|(_, s)| s.color);
                runs.push(effects::Run {
                    range: start..end,
                    effect,
                    color,
                    line: preview.text[..start].rfind('\n').map_or(0, |i| i + 1),
                    key: preview.text[start..end].to_owned(),
                });
            }
            start = end + 1;
        }
        layer(
            &mut preview.styles,
            range.clone(),
            HighlightStyle::default(),
        );
        for (r, s) in &mut preview.styles {
            if range.start <= r.start && r.end <= range.end {
                s.fade_out = Some(1.); // Un color transparente se mezcla y no tapa: desvanecer sí.
            }
        }
    }
    runs
}

#[derive(Clone)]
pub(super) enum Marker {
    Bullet,
    Number(String),
    /// Casilla y posición del carácter que la marca.
    Task(bool, usize),
}

#[derive(Clone)]
pub(super) struct Item {
    pub depth: usize,
    pub marker: Marker,
    pub content: usize,
}

#[derive(Default, Clone)]
pub(super) struct Block {
    pub range: Range<usize>,
    pub heading: usize,
    pub code: bool,
    pub fenced: bool,
    /// Contenido de un bloque de código, sin las vallas.
    pub inside: Option<Range<usize>>,
    pub quote: bool,
    /// Una línea de una cita sencilla: se edita sin ver el «>».
    pub line: bool,
    pub rule: bool,
    pub item: Option<Item>,
    /// Destino y texto alternativo de una imagen que ocupa su propia línea.
    pub image: Option<(String, String)>,
    /// Un párrafo que es solo un enlace a un audio: destino y texto. Se ve un reproductor.
    pub sound: Option<(String, String)>,
    /// Comentario que pide un gráfico de la tabla de debajo.
    pub chart: Option<crate::chart::Kind>,
    /// La tabla de un kanban: el bloque es ella y el comentario de encima.
    pub board: Option<Range<usize>>,
    pub rows: Vec<Vec<Range<usize>>>,
    pub literal: bool,
    /// Propiedades del principio: no se dibujan como texto.
    pub meta: bool,
    pub blank: bool,
    /// Línea vacía que solo separa dos bloques. El cursor la salta.
    pub gap: bool,
    /// LaTeX de un párrafo que es entero una fórmula `$$…$$`.
    pub math: Option<Range<usize>>,
    /// Destino de un párrafo que es solo `![[Nota]]`, `![[Nota#Título]]` o
    /// `![[Nota#^id]]`: se ve la nota, el apartado o el bloque incrustado.
    pub embed: Option<String>,
}

// Accept compact ATX headings in ordinary paragraphs only. Keep the original
// byte ranges so editing, copying and saving never insert a synthetic space.
// Una línea que solo lleva etiquetas (`#persona`, `#a #b/c`) es texto, como en Obsidian:
// `#Título de varias palabras` y `##Título` siguen siendo títulos.
fn compact_level(line: &str) -> Option<usize> {
    let mut words = line.split_whitespace().peekable();
    if words.peek().is_some()
        && words.all(|word| word.strip_prefix('#').is_some_and(crate::tags::valid))
    {
        return None;
    }
    let level = line.bytes().take_while(|&b| b == b'#').count();
    ((1..=6).contains(&level) && line[level..].starts_with(|c: char| !c.is_whitespace()))
        .then_some(level)
}

fn paragraph_lines(result: &mut Vec<Block>, text: &str, range: Range<usize>) {
    let mut start = range.start;
    let mut at = start;
    for line in text[range.clone()].split_inclusive('\n') {
        let next = at + line.len();
        if let Some(level) = compact_level(line) {
            if start < at {
                let end = start + text[start..at].trim_end_matches(['\r', '\n']).len();
                result.push(Block {
                    range: start..end,
                    ..Default::default()
                });
            }
            let end = at + line.trim_end_matches(['\r', '\n']).len();
            result.push(Block {
                range: at..end,
                heading: level,
                ..Default::default()
            });
            start = next;
        }
        at = next;
    }
    if start < range.end {
        result.push(Block {
            range: start..range.end,
            ..Default::default()
        });
    }
}

impl Block {
    /// Se edita tal como se ve, sin enseñar los símbolos de Markdown.
    pub fn visual(&self) -> bool {
        self.inside.is_some()
            || !(self.literal
                || self.code
                || self.rule
                || self.image.is_some()
                || self.sound.is_some()
                || self.quote && !self.line
                || !self.rows.is_empty())
    }

    /// Se selecciona y se borra entero: no tiene texto propio.
    pub fn solid(&self) -> bool {
        self.rule || self.image.is_some() || self.sound.is_some() || self.board.is_some()
    }

    /// Parte que se puede editar, sin el prefijo que da tipo al bloque.
    pub fn content(&self, text: &str) -> Range<usize> {
        let Range { mut start, end } = self.range.clone();
        if let Some(inside) = &self.inside {
            return inside.clone();
        }
        if let Some(item) = &self.item {
            start = item.content;
        } else if self.heading > 0 || self.line {
            let raw = &text[start..end];
            let body = raw.trim_start();
            if self.heading > 0 && !body.starts_with('#') {
                // Título subrayado: la raya de debajo no se edita.
                let line = raw
                    .rfind('\n')
                    .map_or(raw.len(), |i| raw[..i].trim_end().len());
                return start..start + line;
            }
            let mark = if self.line { '>' } else { '#' };
            let rest = if self.line {
                body.strip_prefix(mark).unwrap_or(body)
            } else {
                body.trim_start_matches(mark)
            };
            if rest.len() < body.len() {
                let rest = if self.line {
                    rest.strip_prefix(' ').unwrap_or(rest)
                } else {
                    rest.trim_start_matches([' ', '\t'])
                };
                start = end - rest.len();
            }
        }
        start.min(end)..end
    }

    /// Todo lo que decide el alto del bloque, aparte del ancho de la página.
    fn key(&self, text: &str, first: bool) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        text[self.range.clone()].hash(&mut hash);
        let depth = self.item.as_ref().map(|item| item.depth);
        (
            first,
            self.heading,
            self.code,
            self.quote,
            self.literal,
            depth,
        )
            .hash(&mut hash);
        hash.finish()
    }

    fn display_range(&self, text: &str, active: bool) -> Range<usize> {
        if active && !self.visual() {
            return self.range.clone();
        }
        if self.item.is_some() || self.heading > 0 || self.line || self.inside.is_some() {
            return self.content(text);
        }
        self.range.clone()
    }
}

/// Final de la línea que contiene `at`, sin su salto.
pub(super) fn line_end(text: &str, at: usize) -> usize {
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
    if end > at && text[..end].ends_with('\r') {
        end - 1
    } else {
        end
    }
}

pub(super) fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |i| i + 1)
}

/// Reúne los bloques en orden. Entre dos consecutivos queda un solo salto de
/// línea, de modo que el cursor siempre cae dentro de alguno.
struct Blocks<'a> {
    text: &'a str,
    list: Vec<Block>,
    end: Option<usize>,
}

impl Blocks<'_> {
    fn next_start(&self) -> usize {
        let Some(end) = self.end else { return 0 };
        let rest = &self.text[end..];
        end + if rest.starts_with("\r\n") {
            2
        } else if rest.starts_with('\n') {
            1
        } else {
            0
        }
    }

    fn fill(&mut self, until: usize) {
        let from = self.next_start();
        if from < until {
            let mut at = from;
            for line in self.text[from..until].split_inclusive('\n') {
                let end = at + line.trim_end_matches(['\r', '\n']).len();
                self.list.push(Block {
                    range: at..end,
                    literal: true,
                    ..Default::default()
                });
                self.end = Some(end);
                at += line.len();
            }
        }
    }

    fn push(&mut self, mut block: Block) {
        let from = self.next_start();
        let line = line_start(self.text, block.range.start).max(from);
        if self.text[line..block.range.start].trim().is_empty() {
            block.range.start = line;
        }
        self.fill(block.range.start);
        self.end = Some(block.range.end);
        if !block.literal
            && block.heading == 0
            && !block.code
            && !block.quote
            && !block.rule
            && block.item.is_none()
            && block.rows.is_empty()
            && block.embed.is_none()
            && self.text[block.range.clone()].contains('#')
        {
            paragraph_lines(&mut self.list, self.text, block.range);
        } else {
            self.list.push(block);
        }
    }

    /// Cada elemento es un bloque: al editar uno, los demás conservan su aspecto.
    fn push_list<'t>(
        &mut self,
        events: &mut impl Iterator<Item = (Event<'t>, Range<usize>)>,
        first: Option<u64>,
    ) {
        let mut lists = vec![first];
        let mut open: Option<(Range<usize>, Item)> = None;
        for (event, mut span) in events.by_ref() {
            // Con sangría de tabulador, la sublista llega incluyendo el salto anterior.
            if matches!(event, Event::Start(Tag::Item | Tag::List(_))) {
                let raw = &self.text[span.clone()];
                span.start += raw.len() - raw.trim_start().len();
            }
            match event {
                Event::Start(Tag::Item) => {
                    let marker = match lists.last_mut() {
                        Some(Some(number)) => {
                            let text = format!("{number}.");
                            *number += 1;
                            Marker::Number(text)
                        }
                        _ => Marker::Bullet,
                    };
                    let raw = &self.text[span.start..line_end(self.text, span.start)];
                    let width = raw.find(char::is_whitespace).unwrap_or(raw.len());
                    let content =
                        span.start + width + (raw[width..].len() - raw[width..].trim_start().len());
                    open = Some((
                        span,
                        Item {
                            depth: lists.len() - 1,
                            marker,
                            content,
                        },
                    ));
                }
                Event::TaskListMarker(done) => {
                    if let Some((_, item)) = &mut open {
                        item.marker = Marker::Task(done, span.start + 1);
                        item.content =
                            span.end + usize::from(self.text[span.end..].starts_with(' '));
                    }
                }
                Event::Start(Tag::List(first)) => {
                    self.close_item(&mut open, Some(span.start));
                    lists.push(first);
                }
                Event::End(TagEnd::Item) => self.close_item(&mut open, None),
                Event::End(TagEnd::List(_)) => {
                    lists.pop();
                    if lists.is_empty() {
                        break;
                    }
                }
                _ => {}
            }
        }
    }

    fn close_item(&mut self, open: &mut Option<(Range<usize>, Item)>, nested: Option<usize>) {
        let Some((span, item)) = open.take() else {
            return;
        };
        let stop = nested.map_or(span.end, |at| line_start(self.text, at).max(span.start));
        let trimmed = span.start + self.text[span.start..stop].trim_end().len();
        let mut end = line_end(self.text, trimmed);
        if let Some(at) = nested
            && end > at
        {
            end = at;
        }
        // Una viñeta vacía no interrumpe un párrafo: para Markdown seguiría siendo texto del
        // elemento de arriba. Aquí es el hijo que se está empezando a escribir.
        let mut children = Vec::new();
        while let Some((line, child)) = self.empty_child(span.start..end, item.depth + 1) {
            end = span.start + self.text[span.start..line.start].trim_end().len();
            children.push((line, child));
        }
        self.push(Block {
            range: span.start..end,
            item: Some(item),
            ..Default::default()
        });
        for (range, child) in children.into_iter().rev() {
            self.push(Block {
                range,
                item: Some(child),
                ..Default::default()
            });
        }
    }

    /// Última línea de un elemento, si es solo el símbolo de otro.
    fn empty_child(&self, range: Range<usize>, depth: usize) -> Option<(Range<usize>, Item)> {
        let start = line_start(self.text, range.end);
        if start <= range.start {
            return None;
        }
        let line = &self.text[start..range.end];
        let body = line.trim_start();
        let mark = body.trim_end();
        let digits = mark.bytes().take_while(u8::is_ascii_digit).count();
        let marker = match &mark[digits..] {
            "-" | "*" | "+" if digits == 0 => Marker::Bullet,
            "- [ ]" | "* [ ]" | "+ [ ]" if digits == 0 => {
                Marker::Task(false, start + line.len() - body.len() + 3)
            }
            "." | ")" if (1..10).contains(&digits) => {
                Marker::Number(format!("{}.", &mark[..digits]))
            }
            _ => return None,
        };
        // Sin espacio detrás todavía podría ser texto, como «-5».
        (body.len() > mark.len() && body.len() < line.len()).then_some((
            start..range.end,
            Item {
                depth,
                marker,
                content: range.end,
            },
        ))
    }
}

/// Bloques del editor. En Markdown puro todo el archivo es un solo bloque que se escribe
/// tal cual, sin listas ni formatos que se completen solos.
pub(super) fn parse(text: &str, raw: bool) -> Vec<Block> {
    if raw {
        return vec![Block {
            range: 0..text.len(),
            literal: true,
            ..Default::default()
        }];
    }
    blocks(text)
}

pub(super) fn blocks(text: &str) -> Vec<Block> {
    let front = visual::front(text);
    let mut out = Blocks {
        text,
        list: vec![],
        end: None,
    };
    if front > 0 {
        let end = text[..front].trim_end_matches(['\r', '\n']).len();
        out.list.push(Block {
            range: 0..end,
            literal: true,
            meta: true,
            ..Default::default()
        });
        out.end = Some(end);
    }
    let options = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    let mut parser = Parser::new_ext(&text[front..], options)
        .into_offset_iter()
        .map(|(event, span)| (event, span.start + front..span.end + front));
    let mut seen = 0;
    while let Some((event, span)) = parser.next() {
        if span.start < seen {
            continue;
        }
        let mut block = Block::default();
        let mut table = false;
        let paragraph = matches!(event, Event::Start(Tag::Paragraph));
        match event {
            Event::Rule => block.rule = true,
            Event::Start(Tag::List(first)) => {
                out.push_list(&mut parser, first);
                seen = span.end.max(out.end.unwrap_or(0));
                continue;
            }
            Event::Start(Tag::Heading { level, .. }) => block.heading = level as usize,
            Event::Start(Tag::CodeBlock(kind)) => {
                block.code = true;
                if let CodeBlockKind::Fenced(_) = kind {
                    block.fenced = true;
                    let raw = text[span.clone()].trim();
                    let fence = raw.chars().next().unwrap_or('`');
                    let count = raw.chars().take_while(|c| *c == fence).count();
                    block.literal = !raw.lines().skip(1).any(|line| {
                        let line = line.trim();
                        line.len() >= count && line.chars().all(|c| c == fence)
                    });
                    if !block.literal && line_start(text, span.start) == span.start {
                        block.inside = code_inside(text, span.clone());
                    }
                }
            }
            Event::Start(Tag::Table(_)) => {
                table = true;
                for (event, _) in parser.by_ref() {
                    if let Event::End(TagEnd::Table) = event {
                        break;
                    }
                }
            }
            Event::Start(Tag::BlockQuote(_)) => {
                block.quote = true;
                let mut simple = true;
                let mut depth = 1;
                for (event, _) in parser.by_ref() {
                    match event {
                        Event::Start(Tag::BlockQuote(_)) => {
                            depth += 1;
                            simple = false;
                        }
                        Event::End(TagEnd::BlockQuote(_)) => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        Event::Start(
                            Tag::List(_)
                            | Tag::Heading { .. }
                            | Tag::CodeBlock(_)
                            | Tag::Table(_)
                            | Tag::HtmlBlock,
                        )
                        | Event::Rule => simple = false,
                        _ => {}
                    }
                }
                let end = span.start + text[span.clone()].trim_end_matches(['\r', '\n']).len();
                let end = line_end(text, end);
                let raw = &text[span.start..end];
                if simple && raw.lines().all(|line| line.trim_start().starts_with('>')) {
                    let mut at = span.start;
                    for line in raw.split_inclusive('\n') {
                        out.push(Block {
                            range: at..at + line.trim_end_matches(['\r', '\n']).len(),
                            quote: true,
                            line: true,
                            ..Default::default()
                        });
                        at += line.len();
                    }
                    seen = span.end.max(end);
                    continue;
                }
            }
            Event::Start(Tag::Paragraph) => {}
            Event::Start(_) => block.literal = true,
            _ => continue,
        }
        let trimmed = span.start + text[span.clone()].trim_end_matches(['\r', '\n']).len();
        block.range = span.start..line_end(text, trimmed);
        if table {
            // Lo que no se entienda como tabla se edita como texto.
            block.rows = super::table::rows(text, block.range.clone());
            block.literal = block.rows.is_empty();
        }
        let raw = &text[block.range.clone()];
        if block.literal && !table {
            block.chart = crate::chart::kind(raw);
        }
        // Un párrafo que es solo `$$…$$` es una fórmula: se edita tal cual, sin formatos.
        if paragraph && let Some(inner) = crate::math::block(raw) {
            let at = block.range.start;
            block.math = Some(at + inner.start..at + inner.end);
            block.literal = true;
        } else if paragraph {
            block.embed = embed(raw);
            block.sound = super::sounds::sound(raw);
        }
        if block.heading > 0 && raw.trim().bytes().all(|b| b == b'#') && !raw.ends_with([' ', '\t'])
        {
            // «#» a secas todavía no es un título: falta el espacio.
            block.heading = 0;
            block.literal = true;
        } else if raw.starts_with("![") && block.sound.is_none() {
            block.image = image(raw);
        }
        seen = span.end.max(block.range.end);
        if super::table::is(&block)
            && let Some(mark) = out.list.last_mut()
            && mark.chart == Some(crate::chart::Kind::Board)
            && text[mark.range.end..block.range.start].trim().is_empty()
        {
            // Un kanban es un solo bloque: se mueve, se copia y se borra entero.
            mark.board = Some(block.range.clone());
            mark.range.end = block.range.end;
            out.end = Some(block.range.end);
            continue;
        }
        out.push(block);
    }
    out.fill(text.len());
    if text.is_empty() || text.ends_with('\n') || front == text.len() {
        out.list.push(Block {
            range: text.len()..text.len(),
            literal: true,
            ..Default::default()
        });
    }
    mark_gaps(text, &mut out.list);
    out.list
}

/// Entre dos bloques, la primera y la última línea vacía solo separan; las demás son
/// bloques vacíos donde se puede escribir.
fn mark_gaps(text: &str, list: &mut [Block]) {
    for block in list.iter_mut() {
        block.blank = block.literal && !block.meta && text[block.range.clone()].trim().is_empty();
    }
    let mut i = 0;
    while i < list.len() {
        if !list[i].blank {
            i += 1;
            continue;
        }
        let start = i;
        while i < list.len() && list[i].blank {
            i += 1;
        }
        let count = i - start;
        let (first, last) = (start == 0 || list[start - 1].meta, i == list.len());
        list[start].gap = !first;
        list[i - 1].gap |= !last && count > 1 && (first || count > 2);
    }
}

fn code_inside(text: &str, span: Range<usize>) -> Option<Range<usize>> {
    let raw = text[span.clone()].trim_end();
    let start = raw.find('\n')? + 1;
    let close = raw.rfind('\n')?;
    let end = raw[..close.max(start)].len();
    if close < start {
        return None;
    }
    let end = end - usize::from(raw[start..end].ends_with('\r'));
    Some(span.start + start..span.start + end)
}

/// Imagen que ocupa todo el párrafo.
/// Lo que nombra un párrafo que es solo `![[…]]` de una nota (no de una imagen ni de otro
/// archivo).
pub(crate) fn embed(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let (target, _) = links::parts(raw).filter(|_| raw.starts_with("![["))?;
    let target = raw[target].trim();
    let name = target.split('#').next().unwrap_or(target);
    let file = links::name(name);
    let other = file
        .rsplit_once('.')
        .is_some_and(|(_, ext)| !ext.eq_ignore_ascii_case("md") && !ext.contains(' '));
    (!other && !raw[3..].contains("[[")).then(|| target.to_owned())
}

fn image(raw: &str) -> Option<(String, String)> {
    let mut events = Parser::new(raw);
    let mut found = None;
    let mut open = false;
    for event in events.by_ref() {
        match event {
            Event::Start(Tag::Paragraph) | Event::End(TagEnd::Paragraph) => {}
            Event::Start(Tag::Image { dest_url, .. }) if found.is_none() => {
                found = Some((dest_url.to_string(), String::new()));
                open = true;
            }
            Event::End(TagEnd::Image) => open = false,
            Event::Text(text) if open => found.as_mut()?.1.push_str(&text),
            _ => return None,
        }
    }
    found
}

/// Prefijo que hereda la línea siguiente al pulsar Intro dentro de una lista o cita.
/// `None` si la línea no es de lista; cadena vacía si el elemento estaba vacío.
pub(super) fn continuation(line: &str) -> Option<String> {
    let indent = &line[..line.len() - line.trim_start().len()];
    let body = &line[indent.len()..];
    let (marker, rest) = if let Some(rest) = body.strip_prefix("> ") {
        ("> ".to_owned(), rest)
    } else if body.starts_with(['-', '*', '+']) && body[1..].starts_with(' ') {
        (body[..2].to_owned(), &body[2..])
    } else {
        let digits = body.bytes().take_while(u8::is_ascii_digit).count();
        let tail = &body[digits..];
        if digits == 0 || digits > 9 || !(tail.starts_with(". ") || tail.starts_with(") ")) {
            return None;
        }
        let next = body[..digits].parse::<u64>().ok()? + 1;
        (format!("{next}{}", &tail[..2]), &tail[2..])
    };
    let task = ["[ ] ", "[x] ", "[X] "]
        .iter()
        .any(|task| rest.starts_with(task));
    let rest = if task { &rest[4..] } else { rest };
    if rest.trim().is_empty() {
        return Some(String::new());
    }
    Some(format!(
        "{indent}{marker}{}",
        if task { "[ ] " } else { "" }
    ))
}

impl TextInput {
    #[cfg(all(test, any(target_os = "linux", target_os = "windows")))]
    pub fn highlighted_text(&self) -> Option<&str> {
        self.content
            .get(self.body.as_ref()?.highlight.as_ref()?.0.clone())
    }

    pub fn highlight_fragment(&mut self, range: Range<usize>, w: &Window, cx: &mut Context<Self>) {
        self.move_to(range.start, w, cx);
        let started = Instant::now();
        self.body.as_mut().unwrap().highlight = Some((range, started, self.content.clone()));
        let timer = cx.background_executor().timer(Duration::from_secs(3));
        cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |input, cx| {
                if let Some(body) = &mut input.body
                    && body.highlight.as_ref().is_some_and(|h| h.1 == started)
                {
                    body.highlight = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn markdown(
        content: SharedString,
        base: &Path,
        root: &Path,
        scroll: ScrollHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut input = new(cx);
        input.content = content;
        let start = typing::settle(&input.content, &blocks(&input.content), 0);
        input.selected_range = start..start;
        input.placeholder = "Escribe, o pulsa «/» para insertar".into();
        input.body = Some(Body {
            pieces: vec![],
            space: Cell::new(BODY * 0.25),
            notation: RefCell::new(None),
            focused: false,
            played: Rc::default(),
            opened: Instant::now(),
            parsed: None,
            previews: HashMap::new(),
            theme: theme::of(cx),
            caret: Cell::new(None),
            scroll,
            highlight: None,
            reveal: false,
            base: base.to_owned(),
            root: root.to_owned(),
            pictures: Pictures::default(),
            sounds: Default::default(),
            embeds: Default::default(),
            queries: Default::default(),
            origin: Cell::default(),
            scrolled: Cell::default(),
            keys: Rc::default(),
            heights: Rc::default(),
            menu: None,
            walk: cx.focus_handle(),
            drop: None,
            pending: vec![],
            carry: None,
            soft: None,
            link: None,
            find: None,
            comment: None,
            reply: None,
            board: None,
            raw: false,
            code: false,
            sketch: None,
            around: Around::default(),
            cells: Rc::default(),
            table_scrolls: RefCell::default(),
            copied: None,
            table_heads: Rc::default(),
            hovered_note: None,
            hovered_tag: false,
            folded: HashSet::new(),
            fold_rev: 0,
            fold_hidden: None,
            zoom: None,
            peek: None,
        });
        input
    }

    /// Un editor de código: el texto tal cual, en fuente mono y sin formato.
    pub fn code(
        content: SharedString,
        base: &Path,
        root: &Path,
        scroll: ScrollHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut input = Self::markdown(content, base, root, scroll, cx);
        input.selected_range = 0..0;
        input.placeholder = "Escribe SQL".into();
        if let Some(body) = input.body.as_mut() {
            body.raw = true;
            body.code = true;
        }
        input
    }

    /// La nota ya no se ve: suelta sus imágenes hasta que vuelva a dibujarse.
    pub fn rest(&self) {
        if let Some(body) = &self.body {
            body.pictures.rest();
            body.embeds.rest();
            body.queries.rest();
        }
    }

    pub fn sync(&mut self, content: SharedString, cx: &mut Context<Self>) {
        if self.content == content {
            return;
        }
        for index in [&mut self.selected_range.start, &mut self.selected_range.end] {
            *index = content.floor_char_boundary((*index).min(content.len()));
        }
        self.content = content;
        self.marked_range = None;
        self.close_menus(cx);
        cx.notify();
    }

    /// Si se ve el Markdown puro en vez del editor por bloques.
    pub fn raw(&self) -> bool {
        self.body.as_ref().is_some_and(|body| body.raw)
    }

    /// Cambia entre el editor por bloques y el Markdown puro. El texto no cambia y el
    /// cursor se queda donde estaba.
    pub fn set_raw(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(body) = self.body.as_mut() else {
            return;
        };
        if body.raw == on || body.code {
            return;
        }
        body.raw = on;
        body.sketch = None;
        body.parsed = None;
        body.previews.clear();
        body.heights.borrow_mut().known.clear();
        body.pending.clear();
        body.carry = None;
        body.soft = None;
        self.close_menus(cx);
        cx.notify();
    }

    /// Hay un gesto o una composición a medias que un cambio de texto rompería.
    pub fn engaged(&self) -> bool {
        self.marked_range.is_some() || self.is_selecting
    }

    /// Recibe cambios hechos fuera. El cursor sigue junto a su texto, y deshacer solo retira
    /// lo escrito aquí, no lo que llegó.
    pub fn absorb(&mut self, text: SharedString, cx: &mut Context<Self>) {
        const STEPS: usize = 60;
        if self.content == text {
            return;
        }
        let old = self.content.clone();
        for steps in [&mut self.undo, &mut self.redo] {
            let mut kept: Vec<_> = steps
                .iter()
                .rev()
                .take(STEPS)
                .map_while(|(past, range)| {
                    let both = merge::merge(&old, past, &text)?;
                    let range = merge::shift(past, &both, range.start)
                        ..merge::shift(past, &both, range.end);
                    Some((both.into(), range))
                })
                .collect();
            kept.reverse();
            *steps = kept;
        }
        let range = merge::shift(&old, &text, self.selected_range.start)
            ..merge::shift(&old, &text, self.selected_range.end);
        self.sync(text, cx);
        self.selected_range = range;
        self.typed = None;
        if let Some(body) = &mut self.body {
            (body.soft, body.carry) = (None, None);
            body.pending.clear();
        }
    }

    /// Notas a las que puede enlazar esta, que es `from`.
    pub fn relate(&mut self, names: &Arc<Names>, from: &links::Id, cx: &mut Context<Self>) {
        let Some(body) = &mut self.body else { return };
        let same = body
            .around
            .names
            .as_ref()
            .is_some_and(|known| Arc::ptr_eq(known, names));
        if same && body.around.from == *from {
            return;
        }
        body.around = Around {
            names: Some(names.clone()),
            from: from.clone(),
        };
        body.previews.clear();
        cx.notify();
    }

    /// Lleva al encabezado que se llama así.
    pub fn go_to_heading(&mut self, title: &str, window: &Window, cx: &mut Context<Self>) {
        // `#^id` lleva a un bloque, no a un título.
        if title.trim().starts_with('^') {
            if let Some(found) = crate::blocks::find(&self.content, title) {
                self.highlight_fragment(found.whole, window, cx);
            }
            return;
        }
        let wanted = fold(title.trim());
        let range = self.list().iter().find_map(|block| {
            let range = block.content(&self.content);
            let shown = fold(
                &rich(
                    &self.content[range.clone()],
                    &Around::default(),
                    theme::of(cx),
                )
                .text,
            );
            (block.heading > 0 && shown.trim() == wanted).then_some(range)
        });
        if let Some(range) = range {
            self.highlight_fragment(range, window, cx);
        }
    }

    /// Nota que nombra el enlace que hay en `offset`.
    pub(super) fn note_at(&self, offset: usize) -> Option<String> {
        links::find(&self.content)
            .into_iter()
            .find(|link| {
                link.outer.contains(&offset) && self.content[link.outer.clone()].starts_with('[')
            })
            .map(|link| self.content[link.target].to_owned())
    }

    /// Destino del enlace que hay en `offset`, si es una dirección que se pueda abrir.
    pub(super) fn link_at(&self, offset: usize) -> Option<String> {
        Parser::new(&self.content)
            .into_offset_iter()
            .find_map(|(event, span)| match event {
                Event::Start(Tag::Link { dest_url, .. }) if span.contains(&offset) => {
                    ["https://", "http://", "mailto:"]
                        .iter()
                        .any(|scheme| dest_url.starts_with(scheme))
                        .then(|| dest_url.to_string())
                }
                _ => None,
            })
    }

    /// Destino del enlace que hay en `offset`, si es un archivo y no una dirección.
    pub(super) fn file_at(&self, offset: usize) -> Option<String> {
        Parser::new(&self.content)
            .into_offset_iter()
            .find_map(|(event, span)| match event {
                Event::Start(Tag::Link { dest_url, .. }) if span.contains(&offset) => {
                    (!dest_url.is_empty() && !dest_url.starts_with('#') && !dest_url.contains(':'))
                        .then(|| dest_url.to_string())
                }
                _ => None,
            })
    }

    /// Marca de nota al pie que hay en `offset`, con sus corchetes.
    pub(super) fn footnote_at(&self, offset: usize) -> Option<Range<usize>> {
        if !self.content.contains("[^") {
            return None;
        }
        let list = self.list();
        let block = list.get(typing::home(&list, offset))?;
        typing::spans(&self.content, block)
            .into_iter()
            .find(|s| s.mark == Mark::Footnote && s.outer.start <= offset && offset < s.outer.end)
            .map(|s| s.outer)
    }

    /// El `[[enlace]]` que hay en `offset`: dónde empieza y lo que nombra.
    pub(super) fn wiki_at(&self, offset: usize) -> Option<(usize, String)> {
        if !self.content.contains("[[") {
            return None;
        }
        let list = self.list();
        let block = list.get(typing::home(&list, offset))?;
        let range = block.range.clone();
        let text = self.content.get(range.clone())?;
        links::find(text)
            .into_iter()
            .find(|link| {
                range.start + link.outer.start <= offset
                    && offset < range.start + link.outer.end
                    && !text[link.outer.clone()].starts_with('!')
            })
            .map(|link| (range.start + link.outer.start, text[link.target].to_owned()))
    }

    /// El puntero pasa a `link`. Tras una pausa, o con ⌘/Ctrl si así se pidió, se lee el
    /// principio de la nota; al irse se suelta todo.
    pub(super) fn hover_link(
        &mut self,
        link: Option<(usize, String)>,
        held: bool,
        cx: &mut Context<Self>,
    ) {
        let key = super::peek_with_key();
        let body = self.body.as_mut().unwrap();
        let same = match (&body.peek, &link) {
            (Some(peek), Some((start, target))) => peek.start == *start && peek.target == *target,
            (None, None) => true,
            _ => false,
        };
        if same {
            let waiting = body
                .peek
                .as_ref()
                .is_some_and(|p| p.task.is_none() && p.text.is_none());
            if key && held && waiting {
                self.load_peek(Duration::ZERO, cx);
            }
            return;
        }
        let shown = body.peek.take().is_some_and(|p| p.text.is_some());
        if let Some((start, target)) = link {
            let name = target.split(['#', '|']).next().unwrap_or(&target).trim();
            let title = links::name(name).to_owned().into();
            body.peek = Some(Peek {
                start,
                target,
                title,
                text: None,
                task: None,
            });
            if !key {
                self.load_peek(Duration::from_millis(450), cx);
            } else if held {
                self.load_peek(Duration::ZERO, cx);
            }
        }
        if shown {
            cx.notify();
        }
    }

    fn load_peek(&mut self, delay: Duration, cx: &mut Context<Self>) {
        if self
            .body
            .as_ref()
            .and_then(|b| b.peek.as_ref())
            .is_some_and(|p| p.task.is_some())
        {
            return;
        }
        let body = self.body.as_mut().unwrap();
        let names = body.around.names.clone();
        let from = body.around.from.clone();
        let root = body.root.clone();
        let Some(peek) = body.peek.as_mut() else {
            return;
        };
        let target = peek.target.clone();
        let timer = cx.background_executor().timer(delay);
        peek.task = Some(cx.spawn(async move |this, cx| {
            timer.await;
            let Some(names) = names else { return };
            let id = names.resolve(&target, &from);
            let heading = target
                .split_once('#')
                .map(|(_, h)| h.split('|').next().unwrap_or(h).trim().to_owned());
            let text = match id {
                Some(id) => {
                    let path = links::path(&root, &id);
                    cx.background_executor()
                        .spawn(async move {
                            use std::io::Read;
                            // Basta el principio: una nota enorme no se lee entera.
                            let mut bytes = Vec::new();
                            std::fs::File::open(&path)
                                .and_then(|f| f.take(64 * 1024).read_to_end(&mut bytes))
                                .ok()?;
                            let text = String::from_utf8_lossy(&bytes);
                            Some(crate::peek::excerpt(&text, heading.as_deref()))
                        })
                        .await
                }
                None => None,
            };
            this.update(cx, |input, cx| {
                let Some(peek) = input.body.as_mut().and_then(|b| b.peek.as_mut()) else {
                    return;
                };
                if peek.target == target {
                    peek.text = Some(
                        text.unwrap_or_else(|| "\u{0}".to_owned())
                            .into_boxed_str()
                            .into(),
                    );
                    peek.task = None;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// La tarjeta con el principio de la nota enlazada.
    fn peek_card(&self, t: &'static Theme) -> Option<gpui::Stateful<gpui::Div>> {
        let peek = self.body.as_ref()?.peek.as_ref()?;
        let text = peek.text.as_ref()?;
        let mut card = ui::menu(t)
            .id("link-peek")
            .w(px(360.))
            .max_h(px(320.))
            .overflow_hidden()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .text_size(px(13.))
            .line_height(px(19.))
            .child(div().text_size(px(11.5)).text_color(t.faint).child(format!(
                "{} · {} para abrirla",
                peek.title,
                ui::keys("clic")
            )));
        // `\0` marca una nota que aún no existe o no se pudo leer.
        if &**text == "\u{0}" {
            return Some(
                card.child(
                    div()
                        .text_color(t.faint)
                        .child("Esta hoja aún no existe: al abrir el enlace se crea."),
                ),
            );
        }
        if text.trim().is_empty() {
            let why = match peek.target.split_once("#^") {
                Some((_, id)) => format!("Esa hoja no tiene ningún bloque «^{}».", id.trim()),
                None => "La hoja está vacía.".to_owned(),
            };
            return Some(card.child(div().text_color(t.faint).child(why)));
        }
        for line in render_static(text, 13., 10, t) {
            card = card.child(line);
        }
        Some(card)
    }

    /// Etiqueta que hay en `offset`, con su almohadilla.
    pub(super) fn tag_at(&self, offset: usize) -> Option<Range<usize>> {
        if !self.content.contains('#') {
            return None;
        }
        let list = self.list();
        let block = list.get(typing::home(&list, offset))?;
        typing::spans(&self.content, block)
            .into_iter()
            .find(|s| s.mark == Mark::Tag && s.outer.start <= offset && offset < s.outer.end)
            .map(|s| s.outer)
    }

    /// Adónde lleva la nota al pie que hay en `offset`: de la marca a su definición, y de la
    /// definición a la primera marca.
    pub(super) fn footnote_jump(&self, offset: usize) -> Option<Range<usize>> {
        let text: &str = &self.content;
        if let Some(outer) = self.footnote_at(offset) {
            let label = &text[outer.start + 2..outer.end - 1];
            return crate::footnotes::note(text, label).map(|note| note.range);
        }
        let note = crate::footnotes::notes(text)
            .into_iter()
            .find(|note| note.range.start <= offset && offset < note.body.start)?;
        crate::footnotes::first_mark(text, &text[note.label]).map(|mark| mark.outer)
    }

    /// Tarjeta con el texto de la nota al pie que empieza en `start`.
    fn footnote_card(&self, start: usize, t: &'static Theme) -> Option<gpui::Stateful<gpui::Div>> {
        let text: &str = &self.content;
        let outer = self.footnote_at(start)?;
        let label = &text[outer.start + 2..outer.end - 1];
        let shown =
            crate::footnotes::body(text, label).map(|body| rich(&body, &Around::default(), t).text);
        let (body, color) = match shown {
            Some(body) if !body.trim().is_empty() => (body, t.text),
            _ => ("Esta hoja aún no tiene texto.".to_owned(), t.faint),
        };
        Some(
            ui::menu(t)
                .id("footnote-here")
                .max_w(px(340.))
                .p(px(10.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .text_size(px(13.))
                .child(div().text_size(px(11.5)).text_color(t.faint).child(format!(
                    "Hoja {label} · {} para ir a ella",
                    ui::keys("clic")
                )))
                .child(div().text_color(color).child(body)),
        )
    }

    fn toggle_task(&mut self, at: usize, cx: &mut Context<Self>) {
        let next = match self.content.get(at..at + 1) {
            Some(" ") => "x",
            Some("x" | "X") => " ",
            _ => return,
        };
        self.snapshot(false);
        self.splice(&(at..at + 1), next);
        cx.emit(Edited);
        cx.notify();
    }

    /// Sustituye `range` respetando formato y estructura. Devuelve dónde queda el cursor.
    pub(super) fn write(&mut self, range: &Range<usize>, new: &str) -> usize {
        let list = self.list();
        let body = self.body.as_mut().unwrap();
        let carry = body
            .carry
            .take()
            .filter(|(at, _)| range.is_empty() && *at == range.start);
        let soft = body.soft.take() == Some(range.start) && range.is_empty();
        let pending = std::mem::take(&mut body.pending);
        let space = !new.is_empty() && new.chars().all(|c| c == ' ');
        let word = !new.is_empty() && !new.contains('\n') && !space;
        if soft {
            self.splice(range, new);
            return range.start + new.len();
        }
        if let Some((at, close)) = carry {
            if space {
                self.splice(range, new);
                let end = at + new.len();
                self.body.as_mut().unwrap().carry = Some((end, close));
                return end;
            }
            let head = self.content[..at].trim_end_matches(' ');
            if word && head.ends_with(&close) {
                // La frase sigue: el formato se alarga hasta lo nuevo.
                let inner = head.len() - close.len();
                let gap = self.content[head.len()..at].to_owned();
                self.splice(&(inner..at), &format!("{gap}{new}{close}"));
                return inner + gap.len() + new.len();
            }
        }
        if word && range.is_empty() && !pending.is_empty() {
            let open: String = pending.iter().map(|mark| mark.tags().0).collect();
            let close: String = pending.iter().rev().map(|mark| mark.tags().1).collect();
            let edit = typing::insert(&self.content, &list, range, &format!("{open}{new}{close}"));
            self.content = edit.text.into();
            return edit.caret - close.len();
        }
        let edit = typing::insert(&self.content, &list, range, new);
        let caret = edit.caret;
        self.body.as_mut().unwrap().carry = edit.carry.map(|close| (caret, close));
        self.content = edit.text.into();
        if new.is_empty() {
            self.settled(caret)
        } else {
            caret
        }
    }

    /// Lo que se acaba de escribir puede abrir un menú o cambiar el tipo del bloque.
    pub(super) fn autoformat(&mut self, typed: &str) {
        // Los campos de una línea (la paleta, un nombre) no tienen bloques ni menús.
        if self.body.is_none() {
            return;
        }
        let at = self.cursor_offset();
        let list = self.list();
        let i = typing::home(&list, at);
        let block = &list[i];
        let start = line_start(&self.content, at);
        match typed {
            "/" if block.visual() && block.inside.is_none() || typed == "/" && block.blank => {
                let before = self.content[..at - 1].chars().next_back();
                if at - 1 == block.content(&self.content).start
                    || before.is_none_or(char::is_whitespace)
                {
                    self.body.as_mut().unwrap().menu = Some(Menu::Insert {
                        start: at - 1,
                        selected: 0,
                    });
                }
            }
            "[" if self.content[..at].ends_with("[[")
                && !block.code
                && block.inside.is_none()
                && !typing::spans(&self.content, block)
                    .iter()
                    .any(|span| span.mark == Mark::Code && span.outer.contains(&(at - 1))) =>
            {
                self.body.as_mut().unwrap().menu = Some(Menu::Note {
                    start: at - 2,
                    selected: 0,
                });
            }
            "`" if &self.content[start..at] == "```"
                && line_end(&self.content, at) == at
                && !table::is(block) =>
            {
                // Una valla sin cerrar se tragaría el resto de la nota.
                let eol = visual::eol(&self.content);
                let tail = format!("{eol}{eol}```");
                self.splice(&(at..at), &tail);
                let at = at + eol.len();
                self.selected_range = at..at;
            }
            " " if matches!(&self.content[start..at], "[] " | "[ ] " | "[x] ")
                && block.range.start == start
                && !table::is(block) =>
            {
                let done = if self.content[start..at].contains('x') {
                    "x"
                } else {
                    " "
                };
                self.splice(&(start..at), &format!("- [{done}] "));
                self.selected_range = start + 6..start + 6;
            }
            _ => {}
        }
    }

    pub(super) fn erase(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.settled(self.cursor_offset());
        let list = self.list();
        let edit = if forward {
            typing::forward(&self.content, &list, at)
        } else {
            typing::back(&self.content, &list, at)
        };
        match edit {
            Some(edit) => {
                // Borrar la búsqueda de «/» no cierra el menú.
                let menu = self.body.as_mut().unwrap().menu.take();
                self.commit(edit, window, cx);
                self.body.as_mut().unwrap().menu = menu;
            }
            None => window.play_system_bell(),
        }
    }

    /// Markdown de la selección, completo por sí mismo.
    pub(super) fn selected_source(&self) -> String {
        let range = self.selected_range.clone();
        if self.body.is_none() {
            return self.content[range].to_owned();
        }
        let list = self.list();
        let first = &list[typing::home(&list, range.start)];
        let last = &list[visual::block_at(&list, range.end)];
        if table::is(first) && range.end <= first.range.end {
            // Dentro de una tabla se copia como en una hoja de cálculo.
            return table::copy(&self.content, first, &range);
        }
        if range.end > first.range.end {
            let mut range = range;
            if range.start
                <= typing::edges(&self.content, &list, typing::home(&list, range.start)).start
            {
                // Desde el principio del bloque: se lleva también su tipo.
                range.start = first.range.start;
            }
            let mut spans = typing::spans(&self.content, first);
            spans.extend(typing::spans(&self.content, last));
            return visual::excerpt(&self.content, &spans, &range);
        }
        visual::excerpt(&self.content, &typing::spans(&self.content, first), &range)
    }

    pub(super) fn paste_blocks(
        &mut self,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let eol = visual::eol(&self.content);
        let text = text.replace("\r\n", "\n").replace('\n', eol);
        let list = self.list();
        let block = &list[typing::home(&list, self.selected_range.start)];
        let url = text.trim();
        let web = ["https://", "http://", "mailto:"]
            .iter()
            .any(|scheme| url.starts_with(scheme))
            && !url.contains(char::is_whitespace);
        if web && !self.selected_range.is_empty() && block.visual() && block.inside.is_none() {
            let before = self.content.clone();
            self.set_link(url, window, cx);
            if before != self.content {
                return;
            }
        }
        if let Some(grid) = table::sheet(&text) {
            // Celdas de una hoja de cálculo: rellenan la tabla, o crean una en una línea vacía.
            let at = self.selected_range.start;
            if table::is(block) {
                let edit = table::fill(&self.content, block, at, &grid);
                self.commit(edit, window, cx);
                return;
            }
            if block.blank && self.selected_range.is_empty() {
                let raw = table::write(&grid, &[], eol);
                let edit = typing::place(&self.content, &list, at, visual::Kind::Other, Some(&raw));
                let made = blocks(&edit.text);
                let end = typing::edges(&edit.text, &made, typing::home(&made, edit.caret)).end;
                self.commit(Edit::new(edit.text, end), window, cx);
                return;
            }
        }
        // Bloques pegados al final de un texto: empiezan debajo.
        let heads = blocks(&text);
        let structured = heads
            .iter()
            .any(|b| b.item.is_some() || b.heading > 0 || b.code || b.quote || b.rule);
        let edges = typing::edges(
            &self.content,
            &list,
            typing::home(&list, self.selected_range.start),
        );
        if structured
            && self.selected_range.is_empty()
            && !block.blank
            && block.visual()
            && block.inside.is_none()
            && self.cursor_offset() == edges.end
        {
            let item = block.item.is_some() && heads[0].item.is_some();
            let text = format!(
                "{}{}",
                eol.repeat(if item { 1 } else { 2 }),
                text.trim_end()
            );
            let at = block.range.end;
            let content = format!("{}{text}{}", &self.content[..at], &self.content[at..]);
            self.commit(Edit::new(content, at + text.len()), window, cx);
            return;
        }
        self.replace_text_in_range(None, &text, window, cx);
    }

    /// Un clic bajo el último bloque permite seguir escribiendo si en él no se puede.
    pub(super) fn click_below(
        &mut self,
        pos: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let list = self.list();
        let last = typing::home(&list, self.content.len());
        let body = self.body.as_ref().unwrap();
        let bottom = body
            .pieces
            .last()
            .map(|piece| piece.layout.bounds().bottom());
        if bottom.is_none_or(|bottom| pos.y < bottom + px(26.)) || !self.closed(&list[last]) {
            return false;
        }
        self.commit(typing::append(&self.content), window, cx);
        true
    }

    /// Bloque tras el que no se puede escribir sin añadir otro.
    fn closed(&self, block: &Block) -> bool {
        !block.blank && (!block.visual() || block.inside.is_some())
    }

    fn new_line(&mut self, soft: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            let range = self.selected_range.clone();
            let edit = typing::insert(&self.content, &self.list(), &range, "");
            self.commit(edit, window, cx);
        }
        let at = self.cursor_offset();
        let list = self.list();
        let i = typing::home(&list, at);
        let block = &list[i];
        if soft && block.visual() && block.inside.is_none() && block.heading == 0 && !block.line {
            let eol = visual::eol(&self.content);
            // Dentro de una lista, la línea sigue siendo del elemento si lleva su sangría.
            let indent = block
                .item
                .as_ref()
                .map_or(0, |item| item.content - block.range.start);
            let new = format!("{eol}{}", " ".repeat(indent.min(12)));
            self.snapshot(false);
            self.splice(&(at..at), &new);
            let end = at + new.len();
            self.move_to(end, window, cx);
            self.body.as_mut().unwrap().soft = Some(end);
            cx.emit(Edited);
            return;
        }
        let edit = typing::enter(&self.content, &list, at);
        self.commit(edit, window, cx);
    }

    fn indent(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.cursor_offset();
        let list = self.list();
        let i = typing::home(&list, at);
        if table::is(&list[i]) {
            if let Some(edit) = table::tab(&self.content, i, &list[i], at, !back) {
                self.commit(edit, window, cx);
            }
        } else if list[i].item.is_some() {
            if let Some(edit) = visual::shift(&self.content, i, !back, at) {
                self.commit(edit, window, cx);
            }
        } else if !back && !list[i].visual() && !list[i].blank && !list[i].solid()
            || !back && list[i].inside.is_some()
        {
            self.replace_text_in_range(None, "  ", window, cx);
        }
    }

    /// Flechas arriba y abajo en una tabla: la misma columna en la fila de al lado.
    fn table_row(
        &mut self,
        list: &[Block],
        i: usize,
        up: bool,
        shift: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let block = &list[i];
        let (row, col) = table::place(&self.content, block, self.cursor_offset());
        let target = if up {
            row.checked_sub(1)
        } else {
            (row + 1 < block.rows.len()).then_some(row + 1)
        };
        let index = match target {
            Some(row) => table::caret(&self.content, block, row, col),
            None => {
                let near = if up {
                    typing::previous(list, i)
                } else {
                    typing::next(list, i)
                };
                match near {
                    Some(j) => {
                        let edges = typing::edges(&self.content, list, j);
                        if up { edges.end } else { edges.start }
                    }
                    None if !up && !shift => {
                        // Tras la última tabla de la nota se sigue escribiendo debajo.
                        self.commit(typing::append(&self.content), window, cx);
                        return;
                    }
                    None => self.cursor_offset(),
                }
            }
        };
        if shift {
            self.select_to(index, window, cx)
        } else {
            self.move_to(index, window, cx)
        }
    }

    pub(super) fn body_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        let held = &key.modifiers;
        if held.platform || held.control || held.alt {
            return;
        }
        if self.insert_key(&key.key, window, cx) || self.note_key(&key.key, window, cx) {
            cx.stop_propagation();
            window.prevent_default();
            return;
        }
        match key.key.as_str() {
            "escape" => {
                let body = self.body.as_mut().unwrap();
                if body.menu.is_none() && body.link.is_none() {
                    // Sin menús abiertos, Escape sale de la viñeta en la que se entró.
                    if body.zoom.take().is_none() {
                        return;
                    }
                    cx.notify();
                } else {
                    self.close_menus(cx);
                }
            }
            "enter" => self.new_line(held.shift, window, cx),
            "tab" => self.indent(held.shift, window, cx),
            // Con el menú del bloque o de la tabla abierto, las flechas entran en él.
            "up" | "down" if self.walkable() => {
                let walk = self.body.as_ref().unwrap().walk.clone();
                ui::walk(&walk, true, window, cx);
            }
            "f10" if held.shift => self.open_here(window, cx),
            "menu" | "contextmenu" | "apps" => self.open_here(window, cx),
            "up" | "down" => {
                let up = key.key == "up";
                let body = self.body.as_ref().unwrap();
                let cursor = self.cursor_offset();
                let Some(pos) = body.position(cursor) else {
                    return;
                };
                let list = self.list();
                let here = typing::home(&list, cursor);
                if table::is(&list[here]) {
                    self.table_row(&list, here, up, held.shift, window, cx);
                    cx.stop_propagation();
                    window.prevent_default();
                    return;
                }
                let height = body.piece_at(cursor).map_or(px(LINE), |p| p.height);
                // Los bloques llevan márgenes: avanza hasta dar con otra línea.
                let mut index = [4., 14., 28.].into_iter().find_map(|step| {
                    let mut next = pos;
                    next.y += if up { px(-step) } else { height + px(step) };
                    let index = self.index_for_mouse_position(next);
                    let moved = body
                        .position(index)
                        .is_some_and(|p| if up { p.y < pos.y } else { p.y > pos.y });
                    moved.then_some(index)
                });
                // Nada de saltarse un bloque: una imagen no tiene líneas que encontrar.
                let near = if up {
                    typing::previous(&list, here)
                } else {
                    typing::next(&list, here)
                };
                if let Some(near) = near {
                    let found = index.map(|at| typing::home(&list, at));
                    if found.is_none_or(|j| if up { j < near } else { j > near }) {
                        let edges = typing::edges(&self.content, &list, near);
                        index = Some(if up { edges.end } else { edges.start });
                    }
                } else if index.is_none() && !up && !held.shift && self.closed(&list[here]) {
                    self.commit(typing::append(&self.content), window, cx);
                    cx.stop_propagation();
                    return;
                }
                let edges = typing::edges(&self.content, &list, here);
                let index = self.settled(index.unwrap_or(if up { edges.start } else { edges.end }));
                if held.shift {
                    self.select_to(index, window, cx)
                } else {
                    self.move_to(index, window, cx)
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        window.prevent_default();
    }

    /// Qué bloques oculta el plegado. Se guarda mientras no cambien los bloques ni lo plegado.
    fn fold_hidden(&mut self, parsed: &[Block]) -> Rc<Vec<bool>> {
        let body = self.body.as_mut().unwrap();
        if let Some((rev, hidden)) = &body.fold_hidden
            && *rev == body.fold_rev
        {
            return hidden.clone();
        }
        let hidden = Rc::new(fold::hidden(&self.content, parsed, &body.folded));
        body.fold_hidden = Some((body.fold_rev, hidden.clone()));
        hidden
    }

    /// Las viñetas plegadas de esta nota, tal como se recordaban.
    pub fn set_folds(&mut self, lines: Vec<String>, cx: &mut Context<Self>) {
        if let Some(body) = self.body.as_mut() {
            body.folded = lines.into_iter().collect();
            body.fold_rev += 1;
            cx.notify();
        }
    }

    fn folds_changed(&mut self, cx: &mut Context<Self>) {
        let list = self.list();
        let content = self.content.clone();
        let body = self.body.as_mut().unwrap();
        // Lo plegado que ya no está en la nota se olvida.
        let present: HashSet<String> = list.iter().filter_map(|b| fold::key(&content, b)).collect();
        body.folded.retain(|k| present.contains(k));
        body.fold_rev += 1;
        let mut lines: Vec<String> = body.folded.iter().cloned().collect();
        lines.sort();
        cx.emit(super::Folded(lines));
        cx.notify();
    }

    /// Pliega o despliega la viñeta `i`. Si el cursor estaba en lo que se oculta, pasa a ella.
    pub(super) fn toggle_fold(&mut self, i: usize, window: &Window, cx: &mut Context<Self>) {
        let list = self.list();
        let Some(block) = list.get(i) else { return };
        let Some(key) = fold::key(&self.content, block) else {
            return;
        };
        let body = self.body.as_mut().unwrap();
        if !body.folded.remove(&key) {
            body.folded.insert(key);
            let cursor = typing::home(&list, self.cursor_offset());
            if fold::branch(&list, i).contains(&cursor) {
                self.move_to(block.range.end, window, cx);
            }
        }
        self.folds_changed(cx);
    }

    /// Entra en la viñeta `i`: solo se ve ella con su rama hasta salir con Escape o la ruta.
    pub(super) fn enter_item(&mut self, i: usize, window: &Window, cx: &mut Context<Self>) {
        let list = self.list();
        let Some(block) = list.get(i).filter(|b| b.item.is_some()) else {
            return;
        };
        let body = self.body.as_mut().unwrap();
        body.zoom = Some(block.range.start);
        let unfolded = fold::key(&self.content, block).is_some_and(|k| body.folded.remove(&k));
        self.move_to(block.range.end, window, cx);
        if unfolded {
            self.folds_changed(cx);
        }
        cx.notify();
    }

    /// El triángulo de una viñeta con hijas. Plegada, se ve siempre; si no, con el puntero.
    fn fold_toggle(
        &self,
        i: usize,
        block: &Block,
        height: f32,
        group: SharedString,
        t: &'static Theme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let key = fold::key(&self.content, block)?;
        let folded = self.body.as_ref()?.folded.contains(&key);
        let depth = block.item.as_ref().map_or(0, |it| it.depth);
        Some(
            div()
                .id(("fold", i))
                .role(gpui::Role::Button)
                .aria_label(if folded { "Desplegar" } else { "Plegar" })
                .ml(px(GUTTER - 28. + 24. * depth as f32))
                .mt(px((height - 24.) / 2.))
                .w(px(22.))
                .h(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(t.round(6.))
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .when(!folded, |d| {
                    d.invisible().group_hover(group, |s| s.visible())
                })
                .child(ui::icon(
                    if folded {
                        "chevron-right"
                    } else {
                        "chevron-down"
                    },
                    14.,
                    t.muted,
                ))
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(
                    cx.listener(move |input, _, window, cx| input.toggle_fold(i, window, cx)),
                ),
        )
    }

    /// La ruta de vuelta sobre una viñeta en la que se entró: la nota entera y sus madres.
    fn zoom_trail(
        &self,
        parsed: &[Block],
        i: usize,
        t: &'static Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let label = |j: usize| -> SharedString {
            let text = fold::key(&self.content, &parsed[j]).unwrap_or_else(|| "Viñeta".into());
            let plain: String = text.chars().filter(|c| !"*`~_[]".contains(*c)).collect();
            let short: String = plain.chars().take(40).collect();
            if plain.chars().count() > 40 {
                format!("{short}…").into()
            } else {
                short.into()
            }
        };
        let crumb = |id: gpui::ElementId, text: SharedString| {
            div()
                .id(id)
                .role(gpui::Role::Button)
                .flex()
                .items_center()
                .gap(px(4.))
                .px(px(6.))
                .py(px(2.))
                .rounded(t.round(6.))
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .text_color(t.muted)
                .child(text)
        };
        let mut row = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(2.))
            .pl(px(GUTTER - 6.))
            .pr(px(MARGIN))
            .pb(px(10.))
            .text_size(px(13.))
            .line_height(px(20.))
            .child(
                crumb("zoom-out".into(), "Hoja entera".into())
                    .child(ui::icon("back", 13., t.muted))
                    .on_click(cx.listener(|input, _, _, cx| {
                        input.body.as_mut().unwrap().zoom = None;
                        cx.notify();
                    })),
            );
        let separator = || ui::icon("chevron-right", 12., t.faint);
        for j in fold::trail(parsed, i) {
            let start = parsed[j].range.start;
            row = row
                .child(separator())
                .child(crumb(("zoom-to", j).into(), label(j)).on_click(cx.listener(
                    move |input, _, _, cx| {
                        input.body.as_mut().unwrap().zoom = Some(start);
                        cx.notify();
                    },
                )));
        }
        row.child(separator()).child(
            div()
                .px(px(6.))
                .min_w_0()
                .truncate()
                .text_color(t.text)
                .font_weight(FontWeight::MEDIUM)
                .child(label(i)),
        )
    }

    pub(super) fn render_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let t = theme::of(cx);
        // Con el foco en un menú suyo sigue siendo la nota en la que se escribe.
        let walk = &self.body.as_ref().unwrap().walk;
        let focused = self.focus_handle.is_focused(window) || walk.contains_focused(window, cx);
        let cursor = self.cursor_offset();
        let mut pieces = Vec::new();
        let mut body = div()
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .line_height(px(LINE))
            .text_size(px(16.));
        // Keep source offsets tied to the exact text used for this frame.
        let state = self.body.as_mut().unwrap();
        state.focused = focused;
        state.cells.borrow_mut().clear();
        if !std::ptr::eq(state.theme, t) {
            state.theme = t;
            state.previews.clear();
        }
        if state
            .parsed
            .as_ref()
            .is_none_or(|(text, _)| text != &self.content)
        {
            let parsed = parse(&self.content, state.raw);
            let mut retained = HashMap::new();
            for block in &parsed {
                let shown = block.display_range(&self.content, false);
                let cells = block.rows.iter().flatten();
                let cells = cells.map(|cell| table::shown(&self.content, cell, 0));
                for range in std::iter::once(shown).chain(cells) {
                    if let Some(entry) = state.previews.remove_entry(&self.content[range]) {
                        retained.insert(entry.0, entry.1);
                    }
                }
            }
            state.previews = retained;
            state.keys = Rc::new(
                parsed
                    .iter()
                    .enumerate()
                    .map(|(i, block)| block.key(&self.content, i == 0))
                    .collect(),
            );
            let mut heights = state.heights.borrow_mut();
            if heights.known.len() > parsed.len() * 2 + 1000 {
                heights.known.clear();
            }
            drop(heights);
            state.parsed = Some((self.content.clone(), Rc::new(parsed)));
            // Va bloque a bloque: con otra lista, aunque el texto sea el mismo, ya no vale.
            state.fold_hidden = None;
        }
        if state
            .highlight
            .as_ref()
            .is_some_and(|h| h.2 != self.content)
        {
            state.highlight = None;
        }
        let highlight = state.highlight.as_ref().map(|h| h.0.clone());
        let parsed = state.parsed.as_ref().unwrap().1.clone();
        if !cx.has_active_drag() {
            state.drop = None;
        }
        let drop = state.drop;
        // Posición de la selección en el último cuadro, respecto al propio texto.
        let anchor = state
            .position(self.selected_range.start)
            .map(|pos| pos - state.origin.get());
        // Lo mismo para la nota al pie bajo el puntero: más abajo los trozos ya son los de
        // este cuadro, aún sin medir, y preguntarles una posición rompe.
        let note_anchor = state
            .hovered_note
            .filter(|_| !self.is_selecting)
            .and_then(|start| Some((start, state.position(start)? - state.origin.get())));
        let peek_anchor = state
            .peek
            .as_ref()
            .filter(|p| p.text.is_some() && !self.is_selecting)
            .and_then(|p| Some(state.position(p.start)? - state.origin.get()));
        let hits = self.insert_hits();
        let picks = self.note_picks();
        let state = self.body.as_mut().unwrap();
        if matches!(state.menu, Some(Menu::Insert { .. })) && hits.is_none()
            || matches!(state.menu, Some(Menu::Note { .. })) && picks.is_none()
        {
            state.menu = None;
        }
        let menu = state.menu.clone();
        let home = typing::home(&parsed, cursor);
        let only = parsed.iter().filter(|b| !b.meta && !b.gap).count() == 1;
        let bottom = (0..parsed.len()).rev().find(|i| !parsed[*i].gap);
        // Solo se dibuja lo que está cerca de la pantalla y lo que rodea al cursor.
        let state = self.body.as_ref().unwrap();
        let viewport = state.scroll.bounds();
        let reach = viewport.size.height.max(px(400.));
        let near = viewport.top() - reach..viewport.bottom() + reach;
        let mut y = state.origin.get().y + state.scroll.offset().y - state.scrolled.get();
        let (keys, heights) = (state.keys.clone(), state.heights.clone());
        let ends = [self.selected_range.start, self.selected_range.end]
            .map(|at| typing::home(&parsed, at));
        let open = match menu {
            Some(Menu::Block(i)) => Some(i),
            _ => None,
        };
        let mut measured = Vec::new();
        let mut away = px(0.);
        let hidden = self.fold_hidden(&parsed);
        let state = self.body.as_mut().unwrap();
        let mut zoom = state.zoom.and_then(|start| fold::zoomed(&parsed, start));
        // Al salir de la rama con el cursor, o si ya no está, se vuelve a la nota entera.
        if zoom.is_none()
            || focused
                && zoom
                    .as_ref()
                    .is_some_and(|z| !ends.iter().all(|e| z.contains(e)))
        {
            state.zoom = None;
            zoom = None;
        }
        if let Some(range) = &zoom {
            body = body.child(self.zoom_trail(&parsed, range.start, t, cx));
            measured.push(None);
        }
        for (index, block) in parsed.iter().enumerate() {
            if block.meta
                && !highlight
                    .as_ref()
                    .is_some_and(|h| h.start < block.range.end && h.end > block.range.start)
            {
                continue;
            }
            // Lo plegado no se dibuja, salvo donde está el cursor; al entrar en una viñeta,
            // solo su rama.
            if hidden[index] && !ends.contains(&index)
                || zoom.as_ref().is_some_and(|z| !z.contains(&index))
            {
                continue;
            }
            let known = if block.gap {
                Some(px(GAP))
            } else {
                heights.borrow().known.get(&keys[index]).copied()
            };
            let needed = ends.iter().any(|end| end.abs_diff(index) <= 4)
                || open == Some(index)
                || bottom == Some(index);
            let top = y;
            y += known.unwrap_or(px(LINE));
            if let Some(height) = known
                && !needed
                && (y < near.start || top > near.end)
            {
                away += height;
                continue;
            }
            if away > px(0.) {
                body = body.child(div().flex_none().h(std::mem::take(&mut away)));
                measured.push(None);
            }
            if block.gap {
                body = body.child(div().flex_none().h(px(GAP)));
                measured.push(None);
                continue;
            }
            // Con los altos aún por medir no se sabe qué imágenes caen cerca.
            let want = match known {
                None => Want::Keep,
                Some(_) if y >= near.start && top <= near.end => Want::Load,
                Some(_) => Want::Drop,
            };
            let mut settled = true;
            let start = block.range.start;
            let active = highlight
                .as_ref()
                .is_some_and(|h| h.start < block.range.end && h.end > start)
                || focused
                    && self.selected_range.end >= start
                    && self.selected_range.start <= block.range.end;
            // Tablas, HTML y demás se ven como Markdown solo mientras se editan.
            let source =
                active && !block.visual() && !block.solid() && !block.blank && !table::is(block);
            let head = visual::head_of(&parsed, index);
            let depth = block.item.as_ref().map_or(0, |item| item.depth);
            let height = if block.code {
                CODE
            } else if block.heading > 0 {
                HEADINGS[block.heading - 1].1
            } else {
                LINE
            };
            let mut row = div()
                .min_h(px(height))
                .flex_none()
                .w_full()
                .line_height(px(height));
            let mut above = 0.;
            if block.heading > 0 {
                above = if index > 0 { 8. } else { 0. };
                row = row
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(HEADINGS[block.heading - 1].0));
            }
            // Un bloque ```mermaid se ve dibujado mientras no se edita.
            let mermaid = block
                .inside
                .clone()
                .filter(|_| block.code && self.language(block).as_deref() == Some("mermaid"))
                .map(|inside| {
                    let source = &self.content[inside.clone()];
                    let key = crate::drawing::key(&[source]);
                    (inside.start, crate::diagram::cached(source), key)
                });
            let drawn = mermaid
                .as_ref()
                .filter(|(_, made, _)| made.is_ok() && !active)
                .map(|(at, made, key)| (*at, made.clone(), *key));
            let failed = mermaid
                .as_ref()
                .and_then(|(_, made, _)| made.as_ref().as_ref().err())
                .map(|why| format!("No se dibuja: {why}"));
            // Una fórmula `$$…$$` o ```math se ve compuesta mientras no se edita.
            let formula = block
                .math
                .clone()
                .or_else(|| {
                    block.inside.clone().filter(|_| {
                        block.code && self.language(block).as_deref() == Some(crate::math::LANGUAGE)
                    })
                })
                .map(|inside| {
                    let latex = self
                        .notation()
                        .apply(&self.content[inside.clone()], Some(inside.start))
                        .into_owned();
                    let made = crate::formula::made(&latex, true, cx);
                    (inside.start, latex, made)
                });
            let composed = formula
                .as_ref()
                .filter(|(_, _, made)| made.is_ok() && !active)
                .map(|(at, latex, _)| (*at, latex.clone()));
            let failed = failed.or_else(|| {
                let (_, _, made) = formula.as_ref()?;
                let why = made.as_ref().as_ref().err()?;
                Some(format!("No se compone: {why}"))
            });
            // Un bloque ```sketch se ve pintado; al pulsarlo se abre su lienzo.
            let sketching = self
                .body
                .as_ref()
                .unwrap()
                .sketch
                .as_ref()
                .is_some_and(|s| s.at == block.range.start)
                && self.is_sketch(block);
            let sketched = block
                .inside
                .clone()
                .filter(|_| !sketching && !active && self.is_sketch(block))
                .map(|inside| {
                    let source = &self.content[inside];
                    (
                        crate::drawing::key(&[source]),
                        crate::sketch::cached(source),
                    )
                })
                .filter(|(_, made)| made.is_ok());
            // Un bloque ```consulta se ve como la lista de notas que cumplen.
            let live = block
                .inside
                .clone()
                .filter(|_| {
                    block.code
                        && !active
                        && self.language(block).as_deref() == Some(crate::bases::QUERY_LANGUAGE)
                })
                .map(|inside| self.content[inside].to_owned());
            if block.code
                && drawn.is_none()
                && sketched.is_none()
                && composed.is_none()
                && live.is_none()
                && !sketching
            {
                row = row
                    .relative()
                    .bg(t.code)
                    .font_family(ui::mono())
                    .text_size(px(13.5))
                    .px(px(16.))
                    .py(px(13.))
                    .rounded(t.round(8.))
                    .child(self.code_corner(block, t, cx));
            }
            if block.quote && !source {
                row = row
                    .border_l_2()
                    .border_color(t.line_strong)
                    .pl(px(16.))
                    .text_color(t.muted);
            }
            if block.rule {
                row = row.relative().child(
                    div()
                        .absolute()
                        .top(px(LINE / 2. - if active { 1. } else { 0. }))
                        .left_0()
                        .w_full()
                        .h(px(if active { 2. } else { 1. }))
                        .bg(if active { t.accent } else { t.line_strong }),
                );
            }
            // El comentario de un gráfico se ve como el gráfico de la tabla de debajo.
            let chart = block.chart.filter(|_| !source).and_then(|kind| {
                let next = parsed.get(index + 1).filter(|next| table::is(next))?;
                Some((kind, next))
            });
            if sketching {
                row = row.child(self.sketch_editor(t, cx));
            } else if let Some((key, made)) = sketched {
                row = row.child(self.sketch_view(start, key, made, t, cx));
            } else if let Some((kind, next)) = chart {
                row = row.child(self.chart_view(kind, next, start, cx));
            } else if let Some((at, latex)) = composed {
                row = row.child(self.formula_view(&latex, at, cx));
            } else if let Some((at, made, key)) = drawn {
                row = row.child(self.diagram_view(made, at, key, cx));
            } else if let Some(query) = live {
                let card;
                (card, settled) = self.query_view(&query, start, t, cx);
                row = row.child(card);
            } else if let Some(target) = block.embed.as_ref().filter(|_| !active) {
                let card;
                (card, settled) = self.embed_view(target, start, t, window, cx);
                row = row.child(card);
            } else if !source
                && !active
                && self.content[block.range.clone()]
                    .trim_start()
                    .starts_with("<!-- yggdrasil:comment")
            {
                // Los datos de los comentarios se leen como una lista; al entrar se editan.
                let text = self.content[block.range.clone()].to_owned();
                row = row.child(self.comments_view(&text, t, cx));
            } else if !source && table::is(block) {
                let spot = Spot {
                    top,
                    height: known,
                    view: viewport,
                };
                let grid = self.table_view(
                    index,
                    block,
                    cursor,
                    focused,
                    menu.as_ref(),
                    spot,
                    t,
                    cx,
                    &mut pieces,
                );
                row = row.child(grid);
            } else {
                let look = if block.solid() {
                    Look::Solid
                } else if source || block.literal || block.inside.is_some() {
                    Look::Raw
                } else if block.visual() {
                    Look::Rich
                } else {
                    Look::Loose
                };
                let range = block.display_range(&self.content, source);
                let empty = self.content[range.clone()].trim().is_empty();
                let piece = self.piece(range, look, height, t, &mut pieces, cx);
                let hint = match visual::kind(block) {
                    _ if !empty || block.solid() || block.code => None,
                    visual::Kind::Heading(level) => Some(format!("Título {level}")),
                    visual::Kind::Task => Some("Tarea".into()),
                    visual::Kind::Bullet | visual::Kind::Number => Some("Lista".into()),
                    visual::Kind::Quote if active => Some("Cita".into()),
                    _ if block.blank && (only || active && self.selected_range.is_empty()) => {
                        Some(self.placeholder.to_string())
                    }
                    _ => None,
                };
                let hint = hint.map(|text| {
                    div()
                        .absolute()
                        .top_0()
                        .left(px(1.))
                        .text_color(t.faint)
                        .whitespace_nowrap()
                        .child(text)
                });
                let piece = div()
                    .relative()
                    .w_full()
                    .min_w_0()
                    .when(block.code, |d| d.min_h(px(CODE)))
                    .children(hint)
                    .child(piece);
                row = match (&block.item, &block.image) {
                    (Some(item), _) => row
                        .flex()
                        .pl(px(24. * item.depth as f32))
                        .child(self.marker(item, t, cx))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .when(matches!(item.marker, Marker::Task(true, _)), |d| {
                                    d.text_color(t.muted)
                                })
                                .child(piece),
                        ),
                    (_, Some((dest, alt))) => {
                        let picture;
                        (picture, settled) =
                            self.picture(index, start, dest, alt, active, want, t, window, cx);
                        row.relative()
                            .child(div().absolute().top_0().left_0().child(piece))
                            // Con el ancho ya decidido, el alto sale de la proporción.
                            .child(div().flex_1().min_w_0().child(picture))
                    }
                    _ if let Some((dest, name)) = &block.sound => row
                        .relative()
                        .child(div().absolute().top_0().left_0().child(piece))
                        .child(self.sound_view(start, dest, name, active, t, cx)),
                    _ if block.board.is_some() => row
                        .relative()
                        .child(div().absolute().top_0().left_0().child(piece))
                        .child(self.board_view(block, active, t, cx)),
                    // Las notas al pie van en su recuadro, y se editan ahí mismo.
                    _ if !source
                        && crate::footnotes::only_notes(&self.content[block.range.clone()]) =>
                    {
                        let count =
                            crate::footnotes::notes(&self.content[block.range.clone()]).len();
                        row.child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .px(px(14.))
                                .py(px(10.))
                                .rounded(t.round(8.))
                                .border_1()
                                .border_color(t.line)
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .line_height(px(20.))
                                        .text_color(t.muted)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(format!("Notas al pie · {count}")),
                                )
                                .child(div().text_size(px(15.)).child(piece)),
                        )
                    }
                    _ => row.child(piece),
                };
                // Si no se puede dibujar, se queda como código con un aviso discreto.
                if let Some(why) = failed {
                    row = row.child(
                        div()
                            .mt(px(6.))
                            .text_xs()
                            .line_height(px(16.))
                            .text_color(t.faint)
                            .child(why),
                    );
                }
            }
            measured.push((!source && settled).then(|| (keys[index], block.image.is_some())));
            let group: SharedString = format!("block-{index}").into();
            let held = menu == Some(Menu::Block(head));
            let line = |d: gpui::Div, depth: usize| {
                d.absolute()
                    .left(px(GUTTER + 24. * depth as f32))
                    .right(px(MARGIN))
                    .h(px(3.))
                    .rounded(t.round(999.))
                    .bg(t.accent)
            };
            let handle = self.handle(head, &parsed[head], height, group.clone(), t, cx);
            let folder = (!fold::branch(&parsed, index).is_empty())
                .then(|| self.fold_toggle(index, block, height, group.clone(), t, cx))
                .flatten();
            let menus = if menu == Some(Menu::Block(index)) {
                Some(self.block_menu(index, block, t, cx))
            } else if index == home
                && let (Some(hits), Some(Menu::Insert { selected, .. })) = (&hits, &menu)
            {
                Some(self.insert_menu(hits, *selected, t, cx))
            } else if index == home
                && let (Some(picks), Some(Menu::Note { selected, .. })) = (&picks, &menu)
            {
                Some(self.note_menu(picks, *selected, t, cx))
            } else {
                None
            };
            body = body.child(
                div()
                    .relative()
                    .flex_none()
                    .w_full()
                    .pl(px(GUTTER))
                    .pr(px(MARGIN))
                    .pt(px(above))
                    .group(group)
                    .on_drag_move(cx.listener(
                        move |input, event: &DragMoveEvent<BlockDrag>, _, cx| {
                            input.drag_over(index, event, cx)
                        },
                    ))
                    .child(
                        div()
                            .relative()
                            .when(held, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .bottom_0()
                                        .left(px(-6.))
                                        .right(px(-6.))
                                        .rounded(t.round(6.))
                                        .bg(t.accent_soft),
                                )
                            })
                            .child(row),
                    )
                    .child(div().absolute().top(px(above)).left_0().child(handle))
                    .children(folder.map(|f| div().absolute().top(px(above)).left_0().child(f)))
                    .when(drop == Some(Some(index)), |d| {
                        d.child(line(div(), depth).top(px(-2.)))
                    })
                    .when(drop == Some(None) && bottom == Some(index), |d| {
                        d.child(line(div(), 0).bottom(px(-3.)))
                    })
                    .children(menus.map(|menu| {
                        div()
                            .absolute()
                            .top(relative(1.))
                            .left(px(GUTTER - 4. + 24. * depth as f32))
                            .child(menu)
                    })),
            );
        }
        if away > px(0.) {
            body = body.child(div().flex_none().h(away));
            measured.push(None);
        }
        self.body.as_ref().unwrap().pictures.sweep();
        self.body.as_ref().unwrap().embeds.sweep();
        self.body.as_ref().unwrap().queries.sweep();
        let body = body.on_children_prepainted(move |bounds, window, _| {
            let mut heights = heights.borrow_mut();
            let Some(width) = bounds.first().map(|b| b.size.width) else {
                return;
            };
            if heights.width != width {
                // Con otro ancho las líneas se parten de otra manera.
                heights.width = width;
                heights.known.clear();
                window.refresh();
            }
            for (key, bounds) in measured.iter().zip(bounds) {
                if let Some((key, picture)) = key {
                    let new = heights.known.insert(*key, bounds.size.height).is_none();
                    if new && *picture {
                        // Ya tiene su sitio: en el próximo cuadro se decide si se carga.
                        window.refresh();
                    }
                }
            }
        });
        self.body.as_mut().unwrap().pieces = pieces;
        let linking = {
            let body = self.body.as_ref().unwrap();
            body.link.is_some() || body.find.is_some() || body.comment.is_some()
        };
        let bar = if (focused || linking) && !self.is_selecting && !self.selected_range.is_empty() {
            anchor.zip(self.format_bar(t, cx)).map(|(at, bar)| {
                div()
                    .absolute()
                    .left(at.x - px(8.))
                    .top(at.y - px(46.))
                    .child(bar)
            })
        } else if focused && !self.is_selecting {
            // Con el cursor en un trozo comentado se ve su comentario debajo.
            let here = self.comment_here();
            anchor.zip(here).map(|(at, here)| {
                div()
                    .absolute()
                    .left(at.x - px(8.))
                    .top(at.y + px(LINE + 4.))
                    .child(self.floating(motion::enter(
                        "comment-here-in",
                        self.comment_card(here, t, cx),
                    )))
            })
        } else {
            None
        };
        let note_card = note_anchor.and_then(|(start, at)| {
            let card = self.footnote_card(start, t)?;
            Some(
                div()
                    .absolute()
                    .left(at.x - px(8.))
                    .top(at.y + px(LINE + 4.))
                    .child(self.floating(motion::enter("footnote-here-in", card))),
            )
        });
        let peek_card = peek_anchor.and_then(|at| {
            let card = self.peek_card(t)?;
            Some(
                div()
                    .absolute()
                    .left(at.x - px(8.))
                    .top(at.y + px(LINE + 4.))
                    .child(self.floating(motion::enter("link-peek-in", card))),
            )
        });
        let entity = cx.entity();
        body.children(bar)
            .children(note_card)
            .children(peek_card)
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        let input = entity.read(cx);
                        window.handle_input(
                            &input.focus_handle,
                            ElementInputHandler::new(bounds, entity.clone()),
                            cx,
                        );
                        let state = input.body.as_ref().unwrap();
                        state.origin.set(bounds.origin);
                        state.scrolled.set(state.scroll.offset().y);
                        let typing = input.selected_range.is_empty().then_some(cursor);
                        state.paint_effects(typing, window, cx);
                        state.paint_formulas(window, cx);
                        let list = input.list();
                        let solid = list[typing::home(&list, cursor)].solid();
                        if !focused {
                            state.caret.set(None);
                            return;
                        }
                        if let Some(pos) = state.position(cursor) {
                            let line = state.piece_at(cursor).map_or(px(LINE), |p| p.height);
                            if solid {
                                state.caret.set(None);
                            } else {
                                let glide = state.glide(pos - bounds.origin, window, cx);
                                let caret = px(CARET).max(line - px(10.)).min(line);
                                let top =
                                    bounds.origin + glide + point(px(0.), (line - caret) / 2.);
                                window.paint_quad(
                                    fill(
                                        Bounds::new(top, size(px(2.), caret)),
                                        theme::of(cx).accent,
                                    )
                                    .corner_radii(Corners::all(px(1.))),
                                );
                            }
                            if state.reveal && input.typewriter {
                                // Modo foco: el renglón que se escribe queda en el centro.
                                let viewport = state.scroll.bounds();
                                let mut offset = state.scroll.offset();
                                let middle = viewport.top() + viewport.size.height / 2.;
                                let shift = pos.y + line / 2. - middle;
                                let lowest = -state.scroll.max_offset().y;
                                let goal = (offset.y - shift).min(px(0.)).max(lowest);
                                if (goal - offset.y).abs() > px(0.5) {
                                    offset.y = goal;
                                    state.scroll.set_offset(offset);
                                    window.refresh();
                                }
                                entity.update(cx, |input, _| {
                                    input.body.as_mut().unwrap().reveal = false
                                });
                            } else if state.reveal {
                                let viewport = state.scroll.bounds();
                                let mut offset = state.scroll.offset();
                                let margin = px(24.);
                                let adjustment = (pos.y - margin - viewport.top()).min(px(0.))
                                    + (pos.y + line + margin - viewport.bottom()).max(px(0.));
                                if adjustment != px(0.) {
                                    // Al llegar a la primera línea se ve también la cabecera.
                                    let first =
                                        adjustment < px(0.) && pos.y - bounds.top() < px(LINE);
                                    offset.y = if first {
                                        px(0.)
                                    } else {
                                        (offset.y - adjustment).min(px(0.))
                                    };
                                    state.scroll.set_offset(offset);
                                    window.refresh();
                                }
                                entity.update(cx, |input, _| {
                                    input.body.as_mut().unwrap().reveal = false
                                });
                            }
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
    }

    /// Ancho mínimo de la columna más estrecha de una tabla: por debajo, se desplaza a lo ancho.
    const MIN_COLUMN: f32 = 110.;

    /// Una tabla con cada celda editable en su sitio, su menú y los «+» de los bordes.
    #[allow(clippy::too_many_arguments)]
    fn table_view(
        &mut self,
        i: usize,
        block: &Block,
        cursor: usize,
        focused: bool,
        menu: Option<&Menu>,
        spot: Spot,
        t: &'static Theme,
        cx: &mut Context<Self>,
        pieces: &mut Vec<Piece>,
    ) -> gpui::Div {
        let text = self.content.clone();
        let shares = table::shares(&text, block);
        let aligns = table::aligns(&text, block);
        let inside = focused && block.range.start <= cursor && cursor <= block.range.end;
        let here = inside.then(|| table::place(&text, block, cursor));
        let group: SharedString = format!("table-{i}").into();
        let bounds = self.body.as_ref().unwrap().cells.clone();
        let scroll = self
            .body
            .as_ref()
            .unwrap()
            .table_scrolls
            .borrow_mut()
            .entry(i)
            .or_default()
            .clone();
        let heads = self.body.as_ref().unwrap().table_heads.clone();
        let head = heads.borrow().get(&i).copied().unwrap_or(px(34.));
        let wide = scroll.max_offset().x >= px(1.);
        let shift = spot.head_shift(head, wide);
        let floating = wide.then(|| spot.floating_bar(head)).flatten();
        let mut lines = Vec::with_capacity(block.rows.len());
        for (r, cells) in block.rows.iter().enumerate() {
            let mut line = div().flex().w_full().map(|d| {
                if r == 0 {
                    // La cabecera baja con la vista mientras se recorre una tabla larga.
                    d.relative()
                        .top(shift)
                        .bg(t.code)
                        .rounded_t(t.round(7.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .when(shift > px(0.), |d| {
                            d.rounded_b(t.round(7.)).shadow(vec![
                                gpui::BoxShadow::new(px(0.), px(2.), t.shadow).blur_radius(px(6.)),
                            ])
                        })
                } else {
                    d.border_t_1().border_color(t.line)
                }
            });
            let mut shown = Vec::with_capacity(shares.len());
            for (c, share) in shares.iter().enumerate() {
                let Some(cell) = cells.get(c) else {
                    // Una fila corta deja su hueco para que las columnas sigan en su sitio.
                    line = line.child(div().flex_none().w(relative(*share)));
                    shown.push(None);
                    continue;
                };
                let range = table::shown(&text, cell, cursor);
                let piece = self.piece(range.clone(), Look::Rich, LINE, t, pieces, cx);
                shown.push(Some(range));
                let current = here == Some((r, c));
                let open = current && menu == Some(&Menu::Table(i));
                let button = ui::icon_button(
                    ("table-actions", i),
                    "chevron-down",
                    "Acciones de la tabla",
                    None,
                    t,
                )
                .size(px(20.))
                .on_click(cx.listener(move |input, _, window, cx| {
                    window.focus(&input.focus_handle, cx);
                    input.body.as_mut().unwrap().menu = Some(Menu::Table(i));
                    cx.notify();
                }));
                let side = aligns.get(c).copied().unwrap_or_default();
                line = line.child(
                    div()
                        .id(("cell", r * 4096 + c))
                        .relative()
                        .flex()
                        .flex_none()
                        .w(relative(*share))
                        .min_w_0()
                        .px(px(12.))
                        .py(px(5.))
                        .when(c > 0, |d| d.border_l_1().border_color(t.line))
                        .map(|d| match side {
                            Align::Left => d,
                            Align::Center => d.justify_center(),
                            Align::Right => d.justify_end(),
                        })
                        // Sin `min_w_0` el texto no se parte y se sale de su columna.
                        .child(div().min_w_0().overflow_hidden().child(piece))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |input, event: &MouseDownEvent, window, cx| {
                                window.focus(&input.focus_handle, cx);
                                let at = input.index_for_mouse_position(event.position);
                                input.move_to(input.settled(at), window, cx);
                                input.body.as_mut().unwrap().menu = Some(Menu::Table(i));
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .when(current, |d| {
                            d.child(div().absolute().top(px(5.)).right(px(4.)).child(button))
                        })
                        .when(open, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top(relative(1.))
                                    .right_0()
                                    .child(self.table_menu(i, block, t, cx)),
                            )
                        }),
                );
            }
            let bounds = bounds.clone();
            let heads = heads.clone();
            line = line.on_children_prepainted(move |children, _, _| {
                let mut known = bounds.borrow_mut();
                for (bounds, range) in children.iter().zip(&shown) {
                    if let Some(range) = range {
                        known.push((*bounds, range.clone()));
                    }
                }
                if r == 0 {
                    let tall = children
                        .iter()
                        .map(|b| b.size.height)
                        .fold(px(0.), Pixels::max);
                    if tall > px(0.) {
                        heads.borrow_mut().insert(i, tall);
                    }
                }
            });
            lines.push(line);
        }
        // Al revés y de abajo arriba: la cabecera se pinta la última y queda encima de las
        // filas que tapa cuando baja con la vista.
        let grid = div()
            .flex()
            .flex_col_reverse()
            .rounded(t.round(8.))
            .border_1()
            .border_color(t.line)
            .text_size(px(14.5))
            .children(lines.into_iter().rev());
        let bar = self
            .table_bar(i, &scroll, false, t)
            .map(|bar| bar.when(floating.is_some(), |d| d.invisible()));
        let float = floating.and_then(|at| {
            let bar = self.table_bar(i, &scroll, true, t)?;
            Some(
                div()
                    .absolute()
                    .top(at - px(3.))
                    .left_0()
                    .right(px(22.))
                    .p(px(3.))
                    .rounded(t.round(999.))
                    .bg(t.raised)
                    .child(bar.mt_0()),
            )
        });
        let edge = |id: &'static str, column: bool| {
            div()
                .id((id, i))
                .absolute()
                .flex()
                .items_center()
                .justify_center()
                .rounded(t.round(6.))
                .cursor_pointer()
                .invisible()
                .group_hover(group.clone(), |s| s.visible())
                .hover(|s| s.bg(t.hover))
                .child(ui::icon("plus", 12., t.muted))
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(cx.listener(move |input, _, window, cx| {
                    input.grow(i, column, window, cx);
                }))
        };
        div()
            .relative()
            .w_full()
            .pr(px(22.))
            .pb(px(16.))
            .group(group.clone())
            .child(
                // En una columna estrecha la tabla no aplasta sus palabras: se desplaza.
                // La rueda sigue bajando por la nota; a lo ancho, Mayús + rueda o la barra.
                div()
                    .id(("table-scroll", i))
                    .w_full()
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .track_scroll(&scroll)
                    .child(grid.min_w(px(
                        Self::MIN_COLUMN / shares.iter().copied().fold(1., f32::min).max(0.05)
                    ))),
            )
            .children(bar)
            .children(float)
            .child(
                edge("add-column", true)
                    .top_0()
                    .bottom(px(16.))
                    .right_0()
                    .w(px(16.))
                    .tooltip(ui::hint("Añadir columna", None)),
            )
            .child(
                edge("add-row", false)
                    .left_0()
                    .right(px(22.))
                    .bottom_0()
                    .h(px(14.))
                    .tooltip(ui::hint("Añadir fila", None)),
            )
    }

    /// Barra bajo una tabla más ancha que su sitio: dice que hay más a la derecha y se
    /// arrastra para verlo.
    fn table_bar(
        &self,
        i: usize,
        scroll: &ScrollHandle,
        floating: bool,
        t: &'static Theme,
    ) -> Option<gpui::Div> {
        let view = scroll.bounds().size.width;
        let max = scroll.max_offset().x;
        if max < px(1.) || view <= px(0.) {
            return None;
        }
        let id: &'static str = if floating {
            "table-bar-float"
        } else {
            "table-bar"
        };
        Some(
            div()
                .relative()
                .mt(px(4.))
                .h(px(TABLE_THUMB))
                .w_full()
                .child(crate::scrollbar::bar(
                    (id, i),
                    scroll,
                    crate::scrollbar::Axis::Horizontal,
                    false,
                    t,
                )),
        )
    }

    /// Esquina de un bloque de código: su lenguaje y un botón que copia el bloque entero.
    fn code_corner(&self, block: &Block, t: &'static Theme, cx: &mut Context<Self>) -> gpui::Div {
        let start = block.range.start;
        let code = block
            .inside
            .clone()
            .map(|inside| code_text(&self.content[inside]))
            .unwrap_or_default();
        let done = self.body.as_ref().is_some_and(|b| b.copied == Some(start));
        let (name, label) = if done {
            ("check", "Copiado")
        } else {
            ("copy", "Copiar el bloque")
        };
        let button = div()
            .id(("copy-code", start))
            .role(gpui::Role::Button)
            .aria_label(label)
            .size(px(22.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(t.round(6.))
            .cursor_pointer()
            .hover(move |s| s.bg(t.hover))
            .active(move |s| s.bg(t.active))
            .tooltip(ui::hint(label, None))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |input, _, _, cx| {
                cx.stop_propagation();
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(code.clone()));
                if let Some(body) = input.body.as_mut() {
                    body.copied = Some(start);
                }
                cx.notify();
                let timer = cx.background_executor().timer(Duration::from_millis(1500));
                cx.spawn(async move |this, cx| {
                    timer.await;
                    this.update(cx, |input, cx| {
                        if let Some(body) = input.body.as_mut()
                            && body.copied == Some(start)
                        {
                            body.copied = None;
                            cx.notify();
                        }
                    })
                    .ok();
                })
                .detach();
            }))
            .child(ui::icon(
                name,
                14.,
                if done { t.accent_text } else { t.faint },
            ));
        div()
            .absolute()
            .top(px(3.))
            .right(px(6.))
            .flex()
            .items_center()
            .gap(px(4.))
            .text_xs()
            .text_color(t.faint)
            .font_family(ui::mono())
            .line_height(px(22.))
            .children(self.language(block))
            .child(button)
    }

    /// Lenguaje escrito en la valla de un bloque de código.
    pub(super) fn language(&self, block: &Block) -> Option<String> {
        let start = block.inside.as_ref()?.start;
        let fence = self.content[block.range.start..start].trim();
        let name = fence.trim_matches(['`', '~']).trim();
        (!name.is_empty() && name.len() < 24).then(|| name.to_owned())
    }

    /// Diagrama Mermaid. Al pulsarlo se edita su código.
    fn diagram_view(
        &self,
        made: std::rc::Rc<Result<crate::scene::Scene, String>>,
        at: usize,
        key: u64,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let Ok(natural) = made.as_ref() else {
            return div().id(("diagram", at));
        };
        // Alto a la medida de la columna más ancha; en una más estrecha, se reduce.
        let height = natural.height * (COLUMN / natural.width).min(1.);
        div()
            .id(("diagram", at))
            .w_full()
            .py(px(8.))
            .cursor_pointer()
            .child(crate::drawing::still(
                height,
                key,
                move |w, h| {
                    let Ok(natural) = made.as_ref() else {
                        return crate::scene::Scene::default();
                    };
                    let factor = (w / natural.width).min(h / natural.height).min(1.);
                    let mut scene = natural.clone().scaled(factor);
                    scene.shift((w - scene.width) / 2., 0.);
                    scene
                },
                cx,
            ))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |input, _, window, cx| {
                    cx.stop_propagation();
                    input.close_menus(cx);
                    window.focus(&input.focus_handle, cx);
                    input.move_to(at, window, cx);
                }),
            )
    }

    /// Fórmula de bloque, centrada como en LaTeX. Al pulsarla se edita su código.
    fn formula_view(
        &self,
        latex: &str,
        at: usize,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let shown = crate::formula::view(latex, true, BODY, cx).ok();
        div()
            .id(("formula", at))
            .w_full()
            .py(px(8.))
            .flex()
            .justify_center()
            .overflow_hidden()
            .cursor_pointer()
            .children(shown)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |input, _, window, cx| {
                    cx.stop_propagation();
                    input.close_menus(cx);
                    window.focus(&input.focus_handle, cx);
                    input.move_to(at, window, cx);
                }),
            )
    }

    /// Gráfico de una tabla. Al pulsarlo se edita su comentario.
    fn chart_view(
        &self,
        kind: crate::chart::Kind,
        table: &Block,
        start: usize,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let rows: Vec<Vec<String>> = table
            .rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|c| self.content[c.clone()].to_owned())
                    .collect()
            })
            .collect();
        let kind_name = format!("{kind:?}");
        let mut parts: Vec<&str> = vec![&kind_name];
        parts.extend(rows.iter().flatten().map(String::as_str));
        let key = crate::drawing::key(&parts);
        let data = crate::chart::data(&rows);
        div()
            .id(("chart", start))
            .w_full()
            .py(px(8.))
            .cursor_pointer()
            .child(crate::drawing::still(
                CHART,
                key,
                move |w, h| crate::chart::scene(kind, &data, w, h),
                cx,
            ))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |input, _, window, cx| {
                    cx.stop_propagation();
                    input.close_menus(cx);
                    window.focus(&input.focus_handle, cx);
                    input.move_to(start, window, cx);
                }),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn picture(
        &self,
        index: usize,
        start: usize,
        dest: &str,
        alt: &str,
        active: bool,
        want: Want,
        t: &'static Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (gpui::Stateful<gpui::Div>, bool) {
        let missing = |text: String| {
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(16.))
                .py(px(14.))
                .rounded(t.round(8.))
                .bg(t.code)
                .text_size(px(14.))
                .text_color(t.muted)
                .child(ui::icon("image", 18., t.faint))
                .child(div().min_w_0().truncate().child(text))
        };
        let frame = div()
            .id(("picture", index))
            .role(gpui::Role::Image)
            .aria_label(alt.to_owned())
            .rounded(t.round(8.))
            .border_2()
            .border_color(if active {
                t.accent
            } else {
                transparent_black()
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |input, _, window, cx| {
                    cx.stop_propagation();
                    input.close_menus(cx);
                    window.focus(&input.focus_handle, cx);
                    input.move_to(start, window, cx);
                }),
            );
        let body = self.body.as_ref().unwrap();
        let Some(path) = local(&body.base, dest) else {
            // Las de internet no se descargan: abrir una nota no debe avisar a nadie.
            return (
                frame.child(missing(format!("Imagen de fuera de este equipo: {dest}"))),
                true,
            );
        };
        // Si la nota cambió de carpeta, la imagen se busca desde la raíz de la bóveda.
        let spare = local(&body.root, dest.trim_start_matches("../"));
        // Ni más ancha que el original ni tan alta que tape la nota.
        let seen = |(width, height): (u32, u32)| {
            let ratio = width.max(1) as f32 / height.max(1) as f32;
            ((width as f32).min(ratio * PICTURE.1), ratio)
        };
        let scale = window.scale_factor();
        let view = cx.entity_id();
        let mut look = |path: &Path| {
            let fit = |extent| seen(extent).0.min(PICTURE.0) * scale;
            body.pictures.look(path, want, fit, view, cx)
        };
        let found = match (look(&path), spare) {
            (Seen::Missing, Some(spare)) if spare != path => look(&spare),
            (found, _) => found,
        };
        match found {
            Seen::Ready(extent, data) => {
                let (width, ratio) = seen(extent);
                // La imagen sola ocuparía su alto original aunque se estreche.
                let place = div()
                    .relative()
                    .w_full()
                    .aspect_ratio(ratio)
                    .rounded(t.round(8.));
                let place = match data {
                    Some(data) => place.child(
                        gpui::img(data)
                            .absolute()
                            .inset_0()
                            .size_full()
                            // Al reducirla se redondea el alto: que no deje una rendija.
                            .object_fit(gpui::ObjectFit::Fill)
                            .rounded(t.round(8.)),
                    ),
                    None => place.bg(t.code),
                };
                (frame.max_w(px(width + 4.)).child(place), true)
            }
            Seen::Missing => (
                frame.child(missing(format!("No se encuentra la imagen «{dest}»"))),
                false,
            ),
            Seen::Waiting => (frame.child(missing("Cargando la imagen…".into())), false),
        }
    }

    fn marker(&self, item: &Item, t: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let slot = div().flex_none().h(px(LINE)).flex().items_center();
        match &item.marker {
            Marker::Bullet => slot.w(px(22.)).pl(px(4.)).child(
                div()
                    .size(px(5.))
                    .rounded(t.round(999.))
                    .when(item.depth.is_multiple_of(2), |d| d.bg(t.muted))
                    .when(!item.depth.is_multiple_of(2), |d| {
                        d.border_1().border_color(t.muted)
                    }),
            ),
            Marker::Number(text) => slot
                .min_w(px(22.))
                .pr(px(7.))
                .text_color(t.muted)
                .child(text.clone()),
            Marker::Task(done, at) => {
                let (done, at) = (*done, *at);
                let hover = t.accent_text;
                slot.w(px(26.)).child(
                    div()
                        .id(("task", at))
                        .role(gpui::Role::CheckBox)
                        .aria_label("Tarea")
                        .aria_toggled(done.into())
                        .size(px(17.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(t.round(5.))
                        .border_1()
                        .border_color(if done { t.accent } else { t.faint })
                        .child(motion::glow("done", t.accent, 4., done))
                        .when(done, |d| d.child(ui::icon("check", 13., t.on_accent)))
                        .hover(move |s| s.border_color(hover))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, |_, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                        })
                        .on_click(cx.listener(move |input, _, _, cx| input.toggle_task(at, cx))),
                )
            }
        }
    }

    fn piece(
        &mut self,
        range: Range<usize>,
        look: Look,
        height: f32,
        t: &Theme,
        pieces: &mut Vec<Piece>,
        cx: &App,
    ) -> StyledText {
        let raw = &self.content[range.clone()];
        let mut preview = match look {
            Look::Solid => Preview::default(),
            Look::Raw if self.body.as_ref().is_some_and(|b| b.code) => {
                let mut preview = plain(raw);
                preview.mono = std::iter::once(0..preview.text.len()).collect();
                preview
            }
            Look::Raw if self.body.as_ref().is_some_and(|b| b.raw) => {
                let body = self.body.as_mut().unwrap();
                let (cache, around) = (&mut body.previews, &body.around);
                if let Some(preview) = cache.get(raw) {
                    preview.clone()
                } else {
                    let preview = syntax(raw, around, t);
                    cache.insert(raw.to_owned(), preview.clone());
                    preview
                }
            }
            Look::Raw => plain(raw),
            Look::Rich | Look::Loose => {
                // Relative offsets stay valid when typing above an unchanged paragraph.
                let body = self.body.as_mut().unwrap();
                let (cache, around) = (&mut body.previews, &body.around);
                if let Some(preview) = cache.get(raw) {
                    preview.clone()
                } else {
                    let mut preview = if look == Look::Rich {
                        rich(raw, around, t)
                    } else {
                        inline(raw, 0, around, t)
                    };
                    if preview.text.is_empty() {
                        preview = plain(raw);
                    }
                    cache.insert(raw.to_owned(), preview.clone());
                    preview
                }
            }
        };
        let formulas = if look == Look::Rich && raw.contains('$') {
            self.veil_formulas(&mut preview, range.clone(), cx)
        } else {
            Vec::new()
        };
        let effects = veil_effects(&mut preview);
        if preview.text.is_empty() {
            preview.text = " ".into();
            preview.source = Rc::default();
        } else {
            let shown = |at: usize| {
                let at = at.clamp(range.start, range.end) - range.start;
                if preview.source.is_empty() {
                    at
                } else {
                    preview.source.partition_point(|i| *i < at)
                }
            };
            let selected = self
                .body
                .as_ref()
                .and_then(|b| b.highlight.as_ref())
                .filter(|_| self.selected_range.is_empty())
                .map_or(&self.selected_range, |h| &h.0);
            let selected = shown(selected.start)..shown(selected.end);
            let marked = self
                .marked_range
                .as_ref()
                .map(|m| shown(m.start)..shown(m.end));
            layer(
                &mut preview.styles,
                selected,
                HighlightStyle {
                    background_color: Some(t.selection),
                    ..Default::default()
                },
            );
            if let Some(marked) = marked {
                layer(
                    &mut preview.styles,
                    marked,
                    HighlightStyle {
                        underline: Some(UnderlineStyle {
                            thickness: px(1.),
                            color: None,
                            wavy: false,
                        }),
                        ..Default::default()
                    },
                );
            }
        }
        let mono = preview.mono.into_iter().map(|r| (r, ui::mono().into()));
        let text = StyledText::new(preview.text)
            .with_highlights(preview.styles)
            .with_font_family_overrides(mono);
        pieces.push(Piece {
            layout: text.layout().clone(),
            height: px(height),
            range,
            source: preview.source,
            effects,
            formulas,
        });
        text
    }

    /// Cambia cada fórmula `$…$` del trozo por un hueco de su ancho, salvo la que tiene el
    /// cursor dentro: esa se ve como LaTeX para editarla. Lo que no se compone se queda
    /// como texto.
    fn veil_formulas(&self, preview: &mut Preview, range: Range<usize>, cx: &App) -> Vec<Inline> {
        let body = self.body.as_ref().unwrap();
        let raw = &self.content[range.clone()];
        if preview.source.is_empty() {
            preview.source = Rc::new((0..preview.text.len()).collect());
        }
        let selected = &self.selected_range;
        let space = body.space.get().max(1.);
        let notation = self.notation();
        let mut found: Vec<Inline> = Vec::new();
        // Del final al principio: así los huecos ya hechos no mueven los que faltan.
        for f in crate::math::inline(raw).into_iter().rev() {
            let at = range.start + f.start..range.start + f.end;
            if body.focused && selected.start <= at.end && selected.end >= at.start {
                continue;
            }
            let (latex, display) = crate::math::source(&raw[f.clone()]);
            let latex = notation.apply(latex, display.then_some(at.start));
            let made = crate::formula::made(&latex, display, cx);
            let Ok(formula) = made.as_ref() else {
                continue;
            };
            let width = formula.width * crate::formula::zoom(BODY);
            // La que solo define macros no ocupa nada.
            let count = if width > 0. {
                (width / space).ceil().max(1.) as usize
            } else {
                0
            };
            let gap = "\u{a0}".repeat(count);
            let cut = preview.source.partition_point(|i| *i < f.start)
                ..preview.source.partition_point(|i| *i < f.end);
            let grow = gap.len() as isize - cut.len() as isize;
            preview.splice(cut.clone(), &gap, f.start);
            for later in &mut found {
                later.range = (later.range.start as isize + grow) as usize
                    ..(later.range.end as isize + grow) as usize;
            }
            found.push(Inline {
                range: cut.start..cut.start + gap.len(),
                latex: latex.into_owned(),
                display,
            });
        }
        found
    }

    /// Macros y numeración de las fórmulas de esta nota. Se recalculan cuando cambia el
    /// texto o el archivo de macros de la bóveda.
    fn notation(&self) -> Rc<crate::math::Notation> {
        let body = self.body.as_ref().unwrap();
        let stamp = std::fs::metadata(body.root.join(crate::math::VAULT_MACROS))
            .and_then(|m| m.modified())
            .ok();
        let key = (self.content.as_ptr() as usize, self.content.len(), stamp);
        if let Some((k, notation)) = body.notation.borrow().as_ref()
            && *k == key
        {
            return notation.clone();
        }
        let vault = crate::math::vault_macros(&body.root);
        let notation = Rc::new(crate::math::Notation::read(&self.content, &vault));
        *body.notation.borrow_mut() = Some((key, notation.clone()));
        notation
    }
}

/// Cómo se dibuja un trozo de texto.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    /// Con formato y sin símbolos; es lo que se edita.
    Rich,
    /// Aproximación de solo lectura para lo que no se edita por bloques.
    Loose,
    Raw,
    Solid,
}

/// Markdown puro con colores: los símbolos se apagan y cada formato se ve con su estilo,
/// para que el código no se lea plano. Los enlaces llevan el color del editor por bloques.
fn syntax(raw: &str, around: &Around, t: &Theme) -> Preview {
    let mut out = plain(raw);
    let text = out.text.clone();
    let mut styles = Vec::new();
    let mut mono = Vec::new();
    let color = |c: Hsla| HighlightStyle {
        color: Some(c),
        ..Default::default()
    };
    let mut at = 0;
    let mut front = text.starts_with("---\n") || text == "---";
    let mut fence: Option<&str> = None;
    for (n, full) in text.split_inclusive('\n').enumerate() {
        let line = full.trim_end_matches('\n');
        let range = at..at + line.len();
        at += full.len();
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        if front {
            if n > 0 && line.trim_end() == "---" {
                front = false;
            }
            if line.trim_end() == "---" {
                layer(&mut styles, range, color(t.faint));
            } else if let Some(colon) = line.find(':') {
                layer(
                    &mut styles,
                    range.start..range.start + colon,
                    color(t.accent_text),
                );
                layer(&mut styles, range.start + colon..range.end, color(t.muted));
            } else {
                layer(&mut styles, range, color(t.muted));
            }
            continue;
        }
        if let Some(open) = fence {
            mono.push(range.clone());
            if trimmed.starts_with(open) && trimmed.trim_end().trim_start_matches(open).is_empty() {
                fence = None;
                layer(&mut styles, range, color(t.faint));
            } else {
                layer(&mut styles, range, color(t.muted));
            }
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fence = Some(&trimmed[..3]);
            mono.push(range.clone());
            layer(&mut styles, range, color(t.faint));
            continue;
        }
        let compact = line.replace([' ', '\t'], "");
        if compact.len() >= 3
            && (compact.chars().all(|c| c == '-')
                || compact.chars().all(|c| c == '*')
                || compact.chars().all(|c| c == '_'))
        {
            layer(&mut styles, range, color(t.faint));
            continue;
        }
        let mut body = range.start + indent;
        let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with([' ', '\t']) {
            layer(&mut styles, body..body + hashes, color(t.faint));
            layer(
                &mut styles,
                body + hashes..range.end,
                HighlightStyle {
                    color: Some(t.text),
                    font_weight: Some(FontWeight::BOLD),
                    ..Default::default()
                },
            );
            body += hashes;
        } else if let Some(rest) = trimmed.strip_prefix('>') {
            let marks = 1 + rest.len() - rest.trim_start_matches(['>', ' ']).len();
            layer(&mut styles, body..body + marks, color(t.faint));
            layer(&mut styles, body + marks..range.end, color(t.muted));
            body += marks;
        } else if let Some(marker) = list_marker(trimmed) {
            layer(&mut styles, body..body + marker, color(t.accent_text));
            body += marker;
        } else if trimmed.starts_with('|') {
            for (i, _) in line.match_indices('|') {
                layer(
                    &mut styles,
                    range.start + i..range.start + i + 1,
                    color(t.faint),
                );
            }
        }
        for span in visual::spans(&text, body..range.end) {
            let inner = span.inner.clone();
            let style = match span.mark {
                Mark::Bold => HighlightStyle {
                    font_weight: Some(FontWeight::BOLD),
                    ..Default::default()
                },
                Mark::Italic => HighlightStyle {
                    font_style: Some(FontStyle::Italic),
                    ..Default::default()
                },
                Mark::Strike => HighlightStyle {
                    strikethrough: Some(StrikethroughStyle {
                        thickness: px(1.),
                        color: None,
                    }),
                    ..Default::default()
                },
                Mark::Code => {
                    mono.push(span.outer.clone());
                    HighlightStyle {
                        background_color: Some(t.active),
                        ..Default::default()
                    }
                }
                Mark::Link => {
                    let mut style = HighlightStyle::default();
                    linked(&mut style, around.color(&text[span.outer.clone()], t));
                    style
                }
                Mark::Effect(_) | Mark::Footnote | Mark::Tag | Mark::Note => color(t.accent_text),
                Mark::Comment => HighlightStyle {
                    background_color: Some(commented(t)),
                    ..Default::default()
                },
            };
            layer(&mut styles, inner.clone(), style);
            layer(&mut styles, span.outer.start..inner.start, color(t.faint));
            layer(&mut styles, inner.end..span.outer.end, color(t.faint));
        }
    }
    out.styles = styles;
    out.mono = mono;
    out
}

/// Largo del marcador de lista al principio de `line` («- », «1. », «- [ ] »…), si lo hay.
fn list_marker(line: &str) -> Option<usize> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let bullet = if line.starts_with(['-', '*', '+']) {
        1
    } else if (1..=9).contains(&digits) && line[digits..].starts_with(['.', ')']) {
        digits + 1
    } else {
        return None;
    };
    if !line[bullet..].starts_with(' ') {
        return None;
    }
    let mut end = bullet + 1;
    for task in ["[ ] ", "[x] ", "[X] "] {
        if line[end..].starts_with(task) {
            end += task.len();
        }
    }
    Some(end)
}

fn plain(raw: &str) -> Preview {
    let mut out = Preview {
        text: raw.into(),
        ..Default::default()
    };
    if raw.contains('\r') {
        out.source = Rc::new(
            (0..raw.len())
                .filter(|i| raw.as_bytes()[*i] != b'\r')
                .collect(),
        );
        out.text = raw.replace('\r', "");
    }
    out
}

/// Ruta de una imagen de la bóveda, o `None` si está en internet o en otro equipo.
pub fn local(base: &Path, dest: &str) -> Option<PathBuf> {
    if dest.contains("://") || dest.starts_with("data:") {
        return None;
    }
    let mut bytes = Vec::new();
    let mut rest = dest.as_bytes();
    while let Some((first, tail)) = rest.split_first() {
        let code = (*first == b'%')
            .then(|| std::str::from_utf8(tail.get(..2)?).ok())
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        bytes.push(code.unwrap_or(*first));
        rest = if code.is_some() { &tail[2..] } else { tail };
    }
    let dest = String::from_utf8(bytes).unwrap_or_else(|_| dest.into());
    // La bóveda sí puede estar en una unidad de red: se mira lo que pone la nota.
    (!crate::storage::networked(Path::new(&dest))).then(|| base.join(dest))
}

#[cfg(test)]
mod tests {
    use super::{
        super::table, Around, Marker, Spot, TABLE_BAR, TABLE_BAR_GAP, TABLE_FOOT, TABLE_THUMB,
        blocks, code_text, continuation, rich,
    };
    use gpui::{Bounds, point, px, size};

    /// Vista de 600 de alto que empieza en y = 100.
    fn spot(top: f32, height: f32) -> Spot {
        Spot {
            top: px(top),
            height: Some(px(height)),
            view: Bounds::new(point(px(0.), px(100.)), size(px(800.), px(600.))),
        }
    }

    #[test]
    fn a_long_table_keeps_its_header_at_the_top_of_the_view() {
        let head = px(34.);
        // Entera a la vista: la cabecera no se mueve.
        assert_eq!(spot(200., 300.).head_shift(head, true), px(0.));
        // Empezó 250 por encima de la vista: la cabecera baja eso mismo.
        assert_eq!(spot(-150., 2000.).head_shift(head, true), px(250.));
        // Casi pasada: la cabecera no se sale de la tabla.
        let ending = spot(-1000., 1100.);
        assert_eq!(
            ending.head_shift(head, true),
            px(1100. - TABLE_FOOT - TABLE_BAR - 68.)
        );
        // Sin medir aún, quieta.
        let unknown = Spot {
            height: None,
            ..spot(-150., 0.)
        };
        assert_eq!(unknown.head_shift(head, false), px(0.));
    }

    #[test]
    fn the_scrollbar_of_a_tall_wide_table_floats_at_the_bottom_of_the_view() {
        let head = px(34.);
        // Su barra cae debajo de la vista: flota pegada al borde de abajo.
        assert_eq!(
            spot(200., 2000.).floating_bar(head),
            Some(px(700. - TABLE_BAR_GAP - TABLE_THUMB - 200.))
        );
        // Se ve el final de la tabla: la barra se queda en su sitio.
        assert_eq!(spot(200., 300.).floating_bar(head), None);
        // La tabla empieza debajo de la vista: nada que mostrar.
        assert_eq!(spot(800., 2000.).floating_bar(head), None);
        // Asoma solo su borde de arriba: aún no hace falta.
        assert_eq!(spot(660., 2000.).floating_bar(head), None);
    }

    #[test]
    fn copying_a_code_block_leaves_out_the_last_line_break() {
        assert_eq!(
            code_text("server {\n    listen 443;\n}\n"),
            "server {\n    listen 443;\n}"
        );
        assert_eq!(code_text("uno\r\n"), "uno");
        assert_eq!(code_text(""), "");
    }

    fn inline(raw: &str, offset: usize) -> super::Preview {
        super::inline(raw, offset, &Default::default(), crate::theme::sample())
    }

    #[cfg(windows)]
    #[test]
    fn notes_cannot_reach_other_computers() {
        let base = std::path::Path::new(r"C:\boveda");
        for dest in [
            "//equipo/c/a.png",
            r"\\equipo\c\a.png",
            "%5C%5Cequipo%5Cc%5Ca.png",
            r"\\?\UNC\equipo\c\a.png",
            r"\\?\GLOBALROOT\Device\Mup\equipo\c\a.png",
            r"\\.\UNC\equipo\c\a.png",
            "//?/UNC/equipo/c/a.png",
        ] {
            assert_eq!(super::local(base, dest), None, "{dest}");
        }
        assert_eq!(
            super::local(base, "adjuntos/a%20b.png"),
            Some(base.join("adjuntos/a b.png"))
        );
        // Una bóveda en la red sigue viendo sus propias imágenes.
        let shared = std::path::Path::new(r"\\equipo\notas");
        assert!(super::local(shared, "a.png").is_some());
    }

    // Si un byte quedara fuera de todos los bloques, el cursor desaparecería en él.
    #[test]
    fn blocks_cover_the_whole_source_in_order() {
        for text in [
            "",
            "\n",
            "hola ",
            "a\n\n\nb",
            "- uno \n- \n- dos\n  - tres\n\n  - cuatro\n\nfin\n",
            "- [ ] x\n- [x] y\r\n- [ ] \r\n",
            "- - doble\n- uno\n\n  párrafo\n  - hijo\n\n  después\n",
            "1. a\n2. b\n   sigue\n\n\n# t \n",
            "> cita\n> dos\n\n---\n***\ntexto\n",
            "    código\n    más\n\nfin",
            "```rs\nlet x;\n\n```\ny\n```\nabierta",
            "| A | B |\n|---|---|\n| x | y |\n\n<div>\nhtml\n</div>\n\nfin",
            "  # con sangría\n   texto\n[ref]: https://x.y\n",
            "título\n===\n\notro\n---\n",
        ] {
            let mut next = 0;
            let list = blocks(text);
            for block in &list {
                assert_eq!(block.range.start, next, "{text:?} {:?}", block.range);
                let end = block.range.end;
                next = end
                    + if text[end..].starts_with("\r\n") {
                        2
                    } else if text[end..].starts_with('\n') {
                        1
                    } else {
                        // Solo una lista que empieza en la línea de otra sigue sin salto.
                        assert!(end == text.len() || text.starts_with("- - "), "{text:?}");
                        usize::from(end == text.len())
                    };
            }
            assert_eq!(list.last().unwrap().range.end, text.len(), "{text:?}");
        }
    }

    /// Cualquier texto a medio escribir debe poder dibujarse: un fallo aquí cierra la
    /// aplicación y la nota no vuelve a abrirse.
    #[test]
    fn any_combination_of_marks_has_valid_blocks() {
        let parts = [
            "- ",
            "1. ",
            "[ ] ",
            "> ",
            "# ",
            "```",
            "---",
            "|",
            "  ",
            "\t",
            "\n",
            "\r\n",
            "ñ",
            "`",
            "**",
            "~~",
            "[a](b)",
            "| a | b |\n|---|---|\n",
            "x ",
        ];
        let valid = |text: &str| {
            std::panic::catch_unwind(|| {
                let mut end = 0;
                for block in &blocks(text) {
                    assert!(block.range.start >= end);
                    assert!(text[end..block.range.start].trim().is_empty());
                    end = block.range.end;
                    for editing in [false, true] {
                        inline(&text[block.display_range(text, editing)], 0);
                    }
                    for cell in block.rows.iter().flatten() {
                        inline(&text[cell.clone()], 0);
                        assert!(block.range.start <= cell.start && cell.end <= block.range.end);
                        // Cada celda se edita como un párrafo, esté donde esté el cursor.
                        for caret in [0, cell.start, cell.end, usize::MAX] {
                            let shown = table::shown(text, cell, caret);
                            assert!(cell.start <= shown.start && shown.start <= shown.end);
                            assert!(shown.end <= cell.end);
                            rich(&text[shown], &Around::default(), crate::theme::sample());
                        }
                    }
                    if table::is(block) {
                        assert_eq!(table::shares(text, block).len(), table::width(block));
                        table::aligns(text, block);
                    }
                }
                assert!(text[end..].trim().is_empty());
            })
            .is_ok()
        };
        let mut broken = Vec::new();
        let mut check = |text: String| {
            if !valid(&text) {
                broken.push(text);
            }
        };
        for length in 1..=4 {
            for mut index in 0..parts.len().pow(length) {
                let mut text = String::new();
                for _ in 0..length {
                    text.push_str(parts[index % parts.len()]);
                    index /= parts.len();
                }
                check(text);
            }
        }
        // Generador fijo: los textos largos son siempre los mismos.
        let mut seed = 1_u64;
        for _ in 0..40_000 {
            let mut text = String::new();
            for _ in 0..24 {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                text.push_str(parts[(seed >> 33) as usize % parts.len()]);
            }
            check(text);
        }
        broken.truncate(12);
        assert!(broken.is_empty(), "{broken:?}");
    }

    #[test]
    fn tab_indented_sublists_keep_depth_and_content() {
        let text = "- uno\n\t- dos\n\t\t- [ ] tres\n- \n\t- cuatro";
        let items: Vec<_> = blocks(text)
            .iter()
            .filter_map(|b| {
                let depth = b.item.as_ref()?.depth;
                Some((depth, &text[b.display_range(text, false)]))
            })
            .collect();
        assert_eq!(
            items,
            [(0, "uno"), (1, "dos"), (2, "tres"), (0, ""), (1, "cuatro")]
        );
    }

    #[test]
    fn lists_split_into_items_with_markers_and_depth() {
        let text = "- [x] hecha\n- [ ] por hacer\n  1. uno\n  2. dos\n- normal\n";
        let list = blocks(text);
        let items: Vec<_> = list
            .iter()
            .filter_map(|b| Some((b.item.as_ref()?, &text[b.display_range(text, false)])))
            .collect();
        assert_eq!(
            items.iter().map(|(i, s)| (i.depth, *s)).collect::<Vec<_>>(),
            [
                (0, "hecha"),
                (0, "por hacer"),
                (1, "uno"),
                (1, "dos"),
                (0, "normal")
            ]
        );
        let Marker::Task(true, at) = items[0].0.marker else {
            panic!("tarea hecha")
        };
        assert_eq!(&text[at..at + 1], "x");
        assert!(matches!(&items[3].0.marker, Marker::Number(n) if n == "2."));
    }

    #[test]
    fn enter_continues_lists_and_stops_on_empty_items() {
        assert_eq!(continuation("- pan").as_deref(), Some("- "));
        assert_eq!(continuation("  * [x] pan").as_deref(), Some("  * [ ] "));
        assert_eq!(continuation("9. pan").as_deref(), Some("10. "));
        assert_eq!(continuation("> cita").as_deref(), Some("> "));
        assert_eq!(continuation("- [ ] ").as_deref(), Some(""));
        assert_eq!(continuation("- ").as_deref(), Some(""));
        for plain in ["", "texto", "-sin espacio", "2024 fue", "---"] {
            assert!(continuation(plain).is_none(), "{plain}");
        }
    }

    #[test]
    fn effects_hide_their_tags_and_leave_a_gap_to_paint() {
        use super::{Effect, veil_effects};
        use std::ops::Range;
        let raw = "di <span class=\"shake\">hola</span> ya";
        let t = crate::theme::sample();
        let mut shown = rich(raw, &Around::default(), t);
        assert_eq!(shown.text, "di hola ya");
        assert_eq!(shown.effects, vec![(3..7, Effect::Shake)]);
        let runs = veil_effects(&mut shown);
        assert_eq!(runs.len(), 1);
        assert_eq!(
            (runs[0].range.clone(), runs[0].key.as_str()),
            (3..7, "hola")
        );
        let hidden = |range: &Range<usize>| {
            shown
                .styles
                .iter()
                .filter(|(r, _)| r.start < range.end && range.start < r.end)
                .all(|(_, s)| s.fade_out == Some(1.))
        };
        assert!(hidden(&(3..7)));
        assert!(
            !shown
                .styles
                .iter()
                .any(|(r, s)| r.start < 3 && s.fade_out.is_some())
        );

        let read = inline(raw, 0);
        assert_eq!(read.text, "di hola ya");
        assert_eq!(read.effects, vec![(3..7, Effect::Shake)]);
        // Lo que no es un efecto completo se sigue viendo tal cual.
        assert_eq!(inline("a <span class=\"shake\">b", 0).text, "");
    }

    #[test]
    fn links_to_notes_show_only_what_is_read() {
        let t = crate::theme::sample();
        let shown = |raw: &str| rich(raw, &Around::default(), t);
        assert_eq!(shown("ver [[Plan]] ya").text, "ver Plan ya");
        assert_eq!(shown("ver [[a/Plan|el *plan*]] ya").text, "ver el plan ya");
        assert_eq!(shown("**[[Plan#Hoy]]**").text, "Plan#Hoy");
        // Lo que no enlaza con nada se ve tal cual.
        for raw in ["[[]]", "[[Plan|]]", "`[[Plan]]`", "[[Plan", "![[foto.png]]"] {
            assert_eq!(shown(raw).text, raw.trim_matches('`'), "{raw}");
        }
        assert_eq!(inline("[[Plan\\|ver]]", 0).text, "ver");

        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Plan.md"), "").unwrap();
        let around = Around {
            names: Some(crate::links::Graph::scan(dir.path(), None).names),
            from: "Y".into(),
        };
        let color = |raw| rich(raw, &around, t).styles[0].1.color;
        assert_eq!(color("[[plan]]"), Some(t.accent_text));
        assert_eq!(color("[[Nada]]"), Some(t.muted));
        assert_eq!(color("[x](y)"), Some(t.accent_text));
    }

    #[test]
    fn links_quotes_and_strikethrough_render_without_syntax() {
        let link = inline("ver [guía](https://x.y) ya", 0);
        assert_eq!(link.text, "ver guía ya");
        assert_eq!(link.source.len(), link.text.len());
        assert_eq!(inline("> uno\n> dos", 0).text, "uno\ndos");
        assert_eq!(inline("~~no~~ sí", 0).text, "no sí");
        assert_eq!(inline("`a` b", 0).mono.first(), Some(&(0..1)));
        assert!(blocks("a\n\n---\n")[2].rule);
    }

    #[test]
    fn compact_headings_preserve_editor_offsets() {
        let text = "antes\r\n##Hola\r\n#Árbol alto\r\ndespués\n";
        let parts = blocks(text);
        assert_eq!(
            parts.iter().map(|b| b.heading).collect::<Vec<_>>(),
            [0, 2, 1, 0, 0]
        );
        assert_eq!(&text[parts[1].display_range(text, false)], "Hola");
        assert_eq!(&text[parts[1].display_range(text, true)], "Hola");
        assert_eq!(&text[parts[2].display_range(text, false)], "Árbol alto");
        assert_eq!(&text[parts[3].range.clone()], "después");
    }

    #[test]
    fn a_line_of_only_tags_is_not_a_heading() {
        let levels = |text: &str| blocks(text).iter().map(|b| b.heading).collect::<Vec<_>>();
        assert_eq!(levels("#persona"), [0]);
        assert_eq!(levels("#persona #trabajo/casa  "), [0]);
        assert_eq!(levels("Ana\n#persona\nmás"), [0]);
        assert_eq!(levels("#Título largo"), [1]);
        assert_eq!(levels("##persona"), [2]);
        assert_eq!(levels("#2026"), [1]);
    }

    #[test]
    fn compact_headings_respect_markdown_context() {
        let text = "texto #tema\n#######siete\n\n```\n##Hola\n```\n\n######Seis";
        assert_eq!(
            blocks(text)
                .iter()
                .filter(|b| b.heading > 0)
                .map(|b| b.heading)
                .collect::<Vec<_>>(),
            [6]
        );
    }

    #[test]
    fn source_positions_and_formatting() {
        let source = "## Título\n\n**Hola** y *día*\n\n| A | B |\n|---|---|\n| x | y |\n\n```rust\nlet x = 1;\n```\n";
        let parts = blocks(source);
        let title = &parts[0];
        assert_eq!(title.heading, 2);
        assert_eq!(&source[title.range.clone()], "## Título");
        let preview = inline(&source[title.range.clone()], 0);
        assert_eq!(preview.text, "Título");
        assert_eq!(preview.source[0], 3);
        let formatted = inline("**Hola** y *día*", 0);
        assert_eq!(formatted.text, "Hola y día");
        assert!(formatted.styles[0].1.font_weight.is_some());
        assert!(formatted.styles.last().unwrap().1.font_style.is_some());
        let table = parts.iter().find(|b| !b.rows.is_empty()).unwrap();
        assert_eq!(table.rows.len(), 2);
        assert_eq!(source[table.rows[1][0].clone()].trim(), "x");
        assert!(source[table.range.clone()].contains("|---|---|"));
        assert_eq!(parts.iter().filter(|b| b.code).count(), 1);
        assert!(blocks("```\ntexto")[0].literal);
        assert_eq!(inline("**incompleto", 0).text, "**incompleto");
    }

    #[test]
    fn a_paragraph_of_dollars_is_a_formula_edited_as_text() {
        let text = "Antes\n\n$$\n\\frac{a_1}{b}\n$$\n\nDespués $x$";
        let list = blocks(text);
        let formula = list.iter().find(|b| b.math.is_some()).unwrap();
        assert!(formula.literal);
        assert_eq!(&text[formula.math.clone().unwrap()], "\n\\frac{a_1}{b}\n");
        assert_eq!(list.iter().filter(|b| b.math.is_some()).count(), 1);
    }

    #[test]
    fn a_line_that_is_only_a_note_embed_is_an_embed() {
        let text = "Antes ![[Nota]]\n\n![[Nota#^idea]]\n\n![[foto.png]]\n\n  ![[Otra#Título]]  \n";
        let list = blocks(text);
        let embeds: Vec<_> = list.iter().filter_map(|b| b.embed.clone()).collect();
        assert_eq!(embeds, ["Nota#^idea", "Otra#Título"]);
    }

    #[test]
    fn a_formula_gap_keeps_styles_and_offsets_in_place() {
        let mut preview = super::Preview {
            text: "ab$x$cd".into(),
            source: std::rc::Rc::new((0..7).collect()),
            styles: vec![(0..2, Default::default()), (5..7, Default::default())],
            mono: std::iter::once(2..5).collect(),
            effects: Vec::new(),
        };
        preview.splice(2..5, "\u{a0}\u{a0}", 2);
        assert_eq!(preview.text, "ab\u{a0}\u{a0}cd");
        // Cada espacio duro mide dos bytes y lleva al principio de la fórmula.
        assert_eq!(*preview.source, vec![0, 1, 2, 2, 2, 2, 5, 6]);
        assert_eq!(preview.styles[0].0, 0..2);
        assert_eq!(preview.styles[1].0, 6..8);
        assert_eq!(preview.mono.as_slice(), std::slice::from_ref(&(2..6)));
    }
}

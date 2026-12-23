//! PDF en A4. Primero se compone cada página como una lista de dibujos, sin tocar el PDF;
//! después `krilla` los escribe, con solo las letras usadas de cada fuente.
use super::doc::{Align, Block, Document, Formula, List, Span, Style, Table};
use super::{Kind, Place};
use krilla::{
    action::{Action, LinkAction},
    annotation::{Annotation, LinkAnnotation, Target},
    color::rgb,
    geom::{PathBuilder, Point, Rect, Size, Transform},
    image::Image,
    metadata::Metadata,
    num::NormalizedF32,
    page::PageSettings,
    paint::{Fill, Stroke},
    text::{Font, TextDirection},
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
    sync::Arc,
};
use unicode_segmentation::UnicodeSegmentation;

/// A4, en puntos.
const PAGE: (f32, f32) = (595.28, 841.89);
const MARGIN: f32 = 64.;
const TOP: f32 = MARGIN;
const BOTTOM: f32 = PAGE.1 - MARGIN;
const WIDTH: f32 = PAGE.0 - 2. * MARGIN;

const BODY: f32 = 11.;
const INDENT: f32 = 18.;

type Color = (u8, u8, u8);
const TEXT: Color = (0x1f, 0x23, 0x28);
const MUTED: Color = (0x59, 0x63, 0x6e);
const LINE: Color = (0xd0, 0xd5, 0xdd);
const SOFT: Color = (0xf3, 0xf4, 0xf6);
const LINK: Color = (0x09, 0x69, 0xda);

pub fn write(doc: &Document, place: &Place) -> Result<Vec<u8>, String> {
    let mut fonts = Fonts::system()?;
    let pages = compose(doc, place, &mut fonts);
    render(doc, &pages, &fonts, place)
}

/// Lo que se pinta en una página. Las coordenadas parten de la esquina de arriba a la izquierda.
#[derive(Debug)]
enum Draw {
    /// `y` es la línea base.
    Text {
        x: f32,
        y: f32,
        size: f32,
        font: usize,
        text: String,
        color: Color,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: Color,
    },
    /// Casilla de una tarea.
    Check { x: f32, y: f32, done: bool },
    Image {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        src: String,
    },
    Link {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        uri: String,
    },
    /// Fórmula en trazos, con su esquina de arriba en `x`, `y`, agrandada `zoom` veces.
    Formula {
        x: f32,
        y: f32,
        zoom: f32,
        formula: Rc<Formula>,
        color: Color,
    },
    /// Trazo abierto (`fill` vacío) o figura rellena.
    Path {
        points: Vec<(f32, f32)>,
        fill: Option<(Color, f32)>,
        stroke: Option<(Color, f32)>,
    },
}

// --- Fuentes ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Face {
    Sans { bold: bool, italic: bool },
    Mono { bold: bool },
}

type Shared = Arc<dyn AsRef<[u8]> + Send + Sync>;

/// Las fuentes del equipo. Se abren sin copiarlas a memoria y solo las que hacen falta.
struct Fonts {
    db: fontdb::Database,
    loaded: Vec<(Shared, u32, bool)>,
    by_id: HashMap<fontdb::ID, usize>,
    primary: HashMap<Face, usize>,
    fallback: HashMap<char, Option<usize>>,
    /// Avance de cada letra, en fracción del cuerpo. `None` si la fuente no la tiene.
    advance: HashMap<(usize, char), Option<f32>>,
}

const SANS: &[&str] = &[
    "Helvetica Neue",
    "Helvetica",
    "Segoe UI",
    "Noto Sans",
    "DejaVu Sans",
    "Liberation Sans",
    "Arial",
];
const MONO: &[&str] = &[
    "Menlo",
    "SF Mono",
    "Consolas",
    "DejaVu Sans Mono",
    "Noto Sans Mono",
    "Liberation Mono",
    "Courier New",
];

impl Fonts {
    fn system() -> Result<Fonts, String> {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let mut fonts = Fonts {
            db,
            loaded: Vec::new(),
            by_id: HashMap::new(),
            primary: HashMap::new(),
            fallback: HashMap::new(),
            advance: HashMap::new(),
        };
        let regular = Face::Sans {
            bold: false,
            italic: false,
        };
        let faces = [
            regular,
            Face::Sans {
                bold: true,
                italic: false,
            },
            Face::Sans {
                bold: false,
                italic: true,
            },
            Face::Sans {
                bold: true,
                italic: true,
            },
            Face::Mono { bold: false },
            Face::Mono { bold: true },
        ];
        for face in faces {
            let (names, generic, bold, italic) = match face {
                Face::Sans { bold, italic } => (SANS, fontdb::Family::SansSerif, bold, italic),
                Face::Mono { bold } => (MONO, fontdb::Family::Monospace, bold, false),
            };
            let mut families: Vec<fontdb::Family> =
                names.iter().map(|n| fontdb::Family::Name(n)).collect();
            families.push(generic);
            let query = fontdb::Query {
                families: &families,
                weight: if bold {
                    fontdb::Weight::BOLD
                } else {
                    fontdb::Weight::NORMAL
                },
                stretch: fontdb::Stretch::Normal,
                style: if italic {
                    fontdb::Style::Italic
                } else {
                    fontdb::Style::Normal
                },
            };
            let found = fonts.db.query(&query).and_then(|id| fonts.load(id));
            match found.or_else(|| fonts.primary.get(&regular).copied()) {
                Some(index) => {
                    fonts.primary.insert(face, index);
                }
                None => return Err("No se encontró ninguna fuente en este equipo.".into()),
            }
        }
        Ok(fonts)
    }

    fn load(&mut self, id: fontdb::ID) -> Option<usize> {
        if let Some(index) = self.by_id.get(&id) {
            return Some(*index);
        }
        let emoji = self
            .db
            .face(id)?
            .families
            .iter()
            .any(|(name, _)| name.contains("Emoji"));
        // SAFETY: el archivo se proyecta en memoria sin copiarlo. Si otro programa lo cambia
        // mientras se exporta, el PDF puede salir mal, pero la lectura sigue siendo segura en
        // los sistemas que usamos, que no recortan los archivos proyectados.
        let (data, index) = unsafe { self.db.make_shared_face_data(id)? };
        ttf_parser::Face::parse((*data).as_ref(), index).ok()?;
        self.loaded.push((data, index, emoji));
        self.by_id.insert(id, self.loaded.len() - 1);
        Some(self.loaded.len() - 1)
    }

    fn advance(&mut self, font: usize, c: char) -> Option<f32> {
        if let Some(known) = self.advance.get(&(font, c)) {
            return *known;
        }
        let (data, index, _) = &self.loaded[font];
        let found = ttf_parser::Face::parse((**data).as_ref(), *index)
            .ok()
            .and_then(|face| {
                let glyph = face.glyph_index(c)?;
                let advance = face.glyph_hor_advance(glyph).unwrap_or(0) as f32;
                Some(advance / face.units_per_em().max(1) as f32)
            });
        self.advance.insert((font, c), found);
        found
    }

    /// La fuente que pinta `c`: la pedida, la normal, o cualquiera del equipo que la tenga.
    fn pick(&mut self, face: Face, c: char) -> usize {
        let wanted = self.primary[&face];
        if c.is_whitespace() || self.advance(wanted, c).is_some() {
            return wanted;
        }
        let regular = self.primary[&Face::Sans {
            bold: false,
            italic: false,
        }];
        if self.advance(regular, c).is_some() {
            return regular;
        }
        if let Some(known) = self.fallback.get(&c) {
            return known.unwrap_or(wanted);
        }
        let found = self.search(c);
        self.fallback.insert(c, found);
        found.unwrap_or(wanted)
    }

    /// Recorre las fuentes del equipo. Para los emojis mira antes las de emojis.
    fn search(&mut self, c: char) -> Option<usize> {
        let emoji = (c as u32) >= 0x1f000 || ('\u{2600}'..='\u{27bf}').contains(&c);
        let mut ids: Vec<(bool, fontdb::ID)> = self
            .db
            .faces()
            .filter(|face| face.style == fontdb::Style::Normal)
            .map(|face| {
                let is_emoji = face.families.iter().any(|(n, _)| n.contains("Emoji"));
                (is_emoji != emoji, face.id)
            })
            .collect();
        ids.sort_by_key(|(later, _)| *later);
        for (_, id) in ids {
            let has = self.db.with_face_data(id, |data, index| {
                ttf_parser::Face::parse(data, index)
                    .ok()
                    .and_then(|face| face.glyph_index(c))
                    .is_some()
            });
            if has == Some(true) {
                return self.load(id);
            }
        }
        None
    }

    /// Ancho de un grafema y la fuente con la que se pinta.
    fn grapheme(&mut self, face: Face, grapheme: &str, size: f32) -> (usize, f32) {
        let first = grapheme.chars().next().unwrap_or(' ');
        let font = self.pick(face, first);
        let emoji = self.loaded[font].2;
        // Un emoji compuesto ocupa lo que su primera parte.
        let width = if emoji {
            self.advance(font, first).unwrap_or(1.)
        } else {
            grapheme
                .chars()
                .map(|c| self.advance(font, c).unwrap_or(0.))
                .sum()
        };
        (font, width * size)
    }
}

fn face(style: &Style) -> Face {
    if style.code {
        Face::Mono { bold: style.bold }
    } else {
        Face::Sans {
            bold: style.bold,
            italic: style.italic,
        }
    }
}

/// El código en línea se ve un poco más pequeño, como en el editor, y el número de una nota
/// al pie, mucho más.
fn scale(style: &Style) -> f32 {
    if style.note.is_some() {
        0.68
    } else if style.code {
        0.9
    } else {
        1.
    }
}

/// Cuánto sube un tramo sobre la línea base: solo los números de nota, que van volados.
fn rise(style: &Style, size: f32) -> f32 {
    if style.note.is_some() { size * 0.4 } else { 0. }
}

// --- Composición -----------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Frag {
    text: String,
    style: Style,
    width: f32,
}

#[derive(Default, Debug)]
struct Line {
    frags: Vec<Frag>,
    width: f32,
}

#[derive(Clone, Copy)]
struct Context {
    x: f32,
    width: f32,
    color: Color,
    /// Dentro de una lista, los párrafos van más juntos.
    tight: bool,
}

struct Composer<'a> {
    fonts: &'a mut Fonts,
    place: &'a Place,
    pages: Vec<Vec<Draw>>,
    y: f32,
    /// Las notas al pie de la hoja, por su número menos uno.
    notes: &'a [super::doc::Item],
    /// Las que ya tienen sitio: cada una sale una vez, en la página donde se cita primero.
    cited: HashSet<usize>,
    /// Trozos de nota que esperan sitio al pie de esta página o de las siguientes.
    waiting: VecDeque<Foot>,
    /// Lo que ocupan las notas al pie de cada página, con su raya.
    feet: Vec<f32>,
    /// Sus dibujos, que se escriben tras los del texto: así se leen y se copian en orden.
    footers: Vec<Vec<Draw>>,
    /// Al componer una nota: página sin fin, y las alturas por donde se puede cortar.
    cuts: Option<Vec<f32>>,
}

/// Una nota al pie compuesta aparte, con `y` desde cero.
struct Foot {
    draws: Vec<Draw>,
    cuts: Vec<f32>,
    height: f32,
}

/// Las notas van más pequeñas que el texto.
const FOOT: f32 = 0.82;
/// La raya y su aire, sobre las notas de una página.
const FOOT_RULE: f32 = 14.;
/// Lo más que ocupan las notas en una página: el resto de una larga sigue en la siguiente.
const MAX_FOOT: f32 = (BOTTOM - TOP) * 0.5;

impl Draw {
    /// El mismo dibujo, `zoom` veces más grande desde el origen y luego movido.
    fn moved(mut self, zoom: f32, dx: f32, dy: f32) -> Self {
        let place = |x: &mut f32, y: &mut f32| {
            *x = *x * zoom + dx;
            *y = *y * zoom + dy;
        };
        match &mut self {
            Draw::Text { x, y, size, .. } => {
                place(x, y);
                *size *= zoom;
            }
            Draw::Check { x, y, .. } => place(x, y),
            Draw::Formula { x, y, zoom: z, .. } => {
                place(x, y);
                *z *= zoom;
            }
            Draw::Rect { x, y, w, h, .. }
            | Draw::Image { x, y, w, h, .. }
            | Draw::Link { x, y, w, h, .. } => {
                place(x, y);
                *w *= zoom;
                *h *= zoom;
            }
            Draw::Path { points, .. } => {
                for (x, y) in points {
                    place(x, y);
                }
            }
        }
        self
    }

    fn top(&self) -> f32 {
        match self {
            Draw::Text { y, .. }
            | Draw::Check { y, .. }
            | Draw::Formula { y, .. }
            | Draw::Rect { y, .. }
            | Draw::Image { y, .. }
            | Draw::Link { y, .. } => *y,
            Draw::Path { points, .. } => points.iter().map(|p| p.1).fold(f32::INFINITY, f32::min),
        }
    }
}

impl Foot {
    /// Aparta lo que cabe en `room`, por la última línea que entra entera. Con `force`, al
    /// menos la primera, aunque no quepa.
    fn split(&mut self, room: f32, force: bool) -> Option<Foot> {
        if self.height <= room {
            return Some(Foot {
                draws: std::mem::take(&mut self.draws),
                cuts: Vec::new(),
                height: std::mem::take(&mut self.height),
            });
        }
        let cut = self
            .cuts
            .iter()
            .copied()
            .rfind(|c| *c <= room)
            .or_else(|| force.then(|| self.cuts.first().copied().unwrap_or(self.height)))?;
        let (head, rest): (Vec<Draw>, Vec<Draw>) = std::mem::take(&mut self.draws)
            .into_iter()
            .partition(|d| d.top() < cut - 0.01);
        self.draws = rest.into_iter().map(|d| d.moved(1., 0., -cut)).collect();
        self.cuts.retain(|c| *c > cut + 0.01);
        for c in &mut self.cuts {
            *c -= cut;
        }
        self.height -= cut;
        Some(Foot {
            draws: head,
            cuts: Vec::new(),
            height: cut,
        })
    }
}

/// Los números de nota de una línea, como posiciones.
fn marks(line: &Line) -> impl Iterator<Item = usize> + '_ {
    line.frags
        .iter()
        .filter_map(|f| f.style.note.as_ref()?.parse::<usize>().ok()?.checked_sub(1))
}

fn compose(doc: &Document, place: &Place, fonts: &mut Fonts) -> Vec<Vec<Draw>> {
    let mut composer = Composer {
        fonts,
        place,
        pages: vec![Vec::new()],
        y: TOP,
        notes: &doc.notes.items,
        cited: HashSet::new(),
        waiting: VecDeque::new(),
        feet: vec![0.],
        footers: vec![Vec::new()],
        cuts: None,
    };
    let all = Context {
        x: MARGIN,
        width: WIDTH,
        color: TEXT,
        tight: false,
    };
    let title = [Span {
        text: doc.title.clone(),
        style: Style::default(),
    }];
    let bold = Style {
        bold: true,
        ..Default::default()
    };
    composer.text(&title, 24., 1.25, &bold, all, Align::Left);
    composer.y += 12.;
    composer.blocks(&doc.blocks, all);
    // Las que solo se citan dentro de otra nota van al pie de la última página, y lo que
    // quede de una nota larga, en páginas propias.
    composer.hold(0., (0..doc.notes.items.len()).collect());
    while !composer.waiting.is_empty() {
        composer.new_page();
    }
    let Composer {
        mut pages, footers, ..
    } = composer;
    for (page, footer) in pages.iter_mut().zip(footers) {
        page.extend(footer);
    }
    pages
}

impl Composer<'_> {
    fn page(&mut self) -> &mut Vec<Draw> {
        self.pages.last_mut().expect("siempre hay una página")
    }

    fn new_page(&mut self) {
        self.pages.push(Vec::new());
        self.feet.push(0.);
        self.footers.push(Vec::new());
        self.y = TOP;
        // Lo que no cupo de las notas de antes sigue aquí, y algo entra siempre.
        self.fill(TOP, true);
    }

    /// Hasta dónde llega el texto en una página: encima de sus notas.
    fn floor(&self, page: usize) -> f32 {
        match self.cuts {
            Some(_) => f32::INFINITY,
            None => BOTTOM - self.feet[page],
        }
    }

    fn bottom(&self) -> f32 {
        self.floor(self.pages.len() - 1)
    }

    /// Como `need`, para una línea de `height` que cita estas notas: pasa de página si no
    /// cabe con el principio de la primera, y les hace sitio al pie.
    fn hold(&mut self, height: f32, marks: Vec<usize>) -> bool {
        let mut new = Vec::new();
        for n in marks {
            if self.cuts.is_none() && n < self.notes.len() && self.cited.insert(n) {
                new.push(self.foot(n));
            }
        }
        let least = match new.first() {
            Some(foot) if self.waiting.is_empty() => {
                let rule = if self.feet.last() == Some(&0.) {
                    FOOT_RULE
                } else {
                    0.
                };
                rule + foot.cuts.first().copied().unwrap_or(foot.height)
            }
            _ => 0.,
        };
        let broke = self.need(height + least);
        if !new.is_empty() {
            self.waiting.extend(new);
            self.fill(self.y + height, false);
        }
        broke
    }

    /// Una nota compuesta aparte, con su número.
    fn foot(&mut self, n: usize) -> Foot {
        let mut inner = Composer {
            fonts: &mut *self.fonts,
            place: self.place,
            pages: vec![Vec::new()],
            y: 0.,
            notes: &[],
            cited: HashSet::new(),
            waiting: VecDeque::new(),
            feet: vec![0.],
            footers: vec![Vec::new()],
            cuts: Some(Vec::new()),
        };
        let cx = Context {
            x: 0.,
            width: WIDTH / FOOT,
            color: TEXT,
            tight: true,
        };
        inner.item(&self.notes[n], Some(n as u64 + 1), 0, cx);
        let height = inner.y * FOOT;
        Foot {
            draws: inner
                .pages
                .into_iter()
                .flatten()
                .map(|d| d.moved(FOOT, MARGIN, 0.))
                .collect(),
            cuts: inner
                .cuts
                .unwrap_or_default()
                .into_iter()
                .map(|c| c * FOOT)
                .filter(|c| *c < height - 0.01)
                .collect(),
            height,
        }
    }

    /// Pone al pie las notas que esperan, en orden, con el texto llegando hasta `used`.
    fn fill(&mut self, used: f32, mut force: bool) {
        let page = self.pages.len() - 1;
        while let Some(foot) = self.waiting.front_mut() {
            let taken = self.feet[page];
            let start = if taken == 0. { FOOT_RULE } else { taken };
            let room = MAX_FOOT.min(BOTTOM - used) - start;
            let Some(piece) = foot.split(room, std::mem::take(&mut force)) else {
                return;
            };
            let footer = &mut self.footers[page];
            if taken == 0. {
                footer.push(Draw::Rect {
                    x: MARGIN,
                    y: BOTTOM - FOOT_RULE + 5.,
                    w: WIDTH / 3.,
                    h: 0.6,
                    color: LINE,
                });
            }
            // Las que ya estaban suben para dejar sitio debajo.
            *footer = std::mem::take(footer)
                .into_iter()
                .map(|d| d.moved(1., 0., -piece.height))
                .collect();
            self.feet[page] = start + piece.height;
            let y = BOTTOM - piece.height;
            footer.extend(piece.draws.into_iter().map(|d| d.moved(1., 0., y)));
            if foot.height > 0.01 {
                return;
            }
            self.waiting.pop_front();
        }
    }

    /// Pasa de página si `height` no cabe, salvo que la página esté vacía.
    fn need(&mut self, height: f32) -> bool {
        let mut broke = false;
        while self.y + height > self.bottom()
            // Una página que empieza con notas de la anterior también puede no bastar.
            && (self.y > TOP + 0.5 || self.feet.last() > Some(&0.) && height < BOTTOM - TOP)
        {
            self.new_page();
            broke = true;
        }
        broke
    }

    fn blocks(&mut self, blocks: &[Block], cx: Context) {
        for (i, block) in blocks.iter().enumerate() {
            let after = if cx.tight { 3. } else { 8. };
            match block {
                Block::Heading(level, line) => {
                    let size = match level {
                        1 => 19.,
                        2 => 16.,
                        3 => 13.5,
                        4 => 12.,
                        _ => BODY,
                    };
                    if i > 0 && self.y > TOP + 0.5 {
                        self.y += size * 0.6;
                    }
                    // Un título no se queda solo al final de la página.
                    self.need(size * 1.3 + BODY * 3.);
                    let style = Style {
                        bold: true,
                        italic: *level >= 6,
                        ..Default::default()
                    };
                    self.text(line, size, 1.3, &style, cx, Align::Left);
                    self.y += 4.;
                }
                Block::Paragraph(line) => {
                    self.text(line, BODY, 1.45, &Style::default(), cx, Align::Left);
                    self.y += after;
                }
                Block::List(list) => {
                    self.list(list, cx);
                    self.y += if cx.tight { 0. } else { 5. };
                }
                Block::Quote(inner) => {
                    let start = (self.pages.len() - 1, self.y);
                    let inside = Context {
                        x: cx.x + 14.,
                        width: cx.width - 14.,
                        color: MUTED,
                        ..cx
                    };
                    self.blocks(inner, inside);
                    let end_y = self.y - after;
                    self.span(start, end_y, None, cx.x, 2.5, LINE);
                }
                Block::Code { text, .. } => self.code(text, cx),
                Block::Figure(figure) => self.figure(figure, cx),
                Block::Math(formula) => {
                    self.formula(formula, cx);
                    self.y += after;
                }
                Block::Table(table) => {
                    self.table(table, cx);
                    self.y += 10.;
                }
                Block::Image(picture) => self.image(&picture.src, &picture.alt, cx),
                Block::Rule => {
                    self.need(20.);
                    let y = self.y + 9.;
                    self.page().push(Draw::Rect {
                        x: cx.x,
                        y,
                        w: cx.width,
                        h: 0.8,
                        color: LINE,
                    });
                    self.y += 20.;
                }
            }
            self.cut();
        }
    }

    /// Por aquí se puede partir una nota al pie.
    fn cut(&mut self) {
        let y = self.y;
        if let Some(cuts) = &mut self.cuts
            && cuts.last().is_none_or(|last| *last < y)
        {
            cuts.push(y);
        }
    }

    /// Un rectángulo que va de `start` a `end_y`, repartido por las páginas que cruza.
    /// Con `under`, se pinta debajo de lo que ya había desde ese dibujo.
    fn span(
        &mut self,
        start: (usize, f32),
        end_y: f32,
        under: Option<usize>,
        x: f32,
        w: f32,
        color: Color,
    ) {
        let last = self.pages.len() - 1;
        let floors: Vec<f32> = (0..=last).map(|page| self.floor(page)).collect();
        for (page, draws) in self.pages.iter_mut().enumerate().skip(start.0) {
            let top = if page == start.0 { start.1 } else { TOP };
            let bottom = if page == last { end_y } else { floors[page] };
            if bottom <= top {
                continue;
            }
            let rect = Draw::Rect {
                x,
                y: top,
                w,
                h: bottom - top,
                color,
            };
            let at = match under {
                Some(at) if page == start.0 => at,
                Some(_) => 0,
                None => draws.len(),
            };
            draws.insert(at.min(draws.len()), rect);
        }
    }

    /// Escribe un texto con sus saltos de línea. Devuelve la línea base de la primera línea.
    fn text(
        &mut self,
        line: &[Span],
        size: f32,
        leading: f32,
        base: &Style,
        cx: Context,
        align: Align,
    ) -> Option<(usize, f32)> {
        let lines = self.wrap(line, size, cx.width, base, false);
        let height = size * leading;
        let mut first = None;
        for line in lines {
            // Como en TeX: una fórmula más alta que el renglón lo separa de sus vecinos en
            // lugar de pisarlos.
            let ascent = (height - size) / 2. + size * 0.8;
            let (above, below) = line
                .frags
                .iter()
                .filter_map(|f| f.style.math.as_ref())
                .map(|f| {
                    let zoom = zoom(size);
                    (
                        f.made.baseline * zoom,
                        (f.made.height - f.made.baseline) * zoom,
                    )
                })
                .fold((0f32, 0f32), |(a, b), (x, y)| (a.max(x), b.max(y)));
            let gap = 1.;
            let extra_above = (above + gap - ascent).max(0.);
            let extra_below = (below + gap - (height - ascent)).max(0.);
            self.hold(height + extra_above + extra_below, marks(&line).collect());
            let baseline = self.y + extra_above + ascent;
            first.get_or_insert((self.pages.len() - 1, baseline));
            self.emit(&line, cx.x, baseline, size, cx.width, align, cx.color, true);
            self.y += height + extra_above + extra_below;
            self.cut();
        }
        first
    }

    /// Reparte el texto en líneas de `width` como mucho. Con `keep`, los espacios cuentan como
    /// letras: así el código conserva su sangría.
    fn wrap(
        &mut self,
        spans: &[Span],
        size: f32,
        width: f32,
        base: &Style,
        keep: bool,
    ) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut line = Line::default();
        let mut word: Vec<Frag> = Vec::new();
        for span in spans {
            let style = Style {
                bold: span.style.bold || base.bold,
                italic: span.style.italic || base.italic,
                code: span.style.code || base.code,
                ..span.style.clone()
            };
            // Una fórmula es una pieza entera, del ancho que le da TeX.
            if let Some(formula) = &style.math {
                let width = formula.made.width * zoom(size);
                push(
                    &mut word,
                    Frag {
                        text: OBJECT.into(),
                        style,
                        width,
                    },
                );
                continue;
            }
            let mut rest = span.text.as_str();
            while !rest.is_empty() {
                let c = rest.chars().next().unwrap_or(' ');
                if c == '\n' {
                    self.place_word(&mut lines, &mut line, &mut word, width, size);
                    lines.push(std::mem::take(&mut line));
                    rest = &rest[1..];
                    continue;
                }
                let blank = c.is_whitespace() && !keep;
                let end = rest
                    .char_indices()
                    .find(|(_, d)| *d == '\n' || (d.is_whitespace() && !keep) != blank)
                    .map_or(rest.len(), |(i, _)| i);
                let piece = &rest[..end];
                rest = &rest[end..];
                if blank {
                    self.place_word(&mut lines, &mut line, &mut word, width, size);
                    if !line.frags.is_empty() {
                        let frag = self.frag(" ", &style, size);
                        line.width += frag.width;
                        push(&mut line.frags, frag);
                    }
                } else {
                    let frag = self.frag(piece, &style, size);
                    push(&mut word, frag);
                }
            }
        }
        self.place_word(&mut lines, &mut line, &mut word, width, size);
        if !line.frags.is_empty() || lines.is_empty() {
            lines.push(line);
        }
        for line in &mut lines {
            trim(line);
        }
        lines
    }

    fn place_word(
        &mut self,
        lines: &mut Vec<Line>,
        line: &mut Line,
        word: &mut Vec<Frag>,
        width: f32,
        size: f32,
    ) {
        if word.is_empty() {
            return;
        }
        let word_width: f32 = word.iter().map(|f| f.width).sum();
        // El margen evita cortar por redondeos: medir la misma frase de otra forma suma
        // un poco distinto.
        if line.width + word_width > width + 0.01
            && line.frags.iter().any(|f| !f.text.trim().is_empty())
        {
            trim(line);
            lines.push(std::mem::take(line));
        }
        for frag in word.drain(..) {
            if line.width + frag.width <= width + 0.01 || frag.style.math.is_some() {
                line.width += frag.width;
                push(&mut line.frags, frag);
                continue;
            }
            // Una palabra más ancha que la línea se corta por cualquier letra.
            let mut piece = String::new();
            let mut piece_width = 0.;
            for grapheme in frag.text.graphemes(true) {
                let w = self.measure(grapheme, &frag.style, size);
                if line.width + piece_width + w > width + 0.01
                    && (line.width > 0. || !piece.is_empty())
                {
                    if !piece.is_empty() {
                        line.width += piece_width;
                        push(
                            &mut line.frags,
                            Frag {
                                text: std::mem::take(&mut piece),
                                style: frag.style.clone(),
                                width: piece_width,
                            },
                        );
                    }
                    lines.push(std::mem::take(line));
                    piece_width = 0.;
                }
                piece.push_str(grapheme);
                piece_width += w;
            }
            if !piece.is_empty() {
                line.width += piece_width;
                push(
                    &mut line.frags,
                    Frag {
                        text: piece,
                        style: frag.style,
                        width: piece_width,
                    },
                );
            }
        }
    }

    fn frag(&mut self, text: &str, style: &Style, size: f32) -> Frag {
        Frag {
            text: text.to_owned(),
            style: style.clone(),
            width: self.measure(text, style, size),
        }
    }

    fn measure(&mut self, text: &str, style: &Style, size: f32) -> f32 {
        let face = face(style);
        let size = size * scale(style);
        text.graphemes(true)
            .map(|g| self.fonts.grapheme(face, g, size).1)
            .sum()
    }

    /// Pinta una línea ya cortada.
    #[allow(clippy::too_many_arguments)]
    fn emit(
        &mut self,
        line: &Line,
        x: f32,
        baseline: f32,
        size: f32,
        width: f32,
        align: Align,
        color: Color,
        backgrounds: bool,
    ) {
        let mut x = match align {
            Align::Left => x,
            Align::Center => x + (width - line.width) / 2.,
            Align::Right => x + width - line.width,
        };
        for frag in &line.frags {
            let style = &frag.style;
            if let Some(formula) = &style.math {
                let zoom = zoom(size);
                self.page().push(Draw::Formula {
                    x,
                    y: baseline - formula.made.baseline * zoom,
                    zoom,
                    formula: formula.clone(),
                    color,
                });
                x += frag.width;
                continue;
            }
            let baseline = baseline - rise(style, size);
            let size = size * scale(style);
            let color = if style.link.is_some() { LINK } else { color };
            if style.code && backgrounds {
                self.page().push(Draw::Rect {
                    x: x - 1.,
                    y: baseline - size * 0.85,
                    w: frag.width + 2.,
                    h: size * 1.15,
                    color: SOFT,
                });
            }
            // Cada tramo con la fuente que tiene sus letras.
            let face = face(style);
            let mut run = String::new();
            let mut run_font = None;
            let mut run_x = x;
            let mut cursor = x;
            for grapheme in frag.text.graphemes(true) {
                let (font, w) = self.fonts.grapheme(face, grapheme, size);
                if run_font.is_some_and(|f| f != font) {
                    let text = std::mem::take(&mut run);
                    self.page().push(Draw::Text {
                        x: run_x,
                        y: baseline,
                        size,
                        font: run_font.unwrap_or(font),
                        text,
                        color,
                    });
                    run_x = cursor;
                }
                run_font = Some(font);
                run.push_str(grapheme);
                cursor += w;
            }
            if let Some(font) = run_font.filter(|_| !run.trim().is_empty()) {
                self.page().push(Draw::Text {
                    x: run_x,
                    y: baseline,
                    size,
                    font,
                    text: run,
                    color,
                });
            }
            if style.strike {
                self.page().push(Draw::Rect {
                    x,
                    y: baseline - size * 0.3,
                    w: frag.width,
                    h: 0.7,
                    color,
                });
            }
            if let Some(uri) = &style.link {
                self.page().push(Draw::Rect {
                    x,
                    y: baseline + 1.5,
                    w: frag.width,
                    h: 0.6,
                    color,
                });
                self.page().push(Draw::Link {
                    x,
                    y: baseline - size * 0.9,
                    w: frag.width,
                    h: size * 1.25,
                    uri: uri.clone(),
                });
            }
            x += frag.width;
        }
    }

    fn list(&mut self, list: &List, cx: Context) {
        let level = ((cx.x - MARGIN).max(0.) / INDENT) as usize;
        for (i, item) in list.items.iter().enumerate() {
            self.item(item, list.start.map(|start| start + i as u64), level, cx);
        }
    }

    /// Un elemento de lista, con su casilla, su número o su viñeta.
    fn item(&mut self, item: &super::doc::Item, number: Option<u64>, level: usize, cx: Context) {
        let inside = Context {
            x: cx.x + INDENT,
            width: cx.width - INDENT,
            tight: true,
            ..cx
        };
        {
            // La marca va en la línea del primer párrafo: los dos pasan juntos de página.
            self.need(BODY * 1.45);
            let page = self.pages.len() - 1;
            let baseline = self.y + (BODY * 1.45 - BODY) / 2. + BODY * 0.8;
            let mark_x = cx.x + 4.;
            match (item.task, number) {
                (Some(done), _) => self.pages[page].push(Draw::Check {
                    x: mark_x - 1.,
                    y: baseline - 8.,
                    done,
                }),
                (None, Some(number)) => {
                    let number = format!("{number}.");
                    let style = Style::default();
                    let w = self.measure(&number, &style, BODY);
                    let span = [Span {
                        text: number,
                        style: style.clone(),
                    }];
                    let line = self.wrap(&span, BODY, w + 1., &style, false);
                    if let Some(line) = line.first() {
                        // Los números se alinean por la derecha, junto al texto.
                        let x = cx.x + INDENT - 5. - w;
                        self.emit(line, x, baseline, BODY, w, Align::Left, cx.color, false);
                    }
                }
                (None, None) => {
                    let bullet = ["•", "◦", "▪"][level % 3];
                    let style = Style::default();
                    let lines = self.wrap(
                        &[Span {
                            text: bullet.into(),
                            style: style.clone(),
                        }],
                        BODY,
                        INDENT,
                        &style,
                        false,
                    );
                    if let Some(line) = lines.first() {
                        self.emit(
                            line,
                            mark_x,
                            baseline,
                            BODY,
                            INDENT,
                            Align::Left,
                            cx.color,
                            false,
                        );
                    }
                }
            }
            if item.blocks.is_empty() {
                self.y += BODY * 1.45;
            }
            self.blocks(&item.blocks, inside);
        }
    }

    fn code(&mut self, text: &str, cx: Context) {
        let size = 9.5;
        let height = size * 1.45;
        let pad = 8.;
        let style = Style {
            code: true,
            ..Default::default()
        };
        self.need(height + 2. * pad);
        let page = self.pages.len() - 1;
        let under = self.pages[page].len();
        let start = (page, self.y);
        self.y += pad;
        for source in text.split('\n') {
            let source = source.strip_suffix('\r').unwrap_or(source);
            let span = [Span {
                text: source.replace('\t', "    "),
                style: Style::default(),
            }];
            // `scale` ya reduce el código: aquí se compensa para que mida `size`.
            let lines = self.wrap(&span, size / 0.9, cx.width - 2. * pad, &style, true);
            for line in lines {
                if self.y + height > self.bottom() - pad && self.y > TOP + 0.5 {
                    self.new_page();
                    self.y += pad;
                }
                let baseline = self.y + (height - size) / 2. + size * 0.8;
                self.emit(
                    &line,
                    cx.x + pad,
                    baseline,
                    size / 0.9,
                    cx.width,
                    Align::Left,
                    cx.color,
                    false,
                );
                self.y += height;
            }
        }
        self.y += pad;
        let end = self.y;
        self.span(start, end, Some(under), cx.x, cx.width, SOFT);
        self.y += 10.;
    }

    fn table(&mut self, table: &Table, cx: Context) {
        let size = 10.;
        let height = size * 1.4;
        let (pad_x, pad_y) = (6., 4.);
        let columns = table.rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        // Cada columna pide lo que ocupa su celda más larga en una sola línea.
        let mut natural = vec![0f32; columns];
        let mut least = vec![0f32; columns];
        for (r, row) in table.rows.iter().enumerate() {
            let base = Style {
                bold: r == 0,
                ..Default::default()
            };
            for (c, cell) in row.iter().enumerate() {
                let line = self.wrap(cell, size, f32::INFINITY, &base, false);
                let width = line.iter().map(|l| l.width).fold(0., f32::max);
                natural[c] = natural[c].max(width + 2. * pad_x);
                // Ninguna columna tan estrecha que corte sus palabras.
                let longest = super::doc::words(cell)
                    .split_whitespace()
                    .map(|w| self.measure(w, &base, size))
                    .fold(0., f32::max);
                least[c] = least[c].max((longest + 2. * pad_x).min(cx.width / 3.));
            }
        }
        let total: f32 = natural.iter().sum();
        let widths: Vec<f32> = if total <= cx.width {
            natural
        } else {
            let spare = (cx.width - least.iter().sum::<f32>()).max(0.);
            let extra: f32 = natural.iter().zip(&least).map(|(n, l)| n - l).sum();
            natural
                .iter()
                .zip(&least)
                .map(|(n, l)| {
                    l + if extra > 0. {
                        (n - l) * spare / extra
                    } else {
                        0.
                    }
                })
                .collect()
        };
        let row_lines = |composer: &mut Self, r: usize| {
            let base = Style {
                bold: r == 0,
                ..Default::default()
            };
            let lines: Vec<Vec<Line>> = (0..columns)
                .map(|c| {
                    let cell = table.rows[r].get(c).map_or(&[][..], Vec::as_slice);
                    composer.wrap(cell, size, widths[c] - 2. * pad_x, &base, false)
                })
                .collect();
            let tall = lines.iter().map(Vec::len).max().unwrap_or(1) as f32;
            (lines, tall * height + 2. * pad_y)
        };
        let header = row_lines(self, 0);
        for r in 0..table.rows.len() {
            let (lines, row_height) = if r == 0 {
                (
                    header
                        .0
                        .iter()
                        .map(|c| c.iter().map(copy).collect())
                        .collect(),
                    header.1,
                )
            } else {
                row_lines(self, r)
            };
            let cited = lines.iter().flatten().flat_map(marks).collect();
            let broke = self.hold(row_height, cited);
            // La cabecera se repite al principio de cada página.
            if broke && r > 0 {
                let again = header
                    .0
                    .iter()
                    .map(|c| c.iter().map(copy).collect())
                    .collect();
                self.row(
                    again,
                    header.1,
                    true,
                    &widths,
                    table,
                    cx,
                    size,
                    height,
                    (pad_x, pad_y),
                );
            }
            self.row(
                lines,
                row_height,
                r == 0,
                &widths,
                table,
                cx,
                size,
                height,
                (pad_x, pad_y),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        cells: Vec<Vec<Line>>,
        row_height: f32,
        head: bool,
        widths: &[f32],
        table: &Table,
        cx: Context,
        size: f32,
        height: f32,
        (pad_x, pad_y): (f32, f32),
    ) {
        let total: f32 = widths.iter().sum();
        if head {
            let y = self.y;
            self.page().push(Draw::Rect {
                x: cx.x,
                y,
                w: total,
                h: row_height,
                color: SOFT,
            });
        }
        let mut x = cx.x;
        for (c, lines) in cells.iter().enumerate() {
            let align = table.aligns.get(c).copied().unwrap_or_default();
            for (n, line) in lines.iter().enumerate() {
                let baseline =
                    self.y + pad_y + n as f32 * height + (height - size) / 2. + size * 0.8;
                let inner = widths[c] - 2. * pad_x;
                self.emit(
                    line,
                    x + pad_x,
                    baseline,
                    size,
                    inner,
                    align,
                    cx.color,
                    true,
                );
            }
            x += widths[c];
        }
        // Bordes: arriba de la fila, abajo, y entre columnas.
        let y = self.y;
        let thin = 0.6;
        for edge in [y, y + row_height] {
            self.page().push(Draw::Rect {
                x: cx.x,
                y: edge - thin / 2.,
                w: total,
                h: thin,
                color: LINE,
            });
        }
        let mut x = cx.x;
        for width in std::iter::once(0.).chain(widths.iter().copied()) {
            x += width;
            self.page().push(Draw::Rect {
                x: x - thin / 2.,
                y,
                w: thin,
                h: row_height,
                color: LINE,
            });
        }
        self.y += row_height;
    }

    /// El gráfico de una tabla, con las mismas piezas que en pantalla.
    /// Un gráfico o diagrama, con las mismas piezas que en pantalla. La escena se compone
    /// en píxeles y se pasa a puntos; si no cabe en una página, se reduce.
    fn figure(&mut self, figure: &super::doc::Figure, cx: Context) {
        use crate::scene::{Anchor, Shape, color};
        let mut scene = figure.scene(cx.width / 0.75).scaled(0.75);
        if scene.height > BOTTOM - TOP {
            let factor = (BOTTOM - TOP) / scene.height;
            scene = scene.scaled(factor);
        }
        let height = scene.height;
        self.need(height);
        // Los diagramas estrechos, centrados.
        let left = cx.x + ((cx.width - scene.width) / 2.).max(0.);
        let top = self.y;
        let paint = |p| color(p, false);
        for shape in &scene.shapes {
            let moved = |points: &[(f32, f32)]| {
                points
                    .iter()
                    .map(|(x, y)| (left + x, top + y))
                    .collect::<Vec<_>>()
            };
            match shape {
                // Esquinas redondeadas: cada una, un cuarto de círculo en tramos.
                Shape::Rect {
                    x,
                    y,
                    w,
                    h,
                    radius,
                    paint: p,
                } if *radius > 0.5 => {
                    let r = radius.min(w / 2.).min(h / 2.);
                    let (x0, y0) = (left + x, top + y);
                    let corners = [
                        (x0 + w - r, y0 + r, -0.25f32),
                        (x0 + w - r, y0 + h - r, 0.),
                        (x0 + r, y0 + h - r, 0.25),
                        (x0 + r, y0 + r, 0.5),
                    ];
                    let points = corners
                        .iter()
                        .flat_map(|&(cx, cy, start)| {
                            (0..=6).map(move |k| {
                                let a = (start + k as f32 / 24.) * std::f32::consts::TAU;
                                (cx + r * a.cos(), cy + r * a.sin())
                            })
                        })
                        .collect();
                    self.page().push(Draw::Path {
                        points,
                        fill: Some((paint(*p), 1.)),
                        stroke: None,
                    })
                }
                Shape::Rect {
                    x,
                    y,
                    w,
                    h,
                    paint: p,
                    ..
                } => self.page().push(Draw::Rect {
                    x: left + x,
                    y: top + y,
                    w: *w,
                    h: *h,
                    color: paint(*p),
                }),
                Shape::Line {
                    points,
                    width,
                    paint: p,
                } => self.page().push(Draw::Path {
                    points: moved(points),
                    fill: None,
                    stroke: Some((paint(*p), *width)),
                }),
                Shape::Polygon {
                    points,
                    paint: p,
                    opacity,
                } => self.page().push(Draw::Path {
                    points: moved(points),
                    fill: Some((paint(*p), *opacity)),
                    stroke: None,
                }),
                Shape::Text {
                    x,
                    y,
                    text,
                    size,
                    anchor,
                    paint: p,
                    bold,
                } => {
                    let style = Style {
                        bold: *bold,
                        ..Default::default()
                    };
                    let size = *size;
                    let span = [Span {
                        text: text.clone(),
                        style: style.clone(),
                    }];
                    let lines = self.wrap(&span, size, f32::INFINITY, &style, false);
                    let Some(line) = lines.first() else { continue };
                    let x = left + x
                        - match anchor {
                            Anchor::Start => 0.,
                            Anchor::Middle => line.width / 2.,
                            Anchor::End => line.width,
                        };
                    self.emit(
                        line,
                        x,
                        top + y,
                        size,
                        line.width,
                        Align::Left,
                        paint(*p),
                        false,
                    );
                }
            }
        }
        self.y += height + 10.;
    }

    /// Fórmula de bloque, centrada y a la medida del texto; si no cabe, se reduce.
    fn formula(&mut self, formula: &Rc<Formula>, cx: Context) {
        let made = &formula.made;
        let mut zoom = zoom(BODY);
        if made.width * zoom > cx.width {
            zoom = cx.width / made.width;
        }
        let (width, height) = (made.width * zoom, made.height * zoom);
        self.need(height + 8.);
        self.y += 4.;
        let (x, y) = (cx.x + (cx.width - width) / 2., self.y);
        self.page().push(Draw::Formula {
            x,
            y,
            zoom,
            formula: formula.clone(),
            color: cx.color,
        });
        self.y += height + 4.;
    }

    fn image(&mut self, src: &str, alt: &str, cx: Context) {
        // Solo se lee para saber su tamaño; al escribir el PDF se vuelve a leer y se suelta.
        let found = self
            .place
            .read(src)
            .filter(|p| p.kind != Kind::Svg)
            .map(|p| p.size);
        let Some((w, h)) = found else {
            let shown = if alt.is_empty() { src } else { alt };
            let line = [Span {
                text: format!("Imagen: {shown}"),
                style: Style {
                    italic: true,
                    ..Default::default()
                },
            }];
            self.text(
                &line,
                BODY,
                1.45,
                &Style::default(),
                Context { color: MUTED, ..cx },
                Align::Left,
            );
            self.y += 8.;
            return;
        };
        // A 96 puntos por pulgada, sin pasar del ancho ni de media página.
        let mut width = w.max(1) as f32 * 0.75;
        let mut height = h.max(1) as f32 * 0.75;
        let fit = (cx.width / width)
            .min((BOTTOM - TOP) * 0.6 / height)
            .min(1.);
        width *= fit;
        height *= fit;
        self.need(height);
        let y = self.y;
        self.page().push(Draw::Image {
            x: cx.x,
            y,
            w: width,
            h: height,
            src: src.to_owned(),
        });
        self.y += height + 10.;
    }
}

fn copy(line: &Line) -> Line {
    Line {
        frags: line.frags.clone(),
        width: line.width,
    }
}

/// Lo que ocupa el sitio de una fórmula en el texto de una línea.
const OBJECT: &str = "\u{fffc}";

/// Cuánto se agranda una fórmula, compuesta a `math::SIZE`, para un texto de `size`.
fn zoom(size: f32) -> f32 {
    size * crate::math::MATCH / crate::math::SIZE as f32
}

/// Pinta los trazos de una fórmula, ya pasada a árbol, movidos y agrandados con `place`.
fn draw_formula(
    surface: &mut krilla::surface::Surface,
    group: &resvg::usvg::Group,
    place: resvg::tiny_skia::Transform,
) {
    use resvg::{tiny_skia::PathSegment, usvg};
    for node in group.children() {
        match node {
            usvg::Node::Group(group) => draw_formula(surface, group, place),
            usvg::Node::Path(path) => {
                let Some(paint) = path.fill() else { continue };
                let usvg::Paint::Color(c) = paint.paint() else {
                    continue;
                };
                let moved = path.abs_transform().post_concat(place);
                let at = |mut p: resvg::tiny_skia::Point| {
                    moved.map_point(&mut p);
                    (p.x, p.y)
                };
                let mut out = PathBuilder::new();
                for segment in path.data().segments() {
                    match segment {
                        PathSegment::MoveTo(p) => {
                            let (x, y) = at(p);
                            out.move_to(x, y);
                        }
                        PathSegment::LineTo(p) => {
                            let (x, y) = at(p);
                            out.line_to(x, y);
                        }
                        PathSegment::QuadTo(a, b) => {
                            let ((ax, ay), (bx, by)) = (at(a), at(b));
                            out.quad_to(ax, ay, bx, by);
                        }
                        PathSegment::CubicTo(a, b, c) => {
                            let ((ax, ay), (bx, by), (cx, cy)) = (at(a), at(b), at(c));
                            out.cubic_to(ax, ay, bx, by, cx, cy);
                        }
                        PathSegment::Close => out.close(),
                    }
                }
                let Some(out) = out.finish() else { continue };
                surface.set_stroke(None);
                surface.set_fill(Some(Fill {
                    paint: rgb::Color::new(c.red, c.green, c.blue).into(),
                    opacity: NormalizedF32::new(paint.opacity().get())
                        .unwrap_or(NormalizedF32::ONE),
                    rule: match paint.rule() {
                        usvg::FillRule::EvenOdd => krilla::paint::FillRule::EvenOdd,
                        usvg::FillRule::NonZero => krilla::paint::FillRule::NonZero,
                    },
                }));
                surface.draw_path(&out);
            }
            _ => {}
        }
    }
}

/// Junta el tramo con el anterior si tiene el mismo formato. Las fórmulas, nunca.
fn push(frags: &mut Vec<Frag>, frag: Frag) {
    match frags.last_mut() {
        Some(last) if last.style == frag.style && frag.style.math.is_none() => {
            last.text.push_str(&frag.text);
            last.width += frag.width;
        }
        _ => frags.push(frag),
    }
}

/// Quita los espacios del final de la línea.
fn trim(line: &mut Line) {
    while let Some(last) = line.frags.last_mut() {
        let kept = last.text.trim_end().len();
        if kept == last.text.len() {
            break;
        }
        let cut = last.text.len() - kept;
        // Un espacio mide lo mismo en todo el tramo: se resta en proporción.
        let share = last.width * cut as f32 / last.text.len().max(1) as f32;
        last.text.truncate(kept);
        last.width -= share;
        line.width -= share;
        if last.text.is_empty() {
            line.frags.pop();
        } else {
            break;
        }
    }
}

// --- Escritura -------------------------------------------------------------------------

fn color(c: Color) -> rgb::Color {
    rgb::Color::new(c.0, c.1, c.2)
}

fn fill(c: Color) -> Option<Fill> {
    Some(Fill {
        paint: color(c).into(),
        opacity: NormalizedF32::ONE,
        rule: Default::default(),
    })
}

fn render(
    doc: &Document,
    pages: &[Vec<Draw>],
    fonts: &Fonts,
    place: &Place,
) -> Result<Vec<u8>, String> {
    let mut document = krilla::Document::new();
    document.set_metadata(
        Metadata::new()
            .title(doc.title.clone())
            .language("es".into())
            .creator("Drasil".into()),
    );
    let mut cache: HashMap<usize, Font> = HashMap::new();
    let settings = PageSettings::from_wh(PAGE.0, PAGE.1).ok_or("Tamaño de página no válido.")?;
    for draws in pages {
        let mut page = document.start_page_with(settings.clone());
        let mut links = Vec::new();
        let mut surface = page.surface();
        for draw in draws {
            match draw {
                Draw::Text {
                    x,
                    y,
                    size,
                    font,
                    text,
                    color: c,
                } => {
                    let loaded = match cache.get(font) {
                        Some(found) => found.clone(),
                        None => {
                            let (data, index, _) = &fonts.loaded[*font];
                            let Some(made) = Font::new(data.clone().into(), *index) else {
                                continue;
                            };
                            cache.insert(*font, made.clone());
                            made
                        }
                    };
                    surface.set_fill(fill(*c));
                    surface.draw_text(
                        Point::from_xy(*x, *y),
                        loaded,
                        *size,
                        text,
                        false,
                        TextDirection::Auto,
                    );
                }
                Draw::Rect {
                    x,
                    y,
                    w,
                    h,
                    color: c,
                } => {
                    let Some(rect) = Rect::from_xywh(*x, *y, w.max(0.01), h.max(0.01)) else {
                        continue;
                    };
                    let mut path = PathBuilder::new();
                    path.push_rect(rect);
                    if let Some(path) = path.finish() {
                        surface.set_fill(fill(*c));
                        surface.draw_path(&path);
                    }
                }
                Draw::Check { x, y, done } => {
                    let side = 8.;
                    let Some(rect) = Rect::from_xywh(*x, *y, side, side) else {
                        continue;
                    };
                    let mut path = PathBuilder::new();
                    path.push_rect(rect);
                    surface.set_fill(if *done { fill(LINK) } else { None });
                    surface.set_stroke(Some(Stroke {
                        paint: color(if *done { LINK } else { MUTED }).into(),
                        width: 0.8,
                        ..Default::default()
                    }));
                    if let Some(path) = path.finish() {
                        surface.draw_path(&path);
                    }
                    if *done {
                        let mut tick = PathBuilder::new();
                        tick.move_to(x + 1.8, y + 4.2);
                        tick.line_to(x + 3.4, y + 5.8);
                        tick.line_to(x + 6.3, y + 2.4);
                        surface.set_fill(None);
                        surface.set_stroke(Some(Stroke {
                            paint: color((255, 255, 255)).into(),
                            width: 1.2,
                            ..Default::default()
                        }));
                        if let Some(tick) = tick.finish() {
                            surface.draw_path(&tick);
                        }
                    }
                    surface.set_stroke(None);
                }
                Draw::Image { x, y, w, h, src } => {
                    // Se lee ahora y se suelta al terminar esta imagen.
                    let Some(found) = place.read(src) else {
                        continue;
                    };
                    let data: krilla::Data = found.bytes.into();
                    let image = match found.kind {
                        Kind::Png => Image::from_png(data, true),
                        Kind::Jpeg => Image::from_jpeg(data, true),
                        Kind::Gif => Image::from_gif(data, true),
                        Kind::Webp => Image::from_webp(data, true),
                        Kind::Svg => continue,
                    };
                    let (Ok(image), Some(size)) = (image, Size::from_wh(*w, *h)) else {
                        continue;
                    };
                    surface.push_transform(&Transform::from_translate(*x, *y));
                    surface.draw_image(image, size);
                    surface.pop();
                }
                Draw::Path {
                    points,
                    fill: inside,
                    stroke,
                } => {
                    let mut path = PathBuilder::new();
                    for (n, (x, y)) in points.iter().enumerate() {
                        if n == 0 {
                            path.move_to(*x, *y);
                        } else {
                            path.line_to(*x, *y);
                        }
                    }
                    if inside.is_some() {
                        path.close();
                    }
                    let Some(path) = path.finish() else { continue };
                    surface.set_fill(inside.map(|(c, opacity)| Fill {
                        paint: color(c).into(),
                        opacity:
                            NormalizedF32::new(opacity.clamp(0., 1.)).unwrap_or(NormalizedF32::ONE),
                        rule: Default::default(),
                    }));
                    surface.set_stroke(stroke.map(|(c, width)| Stroke {
                        paint: color(c).into(),
                        width,
                        line_join: krilla::paint::LineJoin::Round,
                        line_cap: krilla::paint::LineCap::Round,
                        ..Default::default()
                    }));
                    surface.draw_path(&path);
                    surface.set_stroke(None);
                }
                Draw::Formula {
                    x,
                    y,
                    zoom,
                    formula,
                    color: c,
                } => {
                    let ink = format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2);
                    let svg = formula.made.svg.replace(super::doc::INK_SVG, &ink);
                    if let Ok(tree) = resvg::usvg::Tree::from_str(&svg, &Default::default()) {
                        // El SVG mide en puntos y `usvg` lo lee en píxeles: se deshace.
                        let zoom = zoom * formula.made.width / tree.size().width().max(0.01);
                        let place =
                            resvg::tiny_skia::Transform::from_row(zoom, 0., 0., zoom, *x, *y);
                        draw_formula(&mut surface, tree.root(), place);
                    }
                }
                Draw::Link { x, y, w, h, uri } => {
                    if let Some(rect) = Rect::from_xywh(*x, *y, *w, *h) {
                        links.push((rect, uri.clone()));
                    }
                }
            }
        }
        surface.finish();
        for (rect, uri) in links {
            let target = Target::Action(Action::Link(LinkAction::new(uri)));
            page.add_annotation(Annotation::new_link(
                LinkAnnotation::new(rect, target),
                None,
            ));
        }
        page.finish();
    }
    document
        .finish()
        .map_err(|e| format!("No se pudo componer el PDF: {e:?}"))
}

#[cfg(test)]
mod tests {
    use super::super::doc::parse;
    use super::*;

    fn place() -> Place {
        Place {
            note: "/no/existe/Nota.md".into(),
            root: "/no/existe".into(),
        }
    }

    /// Sin fuentes en el equipo no hay PDF que probar.
    fn fonts() -> Option<Fonts> {
        Fonts::system().ok()
    }

    fn texts(pages: &[Vec<Draw>]) -> Vec<(usize, String)> {
        let mut out = Vec::new();
        for (n, page) in pages.iter().enumerate() {
            for draw in page {
                if let Draw::Text { text, .. } = draw {
                    out.push((n, text.clone()));
                }
            }
        }
        out
    }

    #[test]
    fn footnote_numbers_are_raised_and_notes_go_last() {
        let Some(mut fonts) = fonts() else { return };
        let pages = compose(
            &parse("N", "Dato[^1] final.\n\n[^1]: La fuente.\n"),
            &place(),
            &mut fonts,
        );
        let draws: Vec<_> = pages.iter().flatten().collect();
        let (mut word, mut mark) = (None, None);
        for draw in &draws {
            if let Draw::Text { text, y, size, .. } = draw {
                match text.trim() {
                    "Dato" => word = Some((*y, *size)),
                    "1" if mark.is_none() => mark = Some((*y, *size)),
                    _ => {}
                }
            }
        }
        let ((word_y, word_size), (mark_y, mark_size)) = (word.unwrap(), mark.unwrap());
        assert!(mark_y < word_y && mark_size < word_size);
        let all = texts(&pages);
        let last = all.last().map(|(_, t)| t.as_str());
        assert_eq!(last, Some("La fuente."));
    }

    #[test]
    fn each_footnote_goes_at_the_foot_of_the_page_that_cites_it() {
        let Some(mut fonts) = fonts() else { return };
        let mut note = String::new();
        for i in 1..=90 {
            note.push_str(&format!("Párrafo {i} con su dato[^{i}] y algo más.\n\n"));
        }
        note.push_str("| a |\n|---|\n| celda[^t] |\n\n");
        for i in 1..=90 {
            note.push_str(&format!("[^{i}]: Fuente número {i}.\n"));
        }
        note.push_str("[^t]: Fuente de la tabla.\n");
        let pages = compose(&parse("N", &note), &place(), &mut fonts);
        assert!(pages.len() > 2);
        for (n, page) in pages.iter().enumerate() {
            let mut body: f32 = 0.;
            let mut foot = f32::INFINITY;
            let mut last = 0.;
            for draw in page {
                let Draw::Text { text, y, size, .. } = draw else {
                    continue;
                };
                assert!(*y < BOTTOM + 2., "página {n}: {text} en {y}");
                if text.starts_with("Fuente") {
                    assert!(*y > last, "en orden");
                    last = *y;
                    foot = foot.min(*y - size);
                    // En la misma página que su cita.
                    if let Some(i) = text.strip_prefix("Fuente número ") {
                        let cited = format!("Párrafo {} con su dato", i.trim_end_matches('.'));
                        assert!(
                            page.iter()
                                .any(|d| matches!(d, Draw::Text { text, .. } if *text == cited)),
                            "{cited}"
                        );
                    }
                } else if text.starts_with("Párrafo") || text == "celda" {
                    body = body.max(*y);
                }
            }
            assert!(body < foot, "página {n}: el texto pisa las notas");
        }
        let all = texts(&pages);
        assert_eq!(
            all.iter().filter(|(_, t)| t.starts_with("Fuente")).count(),
            91
        );
    }

    #[test]
    fn a_huge_footnote_goes_on_in_the_next_pages() {
        let Some(mut fonts) = fonts() else { return };
        let lines: Vec<String> = (0..150).map(|i| format!("    Renglón {i}.")).collect();
        let note = format!(
            "Dato[^1] y otro[^2].\n\n{}\n[^1]: Empieza.\n\n{}\n\n[^2]: La segunda, que cita otra[^3].\n[^3]: La tercera.\n",
            "Texto que sigue.\n\n".repeat(20),
            lines.join("\n\n"),
        );
        let pages = compose(&parse("N", &note), &place(), &mut fonts);
        let all = texts(&pages);
        let found: Vec<_> = all
            .iter()
            .filter(|(_, t)| t.starts_with("Renglón"))
            .map(|(_, t)| t.clone())
            .collect();
        let wanted: Vec<_> = (0..150).map(|i| format!("Renglón {i}.")).collect();
        assert_eq!(found, wanted);
        let at = |start: &str| all.iter().find(|(_, t)| t.starts_with(start)).unwrap().0;
        assert_eq!(at("Empieza"), 0);
        assert!(at("La segunda") >= at("Renglón 149") && at("La tercera") >= at("La segunda"));
        for page in &pages {
            for draw in page {
                if let Draw::Text { y, .. } = draw {
                    assert!(*y > TOP - 1. && *y < BOTTOM + 2., "{y}");
                }
            }
        }
    }

    #[test]
    fn long_notes_flow_onto_new_pages() {
        let Some(mut fonts) = fonts() else { return };
        let note: String = (0..120)
            .map(|i| format!("Párrafo {i} con algo de texto.\n\n"))
            .collect();
        let pages = compose(&parse("Larga", &note), &place(), &mut fonts);
        assert!(pages.len() > 2);
        // Nada se sale de la página.
        for page in &pages {
            for draw in page {
                if let Draw::Text { y, .. } = draw {
                    assert!(*y > TOP && *y < BOTTOM + 2., "{y}");
                }
            }
        }
        let all = texts(&pages);
        assert!(
            all.iter()
                .any(|(_, t)| t == "Párrafo 119 con algo de texto.")
        );
    }

    #[test]
    fn lines_never_pass_the_margin() {
        let Some(mut fonts) = fonts() else { return };
        let word = "supercalifragilisticoespialidoso".repeat(4);
        let note = format!(
            "Una frase normal y luego {word} y fin.\n\n| a | b |\n|---|---|\n| {word} | x |\n"
        );
        let pages = compose(&parse("T", &note), &place(), &mut fonts);
        let mut composer = Composer {
            fonts: &mut fonts,
            place: &place(),
            pages: Vec::new(),
            y: TOP,
            notes: &[],
            cited: Default::default(),
            waiting: Default::default(),
            feet: Vec::new(),
            footers: Vec::new(),
            cuts: None,
        };
        for page in &pages {
            for draw in page {
                if let Draw::Text {
                    x,
                    text,
                    size,
                    font,
                    ..
                } = draw
                {
                    let _ = font;
                    let width = composer.measure(text, &Style::default(), *size);
                    assert!(x + width <= MARGIN + WIDTH + 1., "{text}");
                }
            }
        }
    }

    #[test]
    fn accents_and_emoji_use_fonts_that_have_them() {
        let Some(mut fonts) = fonts() else { return };
        let regular = Face::Sans {
            bold: false,
            italic: false,
        };
        for c in ['á', 'ñ', '¿', '€'] {
            let font = fonts.pick(regular, c);
            assert!(fonts.advance(font, c).is_some(), "{c}");
        }
        let emoji = fonts.pick(regular, '😀');
        // En un equipo sin emojis se ve un recuadro, pero no falla. Si la fuente principal ya
        // trae el emoji (como en los equipos de CI), es la que corresponde usar: solo hace
        // falta una de emojis cuando la principal no lo tiene.
        if emoji != fonts.primary[&regular] {
            assert!(fonts.advance(fonts.primary[&regular], '😀').is_none());
        }
        let pdf = write(
            &parse("Ñandú 😀", "Tildes: áéíóú ü ñ ¿? ¡! — 😀🌳\n"),
            &place(),
        )
        .unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }
}

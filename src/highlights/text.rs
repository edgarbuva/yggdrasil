//! El texto de una página con el sitio de cada letra: es lo que permite saber qué dice un
//! subrayado, que en el archivo solo es un recuadro de color.
use super::objects::{Dict, File, Lexer, Obj};
use std::{collections::HashMap, rc::Rc};

/// Letras de una página como mucho. Una llena de texto ronda las seis mil.
const MAX_LETTERS: usize = 200_000;
const MAX_FORMS: usize = 6;

/// a b c d e f, como en el archivo.
pub type Matrix = [f64; 6];
pub const SAME: Matrix = [1., 0., 0., 1., 0., 0.];

pub fn times(a: Matrix, b: Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn point(m: Matrix, x: f64, y: f64) -> (f64, f64) {
    (x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5])
}

#[derive(Clone, Debug)]
pub struct Letter {
    pub text: String,
    /// Principio y fin sobre su renglón, y el centro de la letra.
    pub start: (f64, f64),
    pub end: (f64, f64),
    pub middle: (f64, f64),
    pub size: f64,
}

/// Lo que mide cada letra, del espacio a «~», en las fuentes que todo lector de PDF trae. Los
/// PDF antiguos las usan sin decir sus medidas.
const STANDARD: [[u16; 95]; 6] = [
    // Helvetica.
    [
        278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556,
        556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722,
        722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722,
        667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556,
        556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500,
        500, 334, 260, 334, 584,
    ],
    // Helvetica negrita.
    [
        278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556,
        556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722,
        722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722,
        667, 944, 667, 667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611,
        611, 278, 278, 556, 278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556,
        500, 389, 280, 389, 584,
    ],
    // Times.
    [
        250, 333, 408, 500, 500, 833, 778, 180, 333, 333, 500, 564, 250, 333, 250, 278, 500, 500,
        500, 500, 500, 500, 500, 500, 500, 500, 278, 278, 564, 564, 564, 444, 921, 722, 667, 667,
        722, 611, 556, 722, 722, 333, 389, 722, 611, 889, 722, 722, 556, 722, 667, 556, 611, 722,
        722, 944, 722, 722, 611, 333, 278, 333, 469, 500, 333, 444, 500, 444, 500, 444, 333, 500,
        500, 278, 278, 500, 278, 778, 500, 500, 500, 500, 333, 389, 278, 500, 500, 722, 500, 500,
        444, 480, 200, 480, 541,
    ],
    // Times negrita.
    [
        250, 333, 555, 500, 500, 1000, 833, 278, 333, 333, 500, 570, 250, 333, 250, 278, 500, 500,
        500, 500, 500, 500, 500, 500, 500, 500, 333, 333, 570, 570, 570, 500, 930, 722, 667, 722,
        722, 667, 611, 778, 778, 389, 500, 778, 667, 944, 722, 778, 611, 778, 722, 556, 667, 722,
        722, 1000, 722, 722, 667, 333, 278, 333, 581, 500, 333, 500, 556, 444, 556, 444, 333, 500,
        556, 278, 333, 556, 278, 833, 556, 500, 556, 556, 444, 389, 333, 556, 500, 722, 500, 500,
        444, 394, 220, 394, 520,
    ],
    // Times cursiva.
    [
        250, 333, 420, 500, 500, 833, 778, 214, 333, 333, 500, 675, 250, 333, 250, 278, 500, 500,
        500, 500, 500, 500, 500, 500, 500, 500, 333, 333, 675, 675, 675, 500, 920, 611, 611, 667,
        722, 611, 611, 722, 722, 333, 444, 667, 556, 833, 667, 722, 611, 722, 611, 500, 556, 722,
        611, 833, 611, 556, 556, 389, 278, 389, 422, 500, 333, 500, 500, 444, 500, 444, 278, 500,
        500, 278, 278, 444, 278, 722, 500, 500, 500, 500, 389, 389, 278, 500, 444, 667, 444, 444,
        389, 400, 275, 400, 541,
    ],
    // Times negrita cursiva.
    [
        250, 389, 555, 500, 500, 833, 778, 278, 333, 333, 500, 570, 250, 333, 250, 278, 500, 500,
        500, 500, 500, 500, 500, 500, 500, 500, 333, 333, 570, 570, 570, 500, 832, 667, 667, 667,
        722, 667, 667, 722, 778, 389, 500, 667, 611, 889, 722, 722, 611, 722, 667, 556, 611, 722,
        667, 889, 667, 611, 611, 333, 278, 333, 570, 500, 333, 500, 500, 444, 500, 444, 333, 500,
        556, 278, 278, 500, 278, 778, 556, 500, 500, 500, 389, 389, 278, 556, 444, 667, 500, 444,
        389, 348, 220, 348, 570,
    ],
];

/// Las medidas de una fuente estándar por su nombre: `Helvetica-Bold`, `ABCDEF+TimesNewRoman`.
fn standard(name: &str) -> Option<&'static [u16; 95]> {
    let bold = name.contains("Bold");
    let slanted = name.contains("Italic") || name.contains("Oblique");
    let at = if name.contains("Helvetica") || name.contains("Arial") {
        usize::from(bold)
    } else if name.contains("Times") {
        2 + usize::from(bold) + 2 * usize::from(slanted)
    } else {
        return None;
    };
    STANDARD.get(at)
}

/// La letra sin su tilde: en estas fuentes miden lo mismo.
fn plain(letter: char) -> char {
    match letter {
        'À'..='Å' => 'A',
        'Ç' => 'C',
        'È'..='Ë' => 'E',
        'Ì'..='Ï' => 'I',
        'Ñ' => 'N',
        'Ò'..='Ö' => 'O',
        'Ù'..='Ü' => 'U',
        'à'..='å' => 'a',
        'ç' => 'c',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ñ' => 'n',
        'ò'..='ö' => 'o',
        'ù'..='ü' => 'u',
        '¡' => '!',
        '¿' => '?',
        other => other,
    }
}

struct Font {
    /// Bytes de cada código: 1, o 2 en las fuentes compuestas.
    wide: bool,
    widths: HashMap<u32, f64>,
    usual: f64,
    /// Lo que mide una unidad de ancho.
    unit: f64,
    map: HashMap<u32, String>,
    names: Vec<char>,
}

#[derive(Clone)]
struct State {
    ctm: Matrix,
    font: Option<Rc<Font>>,
    size: f64,
    spacing: f64,
    words: f64,
    scale: f64,
    leading: f64,
    rise: f64,
}

pub fn letters(file: &File, page: &Dict, resources: &Obj) -> Vec<Letter> {
    let mut content = Vec::new();
    let parts = match page.get("Contents") {
        Some(one) => match file.get(one) {
            Obj::Arr(all) => all,
            _ => vec![one.clone()],
        },
        None => return Vec::new(),
    };
    for part in parts {
        content.extend(file.bytes(&file.get(&part)).unwrap_or_default());
        content.push(b'\n');
    }
    let mut out = Vec::new();
    let state = State {
        ctm: SAME,
        font: None,
        size: 1.,
        spacing: 0.,
        words: 0.,
        scale: 1.,
        leading: 0.,
        rise: 0.,
    };
    draw(file, &content, resources, state, 0, &mut out);
    out
}

fn draw(
    file: &File,
    content: &[u8],
    resources: &Obj,
    mut state: State,
    deep: usize,
    out: &mut Vec<Letter>,
) {
    let mut lexer = Lexer::new(content, 0);
    let mut fonts: HashMap<String, Rc<Font>> = HashMap::new();
    let mut stack: Vec<State> = Vec::new();
    let mut args: Vec<Obj> = Vec::new();
    let (mut text, mut line) = (SAME, SAME);
    while let Some(next) = lexer.next() {
        let Obj::Word(word) = next else {
            if args.len() < 64 {
                args.push(next);
            }
            continue;
        };
        if out.len() >= MAX_LETTERS {
            return;
        }
        let n = |i: usize| args.get(i).and_then(Obj::num).unwrap_or(0.);
        let matrix = || [n(0), n(1), n(2), n(3), n(4), n(5)];
        match word.as_slice() {
            b"q" if stack.len() < 256 => stack.push(state.clone()),
            b"Q" => {
                if let Some(old) = stack.pop() {
                    state = old;
                }
            }
            b"cm" => state.ctm = times(matrix(), state.ctm),
            b"BT" => (text, line) = (SAME, SAME),
            b"Tm" => (text, line) = (matrix(), matrix()),
            b"Td" | b"TD" => {
                if word == b"TD" {
                    state.leading = -n(1);
                }
                line = times([1., 0., 0., 1., n(0), n(1)], line);
                text = line;
            }
            b"T*" => {
                line = times([1., 0., 0., 1., 0., -state.leading], line);
                text = line;
            }
            b"TL" => state.leading = n(0),
            b"Tc" => state.spacing = n(0),
            b"Tw" => state.words = n(0),
            b"Tz" => state.scale = n(0) / 100.,
            b"Ts" => state.rise = n(0),
            b"Tf" => {
                state.size = n(1);
                let name = args.first().and_then(Obj::name).unwrap_or_default();
                if !fonts.contains_key(name) {
                    let all = resources.dict().map(|d| file.at(d, "Font"));
                    let found = all.as_ref().and_then(Obj::dict).map(|d| file.at(d, name));
                    let font = Font::read(file, found.as_ref().and_then(Obj::dict));
                    fonts.insert(name.to_owned(), Rc::new(font));
                }
                state.font = fonts.get(name).cloned();
            }
            b"Tj" => show(&state, &mut text, args.last(), out),
            b"'" | b"\"" => {
                if word == b"\"" {
                    (state.words, state.spacing) = (n(0), n(1));
                }
                line = times([1., 0., 0., 1., 0., -state.leading], line);
                text = line;
                show(&state, &mut text, args.last(), out);
            }
            b"TJ" => {
                for item in args.last().map(Obj::list).unwrap_or_default() {
                    match item {
                        Obj::Num(back) => {
                            let x = -back / 1000. * state.size * state.scale;
                            text = times([1., 0., 0., 1., x, 0.], text);
                        }
                        item => show(&state, &mut text, Some(item), out),
                    }
                }
            }
            b"Do" if deep < MAX_FORMS => {
                let name = args.last().and_then(Obj::name).unwrap_or_default();
                let all = resources.dict().map(|d| file.at(d, "XObject"));
                let form = all.as_ref().and_then(Obj::dict).map(|d| file.at(d, name));
                if let Some(form) = form
                    && let Some(dict) = form.dict()
                    && dict.get("Subtype").and_then(Obj::name) == Some("Form")
                    && let Ok(bytes) = file.bytes(&form)
                {
                    let mut inner = state.clone();
                    if let [a, b, c, d, e, f] = file.at(dict, "Matrix").list() {
                        let m = [a, b, c, d, e, f].map(|o| file.get(o).num().unwrap_or(0.));
                        inner.ctm = times(m, inner.ctm);
                    }
                    let own = file.at(dict, "Resources");
                    let used = if own.dict().is_some() {
                        &own
                    } else {
                        resources
                    };
                    draw(file, &bytes, used, inner, deep + 1, out);
                }
            }
            // Una imagen dentro del texto: sus bytes no son órdenes.
            b"ID" => {
                let rest = &content[lexer.at.min(content.len())..];
                let end = rest
                    .windows(4)
                    .position(|w| w[0].is_ascii_whitespace() && &w[1..3] == b"EI" && w[3] <= b' ');
                lexer.at += end.map_or(rest.len(), |end| end + 3);
            }
            _ => {}
        }
        args.clear();
    }
}

fn show(state: &State, text: &mut Matrix, item: Option<&Obj>, out: &mut Vec<Letter>) {
    let (Some(Obj::Str(bytes)), Some(font)) = (item, &state.font) else {
        return;
    };
    for code in bytes.chunks(if font.wide { 2 } else { 1 }) {
        if out.len() >= MAX_LETTERS {
            return;
        }
        let code = code.iter().fold(0, |n, b| n << 8 | u32::from(*b));
        let wide = font.widths.get(&code).copied().unwrap_or(font.usual) * font.unit;
        let on = times(
            [state.size * state.scale, 0., 0., state.size, 0., state.rise],
            times(*text, state.ctm),
        );
        let letter = font.text(code);
        if !letter.is_empty() {
            out.push(Letter {
                text: letter,
                start: point(on, 0., 0.),
                end: point(on, wide, 0.),
                middle: point(on, wide / 2., 0.28),
                size: on[2].hypot(on[3]),
            });
        }
        let gap = if code == 32 && !font.wide {
            state.words
        } else {
            0.
        };
        let x = (wide * state.size + state.spacing + gap) * state.scale;
        *text = times([1., 0., 0., 1., x, 0.], *text);
    }
}

impl Font {
    fn read(file: &File, dict: Option<&Dict>) -> Self {
        let mut font = Self {
            wide: false,
            widths: HashMap::new(),
            usual: 500.,
            unit: 0.001,
            map: HashMap::new(),
            names: Vec::new(),
        };
        let Some(dict) = dict else { return font };
        let name = |key| {
            file.at(dict, key)
                .name()
                .map(str::to_owned)
                .unwrap_or_default()
        };
        let map = file.at(dict, "ToUnicode");
        if matches!(map, Obj::Stream(..)) {
            font.map = unicode(&file.bytes(&map).unwrap_or_default());
        }
        let kind = name("Subtype");
        if kind == "Type0" {
            font.wide = true;
            font.usual = 1000.;
            if let Some(inner) = file.at(dict, "DescendantFonts").list().first()
                && let Some(inner) = file.get(inner).dict()
            {
                font.usual = file.at(inner, "DW").num().unwrap_or(1000.);
                font.spread(file, file.at(inner, "W").list());
            }
            return font;
        }
        if kind == "Type3"
            && let Some(unit) = file.at(dict, "FontMatrix").list().first()
        {
            font.unit = file.get(unit).num().unwrap_or(0.001);
        }
        let first = file.at(dict, "FirstChar").num().unwrap_or(0.) as u32;
        for (i, wide) in file.at(dict, "Widths").list().iter().take(256).enumerate() {
            if let Some(wide) = file.get(wide).num() {
                font.widths.insert(first.saturating_add(i as u32), wide);
            }
        }
        if name("BaseFont").contains("Courier") {
            font.usual = 600.;
        }
        let encoding = file.at(dict, "Encoding");
        let base = match &encoding {
            Obj::Name(name) => name.clone(),
            other => (other.dict())
                .and_then(|d| file.at(d, "BaseEncoding").name().map(str::to_owned))
                .unwrap_or_default(),
        };
        font.names = (0..=255u8)
            .map(|b| match base.as_str() {
                "MacRomanEncoding" => mac(b),
                _ => windows(b),
            })
            .collect();
        if let Some(changes) = encoding.dict() {
            let mut at = 0usize;
            for change in file.at(changes, "Differences").list() {
                match file.get(change) {
                    Obj::Num(n) => at = n as usize,
                    Obj::Name(name) => {
                        if let Some(slot) = font.names.get_mut(at) {
                            let text = glyph(&name);
                            let mut chars = text.chars();
                            *slot = chars.next().unwrap_or('\0');
                            // «fi» son dos letras: van al mapa, que las admite.
                            if chars.next().is_some() {
                                font.map.entry(at as u32).or_insert(text);
                            }
                        }
                        at += 1;
                    }
                    _ => {}
                }
            }
        }
        if font.widths.is_empty()
            && let Some(standard) = standard(&name("BaseFont"))
        {
            for (code, letter) in font.names.iter().enumerate() {
                let at = (plain(*letter) as usize).wrapping_sub(32);
                if let Some(wide) = standard.get(at) {
                    font.widths.insert(code as u32, f64::from(*wide));
                }
            }
        }
        font
    }

    /// `[ 3 [500 600] 10 20 700 ]`: a partir de un código, o de uno a otro.
    fn spread(&mut self, file: &File, list: &[Obj]) {
        let list: Vec<Obj> = list.iter().map(|o| file.get(o)).collect();
        let mut at = 0;
        while let Some(first) = list.get(at).and_then(Obj::num) {
            let first = first as u32;
            match (list.get(at + 1), list.get(at + 2)) {
                (Some(Obj::Arr(all)), _) => {
                    for (i, wide) in all.iter().enumerate() {
                        if let Some(wide) = file.get(wide).num() {
                            self.widths.insert(first.saturating_add(i as u32), wide);
                        }
                    }
                    at += 2;
                }
                (Some(Obj::Num(last)), Some(Obj::Num(wide))) => {
                    for code in first..=(*last as u32).min(0xffff) {
                        self.widths.insert(code, *wide);
                    }
                    at += 3;
                }
                _ => return,
            }
        }
    }

    fn text(&self, code: u32) -> String {
        if let Some(text) = self.map.get(&code) {
            return text.clone();
        }
        match self.names.get(code as usize) {
            Some(c) if *c != '\0' => c.to_string(),
            _ => String::new(),
        }
    }
}

fn utf16(bytes: &[u8]) -> String {
    let units = bytes
        .chunks(2)
        .map(|c| c.iter().fold(0, |n, b| n << 8 | u16::from(*b)));
    char::decode_utf16(units)
        .map(|c| c.unwrap_or('\u{fffd}'))
        .filter(|c| *c != '\0')
        .collect()
}

/// La tabla que dice qué letra es cada código.
fn unicode(data: &[u8]) -> HashMap<u32, String> {
    let number = |b: &[u8]| b.iter().fold(0u32, |n, b| n << 8 | u32::from(*b));
    let mut map = HashMap::new();
    let mut lexer = Lexer::new(data, 0);
    let mut args: Vec<Obj> = Vec::new();
    while let Some(next) = lexer.next() {
        match next {
            Obj::Word(word) => {
                match word.as_slice() {
                    b"endbfchar" => {
                        for pair in args.chunks(2) {
                            if let [Obj::Str(code), Obj::Str(text)] = pair {
                                map.insert(number(code), utf16(text));
                            }
                        }
                    }
                    b"endbfrange" => {
                        for range in args.chunks(3) {
                            let [Obj::Str(from), Obj::Str(to), what] = range else {
                                continue;
                            };
                            let (from, to) = (number(from), number(to));
                            for (i, code) in (from..=to).take(0x1_0000).enumerate() {
                                let text = match what {
                                    Obj::Arr(all) => match all.get(i) {
                                        Some(Obj::Str(text)) => utf16(text),
                                        _ => break,
                                    },
                                    Obj::Str(start) if start.len() >= 2 => {
                                        // Solo avanza la última letra.
                                        let (head, tail) = start.split_at(start.len() - 2);
                                        let last = number(tail).wrapping_add(i as u32) as u16;
                                        utf16(&[head, &last.to_be_bytes()].concat())
                                    }
                                    Obj::Str(start) => char::from_u32(number(start) + i as u32)
                                        .map(String::from)
                                        .unwrap_or_default(),
                                    _ => break,
                                };
                                map.insert(code, text);
                            }
                        }
                    }
                    _ => {}
                }
                args.clear();
            }
            next => args.push(next),
        }
    }
    map
}

/// Windows-1252, que es también lo que más se parece a no decir nada.
pub fn windows(b: u8) -> char {
    const HIGH: &str = "€\0‚ƒ„…†‡ˆ‰Š‹Œ\0Ž\0\0‘’“”•–—˜™š›œ\0žŸ";
    match b {
        0x80..=0x9f => HIGH.chars().nth(usize::from(b - 0x80)).unwrap_or('\0'),
        0..=0x1f => '\0',
        b => b as char,
    }
}

fn mac(b: u8) -> char {
    const HIGH: &str = "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü†°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø¿¡¬√ƒ≈∆«»…\u{a0}ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄€‹›ﬁﬂ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔ\u{f8ff}ÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";
    match b {
        0x80.. => HIGH.chars().nth(usize::from(b - 0x80)).unwrap_or('\0'),
        b => windows(b),
    }
}

/// La letra que nombra una fuente: `aacute`, `fi`, `uni00F1`.
fn glyph(name: &str) -> String {
    let name = name.split('.').next().unwrap_or(name);
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next())
        && c.is_ascii_alphabetic()
    {
        return c.to_string();
    }
    let coded = name.strip_prefix("uni").or_else(|| name.strip_prefix('u'));
    if let Some(code) = coded.and_then(|hex| u32::from_str_radix(hex, 16).ok())
        && let Some(c) = char::from_u32(code)
    {
        return c.to_string();
    }
    if name == "bar" {
        return "|".into();
    }
    const NAMES: &str = "space  |exclam !|quotedbl \"|numbersign #|dollar $|percent %|\
        ampersand &|quotesingle '|quoteright ’|quoteleft ‘|parenleft (|parenright )|asterisk *|\
        plus +|comma ,|hyphen -|minus −|period .|slash /|zero 0|one 1|two 2|three 3|four 4|\
        five 5|six 6|seven 7|eight 8|nine 9|colon :|semicolon ;|less <|equal =|greater >|\
        question ?|at @|bracketleft [|backslash \\|bracketright ]|underscore _|grave `|\
        braceleft {|braceright }|asciitilde ~|exclamdown ¡|questiondown ¿|cent ¢|\
        sterling £|yen ¥|Euro €|section §|copyright ©|registered ®|trademark ™|degree °|\
        plusminus ±|paragraph ¶|periodcentered ·|bullet •|guillemotleft «|guillemotright »|\
        guilsinglleft ‹|guilsinglright ›|quotedblleft “|quotedblright ”|quotesinglbase ‚|\
        quotedblbase „|ellipsis …|endash –|emdash —|dagger †|daggerdbl ‡|germandbls ß|\
        ordfeminine ª|ordmasculine º|ae æ|AE Æ|oe œ|OE Œ|oslash ø|Oslash Ø|dotlessi ı|eth ð|\
        thorn þ|multiply ×|divide ÷|onehalf ½|onequarter ¼|threequarters ¾|mu µ|fi fi|fl fl|\
        ff ff|ffi ffi|ffl ffl|nbspace  |circumflex ^|asciicircum ^";
    for pair in NAMES.split('|') {
        if let Some((key, text)) = pair.split_once(' ')
            && key == name
        {
            return if text.is_empty() {
                " ".into()
            } else {
                text.into()
            };
        }
    }
    const MARKS: [(&str, &str, &str); 8] = [
        ("acute", "aeiouyAEIOUYcCnNsSzZ", "áéíóúýÁÉÍÓÚÝćĆńŃśŚźŹ"),
        ("grave", "aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
        ("circumflex", "aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
        ("dieresis", "aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ"),
        ("tilde", "anoANO", "ãñõÃÑÕ"),
        ("cedilla", "cCsS", "çÇşŞ"),
        ("caron", "cCsSzZeErRnN", "čČšŠžŽěĚřŘňŇ"),
        ("ring", "aAuU", "åÅůŮ"),
    ];
    for (mark, plain, marked) in MARKS {
        if let Some(letter) = name.strip_suffix(mark)
            && letter.len() == 1
            && let Some(at) = plain.find(letter)
            && let Some(c) = marked.chars().nth(at)
        {
            return c.to_string();
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_name_their_letters() {
        for (name, text) in [
            ("aacute", "á"),
            ("ntilde", "ñ"),
            ("fi", "fi"),
            ("uni00F1", "ñ"),
            ("space", " "),
            ("bar", "|"),
            ("a", "a"),
            ("questiondown", "¿"),
            ("a.alt", "a"),
            ("g123", ""),
        ] {
            assert_eq!(glyph(name), text, "{name}");
        }
        assert_eq!((windows(0xf1), windows(0x93), mac(0x96)), ('ñ', '“', 'ñ'));
        assert_eq!(mac(0xca), '\u{a0}');
        let map = unicode(
            b"2 beginbfchar <01> <00660069> <02> <00F1> endbfchar \
              2 beginbfrange <10> <12> <0061> <20> <21> [<0078> <0079>] endbfrange",
        );
        let get = |code: u32| map[&code].as_str();
        assert_eq!(
            (get(1), get(2), get(0x12), get(0x21)),
            ("fi", "ñ", "c", "y")
        );
    }
}

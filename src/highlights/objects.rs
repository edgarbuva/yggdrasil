//! Lo justo de PDF para leer anotaciones y texto: objetos, flujos comprimidos y sus filtros.
//! No se fía del índice del archivo: recorre los objetos uno a uno, así que también lee los que
//! guardaron a medias. Con un archivo roto devuelve lo que encuentre; nunca se cuelga.
use std::{
    cell::RefCell,
    collections::HashMap,
    io::{self, Read},
    ops::Range,
    rc::Rc,
};

/// Lo que puede ocupar un flujo ya descomprimido.
const MAX_STREAM: u64 = 64 * 1024 * 1024;
/// Entre todos los que se guardan descomprimidos.
const MAX_KEPT: usize = 128 * 1024 * 1024;
const DEEP: usize = 40;

pub type Dict = HashMap<String, Obj>;

#[derive(Clone, Debug, PartialEq)]
pub enum Obj {
    Null,
    Num(f64),
    Str(Vec<u8>),
    Name(String),
    Arr(Vec<Obj>),
    Dict(Dict),
    Ref(u32),
    /// Un flujo: su diccionario y dónde están sus bytes.
    Stream(Dict, Range<usize>),
    /// Una palabra suelta: en una página, una orden de dibujo.
    Word(Vec<u8>),
}

impl Obj {
    pub fn num(&self) -> Option<f64> {
        match self {
            Self::Num(n) if n.is_finite() => Some(*n),
            _ => None,
        }
    }
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Name(n) => Some(n),
            _ => None,
        }
    }
    pub fn dict(&self) -> Option<&Dict> {
        match self {
            Self::Dict(d) | Self::Stream(d, _) => Some(d),
            _ => None,
        }
    }
    pub fn list(&self) -> &[Obj] {
        match self {
            Self::Arr(all) => all,
            _ => &[],
        }
    }
}

fn blank(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}

fn edge(b: u8) -> bool {
    blank(b) || b"()<>[]{}/%".contains(&b)
}

pub struct Lexer<'a> {
    pub data: &'a [u8],
    pub at: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(data: &'a [u8], at: usize) -> Self {
        Self { data, at }
    }

    fn peek(&self) -> Option<u8> {
        self.data.get(self.at).copied()
    }

    pub fn skip(&mut self) {
        while let Some(b) = self.peek() {
            if b == b'%' {
                while self.peek().is_some_and(|b| b != b'\n' && b != b'\r') {
                    self.at += 1;
                }
            } else if blank(b) {
                self.at += 1;
            } else {
                return;
            }
        }
    }

    /// El siguiente objeto, o nada al acabar.
    pub fn next(&mut self) -> Option<Obj> {
        self.object(0)
    }

    fn object(&mut self, deep: usize) -> Option<Obj> {
        self.skip();
        let first = self.peek()?;
        if deep > DEEP {
            self.at = self.data.len();
            return None;
        }
        match first {
            b'/' => {
                self.at += 1;
                Some(Obj::Name(self.name()))
            }
            b'(' => Some(Obj::Str(self.string())),
            b'<' if self.data.get(self.at + 1) == Some(&b'<') => {
                self.at += 2;
                Some(Obj::Dict(self.pairs(deep)))
            }
            b'<' => Some(Obj::Str(self.hex())),
            b'[' => {
                self.at += 1;
                let mut all = Vec::new();
                loop {
                    self.skip();
                    if self.peek().is_none_or(|b| b == b']') {
                        self.at += 1;
                        return Some(Obj::Arr(all));
                    }
                    self.reference(&mut all, deep)?;
                }
            }
            b'>' if self.data.get(self.at + 1) == Some(&b'>') => {
                self.at += 2;
                Some(Obj::Word(b">>".to_vec()))
            }
            b']' | b'>' | b')' | b'{' | b'}' => {
                self.at += 1;
                Some(Obj::Word(vec![first]))
            }
            _ => Some(self.word()),
        }
    }

    /// Lee un objeto a una lista. «12 0 R» llega como tres: se juntan en la referencia.
    fn reference(&mut self, all: &mut Vec<Obj>, deep: usize) -> Option<()> {
        let next = self.object(deep + 1)?;
        if next == Obj::Word(b"R".to_vec())
            && let [.., Obj::Num(id), Obj::Num(_)] = all.as_slice()
        {
            let id = *id as u32;
            all.truncate(all.len() - 2);
            all.push(Obj::Ref(id));
        } else {
            all.push(next);
        }
        Some(())
    }

    fn pairs(&mut self, deep: usize) -> Dict {
        let mut all = Vec::new();
        loop {
            self.skip();
            if self.data[self.at.min(self.data.len())..].starts_with(b">>") {
                self.at += 2;
                break;
            }
            // Sin cerrar: el objeto acaba aquí y lo leído vale.
            if self.data[self.at.min(self.data.len())..].starts_with(b"endobj")
                || self.reference(&mut all, deep).is_none()
            {
                break;
            }
        }
        let mut out = Dict::new();
        let mut key = None;
        for value in all {
            match (key.take(), value) {
                (None, Obj::Name(name)) => key = Some(name),
                (None, _) => {}
                (Some(name), value) => {
                    out.insert(name, value);
                }
            }
        }
        out
    }

    fn name(&mut self) -> String {
        let mut out = Vec::new();
        while let Some(b) = self.peek().filter(|b| !edge(*b)) {
            self.at += 1;
            let code = self.data.get(self.at..self.at + 2);
            let code = code.and_then(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok());
            match code.filter(|_| b == b'#') {
                Some(code) => {
                    out.push(code);
                    self.at += 2;
                }
                None => out.push(b),
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    fn word(&mut self) -> Obj {
        let start = self.at;
        while self.peek().is_some_and(|b| !edge(b)) {
            self.at += 1;
        }
        let word = &self.data[start..self.at];
        if word.iter().all(|b| b"+-.0123456789".contains(b)) {
            let text = std::str::from_utf8(word).unwrap_or_default();
            // «--5» y «1.2-3» salen de programas descuidados: cuenta lo que se entienda.
            let number = text.parse().ok().or_else(|| {
                let tidy = text.trim_start_matches('-');
                tidy.split('-').next()?.parse::<f64>().ok().map(|n| -n)
            });
            return Obj::Num(number.unwrap_or(0.));
        }
        match word {
            b"null" => Obj::Null,
            _ => Obj::Word(word.to_vec()),
        }
    }

    fn string(&mut self) -> Vec<u8> {
        self.at += 1;
        let (mut out, mut open) = (Vec::new(), 1);
        while let Some(b) = self.peek() {
            self.at += 1;
            match b {
                b'(' => open += 1,
                b')' => {
                    open -= 1;
                    if open == 0 {
                        break;
                    }
                }
                b'\\' => {
                    let Some(b) = self.peek() else { break };
                    self.at += 1;
                    match b {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'0'..=b'7' => {
                            let mut code = u32::from(b - b'0');
                            for _ in 0..2 {
                                let Some(b @ b'0'..=b'7') = self.peek() else {
                                    break;
                                };
                                code = code * 8 + u32::from(b - b'0');
                                self.at += 1;
                            }
                            out.push(code as u8);
                        }
                        b'\r' => {
                            if self.peek() == Some(b'\n') {
                                self.at += 1;
                            }
                        }
                        b'\n' => {}
                        b => out.push(b),
                    }
                    continue;
                }
                _ => {}
            }
            out.push(b);
        }
        out
    }

    fn hex(&mut self) -> Vec<u8> {
        self.at += 1;
        let start = self.at;
        while self.peek().is_some_and(|b| b != b'>') {
            self.at += 1;
        }
        let out = unhex(&self.data[start..self.at]);
        self.at += 1;
        out
    }
}

fn unhex(text: &[u8]) -> Vec<u8> {
    let digits: Vec<u8> = text
        .iter()
        .filter_map(|b| (*b as char).to_digit(16).map(|d| d as u8))
        .collect();
    digits
        .chunks(2)
        .map(|c| c[0] << 4 | c.get(1).unwrap_or(&0))
        .collect()
}

#[derive(Clone, Copy)]
enum Place {
    At(usize),
    /// Dentro de un flujo de objetos, en esa posición.
    In(u32, usize),
}

pub struct File<'a> {
    data: &'a [u8],
    places: HashMap<u32, Place>,
    kept: RefCell<HashMap<u32, Rc<Vec<u8>>>>,
    pub locked: bool,
    pub root: Option<Obj>,
}

fn find(data: &[u8], what: &[u8], from: usize) -> Option<usize> {
    let data = data.get(from..)?;
    let first = what[0];
    let mut at = 0;
    while let Some(next) = data[at..].iter().position(|b| *b == first) {
        at += next;
        if data[at..].starts_with(what) {
            return Some(from + at);
        }
        at += 1;
    }
    None
}

impl<'a> File<'a> {
    pub fn open(data: &'a [u8]) -> Self {
        let mut file = Self {
            data,
            places: HashMap::new(),
            kept: RefCell::default(),
            locked: false,
            root: None,
        };
        let mut packs = Vec::new();
        let mut at = 0;
        let mut catalog = None;
        while let Some(found) = find(data, b"obj", at) {
            at = found + 3;
            // El final del trailer está entre objetos: también se busca ahí.
            let Some((id, start)) = header(data, found) else {
                continue;
            };
            // Un número más alto que esto no es de verdad.
            if id > 50_000_000 {
                continue;
            }
            file.places.insert(id, Place::At(start));
            let mut lexer = Lexer::new(data, at);
            let Some(object) = lexer.next() else { continue };
            at = at.max(lexer.at.min(data.len()));
            let Some(dict) = object.dict() else { continue };
            let kind = dict.get("Type").and_then(Obj::name);
            if kind == Some("Catalog") {
                catalog = Some(Obj::Ref(id));
            }
            if kind == Some("XRef") {
                file.trailer(dict);
            }
            if let Some(body) = file.body(dict, at) {
                if kind == Some("ObjStm") {
                    packs.push(id);
                }
                at = body.end;
            }
        }
        let mut from = 0;
        while let Some(found) = find(data, b"trailer", from) {
            from = found + 7;
            if let Some(Obj::Dict(dict)) = Lexer::new(data, from).next() {
                file.trailer(&dict);
            }
        }
        if !file.locked {
            for id in packs {
                file.unpack(id, &mut catalog);
            }
        }
        // La raíz que dice el archivo, si de verdad lo es; si no, el último catálogo visto.
        let good = |root: &Obj| (file.get(root).dict()).is_some_and(|d| d.contains_key("Pages"));
        if !file.root.as_ref().is_some_and(good) {
            file.root = catalog;
        }
        file
    }

    fn trailer(&mut self, dict: &Dict) {
        self.locked |= dict.contains_key("Encrypt");
        if let Some(root) = dict.get("Root") {
            self.root = Some(root.clone());
        }
    }

    /// Dónde están los bytes de un flujo cuyo diccionario acaba en `at`.
    fn body(&self, dict: &Dict, at: usize) -> Option<Range<usize>> {
        let mut lexer = Lexer::new(self.data, at);
        lexer.skip();
        let mut start = lexer.at;
        if !self.data.get(start..)?.starts_with(b"stream") {
            return None;
        }
        start += 6;
        if self.data.get(start) == Some(&b'\r') {
            start += 1;
        }
        if self.data.get(start) == Some(&b'\n') {
            start += 1;
        }
        let long = dict.get("Length").and_then(Obj::num).map(|n| n as usize);
        if let Some(end) = long.and_then(|n| start.checked_add(n))
            && let Some(rest) = self.data.get(end..)
        {
            let mut lexer = Lexer::new(rest, 0);
            lexer.skip();
            if rest[lexer.at..].starts_with(b"endstream") {
                return Some(start..end);
            }
        }
        let mut end = find(self.data, b"endstream", start).unwrap_or(self.data.len());
        // El salto de línea de antes no es del flujo.
        for b in *b"\n\r" {
            if end > start && self.data[end - 1] == b {
                end -= 1;
            }
        }
        Some(start..end)
    }

    fn unpack(&mut self, id: u32, catalog: &mut Option<Obj>) {
        let (Some(Place::At(own)), pack) = (self.places.get(&id).copied(), self.get(&Obj::Ref(id)))
        else {
            return;
        };
        let count = |key| pack.dict()?.get(key)?.num().map(|n| n as usize);
        let (Some(count), Some(first)) = (count("N"), count("First")) else {
            return;
        };
        let Some(bytes) = self.pack(id) else { return };
        let mut lexer = Lexer::new(&bytes, 0);
        for _ in 0..count {
            let (Some(Obj::Num(inner)), Some(Obj::Num(offset))) = (lexer.next(), lexer.next())
            else {
                break;
            };
            let at = first.saturating_add(offset as usize);
            // Gana lo que se escribió más tarde: al guardar cambios se añaden al final.
            let newer = match self.places.get(&(inner as u32)) {
                Some(Place::At(old)) => *old < own,
                _ => true,
            };
            if newer && at < bytes.len() {
                self.places.insert(inner as u32, Place::In(id, at));
                let head = &bytes[at..bytes.len().min(at + 400)];
                if find(head, b"/Catalog", 0).is_some()
                    && let Some(Obj::Dict(d)) = Lexer::new(&bytes, at).next()
                    && d.get("Type").and_then(Obj::name) == Some("Catalog")
                {
                    *catalog = Some(Obj::Ref(inner as u32));
                }
            }
        }
    }

    fn pack(&self, id: u32) -> Option<Rc<Vec<u8>>> {
        if let Some(bytes) = self.kept.borrow().get(&id) {
            return Some(bytes.clone());
        }
        // Un paquete solo puede estar suelto en el archivo, nunca dentro de otro.
        let Some(Place::At(_)) = self.places.get(&id) else {
            return None;
        };
        let bytes = Rc::new(self.bytes(&self.get(&Obj::Ref(id))).ok()?);
        let mut kept = self.kept.borrow_mut();
        if kept.values().map(|b| b.len()).sum::<usize>() + bytes.len() > MAX_KEPT {
            kept.clear();
        }
        kept.insert(id, bytes.clone());
        Some(bytes)
    }

    /// El objeto al que lleva una referencia; lo demás, tal cual.
    pub fn get(&self, object: &Obj) -> Obj {
        let mut object = object.clone();
        for _ in 0..8 {
            let Obj::Ref(id) = object else { return object };
            object = match self.places.get(&id) {
                Some(Place::At(at)) => self.read(*at),
                Some(Place::In(pack, at)) => (self.pack(*pack))
                    .and_then(|bytes| Lexer::new(&bytes, *at).next())
                    .unwrap_or(Obj::Null),
                None => Obj::Null,
            };
        }
        Obj::Null
    }

    fn read(&self, at: usize) -> Obj {
        let mut lexer = Lexer::new(self.data, at);
        match lexer.next() {
            Some(Obj::Dict(dict)) => match self.body(&dict, lexer.at) {
                Some(body) => Obj::Stream(dict, body),
                None => Obj::Dict(dict),
            },
            // «7 0 obj 12 0 R endobj»: una referencia a otra.
            Some(Obj::Num(n)) => {
                let rest = (lexer.next(), lexer.next());
                match rest {
                    (Some(Obj::Num(_)), Some(Obj::Word(r))) if r == b"R" => Obj::Ref(n as u32),
                    _ => Obj::Num(n),
                }
            }
            other => other.unwrap_or(Obj::Null),
        }
    }

    pub fn at(&self, dict: &Dict, key: &str) -> Obj {
        dict.get(key).map_or(Obj::Null, |value| self.get(value))
    }

    /// Los bytes de un flujo, ya sin sus filtros.
    pub fn bytes(&self, object: &Obj) -> io::Result<Vec<u8>> {
        let Obj::Stream(dict, range) = object else {
            return Ok(Vec::new());
        };
        let raw = self.data.get(range.clone()).unwrap_or_default();
        let list = |key: &str| match self.at(dict, key) {
            Obj::Null => vec![],
            Obj::Arr(all) => all.iter().map(|o| self.get(o)).collect(),
            one => vec![one],
        };
        let (filters, settings) = (list("Filter"), list("DecodeParms"));
        let mut bytes = std::borrow::Cow::Borrowed(raw);
        for (i, filter) in filters.iter().enumerate() {
            let set = settings.get(i).and_then(Obj::dict);
            let next = match filter.name().unwrap_or_default() {
                "FlateDecode" | "Fl" => {
                    let mut out = Vec::new();
                    // Un flujo cortado da lo que llevaba.
                    let read = flate2::read::ZlibDecoder::new(&bytes[..])
                        .take(MAX_STREAM)
                        .read_to_end(&mut out);
                    if read.is_err() && out.is_empty() {
                        return Err(io::Error::other("Flujo roto"));
                    }
                    self.predict(out, set)
                }
                "LZWDecode" | "LZW" => {
                    let early = set.and_then(|d| self.at(d, "EarlyChange").num()) != Some(0.);
                    let order = weezl::BitOrder::Msb;
                    let mut decoder = if early {
                        weezl::decode::Decoder::with_tiff_size_switch(order, 8)
                    } else {
                        weezl::decode::Decoder::new(order, 8)
                    };
                    let mut out = Vec::new();
                    // Si se corta a medias, vale lo que dio.
                    let done = decoder.into_stream(LimitedWriter(&mut out));
                    { done }.decode_all(&bytes[..]).status.ok();
                    self.predict(out, set)
                }
                "ASCIIHexDecode" | "AHx" => {
                    let end = bytes.iter().position(|b| *b == b'>');
                    unhex(&bytes[..end.unwrap_or(bytes.len())])
                }
                "ASCII85Decode" | "A85" => ascii85(&bytes),
                _ => return Err(io::Error::other("Filtro sin texto")),
            };
            bytes = next.into();
        }
        Ok(bytes.into_owned())
    }

    /// Deshace la resta entre filas con la que algunos flujos se comprimen mejor.
    fn predict(&self, data: Vec<u8>, set: Option<&Dict>) -> Vec<u8> {
        let of = |key, usual: usize| {
            set.and_then(|d| self.at(d, key).num())
                .map_or(usual, |n| n as usize)
        };
        let kind = of("Predictor", 1);
        if kind < 2 {
            return data;
        }
        let bits = of("Colors", 1).min(64) * of("BitsPerComponent", 8).min(16);
        let step = bits.div_ceil(8).max(1);
        let row = (bits * of("Columns", 1).min(1 << 20)).div_ceil(8).max(1);
        let mut out: Vec<u8> = Vec::with_capacity(data.len());
        if kind == 2 {
            for line in data.chunks(row) {
                let start = out.len();
                for (i, b) in line.iter().enumerate() {
                    let left = if i >= step { out[start + i - step] } else { 0 };
                    out.push(b.wrapping_add(left));
                }
            }
            return out;
        }
        let mut above = vec![0; row];
        for line in data.chunks(row + 1) {
            let start = out.len();
            for (i, b) in line[1..].iter().enumerate() {
                let left = if i >= step { out[start + i - step] } else { 0 };
                let corner = if i >= step { above[i - step] } else { 0 };
                let up = above[i];
                let guess = match line[0] {
                    1 => left,
                    2 => up,
                    3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                    4 => {
                        let (a, b, c) = (i32::from(left), i32::from(up), i32::from(corner));
                        let p = a + b - c;
                        let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                        if pa <= pb && pa <= pc {
                            left
                        } else if pb <= pc {
                            up
                        } else {
                            corner
                        }
                    }
                    _ => 0,
                };
                out.push(b.wrapping_add(guess));
            }
            let done = out.len() - start;
            above[..done].copy_from_slice(&out[start..]);
        }
        out
    }
}

/// Para al llegar al tope en vez de llenar la memoria.
struct LimitedWriter<'a>(&'a mut Vec<u8>);

impl io::Write for LimitedWriter<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if (self.0.len() + data.len()) as u64 > MAX_STREAM {
            return Err(io::Error::other("Demasiado grande"));
        }
        self.0.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// «12 0 obj»: el número del objeto cuyo «obj» está en `at`, y dónde empieza su contenido.
fn header(data: &[u8], at: usize) -> Option<(u32, usize)> {
    let back = |mut end: usize, wanted: fn(u8) -> bool| {
        while end > 0 && wanted(data[end - 1]) {
            end -= 1;
        }
        end
    };
    let digit = |b: u8| b.is_ascii_digit();
    let gen_end = back(at, blank);
    let gen_start = back(gen_end, digit);
    let id_end = back(gen_start, blank);
    let id_start = back(id_end, digit);
    if gen_start == gen_end || id_end == gen_start || id_start == id_end {
        return None;
    }
    let id = std::str::from_utf8(&data[id_start..id_end]).ok()?;
    Some((id.parse().ok()?, at + 3))
}

fn ascii85(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut group: Vec<u32> = Vec::new();
    let mut flush = |group: &mut Vec<u32>| {
        let n = group.len();
        if n < 2 {
            return;
        }
        group.resize(5, 84);
        let value = (group.iter()).fold(0u32, |v, d| v.wrapping_mul(85).wrapping_add(*d));
        out.extend_from_slice(&value.to_be_bytes()[..n - 1]);
        group.clear();
    };
    for b in data {
        match b {
            b'~' => break,
            b'z' if group.is_empty() => {
                group.extend([0; 5]);
                flush(&mut group);
            }
            b'!'..=b'u' => {
                group.push(u32::from(b - b'!'));
                if group.len() == 5 {
                    flush(&mut group);
                }
            }
            _ => {}
        }
    }
    flush(&mut group);
    out
}

//! De dónde se importa: una carpeta o un ZIP. Se leen los nombres y después un archivo cada
//! vez, sin descomprimir nada en el disco ni tener un adjunto entero en memoria.
use flate2::{Crc, read::DeflateDecoder};
use std::{
    fs,
    io::{self, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

/// Límites: un ZIP mal hecho no debe llenar la memoria ni el disco.
const MAX_ENTRIES: usize = 300_000;
const MAX_DEPTH: usize = 64;
const MAX_FILE: u64 = 4 * 1024 * 1024 * 1024;
/// El índice de un ZIP, lo más que se lee.
const MAX_INDEX: u64 = 128 * 1024 * 1024;
/// Una hoja mayor que esto se copia tal cual.
pub const MAX_TEXT: u64 = 8 * 1024 * 1024;

enum Place {
    Disk(PathBuf),
    Zip {
        pack: usize,
        header: u64,
        packed: u64,
        method: u16,
        locked: bool,
        crc: u32,
    },
}

pub struct Entry {
    /// Desde la raíz, con «/».
    pub path: String,
    pub size: u64,
    pub modified: Option<SystemTime>,
    place: Place,
}

#[derive(Default)]
pub struct Source {
    packs: Vec<fs::File>,
    pub entries: Vec<Entry>,
    /// Lo que no se pudo ni mirar, con el motivo.
    pub skipped: Vec<(String, String)>,
}

fn bad(text: &str) -> io::Error {
    io::Error::other(text.to_owned())
}

fn n16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
fn n32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
fn n64(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

impl Source {
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut source = Self::default();
        if path.is_dir() {
            source.walk(path, "", 0)?;
        } else {
            source.zip(fs::File::open(path)?, "")?;
        }
        source.entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(source)
    }

    fn full(&self) -> io::Result<()> {
        if self.entries.len() >= MAX_ENTRIES {
            return Err(bad("Hay demasiados archivos para importarlos de una vez."));
        }
        Ok(())
    }

    fn walk(&mut self, dir: &Path, inside: &str, depth: usize) -> io::Result<()> {
        if depth > MAX_DEPTH {
            self.skipped.push((
                inside.to_owned(),
                "demasiadas carpetas dentro de otras".into(),
            ));
            return Ok(());
        }
        let items = match fs::read_dir(dir) {
            Ok(items) => items,
            // Que falle una carpeta no para lo demás; la primera, sí.
            Err(e) if depth > 0 => {
                self.skipped.push((inside.to_owned(), e.to_string()));
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        for item in items.flatten() {
            let Ok(name) = item.file_name().into_string() else {
                self.skipped.push((
                    format!("{inside}{}", item.file_name().to_string_lossy()),
                    "su nombre no se puede leer".into(),
                ));
                continue;
            };
            // Lo oculto es de la otra aplicación: ajustes, papelera, historial.
            if name.starts_with('.') || name == "__MACOSX" {
                continue;
            }
            let path = format!("{inside}{name}");
            // No se siguen los enlaces: podrían salir de la carpeta.
            let Ok(meta) = item.path().symlink_metadata() else {
                continue;
            };
            if meta.is_dir() {
                self.walk(&item.path(), &format!("{path}/"), depth + 1)?;
            } else if meta.is_file() {
                self.full()?;
                self.entries.push(Entry {
                    path,
                    size: meta.len(),
                    modified: meta.modified().ok(),
                    place: Place::Disk(item.path()),
                });
            } else {
                self.skipped
                    .push((path, "es un enlace a otro sitio".into()));
            }
        }
        Ok(())
    }

    /// Apunta lo que hay en un ZIP, bajo `inside`. Con ZIP64, que Notion usa si es grande.
    fn zip(&mut self, mut file: fs::File, inside: &str) -> io::Result<()> {
        let broken = || bad("El archivo ZIP está incompleto o dañado.");
        let len = file.metadata()?.len();
        let tail = len.min(66 * 1024);
        file.seek(SeekFrom::Start(len - tail))?;
        let mut end = Vec::new();
        Read::by_ref(&mut file).take(tail).read_to_end(&mut end)?;
        let at = (0..end.len().saturating_sub(21))
            .rev()
            .find(|&i| end[i..].starts_with(b"PK\x05\x06"))
            .ok_or_else(broken)?;
        let (mut size, mut start) = (n32(&end, at + 12) as u64, n32(&end, at + 16) as u64);
        if (size == u32::MAX as u64 || start == u32::MAX as u64 || n16(&end, at + 10) == u16::MAX)
            && at >= 20
            && end[at - 20..].starts_with(b"PK\x06\x07")
        {
            let mut wide = [0u8; 56];
            file.seek(SeekFrom::Start(n64(&end, at - 20 + 8)))?;
            file.read_exact(&mut wide).map_err(|_| broken())?;
            if !wide.starts_with(b"PK\x06\x06") {
                return Err(broken());
            }
            (size, start) = (n64(&wide, 40), n64(&wide, 48));
        }
        if size > MAX_INDEX || start.checked_add(size).is_none_or(|end| end > len) {
            return Err(broken());
        }
        file.seek(SeekFrom::Start(start))?;
        let mut index = Vec::new();
        Read::by_ref(&mut file).take(size).read_to_end(&mut index)?;
        let pack = self.packs.len();
        let mut at = 0;
        while index.len() >= at + 46 && index[at..].starts_with(b"PK\x01\x02") {
            let head = &index[at..];
            let (name, extra, note) = (
                n16(head, 28) as usize,
                n16(head, 30) as usize,
                n16(head, 32) as usize,
            );
            if head.len() < 46 + name + extra + note {
                return Err(broken());
            }
            let raw = String::from_utf8_lossy(&head[46..46 + name]).replace('\\', "/");
            let (mut packed, mut size, mut header) = (
                n32(head, 20) as u64,
                n32(head, 24) as u64,
                n32(head, 42) as u64,
            );
            let mut more = &head[46 + name..46 + name + extra];
            while more.len() >= 4 {
                let (id, len) = (n16(more, 0), n16(more, 2) as usize);
                let Some(body) = more.get(4..4 + len) else {
                    break;
                };
                if id == 1 {
                    // Solo están los que no cupieron, en este orden.
                    let mut wide = body
                        .as_chunks::<8>()
                        .0
                        .iter()
                        .map(|c| u64::from_le_bytes(*c));
                    for value in [&mut size, &mut packed, &mut header] {
                        if *value == u32::MAX as u64 {
                            *value = wide.next().ok_or_else(broken)?;
                        }
                    }
                }
                more = &more[4 + len..];
            }
            let (method, locked, crc) = (n16(head, 10), n16(head, 8) & 1 != 0, n32(head, 16));
            at += 46 + name + extra + note;
            let hidden = raw
                .split('/')
                .any(|p| p.starts_with('.') || p == "__MACOSX");
            if raw.ends_with('/') || raw.is_empty() || hidden {
                continue;
            }
            self.full()?;
            self.entries.push(Entry {
                path: format!("{inside}{}", raw.trim_start_matches('/')),
                size,
                modified: None,
                place: Place::Zip {
                    pack,
                    header,
                    packed,
                    method,
                    locked,
                    crc,
                },
            });
        }
        self.packs.push(file);
        Ok(())
    }

    /// Notion parte lo grande en varios ZIP dentro de otro: se abren como si fueran uno.
    pub fn open_inner_zips(&mut self) -> io::Result<()> {
        let mut inner = Vec::new();
        let mut i = 0;
        while i < self.entries.len() {
            if self.entries[i].path.to_lowercase().ends_with(".zip") {
                inner.push(self.entries.remove(i));
            } else {
                i += 1;
            }
        }
        for entry in inner {
            let opened = match &entry.place {
                Place::Disk(path) => fs::File::open(path),
                Place::Zip { .. } => tempfile::tempfile().and_then(|mut file| {
                    self.copy(&entry, &mut file)?;
                    Ok(file)
                }),
            };
            let (inside, before) = (super::parent(&entry.path), self.entries.len());
            let inside = match inside {
                "" => String::new(),
                dir => format!("{dir}/"),
            };
            if let Err(e) = opened.and_then(|file| self.zip(file, &inside)) {
                // Un ZIP que no era de Notion sigue siendo un adjunto.
                self.entries.truncate(before);
                self.skipped
                    .push((entry.path.clone(), format!("no se pudo abrir: {e}")));
            }
        }
        self.entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(())
    }

    fn reader<'a>(&'a self, entry: &'a Entry) -> io::Result<Box<dyn Read + 'a>> {
        match &entry.place {
            Place::Disk(path) => Ok(Box::new(fs::File::open(path)?)),
            Place::Zip {
                pack,
                header,
                packed,
                method,
                locked,
                ..
            } => {
                if *locked {
                    return Err(bad("está cifrado con contraseña"));
                }
                let mut file = &self.packs[*pack];
                let mut head = [0u8; 30];
                file.seek(SeekFrom::Start(*header))?;
                file.read_exact(&mut head)?;
                if !head.starts_with(b"PK\x03\x04") {
                    return Err(bad("está dañado dentro del ZIP"));
                }
                let skip = n16(&head, 26) as i64 + n16(&head, 28) as i64;
                file.seek(SeekFrom::Current(skip))?;
                let data = BufReader::new(file.take(*packed));
                match method {
                    0 => Ok(Box::new(data)),
                    8 => Ok(Box::new(DeflateDecoder::new(data))),
                    _ => Err(bad("usa una compresión que no se sabe leer")),
                }
            }
        }
    }

    /// Copia un archivo a `out` por trozos y comprueba que ha llegado entero.
    pub fn copy(&self, entry: &Entry, out: &mut impl Write) -> io::Result<u64> {
        if entry.size > MAX_FILE {
            return Err(bad("ocupa más de 4 GB"));
        }
        let mut from = self.reader(entry)?.take(entry.size + 1);
        let mut crc = Crc::new();
        let mut chunk = vec![0; 64 * 1024];
        let mut total = 0;
        loop {
            let n = match from.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            crc.update(&chunk[..n]);
            out.write_all(&chunk[..n])?;
            total += n as u64;
        }
        if let Place::Zip { crc: wanted, .. } = &entry.place
            && (total != entry.size || crc.sum() != *wanted)
        {
            return Err(bad("está dañado dentro del ZIP"));
        }
        Ok(total)
    }

    /// El texto de un archivo; `None` si es demasiado grande o no es texto.
    pub fn text(&self, entry: &Entry) -> io::Result<Option<String>> {
        if entry.size > MAX_TEXT {
            return Ok(None);
        }
        let mut bytes = Vec::with_capacity(entry.size as usize);
        self.copy(entry, &mut bytes)?;
        let text = String::from_utf8(bytes).ok();
        Ok(text.map(|t| t.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(t)))
    }

    /// El principio de un archivo, para reconocerlo.
    pub fn start(&self, entry: &Entry, most: u64) -> io::Result<String> {
        let mut bytes = Vec::new();
        self.reader(entry)?.take(most).read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes)
            .trim_start_matches('\u{feff}')
            .to_owned())
    }

    /// Quita la carpeta que lo envuelve todo, si `wrapper` la reconoce como tal.
    pub fn unwrap(&mut self, wrapper: impl Fn(&str) -> bool) {
        let Some(first) = self
            .entries
            .first()
            .and_then(|e| e.path.split_once('/'))
            .map(|(dir, _)| format!("{dir}/"))
            .filter(|dir| wrapper(&dir[..dir.len() - 1]))
        else {
            return;
        };
        if self.entries.iter().all(|e| e.path.starts_with(&first)) {
            for entry in &mut self.entries {
                entry.path.drain(..first.len());
            }
        }
    }
}

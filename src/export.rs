//! Exporta una nota a HTML, Word o PDF. Todo ocurre en segundo plano y sin internet.
mod doc;
mod docx;
mod embeds;
mod html;
mod pdf;

use std::{
    fs,
    io::{self, Cursor, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Format {
    Html,
    Word,
    Pdf,
}

impl Format {
    pub const ALL: [Format; 3] = [Format::Pdf, Format::Word, Format::Html];

    pub fn extension(self) -> &'static str {
        match self {
            Format::Html => "html",
            Format::Word => "docx",
            Format::Pdf => "pdf",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Format::Html => "HTML",
            Format::Word => "Word",
            Format::Pdf => "PDF",
        }
    }
}

/// Dónde está la nota, para encontrar sus imágenes y lo que incrusta.
pub struct Place {
    pub note: PathBuf,
    /// Raíz de la bóveda, por si la nota cambió de carpeta.
    pub root: PathBuf,
}

/// Una imagen leída del disco. Se lee cuando hace falta y se suelta en cuanto se ha escrito.
pub struct Picture {
    pub bytes: Vec<u8>,
    pub kind: Kind,
    /// Ancho y alto en píxeles.
    pub size: (u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Png,
    Jpeg,
    Gif,
    Webp,
    Svg,
}

impl Kind {
    pub fn mime(self) -> &'static str {
        match self {
            Kind::Png => "image/png",
            Kind::Jpeg => "image/jpeg",
            Kind::Gif => "image/gif",
            Kind::Webp => "image/webp",
            Kind::Svg => "image/svg+xml",
        }
    }

    fn sniff(bytes: &[u8]) -> Option<Kind> {
        let kind = if bytes.starts_with(b"\x89PNG") {
            Kind::Png
        } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            Kind::Jpeg
        } else if bytes.starts_with(b"GIF8") {
            Kind::Gif
        } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            Kind::Webp
        } else {
            let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]).to_lowercase();
            if !head.contains("<svg") {
                return None;
            }
            Kind::Svg
        };
        Some(kind)
    }
}

/// Tope de cada imagen: el mismo que usa el editor.
const MAX_PICTURE: u64 = 128 * 1024 * 1024;

impl Place {
    /// Carpeta de la nota: de ella parten las rutas de sus imágenes.
    pub fn base(&self) -> &Path {
        self.note.parent().unwrap_or(&self.root)
    }

    /// Lee una imagen de la nota. Las de internet no se descargan.
    pub fn read(&self, src: &str) -> Option<Picture> {
        let root = self.root.canonicalize().ok()?;
        let main = crate::input::local(self.base(), src);
        let spare = crate::input::local(&self.root, src.trim_start_matches("../"));
        // Solo se lee lo que, ya resuelto, queda dentro de la bóveda.
        let bytes = [main, spare]
            .into_iter()
            .flatten()
            .filter_map(|path| path.canonicalize().ok())
            .filter(|path| path.starts_with(&root))
            .find_map(|path| read_limited(&path))?;
        let kind = Kind::sniff(&bytes)?;
        let size = match kind {
            Kind::Svg => svg_size(&bytes),
            _ => image::ImageReader::new(Cursor::new(&bytes))
                .with_guessed_format()
                .ok()?
                .into_dimensions()
                .ok()?,
        };
        Some(Picture { bytes, kind, size })
    }
}

fn read_limited(path: &Path) -> Option<Vec<u8>> {
    let file = fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_PICTURE).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// Tamaño de un SVG según sus atributos, o uno razonable si no lo dice.
fn svg_size(bytes: &[u8]) -> (u32, u32) {
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
    let number = |name: &str| {
        let at = text.find(&format!("{name}=\""))? + name.len() + 2;
        let value: String = text[at..]
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        value.parse::<f32>().ok().filter(|v| *v >= 1.)
    };
    match (number("width"), number("height")) {
        (Some(w), Some(h)) => (w as u32, h as u32),
        _ => (600, 400),
    }
}

/// La hoja con lo que enseñan sus consultas vivas y sus incrustaciones en este momento. Con
/// `quoted`, las incrustaciones van como citas.
pub fn whole(text: &str, place: &Place, quoted: bool) -> String {
    let text = crate::bases::expand_queries(text, &place.root, &place.note);
    embeds::expand(&text, place, quoted)
}

/// Escribe la nota en `dest`. El archivo aparece entero o no aparece.
pub fn write(
    format: Format,
    title: &str,
    text: &str,
    place: &Place,
    dest: &Path,
) -> Result<(), String> {
    let text = whole(text, place, true);
    let document = doc::parse_with(title, &text, &crate::math::vault_macros(&place.root));
    let bytes = match format {
        Format::Html => Ok(html::write(&document, place).into_bytes()),
        Format::Word => docx::write(&document, place).map_err(|e| e.to_string()),
        Format::Pdf => pdf::write(&document, place),
    };
    // La exportación corre en un hilo que sigue vivo: la fuente de las fórmulas no se queda.
    drop(document);
    crate::math::forget();
    let bytes = bytes?;
    let folder = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let save = || -> io::Result<()> {
        // El `mut` solo hace falta donde se fijan permisos.
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = tempfile::Builder::new();
        // Como cualquier archivo nuevo: el temporal nace solo para su dueño.
        #[cfg(unix)]
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
        let mut file = builder.tempfile_in(folder)?;
        file.write_all(&bytes)?;
        file.persist(dest).map_err(|e| e.error)?;
        Ok(())
    };
    save().map_err(|e| e.to_string())
}

/// `dest` con la extensión del formato, si la persona la quitó.
pub fn with_extension(dest: PathBuf, format: Format) -> PathBuf {
    let right = dest
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(format.extension()));
    if right {
        return dest;
    }
    let mut name = dest.file_name().unwrap_or_default().to_owned();
    name.push(".");
    name.push(format.extension());
    dest.with_file_name(name)
}

/// Texto para XML y HTML.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            // Caracteres de control que XML no admite.
            c if (c as u32) < 0x20 && !matches!(c, '\n' | '\t' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extension_is_added_only_when_missing() {
        let pdf = with_extension(PathBuf::from("/a/Nota.PDF"), Format::Pdf);
        assert_eq!(pdf, PathBuf::from("/a/Nota.PDF"));
        let word = with_extension(PathBuf::from("/a/Nota.v2"), Format::Word);
        assert_eq!(word, PathBuf::from("/a/Nota.v2.docx"));
    }

    #[test]
    fn pictures_are_recognised_by_their_bytes() {
        assert_eq!(Kind::sniff(b"\x89PNG\r\n"), Some(Kind::Png));
        assert_eq!(Kind::sniff(b"<?xml?><svg width=\"3\">"), Some(Kind::Svg));
        assert_eq!(Kind::sniff(b"hola"), None);
        assert_eq!(svg_size(b"<svg width=\"30\" height=\"12.5\">"), (30, 12));
    }

    #[test]
    fn every_format_writes_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let place = Place {
            note: folder.path().join("Nota.md"),
            root: folder.path().into(),
        };
        let note =
            "# Hola\n\nTexto con **negrita**, tildes y ñ.\n\n| a | b |\n|---|--:|\n| 1 | 2 |\n";
        for format in Format::ALL {
            let dest = folder.path().join(format!("nota.{}", format.extension()));
            match write(format, "Nota", note, &place, &dest) {
                Ok(()) => assert!(fs::metadata(&dest).unwrap().len() > 200),
                // Un equipo sin ninguna fuente no puede hacer PDF; lo demás sí.
                Err(e) if format == Format::Pdf && e.contains("fuente") => {}
                Err(e) => panic!("{format:?}: {e}"),
            }
        }
    }

    const PNG: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, b'I', b'H', b'D', b'R', 0,
        0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0x0a, b'I', b'D',
        b'A', b'T', 0x78, 0x9c, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0d, 0x0a, 0x2d, 0xb4, 0, 0, 0, 0,
        b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
    ];

    /// Una bóveda con `nota/` dentro y una carpeta `fuera/` con una imagen ajena.
    fn vault() -> (tempfile::TempDir, Place) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("boveda");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::create_dir_all(dir.path().join("fuera")).unwrap();
        fs::write(root.join("dentro.png"), PNG).unwrap();
        fs::write(root.join("sub/cerca.png"), PNG).unwrap();
        fs::write(dir.path().join("fuera/secreto.png"), PNG).unwrap();
        let place = Place {
            note: root.join("sub/Nota.md"),
            root,
        };
        (dir, place)
    }

    #[test]
    fn a_note_with_its_own_title_is_not_in_its_exported_query() {
        let (dir, place) = vault();
        let text =
            "---\ntitle: Otro nombre\n---\n#idea\n\n```consulta\nfile.hasTag(\"idea\")\n```\n";
        fs::write(&place.note, text).unwrap();
        fs::write(place.root.join("Vecina.md"), "#idea").unwrap();
        let dest = dir.path().join("salida.html");
        write(Format::Html, "Otro nombre", text, &place, &dest).unwrap();
        let html = fs::read_to_string(dest).unwrap();
        assert!(html.contains("<li>Vecina"), "{html}");
        assert!(!html.contains("<li>Nota"), "{html}");
    }

    #[test]
    fn pictures_inside_the_vault_are_read() {
        let (_dir, place) = vault();
        assert!(place.read("cerca.png").is_some());
        // Nota en una subcarpeta que apunta a una imagen de la raíz.
        assert!(place.read("../dentro.png").is_some());
        assert!(place.read("dentro.png").is_some());
    }

    #[test]
    fn pictures_outside_the_vault_are_refused() {
        let (dir, place) = vault();
        assert!(place.read("../../fuera/secreto.png").is_none());
        assert!(place.read("../../../fuera/secreto.png").is_none());
        assert!(place.read("../fuera/secreto.png").is_none());
        let absolute = dir.path().join("fuera/secreto.png");
        assert!(place.read(absolute.to_str().unwrap()).is_none());
    }

    #[test]
    fn a_link_pointing_out_of_the_vault_is_refused() {
        let (dir, place) = vault();
        let link = place.root.join("enlace.png");
        let target = dir.path().join("fuera/secreto.png");
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&target, &link).is_ok();
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&target, &link).is_ok();
        // En Windows crear enlaces puede requerir permisos que el equipo no da.
        if made {
            assert!(place.read("../enlace.png").is_none());
        }
    }
}

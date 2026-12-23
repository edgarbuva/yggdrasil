//! Documento de Word: un ZIP con XML. Usa estilos de título reales, para que Word arme el
//! índice y el panel de navegación, y listas con numeración de Word.
use super::doc::{Align, Block, Document, Formula, List, Style};
use super::{Kind, Place, escape};
use flate2::{Compression, Crc, write::DeflateEncoder};
use std::{collections::HashMap, fmt::Write as _, io::Write};

/// A4 con márgenes de 2,5 cm, en veinteavos de punto.
const TEXT_WIDTH: u32 = 9070;
/// Una pulgada en EMU, la unidad de las imágenes.
const INCH: u64 = 914_400;
/// Ancho del texto, en EMU.
const TEXT_EMU: u64 = TEXT_WIDTH as u64 * INCH / 1440;
const INDENT: u32 = 720;
/// Un punto en EMU.
const POINT: f32 = 12_700.;
/// Tamaño de la letra del texto, en puntos: las fórmulas se ajustan a él.
const TEXT_SIZE: f32 = 11.;

pub fn write(doc: &Document, place: &Place) -> std::io::Result<Vec<u8>> {
    let mut zip = Zip::default();
    let mut out = Writer {
        body: String::new(),
        links: HashMap::new(),
        rels: String::new(),
        next_rel: 10,
        lists: Vec::new(),
        pictures: 0,
        kinds: Vec::new(),
        fonts: None,
        failed: None,
        zip: &mut zip,
        place,
    };
    out.paragraph("Title", "", &[plain(&doc.title)], &Style::default());
    out.blocks(&doc.blocks, Context::default())?;
    let footnotes = out.footnotes(&doc.notes)?;
    if let Some(error) = out.failed.take() {
        return Err(error);
    }
    let Writer {
        body,
        rels,
        lists,
        kinds,
        ..
    } = out;

    let mut types = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>"#,
    );
    for kind in kinds {
        let _ = write!(
            types,
            r#"<Default Extension="{}" ContentType="{}"/>"#,
            extension(kind),
            kind.mime()
        );
    }
    if footnotes.is_some() {
        types.push_str(r#"<Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/>"#);
    }
    types.push_str(r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#);
    zip.add("[Content_Types].xml", types.as_bytes(), true)?;
    zip.add("_rels/.rels", ROOT_RELS.as_bytes(), true)?;
    let core = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title></cp:coreProperties>"#,
        escape(&doc.title)
    );
    zip.add("docProps/core.xml", core.as_bytes(), true)?;
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document {NAMESPACES}><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1418" w:right="1418" w:bottom="1418" w:left="1418" w:header="709" w:footer="709" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    zip.add("word/document.xml", document.as_bytes(), true)?;
    let footnote_rel = if footnotes.is_some() {
        r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/>"#
    } else {
        ""
    };
    let all_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>{footnote_rel}{rels}</Relationships>"#
    );
    zip.add("word/_rels/document.xml.rels", all_rels.as_bytes(), true)?;
    if let Some(footnotes) = footnotes {
        zip.add("word/footnotes.xml", footnotes.as_bytes(), true)?;
        // Las notas usan los mismos enlaces e imágenes que el cuerpo, con los mismos números.
        let note_rels = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#
        );
        zip.add("word/_rels/footnotes.xml.rels", note_rels.as_bytes(), true)?;
    }
    zip.add("word/styles.xml", STYLES.as_bytes(), true)?;
    zip.add("word/numbering.xml", numbering(&lists).as_bytes(), true)?;
    Ok(zip.finish())
}

#[derive(Clone, Copy, Default)]
struct Context {
    quote: bool,
    /// Sangría del contenido de un elemento de lista.
    indent: u32,
    /// Nivel de la próxima lista.
    level: u32,
}

struct Writer<'a> {
    body: String,
    links: HashMap<String, String>,
    rels: String,
    next_rel: usize,
    /// Comienzo de cada lista numerada, por su número en `numbering.xml`.
    lists: Vec<(u32, u64)>,
    pictures: usize,
    kinds: Vec<Kind>,
    /// Fuentes del equipo, para los textos de los gráficos. Se cargan con el primero.
    fonts: Option<std::sync::Arc<fontdb::Database>>,
    /// Error al guardar una fórmula dentro de un párrafo, que no devuelve errores.
    failed: Option<std::io::Error>,
    zip: &'a mut Zip,
    place: &'a Place,
}

impl Writer<'_> {
    fn blocks(&mut self, blocks: &[Block], cx: Context) -> std::io::Result<()> {
        let normal = if cx.quote { "Quote" } else { "" };
        let ind = indent(cx.indent);
        for block in blocks {
            match block {
                Block::Heading(level, line) => {
                    let style = format!("Heading{}", level.clamp(&1, &6));
                    self.paragraph(&style, "", line, &Style::default());
                }
                Block::Paragraph(line) => self.paragraph(normal, &ind, line, &Style::default()),
                Block::List(list) => self.list(list, cx)?,
                Block::Quote(inner) => self.blocks(inner, Context { quote: true, ..cx })?,
                Block::Code { text, .. } => {
                    let lines: Vec<&str> = text.split('\n').collect();
                    for (n, line) in lines.iter().enumerate() {
                        let line = line.strip_suffix('\r').unwrap_or(line);
                        // El último deja aire antes de lo que sigue.
                        let extra = if n + 1 == lines.len() {
                            format!(r#"{ind}<w:spacing w:after="200"/>"#)
                        } else {
                            ind.clone()
                        };
                        self.paragraph("Code", &extra, &[plain(line)], &Style::default());
                    }
                    // Algunos programas no dejan el espacio de después antes de una tabla.
                    self.body.push_str(
                        r#"<w:p><w:pPr><w:spacing w:after="0" w:line="120" w:lineRule="exact"/></w:pPr></w:p>"#,
                    );
                }
                Block::Table(table) => self.table(table),
                Block::Figure(figure) => {
                    let scene = figure.scene(640.);
                    let label = figure.label();
                    match self.raster(&scene) {
                        Some(found) => {
                            let run = self.picture(found, &label)?;
                            let _ = write!(self.body, "<w:p><w:pPr>{ind}</w:pPr>{run}</w:p>");
                        }
                        None => {
                            let line = [plain(&label)];
                            self.paragraph(normal, &ind, &line, &Style::default());
                        }
                    }
                }
                Block::Image(picture) => {
                    let found = self.place.read(&picture.src);
                    // Word no muestra WebP ni SVG sin una copia en otro formato.
                    match found.filter(|p| matches!(p.kind, Kind::Png | Kind::Jpeg | Kind::Gif)) {
                        Some(found) => {
                            let run = self.picture(found, &picture.alt)?;
                            let _ = write!(self.body, "<w:p><w:pPr>{ind}</w:pPr>{run}</w:p>");
                        }
                        None => {
                            let shown = if picture.alt.is_empty() {
                                &picture.src
                            } else {
                                &picture.alt
                            };
                            let line = [plain(&format!("Imagen: {shown}"))];
                            let style = Style {
                                italic: true,
                                ..Default::default()
                            };
                            self.paragraph(normal, &ind, &line, &style);
                        }
                    }
                }
                // Con sangría o centrada, la ecuación ya trae su propio párrafo.
                Block::Math(formula) if let Some(math) = equation(formula) => {
                    let _ = write!(self.body, "<w:p><w:pPr>{ind}</w:pPr>{math}</w:p>");
                }
                Block::Math(formula) => match self.formula(formula) {
                    Some(run) => {
                        let _ = write!(
                            self.body,
                            r#"<w:p><w:pPr>{ind}<w:jc w:val="center"/></w:pPr>{run}</w:p>"#
                        );
                    }
                    None => {
                        let line = [plain(&formula.latex)];
                        self.paragraph(normal, &ind, &line, &Style::default());
                    }
                },
                Block::Rule => self.body.push_str(
                    r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="D0D5DD"/></w:pBdr></w:pPr></w:p>"#,
                ),
            }
        }
        Ok(())
    }

    fn list(&mut self, list: &List, cx: Context) -> std::io::Result<()> {
        let level = cx.level.min(8);
        let id = match list.start {
            Some(start) => {
                self.lists.push((level, start));
                // Las numeradas empiezan en 2: el 1 es el de las viñetas.
                self.lists.len() + 1
            }
            None => 1,
        };
        let inner = Context {
            indent: INDENT * (level + 1),
            level: level + 1,
            ..cx
        };
        for item in &list.items {
            let mut rest = item.blocks.as_slice();
            let first = match rest.split_first() {
                Some((Block::Paragraph(line), tail)) => {
                    rest = tail;
                    line.as_slice()
                }
                _ => &[],
            };
            let style = if cx.quote { "Quote" } else { "ListParagraph" };
            match item.task {
                Some(done) => {
                    let mark = plain(if done { "☒ " } else { "☐ " });
                    let line: Vec<_> = std::iter::once(mark).chain(first.iter().cloned()).collect();
                    let ind = format!(
                        r#"<w:ind w:left="{}" w:hanging="360"/>"#,
                        INDENT * (level + 1)
                    );
                    self.paragraph(style, &ind, &line, &Style::default());
                }
                None => {
                    let number = format!(
                        r#"<w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{id}"/></w:numPr>"#
                    );
                    self.paragraph(style, &number, first, &Style::default());
                }
            }
            self.blocks(rest, inner)?;
        }
        Ok(())
    }

    fn table(&mut self, table: &super::doc::Table) {
        let columns = table.rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
        // Cada columna, según lo largo de su texto más largo.
        let weights: Vec<u32> = (0..columns)
            .map(|c| {
                let longest = table
                    .rows
                    .iter()
                    .filter_map(|row| row.get(c))
                    .map(|cell| super::doc::words(cell).chars().count())
                    .max()
                    .unwrap_or(0);
                longest.clamp(4, 40) as u32
            })
            .collect();
        let total: u32 = weights.iter().sum();
        let widths: Vec<u32> = weights.iter().map(|w| TEXT_WIDTH * w / total).collect();
        self.body.push_str(r#"<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/><w:tblW w:w="5000" w:type="pct"/><w:tblLook w:val="04A0" w:firstRow="1" w:lastRow="0" w:firstColumn="0" w:lastColumn="0" w:noHBand="0" w:noVBand="1"/></w:tblPr><w:tblGrid>"#);
        for width in &widths {
            let _ = write!(self.body, r#"<w:gridCol w:w="{width}"/>"#);
        }
        self.body.push_str("</w:tblGrid>");
        for (r, row) in table.rows.iter().enumerate() {
            let head = r == 0;
            self.body.push_str("<w:tr>");
            if head {
                self.body.push_str("<w:trPr><w:tblHeader/></w:trPr>");
            }
            for (c, width) in widths.iter().enumerate() {
                let shade = if head {
                    r#"<w:shd w:val="clear" w:color="auto" w:fill="F3F4F6"/>"#
                } else {
                    ""
                };
                let _ = write!(
                    self.body,
                    r#"<w:tc><w:tcPr><w:tcW w:w="{width}" w:type="dxa"/>{shade}</w:tcPr>"#
                );
                let jc = match table.aligns.get(c).copied().unwrap_or_default() {
                    Align::Left => "",
                    Align::Center => r#"<w:jc w:val="center"/>"#,
                    Align::Right => r#"<w:jc w:val="right"/>"#,
                };
                let extra = format!(r#"<w:spacing w:before="40" w:after="40"/>{jc}"#);
                let base = Style {
                    bold: head,
                    ..Default::default()
                };
                let cell = row.get(c).map_or(&[][..], Vec::as_slice);
                self.paragraph("", &extra, cell, &base);
                self.body.push_str("</w:tc>");
            }
            self.body.push_str("</w:tr>");
        }
        self.body.push_str("</w:tbl>");
        // Sin un párrafo entre medias, Word junta dos tablas seguidas en una.
        self.body
            .push_str(r#"<w:p><w:pPr><w:spacing w:after="0"/></w:pPr></w:p>"#);
    }

    fn paragraph(&mut self, style: &str, extra: &str, line: &[super::doc::Span], base: &Style) {
        self.body.push_str("<w:p><w:pPr>");
        if !style.is_empty() {
            let _ = write!(self.body, r#"<w:pStyle w:val="{style}"/>"#);
        }
        self.body.push_str(extra);
        self.body.push_str("</w:pPr>");
        for span in line {
            let style = Style {
                bold: span.style.bold || base.bold,
                italic: span.style.italic || base.italic,
                ..span.style.clone()
            };
            if let Some(n) = &style.note {
                let _ = write!(
                    self.body,
                    r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteReference w:id="{}"/></w:r>"#,
                    escape(n)
                );
                continue;
            }
            let run = match &style.math {
                Some(formula) => equation(formula)
                    .or_else(|| self.formula(formula))
                    .unwrap_or_else(|| run(&format!("${}$", span.text), &style)),
                None => run(&span.text, &style),
            };
            match &style.link {
                Some(link) => {
                    let id = self.link(link);
                    let _ = write!(self.body, r#"<w:hyperlink r:id="{id}">{run}</w:hyperlink>"#);
                }
                None => self.body.push_str(&run),
            }
        }
        self.body.push_str("</w:p>");
    }

    /// Las notas al pie como notas de Word, que Word numera y pone al pie de cada página.
    /// Su número es el mismo que lleva la marca en el texto.
    fn footnotes(&mut self, notes: &List) -> std::io::Result<Option<String>> {
        if notes.items.is_empty() {
            return Ok(None);
        }
        let mut out = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:footnotes {NAMESPACES}><w:footnote w:type="separator" w:id="-1"><w:p><w:pPr><w:spacing w:after="0"/></w:pPr><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:type="continuationSeparator" w:id="0"><w:p><w:pPr><w:spacing w:after="0"/></w:pPr><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>"#
        );
        for (i, item) in notes.items.iter().enumerate() {
            let body = std::mem::take(&mut self.body);
            self.blocks(&item.blocks, Context::default())?;
            let mut inner = std::mem::replace(&mut self.body, body);
            let mark = r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> </w:t></w:r>"#;
            match inner.find("</w:pPr>") {
                Some(at) if inner.starts_with("<w:p>") => {
                    inner.insert_str(at + "</w:pPr>".len(), mark);
                }
                _ => inner.insert_str(0, &format!("<w:p>{mark}</w:p>")),
            }
            let _ = write!(out, r#"<w:footnote w:id="{}">{inner}</w:footnote>"#, i + 1);
        }
        out.push_str("</w:footnotes>");
        Ok(Some(out))
    }

    fn link(&mut self, url: &str) -> String {
        if let Some(id) = self.links.get(url) {
            return id.clone();
        }
        let id = format!("rId{}", self.next_rel);
        self.next_rel += 1;
        let _ = write!(
            self.rels,
            r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="{}" TargetMode="External"/>"#,
            escape(url)
        );
        self.links.insert(url.to_owned(), id.clone());
        id
    }

    /// La escena como PNG al doble de resolución, para que se vea nítida al imprimir.
    fn raster(&mut self, scene: &crate::scene::Scene) -> Option<super::Picture> {
        use resvg::{tiny_skia, usvg};
        let fonts = self.fonts.get_or_insert_with(|| {
            let mut db = fontdb::Database::new();
            db.load_system_fonts();
            std::sync::Arc::new(db)
        });
        let options = usvg::Options {
            fontdb: fonts.clone(),
            ..Default::default()
        };
        let tree = usvg::Tree::from_str(&crate::scene::svg(scene), &options).ok()?;
        let (w, h) = (scene.width as u32, scene.height as u32);
        let mut pixmap = tiny_skia::Pixmap::new(w * 2, h * 2)?;
        pixmap.fill(tiny_skia::Color::WHITE);
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(2., 2.),
            &mut pixmap.as_mut(),
        );
        Some(super::Picture {
            bytes: pixmap.encode_png().ok()?,
            kind: Kind::Png,
            size: (w, h),
        })
    }

    /// Una fórmula como imagen nítida, a la medida de la letra del texto. Dentro de una
    /// frase baja lo que la fórmula tiene por debajo de su línea base, para sentarse en ella.
    /// Es lo que queda cuando `equation` no sabe decirla entera.
    fn formula(&mut self, formula: &Formula) -> Option<String> {
        use resvg::{tiny_skia, usvg};
        let made = &formula.made;
        let zoom = TEXT_SIZE * crate::math::MATCH / crate::math::SIZE as f32;
        let (mut w, mut h) = (made.width * zoom, made.height * zoom);
        if w * POINT > TEXT_EMU as f32 {
            let fit = TEXT_EMU as f32 / (w * POINT);
            (w, h) = (w * fit, h * fit);
        }
        // Cuatro píxeles por punto: unos 300 por pulgada, como para imprimir.
        let scale = 4. * w / made.width;
        let svg = made.svg.replace(super::doc::INK_SVG, "#000000");
        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()?;
        let mut pixmap = tiny_skia::Pixmap::new(
            (made.width * scale).ceil().max(1.) as u32,
            (made.height * scale).ceil().max(1.) as u32,
        )?;
        // El SVG mide en puntos y `usvg` lo lee en píxeles: se deshace.
        let scale = scale * made.width / tree.size().width().max(0.01);
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        let found = super::Picture {
            bytes: pixmap.encode_png().ok()?,
            kind: Kind::Png,
            size: (pixmap.width(), pixmap.height()),
        };
        let size = ((w * POINT) as u64, (h * POINT) as u64);
        let run = match self.drawing(found, &formula.latex, size) {
            Ok(run) => run,
            Err(error) => {
                self.failed.get_or_insert(error);
                return None;
            }
        };
        if formula.display {
            return Some(run);
        }
        // En medios puntos. Word la baja; LibreOffice no mueve las imágenes.
        let down = ((made.height - made.baseline) / made.height * h * 2.).round();
        if down < 1. {
            return Some(run);
        }
        Some(run.replacen(
            "<w:r>",
            &format!(r#"<w:r><w:rPr><w:position w:val="-{down}"/></w:rPr>"#),
            1,
        ))
    }

    /// Guarda la imagen en el ZIP en cuanto se lee, y devuelve el texto que la coloca.
    fn picture(&mut self, found: super::Picture, alt: &str) -> std::io::Result<String> {
        // A 96 puntos por pulgada, sin pasar del ancho del texto.
        let (w, h) = (found.size.0.max(1) as u64, found.size.1.max(1) as u64);
        let mut cx = w * INCH / 96;
        let mut cy = h * INCH / 96;
        if cx > TEXT_EMU {
            cy = cy * TEXT_EMU / cx;
            cx = TEXT_EMU;
        }
        self.drawing(found, alt, (cx, cy))
    }

    /// Guarda la imagen en el ZIP y devuelve el texto que la coloca, de `cx` por `cy` EMU.
    fn drawing(
        &mut self,
        found: super::Picture,
        alt: &str,
        (cx, cy): (u64, u64),
    ) -> std::io::Result<String> {
        self.pictures += 1;
        let n = self.pictures;
        let name = format!("image{n}.{}", extension(found.kind));
        // Ya vienen comprimidas: comprimirlas otra vez solo gasta tiempo.
        self.zip
            .add(&format!("word/media/{name}"), &found.bytes, false)?;
        if !self.kinds.contains(&found.kind) {
            self.kinds.push(found.kind);
        }
        let id = format!("rId{}", self.next_rel);
        self.next_rel += 1;
        let _ = write!(
            self.rels,
            r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/{name}"/>"#
        );
        let alt = escape(alt);
        Ok(format!(
            r#"<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:docPr id="{n}" name="Imagen {n}" descr="{alt}"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{n}" name="{name}" descr="{alt}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{id}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#
        ))
    }
}

fn indent(left: u32) -> String {
    if left == 0 {
        return String::new();
    }
    format!(r#"<w:ind w:left="{left}"/>"#)
}

fn plain(text: &str) -> super::doc::Span {
    super::doc::Span {
        text: text.to_owned(),
        style: Style::default(),
    }
}

fn run(text: &str, style: &Style) -> String {
    let mut props = String::new();
    if style.link.is_some() {
        props.push_str(r#"<w:rStyle w:val="Hyperlink"/>"#);
    } else if style.code {
        props.push_str(r#"<w:rStyle w:val="CodeChar"/>"#);
    }
    if style.bold {
        props.push_str("<w:b/>");
    }
    if style.italic {
        props.push_str("<w:i/>");
    }
    if style.strike {
        props.push_str("<w:strike/>");
    }
    let mut out = format!("<w:r><w:rPr>{props}</w:rPr>");
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push_str("<w:br/>");
        }
        let _ = write!(out, r#"<w:t xml:space="preserve">{}</w:t>"#, escape(line));
    }
    out.push_str("</w:r>");
    out
}

fn extension(kind: Kind) -> &'static str {
    match kind {
        Kind::Png => "png",
        Kind::Jpeg => "jpeg",
        Kind::Gif => "gif",
        Kind::Webp => "webp",
        Kind::Svg => "svg",
    }
}

fn numbering(lists: &[(u32, u64)]) -> String {
    let mut out = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering {NAMESPACES}>"#
    );
    // La 0 es la de viñetas. Cada lista numerada tiene la suya, con su comienzo: no todos
    // los programas respetan un comienzo distinto sobre una definición compartida.
    let mut abstracts = vec![None];
    abstracts.extend(lists.iter().map(Some));
    for (id, numbered) in abstracts.iter().enumerate() {
        let _ = write!(
            out,
            r#"<w:abstractNum w:abstractNumId="{id}"><w:multiLevelType w:val="hybridMultilevel"/>"#
        );
        for level in 0..9u32 {
            let (format, text, start) = match numbered {
                Some((at, start)) => {
                    let start = if *at == level { *start } else { 1 };
                    ("decimal", format!("%{}.", level + 1), start)
                }
                None => ("bullet", ["•", "◦", "▪"][level as usize % 3].to_owned(), 1),
            };
            let _ = write!(
                out,
                r#"<w:lvl w:ilvl="{level}"><w:start w:val="{start}"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{}" w:hanging="360"/></w:pPr></w:lvl>"#,
                INDENT * (level + 1)
            );
        }
        out.push_str("</w:abstractNum>");
    }
    for id in 0..abstracts.len() {
        let _ = write!(
            out,
            r#"<w:num w:numId="{}"><w:abstractNumId w:val="{id}"/></w:num>"#,
            id + 1
        );
    }
    out.push_str("</w:numbering>");
    out
}

/// La fórmula como ecuación de Word, que se edita con su propio editor.
fn equation(formula: &Formula) -> Option<String> {
    crate::math::omml(&formula.applied, formula.display)
}

const NAMESPACES: &str = r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#;

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:szCs w:val="22"/><w:lang w:val="es-ES"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="140" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="240"/></w:pPr><w:rPr><w:b/><w:sz w:val="52"/><w:szCs w:val="52"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="360" w:after="120"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="40"/><w:szCs w:val="40"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="320" w:after="120"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/><w:szCs w:val="32"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="280" w:after="100"/><w:outlineLvl w:val="2"/></w:pPr><w:rPr><w:b/><w:sz w:val="28"/><w:szCs w:val="28"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading4"><w:name w:val="heading 4"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="80"/><w:outlineLvl w:val="3"/></w:pPr><w:rPr><w:b/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading5"><w:name w:val="heading 5"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="80"/><w:outlineLvl w:val="4"/></w:pPr><w:rPr><w:b/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading6"><w:name w:val="heading 6"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="80"/><w:outlineLvl w:val="5"/></w:pPr><w:rPr><w:b/><w:i/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val="single" w:sz="18" w:space="8" w:color="D0D5DD"/></w:pBdr><w:ind w:left="300"/></w:pPr><w:rPr><w:color w:val="59636E"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Code"><w:name w:val="Code"/><w:basedOn w:val="Normal"/><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="F3F4F6"/><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/><w:noProof/><w:sz w:val="19"/><w:szCs w:val="19"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="60"/><w:contextualSpacing/></w:pPr></w:style>
<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="0969DA"/><w:u w:val="single"/></w:rPr></w:style>
<w:style w:type="character" w:styleId="CodeChar"><w:name w:val="Code Char"/><w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/><w:sz w:val="20"/><w:shd w:val="clear" w:color="auto" w:fill="F3F4F6"/></w:rPr></w:style>
<w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="D0D5DD"/><w:left w:val="single" w:sz="4" w:space="0" w:color="D0D5DD"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="D0D5DD"/><w:right w:val="single" w:sz="4" w:space="0" w:color="D0D5DD"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="D0D5DD"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="D0D5DD"/></w:tblBorders><w:tblCellMar><w:left w:w="108" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>
</w:styles>"#;

/// ZIP mínimo: lo justo para un `.docx`, sin ZIP64 ni cifrado.
#[derive(Default)]
struct Zip {
    out: Vec<u8>,
    central: Vec<u8>,
    count: u16,
}

impl Zip {
    fn add(&mut self, name: &str, data: &[u8], compress: bool) -> std::io::Result<()> {
        let mut crc = Crc::new();
        crc.update(data);
        let packed;
        let (method, body) = if compress {
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(data)?;
            packed = encoder.finish()?;
            (8u16, packed.as_slice())
        } else {
            (0u16, data)
        };
        let too_big = || std::io::Error::other("El documento es demasiado grande");
        let offset = u32::try_from(self.out.len()).map_err(|_| too_big())?;
        let size = u32::try_from(data.len()).map_err(|_| too_big())?;
        let packed_size = u32::try_from(body.len()).map_err(|_| too_big())?;
        // 1 de enero de 1980: la fecha no importa y así el archivo sale siempre igual.
        let (time, date) = (0u16, 33u16);
        let head = |out: &mut Vec<u8>, central: bool| {
            out.extend_from_slice(if central {
                &[0x50, 0x4b, 0x01, 0x02, 20, 0]
            } else {
                &[0x50, 0x4b, 0x03, 0x04]
            });
            // Versión 2.0 y nombres en UTF-8.
            for value in [20u16, 0x0800, method, time, date] {
                out.extend_from_slice(&value.to_le_bytes());
            }
            for value in [crc.sum(), packed_size, size] {
                out.extend_from_slice(&value.to_le_bytes());
            }
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
        };
        head(&mut self.out, false);
        self.out.extend_from_slice(name.as_bytes());
        self.out.extend_from_slice(body);
        head(&mut self.central, true);
        // Comentario, disco y atributos.
        self.central.extend_from_slice(&[0; 10]);
        self.central.extend_from_slice(&offset.to_le_bytes());
        self.central.extend_from_slice(name.as_bytes());
        self.count += 1;
        Ok(())
    }

    fn finish(mut self) -> Vec<u8> {
        let start = self.out.len() as u32;
        let size = self.central.len() as u32;
        self.out.append(&mut self.central);
        self.out
            .extend_from_slice(&[0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0]);
        self.out.extend_from_slice(&self.count.to_le_bytes());
        self.out.extend_from_slice(&self.count.to_le_bytes());
        self.out.extend_from_slice(&size.to_le_bytes());
        self.out.extend_from_slice(&start.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::super::doc::parse;
    use super::*;

    #[test]
    fn footnotes_are_word_footnotes() {
        let place = Place {
            note: "/no/existe/Nota.md".into(),
            root: "/no/existe".into(),
        };
        let note = "Dato[^1] y [web](https://a.b).\n\n[^1]: Fuente en [web](https://c.d).\n";
        let doc = parse("T", note);
        let mut zip = Zip::default();
        let mut out = Writer {
            body: String::new(),
            links: HashMap::new(),
            rels: String::new(),
            next_rel: 10,
            lists: Vec::new(),
            pictures: 0,
            kinds: Vec::new(),
            fonts: None,
            failed: None,
            zip: &mut zip,
            place: &place,
        };
        out.blocks(&doc.blocks, Context::default()).unwrap();
        assert!(out.body.contains(r#"<w:footnoteReference w:id="1"/>"#));
        let notes = out.footnotes(&doc.notes).unwrap().unwrap();
        assert!(notes.contains(r#"<w:footnote w:id="1"><w:p><w:pPr></w:pPr><w:r>"#));
        assert!(notes.contains("<w:footnoteRef/>"));
        assert!(notes.contains("Fuente en "));
        let bytes = write(&doc, &place).unwrap();
        for name in ["word/footnotes.xml", "word/_rels/footnotes.xml.rels"] {
            assert!(bytes.windows(name.len()).any(|w| w == name.as_bytes()));
        }
    }

    #[test]
    fn formulas_are_equations_or_pictures() {
        let place = Place {
            note: "/no/existe/Nota.md".into(),
            root: "/no/existe".into(),
        };
        let pictures = |note: &str| {
            let bytes = write(&parse("T", note), &place).unwrap();
            if let Some(path) = std::env::var_os("DOCX") {
                std::fs::write(path, &bytes).unwrap();
            }
            bytes.windows(10).filter(|w| w == b"word/media").count()
        };
        assert!(pictures("Rojo $\\color{red}{x}$.") > 0);
        assert_eq!(
            pictures(
                "Masa $E=mc^2$ y:\n\n$$\\sum_{i=1}^n \\frac{x_i}{2} = \\binom{n}{k}$$\n\nFin."
            ),
            0
        );
    }

    #[test]
    fn the_zip_lists_every_part() {
        let place = Place {
            note: "/no/existe/Nota.md".into(),
            root: "/no/existe".into(),
        };
        let note = "# Uno\n\n1. a\n2. b\n\n3. c\n\n- [ ] t\n\n> cita [web](https://a.b)\n";
        let bytes = write(&parse("T & T", note), &place).unwrap();
        assert!(bytes.starts_with(b"PK\x03\x04"));
        let end = bytes.len() - 22;
        assert_eq!(&bytes[end..end + 4], b"PK\x05\x06");
        let count = u16::from_le_bytes([bytes[end + 10], bytes[end + 11]]);
        assert_eq!(count, 7);
        for name in [
            "word/document.xml",
            "word/numbering.xml",
            "[Content_Types].xml",
        ] {
            assert!(bytes.windows(name.len()).any(|w| w == name.as_bytes()));
        }
    }

    #[test]
    fn numbered_lists_restart_where_the_note_says() {
        let xml = numbering(&[(0, 1), (1, 3)]);
        assert!(xml.contains(r#"<w:abstractNum w:abstractNumId="2"><w:multiLevelType w:val="hybridMultilevel"/><w:lvl w:ilvl="0"><w:start w:val="1"/>"#));
        assert!(
            xml.contains(r#"<w:lvl w:ilvl="1"><w:start w:val="3"/><w:numFmt w:val="decimal"/>"#)
        );
        assert!(xml.contains(r#"<w:num w:numId="3"><w:abstractNumId w:val="2"/></w:num>"#));
    }
}

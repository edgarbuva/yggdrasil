use super::*;

fn zip(data: &[u8]) -> Vec<u8> {
    let mut out = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    out.write_all(data).unwrap();
    out.finish().unwrap()
}

fn stream(id: u32, dict: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!("{id} 0 obj\n<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream\nendobj\n");
    out
}

/// Dos páginas; la segunda hereda su fuente y sus objetos van en un paquete comprimido.
pub(crate) fn sample() -> Vec<u8> {
    let mut out = b"%PDF-1.5\n%\xe2\xe3\xcf\xd3\n".to_vec();
    // Cada letra mide 500: a 10 puntos, 5.
    let widths = "500 ".repeat(224);
    let font = format!(
        "4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /X /FirstChar 32 /Widths [{widths}] \
         /Encoding << /BaseEncoding /WinAnsiEncoding /Differences [1 /fi /ntilde] >> >>\nendobj\n"
    );
    out.extend(font.as_bytes());
    // «ñandú corre», «di-» / «fícil», y el espacio hecho con un salto.
    let one = b"q 1 0 0 1 0 0 cm BT /F1 10 Tf 14 TL 100 700 Td (\x02and\\372) Tj [ -600 (corre) ] TJ T* (muy di-) Tj T* (\x01cil) Tj ET Q";
    out.extend(stream(5, "/Filter /FlateDecode", &zip(one)));
    out.extend(stream(
        6,
        "",
        b"BT /F1 10 Tf 1 0 0 1 50 50 Tm (otra idea) Tj ET",
    ));
    let objects = [
        (1, "<< /Type /Catalog /Pages 2 0 R >>"),
        (
            2,
            "<< /Type /Pages /Kids [3 0 R 7 0 R] /Count 2 /Resources << /Font << /F1 4 0 R >> >> >>",
        ),
        (
            3,
            "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Annots [8 0 R 9 0 R 10 0 R] >>",
        ),
        (
            7,
            "<< /Type /Page /Parent 2 0 R /Contents [6 0 R] /Annots [11 0 R 12 0 R 13 0 R] >>",
        ),
        (
            8,
            "<< /Subtype /Highlight /Rect [100 670 160 710] /Contents (Ojo: 1 * 2) /QuadPoints [120 682 140 682 120 696 140 696 100 668 130 668 100 682 130 682] >>",
        ),
        (
            9,
            "<< /Subtype /Highlight /Rect [100 697 160 712] /QuadPoints [100 712 160 712 100 698 160 698] >>",
        ),
        (10, "<< /Subtype /Link /Rect [0 0 10 10] >>"),
        (
            11,
            "<< /Subtype /Underline /Rect [70 45 100 62] /Contents (idea) >>",
        ),
        (
            12,
            "<< /Subtype /Text /Rect [300 700 320 720] /Contents <FEFF00610071007500ED> >>",
        ),
        (
            13,
            "<< /Subtype /Text /IRT 12 0 R /Rect [300 700 320 720] /Contents (respuesta) >>",
        ),
    ];
    let (mut index, mut body) = (String::new(), String::new());
    for (id, text) in objects {
        index += &format!("{id} {} ", body.len());
        body += text;
        body.push('\n');
    }
    let dict = format!(
        "/Type /ObjStm /N {} /First {} /Filter /FlateDecode",
        objects.len(),
        index.len()
    );
    out.extend(stream(20, &dict, &zip((index + &body).as_bytes())));
    out.extend(stream(21, "/Type /XRef /Root 1 0 R /Size 22", b""));
    out.extend(b"startxref\n0\n%%EOF\n");
    out
}

#[test]
fn highlights_say_what_is_under_them_and_where() {
    let marks = parse(&sample()).unwrap();
    let got: Vec<_> = marks
        .iter()
        .map(|m| (m.page, m.kind, m.text.as_str(), m.comment.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (1, Kind::Mark, "ñandú corre", ""),
            (1, Kind::Mark, "dificil", "Ojo: 1 * 2"),
            (2, Kind::Note, "", "aquí"),
            // El comentario que repite lo marcado no se cuenta dos veces.
            (2, Kind::Under, "idea", ""),
        ]
    );
    assert_eq!(parse(&sample()).unwrap(), marks);
    // Si esto cambia, las hojas ya hechas repetirían sus citas.
    assert_eq!(digest("hola"), 0xb2c6_5197);
}

/// Los PDF antiguos usan Helvetica o Times sin decir cuánto mide cada letra.
#[test]
fn standard_fonts_without_widths_are_measured() {
    let page = "%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n\
        2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n\
        3 0 obj << /Type /Page /Parent 2 0 R /Contents 5 0 R /Annots [6 0 R] \
        /Resources << /Font << /F1 4 0 R >> >> >> endobj\n\
        4 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> endobj\n\
        6 0 obj << /Subtype /Highlight /Rect [163 697 209 709] >> endobj\n";
    let mut pdf = page.as_bytes().to_vec();
    let text = b"BT /F1 10 Tf 100 700 Td (Una milla fina de camino largo) Tj ET";
    pdf.extend(stream(5, "", text));
    pdf.extend(b"trailer << /Root 1 0 R >>");
    let marks = parse(&pdf).unwrap();
    assert_eq!(marks[0].text, "de camino");
}

#[test]
fn a_broken_file_never_hangs_or_panics() {
    let good = sample();
    for end in (0..good.len()).step_by(7) {
        parse(&good[..end]).ok();
    }
    let mut seed = 7u32;
    for _ in 0..600 {
        let mut bad = good.clone();
        for _ in 0..6 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let at = seed as usize % bad.len();
            bad[at] = (seed >> 13) as u8;
        }
        parse(&bad).ok();
    }
    let deep = [b"%PDF-1.4 1 0 obj ".as_slice(), &b"[<<".repeat(50_000)].concat();
    assert!(parse(&deep).is_err());
    // Páginas que se contienen a sí mismas, y una referencia circular.
    let loops = b"%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n\
        2 0 obj << /Kids [2 0 R 3 0 R] >> endobj\n3 0 obj 3 0 R endobj";
    assert!(parse(loops).unwrap().is_empty());
}

#[test]
fn protected_or_other_files_are_explained() {
    let locked =
        b"%PDF-1.4\n1 0 obj << /Type /Catalog >> endobj\ntrailer << /Encrypt 5 0 R /Root 1 0 R >>";
    assert!(parse(locked).unwrap_err().to_string().contains("protegido"));
    assert!(
        parse(b"hola")
            .unwrap_err()
            .to_string()
            .contains("no es un PDF")
    );
}

#[test]
fn the_note_only_gains_what_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    fs::create_dir(root.join("adjuntos")).unwrap();
    let pdf = root.join("adjuntos/Libro #1.pdf");
    fs::write(&pdf, sample()).unwrap();
    let made = note(&root, &pdf).unwrap();
    assert_eq!(made.added, 4);
    assert_eq!(made.note, root.join("Subrayados de Libro 1.md"));
    let text = fs::read_to_string(&made.note).unwrap();
    assert!(
        text.contains("> ñandú corre [p. 1](<adjuntos/Libro %231.pdf#page=1>) ^pdf-"),
        "{text}"
    );
    assert!(text.contains("\n\nOjo: 1 \\* 2\n\n## Página 2\n"), "{text}");
    // Lo escrito a mano se queda, y volver a leer no repite.
    let mine = text.replace("> ñandú corre", "> El ñandú corre, según él,");
    fs::write(&made.note, &mine).unwrap();
    assert_eq!(note(&root, &pdf).unwrap().added, 0);
    assert_eq!(fs::read_to_string(&made.note).unwrap(), mine);
    // Si se borra uno de la hoja, vuelve al final sin tocar lo demás.
    let gone = mine.lines().find(|l| l.contains("ñandú")).unwrap();
    fs::write(&made.note, mine.replace(gone, "")).unwrap();
    assert_eq!(note(&root, &pdf).unwrap().added, 1);
    let last = fs::read_to_string(&made.note).unwrap();
    assert!(last.contains("Ojo") && last.trim_end().lines().last().unwrap().contains("ñandú"));
}

#[test]
fn quotes_from_a_pdf_stay_as_text() {
    assert_eq!(plain("1. [[a]] #b"), "1\\. \\[\\[a\\]\\] \\#b");
    assert_eq!(plain("- x"), "\\- x");
    assert_eq!(plain("2026 fue"), "2026 fue");
}

/// Con un PDF de verdad: `PDF=/ruta cargo test real_pdf -- --ignored --nocapture`.
#[test]
#[ignore]
fn real_pdf() {
    let path = std::env::var("PDF").unwrap();
    let start = std::time::Instant::now();
    let marks = read(Path::new(&path)).unwrap();
    println!("{} en {:?}", marks.len(), start.elapsed());
    for mark in marks.iter().take(20) {
        println!("{mark:?}");
    }
}
